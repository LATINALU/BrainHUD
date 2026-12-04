//! El vigía: lo que hace un agente sin hooks (Windsurf, Devin, OpenCode, NodeCode, Codex, Cursor…)
//! se ve igual que lo de Claude. El servidor MCP que cada agente lanza al abrir una sesión escucha
//! los cambios de archivos (eventos del sistema, no recorridos: cuesta casi nada mirar los 40
//! proyectos) y anota lo que se crea o modifica, con el nombre del agente.
//!
//! Atribución honesta: espera unos segundos por si fue Claude (su hook anota después de editar), y
//! si hay más de un agente mirando el mismo proyecto, la edición queda a nombre de todos
//! (`agente:devin+nodecode`) en vez de adivinar. Al terminar una racha de trabajo en un proyecto,
//! vuelve a analizarlo para que su memoria quede al día.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{EventKind, RecursiveMode, Watcher};

use brainhud_aplicacion::aprender::RegistrarToque;
use brainhud_dominio::aprendizaje::Accion;
use brainhud_dominio::puertos::{RepositorioAprendizaje, RepositorioProyectos};
use brainhud_infraestructura::config::normalizar;

use crate::app::App;

/// Cuánto se espera antes de anotar (para que el hook de Claude anote lo suyo primero).
const ESPERA: Duration = Duration::from_secs(3);
/// Un archivo que se guarda varias veces seguidas cuenta una vez en este lapso.
const REPETIDO: Duration = Duration::from_secs(10);
/// Sin cambios en un proyecto por este lapso, se vuelve a analizar su memoria.
const FIN_DE_RACHA: Duration = Duration::from_secs(120);
/// Cada cuánto cada vigía dice «sigo vivo» (y cuándo se da por muerto a otro).
const LATIDO: Duration = Duration::from_secs(15);
const MUERTO: i64 = 45;

/// Carpetas que no cuentan: dependencias, compilados y datos de herramientas.
const IGNORAR: &[&str] = &[
    "node_modules", ".git", "target", "build", "dist", ".dart_tool", ".godot", ".next", "venv", ".venv", "__pycache__", "Pods",
    "obj", "bin", ".gradle", ".idea", ".vs", ".vscode", ".cache", "coverage", ".turbo", ".svelte-kit", "out", ".brainhud",
];

/// Qué proyectos (con permiso) mirar. Una carpeta que es un proyecto (o está dentro de uno): ese.
/// Una que contiene varios (el Escritorio): todos los de adentro. Sin carpeta: todos.
fn proyectos_a_mirar(app: &App, carpetas: &[PathBuf]) -> (Vec<(String, String)>, &'static str) {
    if !app.config.permiso().concedido {
        return (Vec::new(), "sin permiso");
    }
    let todos: Vec<(String, String)> = app
        .almacen
        .proyectos()
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.proyecto.id, p.proyecto.raiz))
        .collect();
    let mut directos = Vec::new();
    let mut adentro = Vec::new();
    for c in carpetas {
        let c = normalizar(c).to_lowercase();
        for (id, raiz) in &todos {
            let r = raiz.to_lowercase();
            if c == r || c.starts_with(&format!("{r}/")) {
                directos.push((id.clone(), raiz.clone()));
            } else if r.starts_with(&format!("{c}/")) {
                adentro.push((id.clone(), raiz.clone()));
            }
        }
    }
    if !directos.is_empty() {
        return (directos, "carpeta del agente");
    }
    if !adentro.is_empty() {
        return (adentro, "carpeta con varios proyectos");
    }
    (todos, "sin carpeta: todos los proyectos")
}

/// Extensiones que cuentan como trabajo: código, documentación y configuración. Bases de datos,
/// registros, binarios y temporales no (una base MariaDB se escribe sola todo el tiempo).
fn cuenta(ruta: &Path) -> bool {
    let Some(ext) = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()) else { return false };
    brainhud_dominio::simbolo::Lenguaje::por_extension(&ext).is_some()
        || matches!(
            ext.as_str(),
            "md" | "mdx" | "json" | "jsonc" | "yaml" | "yml" | "toml" | "html" | "css" | "scss" | "sql" | "tscn" | "tres" | "gdshader"
                | "glsl" | "wgsl" | "vue" | "svelte" | "astro" | "sh" | "ps1" | "xml" | "csproj" | "gradle" | "kts" | "proto" | "graphql"
        )
}

fn ignorada(ruta: &Path) -> bool {
    ruta.components().any(|c| {
        let n = c.as_os_str().to_string_lossy();
        IGNORAR.contains(&n.as_ref()) || (n.starts_with('.') && n.len() > 1 && n != "..")
    })
}

/// Registro compartido de vigías vivos: `<datos>/vigias.json` (pid → agente, proyectos, latido).
fn latir(app: &App, cliente: &str, ids: &[String], especifico: bool) -> HashMap<String, serde_json::Value> {
    let ruta = app.datos.join("vigias.json");
    let mut m: HashMap<String, serde_json::Value> =
        std::fs::read_to_string(&ruta).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let ahora = app.ahora();
    m.retain(|_, v| v.get("latido").and_then(|x| x.as_i64()).is_some_and(|t| ahora - t < MUERTO));
    m.insert(std::process::id().to_string(), serde_json::json!({"cliente": cliente, "proyectos": ids, "latido": ahora, "especifico": especifico}));
    let _ = std::fs::write(&ruta, serde_json::to_string(&m).unwrap_or_default());
    m
}

/// Los agentes vivos que miran un proyecto. Si alguno trabaja en él (su carpeta es ese proyecto o lo
/// contiene), solo esos: los que miran «todo» por no saber dónde trabajan no le ganan a nadie.
fn quienes_miran(vigias: &HashMap<String, serde_json::Value>, proyecto: &str) -> BTreeSet<String> {
    let miran: Vec<&serde_json::Value> = vigias
        .values()
        .filter(|v| v.get("proyectos").and_then(|p| p.as_array()).is_some_and(|a| a.iter().any(|x| x.as_str() == Some(proyecto))))
        .collect();
    let especificos: Vec<&&serde_json::Value> = miran.iter().filter(|v| v.get("especifico").and_then(|e| e.as_bool()).unwrap_or(true)).collect();
    let elegidos: Vec<&serde_json::Value> = if especificos.is_empty() { miran } else { especificos.into_iter().copied().collect() };
    elegidos.into_iter().filter_map(|v| v.get("cliente").and_then(|c| c.as_str()).map(str::to_string)).collect()
}

/// El turno de vigía de un editor: `<datos>/vigia-<editor>.turno`, creado de forma atómica (Devin lanza tres
/// servidores en el mismo segundo y, si cada uno revisaba primero y escribía después, vigilaban los tres).
/// Quien lo tiene lo renueva en cada latido; si nadie lo renueva en `MUERTO` segundos, otro lo toma.
fn archivo_turno(datos: &Path, cliente: &str) -> PathBuf {
    let limpio: String = cliente.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    datos.join(format!("vigia-{limpio}.turno"))
}

fn tomar_turno(datos: &Path, cliente: &str) -> bool {
    let f = archivo_turno(datos, cliente);
    for _ in 0..2 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&f) {
            Ok(mut a) => {
                use std::io::Write;
                let _ = write!(a, "{}", std::process::id());
                return true;
            }
            Err(_) => {
                let viejo = std::fs::metadata(&f)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| m.elapsed().ok())
                    .is_none_or(|d| d.as_secs() as i64 >= MUERTO);
                if !viejo {
                    return false;
                }
                let _ = std::fs::remove_file(&f);
            }
        }
    }
    false
}

fn renovar_turno(datos: &Path, cliente: &str) {
    let _ = std::fs::write(archivo_turno(datos, cliente), std::process::id().to_string());
}

/// Proyectos donde Claude Code trabajó (leyó o editó) en los últimos 10 minutos.
fn proyectos_de_claude(app: &App, proyectos: &[(String, String)]) -> Vec<String> {
    let ahora = app.ahora();
    let mut v: Vec<String> = Vec::new();
    for (_, t) in app.almacen.toques_recientes(0, ahora - 600, 500).unwrap_or_default() {
        if t.sesion.starts_with("agente:") {
            continue;
        }
        let r = t.ruta.to_lowercase();
        if let Some((id, _)) = proyectos.iter().filter(|(_, raiz)| r.starts_with(&format!("{}/", raiz.to_lowercase()))).max_by_key(|(_, x)| x.len()) {
            if !v.contains(id) {
                v.push(id.clone());
            }
        }
    }
    v
}

/// Empieza a vigilar en segundo plano. `cliente` = nombre del agente (`windsurf`, `nodecode`…).
pub fn lanzar(cliente: String, carpetas: Vec<PathBuf>) {
    std::thread::spawn(move || {
        let Ok(app) = App::abrir() else { return };
        let (proyectos, por) = proyectos_a_mirar(&app, &carpetas);
        if proyectos.is_empty() {
            return;
        }
        let especifico = !por.starts_with("sin carpeta");
        // Un solo vigía por editor: los demás procesos esperan y lo reemplazan si se cae.
        let mut aviso = false;
        while !tomar_turno(&app.datos, &cliente) {
            if !aviso {
                registrar(&app, &format!("{cliente}: otro proceso del mismo editor ya vigila; este espera"));
                aviso = true;
            }
            std::thread::sleep(LATIDO);
        }
        let carpeta = carpetas.first().map(|c| c.display().to_string()).unwrap_or_default();
        registrar(&app, &format!("{cliente}: vigila {} proyecto(s) ({por}; carpeta {carpeta})", proyectos.len()));
        let (tx, rx) = mpsc::channel();
        let Ok(mut w) = notify::recommended_watcher(tx) else {
            registrar(&app, &format!("{cliente}: no pude escuchar los cambios de archivos"));
            return;
        };
        for (_, raiz) in &proyectos {
            let _ = w.watch(Path::new(raiz), RecursiveMode::Recursive);
        }
        let ids: Vec<String> = proyectos.iter().map(|(id, _)| id.clone()).collect();
        let mut vigias = latir(&app, &cliente, &ids, especifico);
        let mut ultimo_latido = Instant::now();
        // Cambios por anotar: ruta → (acción, cuándo se vio).
        let mut pendientes: HashMap<String, (Accion, Instant)> = HashMap::new();
        let mut anotado: HashMap<String, Instant> = HashMap::new();
        // Proyectos tocados → último cambio (para analizarlos al terminar la racha).
        let mut rachas: HashMap<String, Instant> = HashMap::new();
        loop {
            match rx.recv_timeout(Duration::from_millis(700)) {
                Ok(Ok(ev)) => {
                    let accion = match ev.kind {
                        EventKind::Create(_) => Accion::Crear,
                        EventKind::Modify(_) => Accion::Editar,
                        _ => continue,
                    };
                    for p in ev.paths {
                        if ignorada(&p) || !cuenta(&p) || !p.is_file() {
                            continue;
                        }
                        // Una creación seguida de escrituras sigue siendo creación.
                        let e = pendientes.entry(normalizar(&p)).or_insert((accion, Instant::now()));
                        if accion == Accion::Crear {
                            e.0 = Accion::Crear;
                        }
                    }
                }
                Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if ultimo_latido.elapsed() >= LATIDO {
                renovar_turno(&app.datos, &cliente);
                vigias = latir(&app, &cliente, &ids, especifico);
                ultimo_latido = Instant::now();
            }
            let listos: Vec<String> = pendientes.iter().filter(|(_, (_, t))| t.elapsed() >= ESPERA).map(|(r, _)| r.clone()).collect();
            for ruta in listos {
                let Some((accion, _)) = pendientes.remove(&ruta) else { continue };
                if anotado.get(&ruta).is_some_and(|t| t.elapsed() < REPETIDO) || ya_lo_anoto_otro(&app, &ruta) {
                    continue;
                }
                let baja = ruta.to_lowercase();
                let Some((id, _)) = proyectos.iter().filter(|(_, raiz)| baja.starts_with(&format!("{}/", raiz.to_lowercase()))).max_by_key(|(_, r)| r.len()) else {
                    continue;
                };
                // Si otro agente también mira este proyecto, no se sabe cuál fue: se nombran todos.
                // Claude también cambia archivos con comandos (no solo con su herramienta de edición, que sí
                // anota su hook): si está activo y trabajando en ESTE proyecto, el cambio es suyo.
                let quienes: BTreeSet<String> = if claude_activo(&app) && proyectos_de_claude(&app, &proyectos).contains(id) {
                    ["claude".to_string()].into()
                } else {
                    let mut q = quienes_miran(&vigias, id);
                    if q.is_empty() {
                        q.insert(cliente.clone());
                    }
                    q
                };
                let sesion = format!("agente:{}", quienes.into_iter().collect::<Vec<_>>().join("+"));
                anotado.insert(ruta.clone(), Instant::now());
                if accion != Accion::Leer && baja.ends_with(".html") {
                    crate::figuras::anotar(&app.datos, Path::new(&ruta), app.ahora());
                }
                rachas.insert(id.clone(), Instant::now());
                let _ = RegistrarToque { almacen: &app.almacen }.ejecutar(&sesion, &ruta, accion, app.ahora());
            }
            // Racha terminada: la memoria del proyecto se pone al día.
            let terminadas: Vec<String> = rachas.iter().filter(|(_, t)| t.elapsed() >= FIN_DE_RACHA).map(|(id, _)| id.clone()).collect();
            for id in terminadas {
                rachas.remove(&id);
                if crate::analisis::analizar(&app, Some(&id)).is_ok() {
                    registrar(&app, &format!("{cliente}: memoria de {id} puesta al día"));
                }
            }
        }
    });
}

/// Si una sesión de Claude Code usó herramientas en los últimos 15 s.
fn claude_activo(app: &App) -> bool {
    let ahora = app.ahora();
    let act: Vec<_> = app.almacen.actividad_reciente(0, ahora - 1800, 2000).unwrap_or_default().into_iter().map(|(_, a)| a).collect();
    claude_en_turno(&act, ahora)
}

/// Claude está trabajando si una sesión suya usó una herramienta hace un momento, o si tiene un pedido
/// sin su fin (Stop) en la última media hora: está a mitad de un turno, quizá dentro de un comando largo
/// que cambia archivos antes de que su hook lo anote.
fn claude_en_turno(act: &[brainhud_dominio::actividad::Actividad], ahora: i64) -> bool {
    use brainhud_dominio::actividad::TipoActividad;
    use std::collections::HashMap;
    let mut ultimo: HashMap<&str, (i64, i64)> = HashMap::new(); // sesión → (último pedido, último fin)
    for a in act.iter().filter(|a| !a.sesion.starts_with("agente:") && a.sesion != "sin-sesion") {
        if a.tipo == TipoActividad::Herramienta && ahora - a.cuando <= 15 {
            return true;
        }
        let e = ultimo.entry(a.sesion.as_str()).or_insert((0, 0));
        match a.tipo {
            TipoActividad::Pensar => e.0 = e.0.max(a.cuando),
            TipoActividad::Fin => e.1 = e.1.max(a.cuando),
            _ => {}
        }
    }
    ultimo.values().any(|(pedido, fin)| *pedido > 0 && pedido >= fin && ahora - pedido <= 1800)
}

/// Si otra sesión (Claude por sus hooks, u otro agente) ya anotó ese archivo hace un momento.
fn ya_lo_anoto_otro(app: &App, ruta: &str) -> bool {
    let ahora = app.ahora();
    app.almacen.toques_recientes(0, ahora - 12, 300).unwrap_or_default().iter().any(|(_, t)| t.ruta == ruta)
}

/// Una línea en `<datos>/agentes.log`: qué agente se conectó y qué se vigila (para diagnosticar).
pub fn registrar(app: &App, linea: &str) {
    use std::io::Write;
    let ruta = app.datos.join("agentes.log");
    if std::fs::metadata(&ruta).is_ok_and(|m| m.len() > 200 * 1024) {
        let _ = std::fs::remove_file(&ruta);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&ruta) {
        let s = app.ahora();
        let d = s.rem_euclid(86_400);
        let _ = writeln!(f, "{} {:02}:{:02}:{:02}Z {linea}", brainhud_dominio::metricas::dia_utc(s), d / 3600, d % 3600 / 60, d % 60);
    }
}

/// `file:///C:/x/y` o `file:///home/x` → ruta.
pub fn ruta_de_uri(uri: &str) -> Option<PathBuf> {
    let r = uri.strip_prefix("file://")?;
    let r = decodificar(r);
    // Windows: `/C:/x` → `C:/x`.
    let r = if r.len() > 2 && r.as_bytes()[0] == b'/' && r.as_bytes()[2] == b':' { r[1..].to_string() } else { r };
    Some(PathBuf::from(r))
}

fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// La carpeta desde donde el agente lanzó el servidor (respaldo si no declara sus raíces).
pub fn carpeta_actual() -> Vec<PathBuf> {
    std::env::current_dir().ok().filter(|p| p != Path::new("/")).into_iter().collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn uris_de_carpetas() {
        assert_eq!(ruta_de_uri("file:///c%3A/Users/Yo/Mi%20App").unwrap(), PathBuf::from("c:/Users/Yo/Mi App"));
        assert_eq!(ruta_de_uri("file:///C:/x/y").unwrap(), PathBuf::from("C:/x/y"));
        assert_eq!(ruta_de_uri("file:///home/yo/app").unwrap(), PathBuf::from("/home/yo/app"));
        assert!(ruta_de_uri("https://x").is_none());
    }

    #[test]
    fn carpetas_ignoradas() {
        assert!(ignorada(Path::new("C:/p/node_modules/x/a.js")));
        assert!(ignorada(Path::new("C:/p/.git/index")));
        assert!(!ignorada(Path::new("C:/p/src/main.rs")));
    }

    #[test]
    fn un_solo_turno_por_editor() {
        let tmp = std::env::temp_dir().join(format!("brainhud-turno-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        assert!(tomar_turno(&tmp, "devin"));
        assert!(!tomar_turno(&tmp, "devin"), "el segundo proceso espera");
        assert!(tomar_turno(&tmp, "nodecode"), "otro editor tiene su propio turno");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn varios_agentes_mirando() {
        let mut m = HashMap::new();
        m.insert("1".into(), serde_json::json!({"cliente": "devin", "proyectos": ["ecos", "gym"], "latido": 1, "especifico": true}));
        m.insert("2".into(), serde_json::json!({"cliente": "nodecode", "proyectos": ["ecos"], "latido": 1, "especifico": true}));
        assert_eq!(quienes_miran(&m, "ecos").into_iter().collect::<Vec<_>>(), vec!["devin", "nodecode"]);
        assert_eq!(quienes_miran(&m, "gym").into_iter().collect::<Vec<_>>(), vec!["devin"]);
        // Uno que mira «todo» por descarte no le gana al que trabaja en el proyecto.
        m.insert("3".into(), serde_json::json!({"cliente": "windsurf", "proyectos": ["gym", "ecos"], "latido": 1, "especifico": false}));
        assert_eq!(quienes_miran(&m, "gym").into_iter().collect::<Vec<_>>(), vec!["devin"]);
        m.insert("4".into(), serde_json::json!({"cliente": "x", "proyectos": ["otro"], "latido": 1, "especifico": false}));
        assert_eq!(quienes_miran(&m, "otro").into_iter().collect::<Vec<_>>(), vec!["x"]);
    }

    #[test]
    fn claude_a_mitad_de_turno() {
        use brainhud_dominio::actividad::{Actividad, TipoActividad};
        let a = |s: &str, t: TipoActividad, c: i64| Actividad { sesion: s.into(), tipo: t, detalle: String::new(), rutas: vec![], cuando: c };
        // Pidió algo hace 5 min y no terminó: está trabajando aunque su último uso de herramienta sea viejo.
        assert!(claude_en_turno(&[a("s1", TipoActividad::Pensar, 700), a("s1", TipoActividad::Herramienta, 720)], 1000));
        // Ya terminó su turno.
        assert!(!claude_en_turno(&[a("s1", TipoActividad::Pensar, 700), a("s1", TipoActividad::Fin, 800)], 1000));
        // Un agente no cuenta como Claude.
        assert!(!claude_en_turno(&[a("agente:devin", TipoActividad::Pensar, 900)], 1000));
        // Pedido sin fin pero de hace más de media hora: lo dejó a medias.
        assert!(!claude_en_turno(&[a("s1", TipoActividad::Pensar, 100)], 3000));
    }

    #[test]
    fn solo_archivos_que_cuentan() {
        assert!(cuenta(Path::new("C:/p/src/main.rs")) && cuenta(Path::new("C:/p/README.md")) && cuenta(Path::new("C:/p/escena.tscn")));
        assert!(!cuenta(Path::new("C:/p/mariadb105/data/ib_logfile0")) && !cuenta(Path::new("C:/p/data/x.err")) && !cuenta(Path::new("C:/p/a.log")));
    }
}
