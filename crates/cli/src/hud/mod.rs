//! El HUD: un servidor web local (solo 127.0.0.1) que dibuja la memoria como un cerebro
//! en vivo. Pide una clave que va en la URL la primera vez y queda en una galleta;
//! revisa el `Host` (contra el «DNS rebinding») y el `Origin` de los POST.

pub(crate) mod http;

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

use brainhud_aplicacion::codigo::BuscarCodigo;
use brainhud_aplicacion::mapa::{proyecto_de_ruta, ArmarMapa};
use brainhud_dominio::anatomia::{geometria, Forma};
use brainhud_aplicacion::proyectos::Proyectos;
use brainhud_aplicacion::parecidas::Parecidas;
use brainhud_aplicacion::salud::RevisarSalud;
use brainhud_aplicacion::sobre::{OpcionesSobre, Sobre};
use brainhud_dominio::proyecto::ResumenProyecto;
use brainhud_dominio::puertos::{
    FiltroCodigo, RepositorioAprendizaje, RepositorioCodigo, RepositorioHabilidades, RepositorioNotas,
    RepositorioProyectos,
};
use brainhud_dominio::simbolo::{Lenguaje, TipoSimbolo};
use brainhud_infraestructura::config::normalizar;

use crate::app::{App, Cerrojo};
use crate::lectura;

mod sesion;
use http::Pedido;

const PUERTOS: std::ops::RangeInclusive<u16> = 8780..=8789;
/// Sin pestañas abiertas durante este tiempo, el servidor se apaga solo.
const APAGAR_SIN_PESTANAS: Duration = Duration::from_secs(10 * 60);
/// Minutos de toques que trae el río al abrir.
const RIO_SEG: i64 = 15 * 60;

const INDEX: &str = include_str!("../../hud/index.html");
const APP_JS: &str = include_str!("../../hud/app.js");
const CEREBRO3D_JS: &str = include_str!("../../hud/cerebro3d.js");
const APP_CSS: &str = include_str!("../../hud/app.css");
const ICONO: &str = include_str!("../../hud/icono.svg");

#[derive(Serialize, Deserialize)]
struct Ficha {
    puerto: u16,
    clave: String,
    pid: u32,
}

struct Estado {
    app: Mutex<App>,
    clave: String,
    puerto: u16,
    pestanas: AtomicUsize,
    ultima: Mutex<Instant>,
    proyectos: Mutex<(Instant, Vec<ResumenProyecto>)>,
    /// La geometría del cerebro ya empaquetada, por escala (armarla cuesta; se pide en cada carga).
    geometria: Mutex<Option<(f64, std::sync::Arc<Vec<u8>>)>>,
    /// El último mapa armado (cuesta: notas parecidas y disposición). Vale unos segundos: la página
    /// lo pide dos veces seguidas al cargar (la forma y el mapa).
    mapa: Mutex<Option<(Instant, std::sync::Arc<brainhud_aplicacion::mapa::Mapa>)>>,
}

impl Estado {
    /// El mapa del cerebro, armado ahora o hace menos de 5 segundos.
    fn mapa(&self, app: &App) -> anyhow::Result<std::sync::Arc<brainhud_aplicacion::mapa::Mapa>> {
        let mut m = self.mapa.lock().unwrap_or_else(|x| x.into_inner());
        if let Some((cuando, mapa)) = m.as_ref() {
            if cuando.elapsed() < Duration::from_secs(5) {
                return Ok(mapa.clone());
            }
        }
        let mapa = std::sync::Arc::new(ArmarMapa { almacen: &app.almacen, ahora: app.ahora() }.ejecutar().map_err(|e| anyhow::anyhow!("{e}"))?);
        *m = Some((Instant::now(), mapa.clone()));
        Ok(mapa)
    }

    fn tocar(&self) {
        *self.ultima.lock().unwrap() = Instant::now();
    }

    /// Lista de proyectos, recordada 30 s (para ubicar cada toque en vivo).
    fn proyectos(&self, app: &App) -> Vec<ResumenProyecto> {
        let mut g = self.proyectos.lock().unwrap();
        if g.1.is_empty() || g.0.elapsed() > Duration::from_secs(30) {
            if let Ok(p) = app.almacen.proyectos() {
                *g = (Instant::now(), p);
            }
        }
        g.1.clone()
    }
}

fn clave_nueva() -> String {
    let mut s = String::new();
    for i in 0..4u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i ^ std::process::id() as u64);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

fn ruta_ficha(datos: &Path) -> PathBuf {
    datos.join("hud.json")
}

/// Si ya hay un HUD corriendo, su URL.
fn hud_vivo(datos: &Path) -> Option<String> {
    hud_vivo_con_pestanas(datos).map(|(u, _)| u)
}

/// La URL del HUD que corre y cuántas pestañas tiene abiertas.
fn hud_vivo_con_pestanas(datos: &Path) -> Option<(String, usize)> {
    let f: Ficha = serde_json::from_slice(&std::fs::read(ruta_ficha(datos)).ok()?).ok()?;
    let mut s = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, f.puerto).into(), Duration::from_millis(400)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    use std::io::{Read, Write};
    let p = format!(
        "GET /api/vivo HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nCookie: brainhud={}\r\nConnection: close\r\n\r\n",
        f.puerto, f.clave
    );
    s.write_all(p.as_bytes()).ok()?;
    let mut r = String::new();
    s.read_to_string(&mut r).ok()?;
    if !(r.starts_with("HTTP/1.1 200") && r.contains("brainhud")) {
        return None;
    }
    // El cuerpo JSON empieza en la primera llave (las cabeceras no tienen ninguna).
    let cuerpo = r.find('{').map(|i| &r[i..]).unwrap_or("");
    let pestanas = serde_json::from_str::<serde_json::Value>(cuerpo).ok().and_then(|v| v.get("pestanas")?.as_u64()).unwrap_or(0) as usize;
    Some((url(f.puerto, &f.clave), pestanas))
}

/// Al abrir un editor de IA: si la opción `abrir_hud` está prendida, deja el HUD corriendo y abierto en
/// una pestaña, sin abrir otra si ya hay una (ni varias si arrancan varios agentes a la vez).
pub fn abrir_automatico(app: &App) -> Result<()> {
    if !app.config.abrir_hud {
        return Ok(());
    }
    // Varios arranques juntos (Devin lanza tres servidores): uno solo abre, el resto espera.
    // La hora va DENTRO de la marca: en Windows escribir 0 bytes no cambia la fecha del archivo, y la marca
    // vieja dejaba pasar a todos (dos HUD a la vez; el que quedaba sin pestaña se apagaba y borraba la ficha).
    let marca = app.datos.join("hud_abriendo");
    let ahora = app.ahora();
    let reciente = std::fs::read_to_string(&marca).ok().and_then(|t| t.trim().parse::<i64>().ok()).is_some_and(|t| (0..20).contains(&(ahora - t)));
    if reciente {
        return Ok(());
    }
    let _ = std::fs::write(&marca, ahora.to_string());
    match hud_vivo_con_pestanas(&app.datos) {
        Some((_, n)) if n > 0 => Ok(()),
        Some((u, _)) => {
            abrir_navegador(&u);
            Ok(())
        }
        None => en_fondo(&app.datos, None, true),
    }
}

/// Lanza `brainhud hud --auto` aparte, sin esperar (para hooks y servidores MCP que no deben demorarse).
pub fn abrir_automatico_en_fondo(app: &App) {
    if !app.config.abrir_hud {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["hud", "--auto"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_0008);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let _ = cmd.spawn();
}

fn url(puerto: u16, clave: &str) -> String {
    format!("http://127.0.0.1:{puerto}/?t={clave}")
}

pub fn abrir_navegador(url: &str) {
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        // WSL: sin escritorio Linux, el navegador es el de Windows.
        .or_else(|_| std::process::Command::new("wslview").arg(url).spawn());
    if r.is_err() {
        eprintln!("Abrí esta dirección en el navegador: {url}");
    }
}

/// Lanza el HUD como proceso aparte (sin ventana) y espera a que conteste.
fn en_fondo(datos: &Path, puerto: Option<u16>, navegador: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("hud");
    if let Some(p) = puerto {
        cmd.args(["--puerto", &p.to_string()]);
    }
    if !navegador {
        cmd.arg("--sin-navegador");
    }
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    // En macOS/Linux, en su propio grupo: así no muere con la terminal o el hook que lo lanzó.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().context("no pude lanzar el HUD")?;
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(u) = hud_vivo(datos) {
            println!("BrainHUD abierto en {u}");
            return Ok(());
        }
    }
    bail!("el HUD no arrancó en 5 s; prueba `brainhud hud` para ver el error")
}

pub fn servir(app: App, puerto: Option<u16>, navegador: bool, quedarse: bool, fondo: bool) -> Result<()> {
    if let Some(u) = hud_vivo(&app.datos) {
        println!("El HUD ya está abierto: {u}");
        if navegador {
            abrir_navegador(&u);
        }
        return Ok(());
    }
    if fondo {
        return en_fondo(&app.datos, puerto, navegador);
    }
    let candidatos: Vec<u16> = match puerto {
        Some(p) => vec![p],
        None => PUERTOS.collect(),
    };
    let Some(oyente) = candidatos.iter().find_map(|p| TcpListener::bind((Ipv4Addr::LOCALHOST, *p)).ok()) else {
        bail!("no encontré un puerto libre ({:?})", candidatos);
    };
    let puerto = oyente.local_addr()?.port();
    let clave = clave_nueva();
    let ficha = ruta_ficha(&app.datos);
    std::fs::write(&ficha, serde_json::to_vec(&Ficha { puerto, clave: clave.clone(), pid: std::process::id() })?)
        .with_context(|| format!("no pude escribir {}", normalizar(&ficha)))?;
    let direccion = url(puerto, &clave);
    println!("BrainHUD en {direccion}");
    if !quedarse {
        println!("(se apaga solo cuando no queda ninguna pestaña abierta por 10 minutos)");
    }
    let estado = Arc::new(Estado {
        app: Mutex::new(app),
        clave,
        puerto,
        pestanas: AtomicUsize::new(0),
        ultima: Mutex::new(Instant::now()),
        proyectos: Mutex::new((Instant::now(), Vec::new())),
geometria: Mutex::new(None),
        mapa: Mutex::new(None),
    });
    if navegador {
        abrir_navegador(&direccion);
    }
    if !quedarse {
        let e = estado.clone();
        let f = ficha.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(20));
            let quieto = e.ultima.lock().unwrap().elapsed();
            if e.pestanas.load(Ordering::SeqCst) == 0 && quieto > APAGAR_SIN_PESTANAS {
                // La ficha se borra solo si es la de este HUD (otro pudo escribir la suya después).
                let mia = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Ficha>(&b).ok()).is_some_and(|x| x.pid == std::process::id());
                if mia {
                    let _ = std::fs::remove_file(&f);
                }
                std::process::exit(0);
            }
        });
    }
    for conexion in oyente.incoming() {
        let Ok(s) = conexion else { continue };
        let e = estado.clone();
        std::thread::spawn(move || {
            let _ = atender(&e, s);
        });
    }
    Ok(())
}

fn atender(e: &Estado, mut s: TcpStream) -> std::io::Result<()> {
    let p = match http::leer_pedido(&s) {
        Ok(p) => p,
        Err(_) => return http::error(&mut s, 400, "pedido inválido"),
    };
    // Solo 127.0.0.1 o localhost con nuestro puerto: frena el «DNS rebinding».
    let host = p.cabecera("host").unwrap_or("");
    if host != format!("127.0.0.1:{}", e.puerto) && host != format!("localhost:{}", e.puerto) {
        return http::error(&mut s, 403, "host no permitido");
    }
    e.tocar();
    let autorizado = p.galleta("brainhud") == Some(e.clave.as_str());
    match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/") => {
            if p.param("t") == Some(e.clave.as_str()) {
                let galleta = format!("brainhud={}; HttpOnly; SameSite=Strict; Path=/", e.clave);
                return http::responder(&mut s, 302, "text/plain", b"", &[("Location", "/".into()), ("Set-Cookie", galleta)]);
            }
            if !autorizado {
                return http::responder(
                    &mut s,
                    401,
                    "text/html; charset=utf-8",
                    "<!doctype html><meta charset=utf-8><title>BrainHUD</title><p style=\"font:16px system-ui;margin:3em\">Para abrir el HUD corre <code>brainhud hud</code> (o <code>/brainhud:hud</code> en Claude Code): te da la dirección con la clave.</p>".as_bytes(),
                    &[],
                );
            }
            http::responder(&mut s, 200, "text/html; charset=utf-8", INDEX.as_bytes(), &[])
        }
        ("GET", "/app.js") => http::responder(&mut s, 200, "text/javascript; charset=utf-8", APP_JS.as_bytes(), &[]),
        ("GET", "/cerebro3d.js") => http::responder(&mut s, 200, "text/javascript; charset=utf-8", CEREBRO3D_JS.as_bytes(), &[]),
        // La forma del cerebro para el mapa de ahora (crece con los nodos), antes que el resto del HUD.
        ("GET", "/forma.js") => {
            let forma = if autorizado {
                let app = e.app.lock().unwrap_or_else(|x| x.into_inner());
                e.mapa(&app).map(|m| m.forma.clone()).ok()
            } else {
                None
            };
            let forma = forma.unwrap_or_else(|| Forma::para(0));
            let js = format!("const BRAINHUD_FORMA = {};
", serde_json::to_string(&forma).unwrap_or_else(|_| "null".into()));
            http::responder(&mut s, 200, "text/javascript; charset=utf-8", js.as_bytes(), &[("Cache-Control", "no-store".into())])
        }
        // La geometría fija (corteza, cerebelo, mesa…) como números listos para la tarjeta gráfica.
        ("GET", "/geometria.bin") => {
            if !autorizado {
                return http::error(&mut s, 401, "falta la clave");
            }
            let escala = p.param("escala").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(1.15).clamp(1.0, 2.0);
            let bytes = {
                let mut g = e.geometria.lock().unwrap_or_else(|x| x.into_inner());
                match g.as_ref() {
                    Some((esc, b)) if *esc == escala => b.clone(),
                    _ => {
                        let b = std::sync::Arc::new(geometria(&Forma::con_escala(escala)).empaquetar());
                        *g = Some((escala, b.clone()));
                        b
                    }
                }
            };
            http::responder(&mut s, 200, "application/octet-stream", &bytes, &[])
        }
        ("GET", "/app.css") => http::responder(&mut s, 200, "text/css; charset=utf-8", APP_CSS.as_bytes(), &[]),
        ("GET", "/icono.svg") => http::responder(&mut s, 200, "image/svg+xml", ICONO.as_bytes(), &[]),
        (_, r) if r.starts_with("/api/") => {
            if !autorizado {
                return http::error(&mut s, 401, "falta la clave: abrí el HUD con `brainhud hud`");
            }
            if p.metodo == "POST" {
                let origen = p.cabecera("origin").unwrap_or("");
                if origen != format!("http://{host}") {
                    return http::error(&mut s, 403, "origen no permitido");
                }
            } else if p.metodo != "GET" {
                return http::error(&mut s, 405, "método no permitido");
            }
            if r == "/api/eventos" {
                // Chrome deja 6 conexiones por servidor entre todas las pestañas: si ya hay 2 flujos en vivo
                // (las pestañas nuevas comparten uno solo), un 204 hace que EventSource no reintente y no se
                // queden las conexiones que necesita la página.
                if e.pestanas.load(Ordering::SeqCst) >= 2 {
                    return http::responder(&mut s, 204, "text/plain", b"", &[]);
                }
                return eventos(e, s);
            }
            let r = r.to_string();
            let respuesta = {
                let app = e.app.lock().unwrap_or_else(|x| x.into_inner());
                api(e, &app, &p, &r)
            };
            match respuesta {
                Ok(Some(v)) => http::json(&mut s, 200, &v),
                Ok(None) => http::error(&mut s, 404, "no existe"),
                Err(err) => http::error(&mut s, 400, &format!("{err:#}")),
            }
        }
        _ => http::error(&mut s, 404, "no existe"),
    }
}

fn d(e: brainhud_dominio::ErrorDominio) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

fn requerido<'a>(p: &'a Pedido, k: &str) -> Result<&'a str> {
    p.param(k).with_context(|| format!("falta «{k}»"))
}

fn api(e: &Estado, app: &App, p: &Pedido, ruta: &str) -> Result<Option<serde_json::Value>> {
    let ahora = app.ahora();
    let v = match (p.metodo.as_str(), ruta) {
        ("GET", "/api/vivo") => json!({"brainhud": env!("CARGO_PKG_VERSION"), "pestanas": e.pestanas.load(Ordering::SeqCst)}),
        ("GET", "/api/abrir_hud") => json!({"abrir_hud": brainhud_infraestructura::config::Config::cargar(&app.datos).abrir_hud}),
        ("POST", "/api/abrir_hud") => {
            #[derive(Deserialize)]
            struct Opcion {
                abrir_hud: bool,
            }
            let o: Opcion = serde_json::from_slice(&p.cuerpo).context("opción inválida")?;
            let mut c = brainhud_infraestructura::config::Config::cargar(&app.datos);
            c.abrir_hud = o.abrir_hud;
            c.guardar(&app.datos)?;
            json!({"abrir_hud": c.abrir_hud})
        }
        ("GET", "/api/estado") => {
            let est = app.almacen.estadisticas().map_err(d)?;
            json!({
                "version": env!("CARGO_PKG_VERSION"),
                "datos": normalizar(&app.datos),
                "cantidades": est,
                "edad_indice": app.edad_indice(),
                "indexando": Cerrojo::ocupado(&app.datos),
                "contexto_automatico": app.config.contexto_automatico,
                "aprender": app.config.aprender,
                "raices": app.config.raices_proyectos,
                "carpetas_de_claude": app.config.carpetas_de_claude,
                "config": normalizar(&app.datos.join("config.json")),
                // El HUD relee la config: el permiso puede haber cambiado desde otra ventana.
                "permiso": brainhud_infraestructura::config::Config::cargar(&app.datos).permiso().concedido,
            })
        }
        ("GET", "/api/mapa") => serde_json::to_value(&*e.mapa(app)?)?,
        ("GET", "/api/nota") => {
            let r = requerido(p, "ruta")?;
            let Some(n) = app.almacen.nota(r).map_err(d)? else { return Ok(None) };
            let vecinos = app.almacen.vecinos(&n.ruta, ahora, 12).map_err(d)?;
            let parecidas = Parecidas { almacen: &app.almacen }
                .de_nota(&n.ruta, 8, brainhud_dominio::parecidas::MINIMO)
                .map_err(d)?
                .unwrap_or_default();
            json!({"nota": n, "vecinos": vecinos, "parecidas": parecidas})
        }
        ("GET", "/api/proyecto") => {
            let id = requerido(p, "id")?;
            serde_json::to_value(Proyectos { almacen: &app.almacen }.ficha(id).map_err(d)?)?
        }
        ("GET", "/api/archivo") => {
            let r = requerido(p, "ruta")?;
            let simbolos = app.almacen.simbolos_de_archivo(r).map_err(d)?;
            let vecinos = app.almacen.vecinos(r, ahora, 12).map_err(d)?;
            json!({"ruta": r, "proyecto": proyecto_de_ruta(&e.proyectos(app), r), "simbolos": simbolos, "vecinos": vecinos})
        }
        ("GET", "/api/ver") => {
            let r = requerido(p, "ruta")?;
            let num = |k| p.param(k).and_then(|v| v.parse::<u32>().ok());
            let t = lectura::leer_tramo(app, r, num("desde"), num("hasta"))?;
            json!({"ruta": t.ruta, "desde": t.desde, "hasta": t.hasta, "total": t.total, "lineas": t.lineas})
        }
        ("GET", "/api/sobre") => {
            let tema = requerido(p, "tema")?;
            let op = OpcionesSobre { proyecto_actual: p.param("proyecto").map(String::from), ..Default::default() };
            serde_json::to_value(Sobre { almacen: &app.almacen, ahora }.ejecutar(tema, &op).map_err(d)?)?
        }
        ("GET", "/api/codigo") => {
            let q = requerido(p, "q")?;
            let filtro = FiltroCodigo {
                proyecto: p.param("proyecto").map(String::from),
                lenguaje: p.param("lenguaje").and_then(Lenguaje::desde_texto),
                tipo: p.param("tipo").and_then(TipoSimbolo::desde_texto),
            };
            let n = p.param("n").and_then(|v| v.parse::<usize>().ok()).unwrap_or(15).min(50);
            serde_json::to_value(BuscarCodigo { almacen: &app.almacen }.ejecutar(q, &filtro, None, n).map_err(d)?)?
        }
        ("GET", "/api/metricas") => {
            let dias = p.param("dias").and_then(|v| v.parse::<i64>().ok()).unwrap_or(7).clamp(1, 30);
            app.metricas_json(dias)?
        }
        ("GET", "/api/salud") => serde_json::to_value(RevisarSalud { almacen: &app.almacen }.ejecutar().map_err(d)?)?,
        ("GET", "/api/aprendido") => serde_json::to_value(app.almacen.lazos_mas_fuertes(ahora, 40).map_err(d)?)?,
        ("GET", "/api/habilidades") => {
            let h: Vec<_> = app
                .almacen
                .habilidades()
                .map_err(d)?
                .into_iter()
                .map(|h| json!({"nombre": h.nombre, "descripcion": h.descripcion, "ruta": h.ruta, "origen": h.origen}))
                .collect();
            json!(h)
        }
        ("GET", "/api/proyectos") => serde_json::to_value(Proyectos { almacen: &app.almacen }.listar().map_err(d)?)?,
        ("GET", "/api/permiso") => {
            let c = crate::permisos::estado(app);
            json!({"permiso": c.permiso, "carpetas": c.carpetas, "memorias": c.memorias, "datos": normalizar(&app.datos)})
        }
        ("POST", "/api/permiso") => {
            #[derive(Deserialize)]
            struct Eleccion {
                #[serde(default)]
                carpetas: Vec<String>,
                #[serde(default)]
                memorias: Vec<String>,
                #[serde(default)]
                revocar: bool,
            }
            let e: Eleccion = serde_json::from_slice(&p.cuerpo).context("elección inválida")?;
            let t = if e.revocar { crate::permisos::revocar(app)? } else { crate::permisos::conceder(app, e.carpetas, e.memorias)? };
            json!({"mensaje": t})
        }
        ("GET", "/api/agentes") => sesion::agentes(app, &e.proyectos(app))?,
        ("GET", "/api/sesion") => sesion::sesion(app, &e.proyectos(app), p.param("id"))?,
        ("GET", "/api/toques") => {
            let proyectos = e.proyectos(app);
            let t = app.almacen.toques_recientes(0, ahora - RIO_SEG, 2000).map_err(d)?;
            // La actividad de los últimos 2 minutos: si Claude está trabajando, el cerebro abre ya despierto.
            let a = app.almacen.actividad_reciente(0, ahora - 120, 200).map_err(d)?;
            json!({
                "ahora": ahora,
                "toques": t.iter().map(|(id, t)| toque_json(*id, t, &proyectos)).collect::<Vec<_>>(),
                "actividad": a.iter().map(|(id, a)| actividad_json(*id, a)).collect::<Vec<_>>(),
            })
        }
        ("POST", "/api/indexar") => {
            let ocupado = Cerrojo::ocupado(&app.datos);
            if !ocupado {
                app.indexar_en_fondo_si_viejo(0);
            }
            json!({"lanzado": !ocupado})
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

fn toque_json(id: i64, t: &brainhud_dominio::aprendizaje::Toque, proyectos: &[ResumenProyecto]) -> serde_json::Value {
    json!({
        "id": id,
        "sesion": t.sesion,
        "ruta": t.ruta,
        "accion": t.accion,
        "cuando": t.cuando,
        "proyecto": proyecto_de_ruta(proyectos, &t.ruta),
    })
}

fn actividad_json(id: i64, a: &brainhud_dominio::actividad::Actividad) -> serde_json::Value {
    json!({"id": id, "sesion": a.sesion, "tipo": a.tipo, "detalle": a.detalle, "rutas": a.rutas, "cuando": a.cuando})
}

/// Flujo en vivo: toques y actividad nuevos (cada cuarto de segundo) y fin de un indexado.
fn eventos(e: &Estado, mut s: TcpStream) -> std::io::Result<()> {
    http::abrir_eventos(&mut s)?;
    e.pestanas.fetch_add(1, Ordering::SeqCst);
    let r = (|| -> std::io::Result<()> {
        let (mut ultimo, mut ultima_act, mut indexado) = {
            let app = e.app.lock().unwrap_or_else(|x| x.into_inner());
            let u = app.almacen.toques_recientes(0, 0, 1).ok().and_then(|v| v.last().map(|x| x.0)).unwrap_or(0);
            let a = app.almacen.actividad_reciente(0, 0, 1).ok().and_then(|v| v.last().map(|x| x.0)).unwrap_or(0);
            (u, a, app.almacen.meta("indexado"))
        };
        let mut latido = Instant::now();
        let mut vuelta = 0u32;
        let mut indexando = false;
        loop {
            // Cuarto de segundo: la animación sigue a Claude casi en el momento.
            std::thread::sleep(Duration::from_millis(250));
            vuelta += 1;
            let lento = vuelta.is_multiple_of(4);
            let (nuevos, actividad, idx, proyectos) = {
                let app = e.app.lock().unwrap_or_else(|x| x.into_inner());
                let n = app.almacen.toques_recientes(ultimo, 0, 200).unwrap_or_default();
                let a = app.almacen.actividad_reciente(ultima_act, 0, 200).unwrap_or_default();
                let p = if n.is_empty() { Vec::new() } else { e.proyectos(&app) };
                let idx = if lento {
                    indexando = Cerrojo::ocupado(&app.datos);
                    app.almacen.meta("indexado")
                } else {
                    indexado.clone()
                };
                (n, a, idx, p)
            };
            for (id, a) in &actividad {
                http::evento(&mut s, "actividad", &actividad_json(*id, a))?;
                ultima_act = *id;
            }
            for (id, t) in &nuevos {
                http::evento(&mut s, "toque", &toque_json(*id, t, &proyectos))?;
                ultimo = *id;
            }
            if idx != indexado {
                indexado = idx;
                http::evento(&mut s, "indexado", &json!({"indexando": indexando}))?;
            }
            if latido.elapsed() > Duration::from_secs(15) {
                http::evento(&mut s, "latido", &json!({"indexando": indexando}))?;
                latido = Instant::now();
            }
            e.tocar();
        }
    })();
    e.pestanas.fetch_sub(1, Ordering::SeqCst);
    e.tocar();
    r
}
