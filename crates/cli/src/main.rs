//! `brainhud`: la memoria de contexto de Claude en la consola, como servidor MCP
//! y como hooks de Claude Code.

mod analisis;
mod antes_de_leer;
mod anexar;
mod app;
mod consultas_grafo;
mod contexto;
mod equipo;
mod formato;
mod ganchos;
mod hooks;
mod hud;
mod instalar;
mod lectura;
mod mcp;
mod padre;
mod patrones;
mod permisos;
mod respaldos;
mod serve;
mod vigia;

use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};

use brainhud_aplicacion::codigo::BuscarCodigo;
use brainhud_aplicacion::parecidas::Parecidas;
use brainhud_aplicacion::proyecto_de_carpeta;
use brainhud_aplicacion::proyectos::Proyectos;
use brainhud_aplicacion::salud::RevisarSalud;
use brainhud_aplicacion::sobre::{OpcionesSobre, Sobre};
use brainhud_dominio::puertos::{
    FiltroCodigo, RepositorioAprendizaje, RepositorioCodigo, RepositorioHabilidades, RepositorioProyectos,
};
use brainhud_dominio::simbolo::{Lenguaje, TipoSimbolo};
use brainhud_dominio::texto;
use brainhud_infraestructura::config::{normalizar, Config};

use app::App;

#[derive(Parser)]
#[command(name = "brainhud", version, about = "Memoria de contexto para Claude: tus notas, tu código y tus skills.")]
struct Cli {
    #[command(subcommand)]
    orden: Orden,
}

#[derive(Subcommand)]
enum AccionContexto {
    /// La lista exacta de lo que subiría y de lo que queda fuera.
    Ver,
    /// Sube el contexto. La primera vez solo muestra la lista: con --si la aceptas y sube.
    Subir {
        #[arg(long)]
        si: bool,
        /// Sin salida (lo usa el hook de fin de sesión).
        #[arg(long)]
        silencioso: bool,
    },
    /// En una PC nueva: trae el contexto de dueño/repo. Lo que ya existe y es distinto no se pisa.
    Bajar {
        repo: String,
        /// Reemplazar también lo que ya existe.
        #[arg(long)]
        pisar: bool,
    },
    /// Crea el repo privado dueño/nombre en GitHub (con `gh`) y lo anota.
    Crear { repo: String },
}

#[derive(Subcommand)]
enum ModoEquipo {
    /// Trabajo en conjunto: la bóveda se sincroniza seguido y el agente sabe qué hacen las otras PCs. Se apaga solo.
    Conjunto {
        /// Cuántas horas (1 a 24).
        #[arg(long, default_value_t = brainhud_dominio::equipo::HORAS_CONJUNTO)]
        horas: i64,
    },
    /// Vuelve al modo solo: la bóveda se sincroniza únicamente cuando cambia la memoria de esta PC.
    Solo,
}

#[derive(Subcommand)]
enum Orden {
    /// Indexa memoria, documentación, código de los proyectos y skills (solo lo que cambió).
    Indexar {
        /// Solo el código de este proyecto.
        #[arg(long)]
        proyecto: Option<String>,
        #[arg(long)]
        silencioso: bool,
        /// Después, analizar los proyectos (una memoria por proyecto).
        #[arg(long)]
        analizar: bool,
    },
    /// Analiza los proyectos (o uno) y escribe su memoria: de qué tratan, arquitectura, archivos centrales, cómo probarlos.
    Analizar { proyecto: Option<String> },
    /// Todo lo que se sabe de un tema.
    Sobre {
        tema: Vec<String>,
        #[arg(long)]
        json: bool,
        /// Carpeta de trabajo (para preferir su proyecto).
        #[arg(long)]
        carpeta: Option<String>,
    },
    /// Busca código ya escrito para reutilizarlo.
    Codigo {
        consulta: Vec<String>,
        #[arg(long, short)]
        proyecto: Option<String>,
        #[arg(long, short)]
        lenguaje: Option<String>,
        #[arg(long, short)]
        tipo: Option<String>,
        #[arg(long, short = 'n', default_value_t = 10)]
        cuantos: usize,
        #[arg(long)]
        json: bool,
    },
    /// Busca un símbolo por su nombre exacto.
    Simbolo { nombre: String },
    /// Muestra un tramo de un archivo indexado: `ruta[:desde-hasta]`.
    Ver { ruta: String },
    /// Lista los proyectos, o la ficha de uno.
    Proyectos {
        nombre: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Lista las skills, o las que aplican a una consulta.
    Habilidades { consulta: Vec<String> },
    /// Revisa la salud de la memoria.
    Salud {
        /// Sin revisar contra git (commits y anclas archivo:línea).
        #[arg(long)]
        rapido: bool,
        #[arg(long)]
        json: bool,
    },
    /// Notas parecidas a una (por ruta o nombre); sin nota, los pares más parecidos de la memoria.
    Parecidas {
        nota: Option<String>,
        /// Puntaje mínimo (0 a 1).
        #[arg(long, default_value_t = brainhud_dominio::parecidas::MINIMO)]
        minimo: f64,
        #[arg(long, short = 'n', default_value_t = 10)]
        cuantas: usize,
        /// Sin nota: también README, CLAUDE.md y docs de los proyectos, no solo la memoria.
        #[arg(long)]
        todas: bool,
        #[arg(long)]
        json: bool,
    },
    /// Lo aprendido del uso: uniones más fuertes, o con qué se usa un archivo.
    Aprendido { ruta: Option<String> },
    /// Olvida lo aprendido de un archivo (o solo su unión con otro).
    Olvidar {
        ruta: String,
        #[arg(long)]
        con: Option<String>,
    },
    /// Diagnóstico: qué se indexó, de qué carpetas sale y qué falta para que funcione.
    Estado,
    /// Mapa del repo: los archivos más centrales de un proyecto y lo que exponen (~1 500 tokens).
    Mapa {
        proyecto: String,
        #[arg(long, default_value_t = 40)]
        archivos: usize,
    },
    /// Quién usa un símbolo: archivos, líneas y pruebas que se enteran si cambia.
    Impacto {
        nombre: String,
        #[arg(long)]
        proyecto: Option<String>,
    },
    /// Primera vez: pregunta qué carpetas y qué memorias de agentes puede leer, y crea tu cerebro.
    /// Con `--carpeta`/`--memoria` no pregunta: concede exactamente eso (para scripts e instalaciones automáticas).
    Iniciar {
        /// Carpeta de proyectos que BrainHUD puede leer (se puede repetir).
        #[arg(long = "carpeta")]
        carpetas: Vec<String>,
        /// Memoria de agente que puede leer, por su id de `brainhud permiso` (se puede repetir).
        #[arg(long = "memoria")]
        memorias: Vec<String>,
    },
    /// Conecta BrainHUD con tus agentes (Codex, Gemini, Antigravity, Cursor, Devin, Copilot, Cline, Roo, OpenCode, Kilo, Zed…).
    /// Sin argumentos: la lista y cuáles hay en esta máquina.
    Instalar {
        agentes: Vec<String>,
        /// Todos los encontrados en esta máquina.
        #[arg(long)]
        todos: bool,
        /// Deshacer: quita el servidor y las instrucciones.
        #[arg(long)]
        quitar: bool,
        /// No preguntar antes de escribir.
        #[arg(long)]
        si: bool,
    },
    /// Dependencias de BrainHUD (ECC y CLI-Anything): qué falta y, con --instalar, instalarlo.
    Dependencias {
        /// Instalar lo que falta (plugins de Claude Code, sus paquetes npm y módulos de Python).
        #[arg(long)]
        instalar: bool,
        /// No preguntar antes de instalar.
        #[arg(long)]
        si: bool,
    },
    /// Repo privado de GitHub con tu contexto (notas, fichas de proyectos, skills propias) para una PC nueva.
    Contexto {
        #[command(subcommand)]
        accion: AccionContexto,
    },
    /// Qué está haciendo cada PC (de la copia local de la bóveda, sin red). Y el modo: conjunto o solo.
    Equipo {
        /// Traer antes la bóveda de GitHub.
        #[arg(long)]
        al_dia: bool,
        #[command(subcommand)]
        modo: Option<ModoEquipo>,
    },
    /// Quita BrainHUD de todos los agentes donde esté (MCP, instrucciones, comandos y hooks). No borra tus datos.
    Desinstalar {
        /// No preguntar antes de escribir.
        #[arg(long)]
        si: bool,
    },
    /// Ver, dar o quitar el permiso (sin opciones: lo que hay y lo que se podría permitir).
    Permiso {
        /// Conceder con estas carpetas (--carpetas a --carpetas b) y memorias (--memorias claude --memorias codex).
        #[arg(long)]
        conceder: bool,
        #[arg(long)]
        carpetas: Vec<String>,
        #[arg(long)]
        memorias: Vec<String>,
        /// Quitar el permiso y borrar el índice.
        #[arg(long)]
        revocar: bool,
    },
    /// Cuánto entregó BrainHUD a Claude, cuánto se usó y cuánto se calló.
    Metricas {
        #[arg(long, default_value_t = 7)]
        dias: i64,
        #[arg(long)]
        json: bool,
    },
    /// Guardián de arquitectura: reglas entre capas y lo que las rompe (--proponer: el JSON de reglas).
    Arquitectura {
        proyecto: String,
        #[arg(long)]
        proponer: bool,
    },
    /// Catálogo de arquitecturas para proyectos nuevos: sin acción las lista; ver, recomendar, aplicar o registrar una propia.
    Arquitecturas {
        #[command(subcommand)]
        accion: Option<patrones::Accion>,
    },
    /// Qué pruebas correr tras cambiar unos archivos (por defecto, los sin commit según git).
    Pruebas { proyecto: String, archivos: Vec<String> },
    /// Muestra la configuración; con --iniciar escribe el config.json de fábrica.
    Config {
        #[arg(long)]
        iniciar: bool,
    },
    /// Abre el HUD: el mapa en vivo de la memoria y el código, en el navegador.
    Hud {
        /// Puerto fijo (por defecto el primero libre entre 8780 y 8789).
        #[arg(long)]
        puerto: Option<u16>,
        /// No abrir el navegador (solo muestra la dirección).
        #[arg(long)]
        sin_navegador: bool,
        /// No apagarse solo cuando se cierran las pestañas.
        #[arg(long)]
        quedarse: bool,
        /// Correr en segundo plano (sin ocupar la consola) y salir en cuanto contesta.
        #[arg(long)]
        fondo: bool,
        /// Lo que hacen los editores al arrancar: abrirlo si `abrir_hud` está prendido y no hay pestaña abierta.
        #[arg(long, hide = true)]
        auto: bool,
    },
    /// Anexa a la memoria el contexto de un proyecto escrito por un editor de IA (archivo .md, o `-` / nada = entrada estándar).
    Anexar {
        archivo: Option<String>,
        /// Qué editor lo escribió: windsurf, devin, nodecode, opencode, codex, cursor…
        #[arg(long, default_value = "terminal")]
        agente: String,
        /// Proyecto (si no, el de la carpeta actual o el que nombra el texto).
        #[arg(long)]
        proyecto: Option<String>,
        /// Para guardar más de un contexto del mismo proyecto (p. ej. «api», «decisiones»).
        #[arg(long)]
        titulo: Option<String>,
    },
    /// El pedido para pegarle a la IA de cualquier editor: que escriba el contexto del proyecto y lo anexe.
    PromptMemoria {
        #[arg(long, default_value = "mi-editor")]
        agente: String,
    },
    /// Abrir el HUD solo al iniciar cualquier editor de IA: `on` u `off` (sin nada: cómo está).
    AbrirHud { estado: Option<String> },
    /// Servidor MCP por stdio.
    Mcp,
    /// MCP remoto por HTTP (solo lectura) con los proyectos que elijas: para un agente en otra máquina
    /// (publícalo con `tailscale serve`, que pone HTTPS). Necesita una clave (`brainhud clave crear`).
    Serve {
        #[arg(long)]
        puerto: Option<u16>,
        /// IP donde escuchar (por defecto solo esta máquina).
        #[arg(long, default_value = "127.0.0.1")]
        escuchar: String,
        /// Permite escuchar en una IP que no es local (con aviso).
        #[arg(long)]
        permitir_red: bool,
        /// Proyectos compartidos, separados por coma (si no, config.json → remoto.proyectos).
        #[arg(long, value_delimiter = ',')]
        proyectos: Vec<String>,
        /// No sumar notas generales de memoria (solo las de esos proyectos).
        #[arg(long)]
        sin_memoria: bool,
    },
    /// Notas que propusieron agentes remotos: lista | ver <id> | aprobar <id> | rechazar <id>
    Bandeja {
        #[arg(default_value = "lista")]
        accion: String,
        id: Option<String>,
    },
    /// Respaldos de la memoria, la config y lo aprendido: crear [--con-indice] [--a <carpeta>] | lista | verificar [nombre] | restaurar <nombre> | podar
    Respaldo {
        #[arg(default_value = "lista")]
        accion: String,
        objetivo: Option<String>,
        /// Carpeta de los respaldos (por defecto `<datos>/respaldos`); p. ej. una USB.
        #[arg(long)]
        a: Option<std::path::PathBuf>,
        /// Incluye también el índice completo (grande; normalmente se regenera indexando).
        #[arg(long)]
        con_indice: bool,
    },
    /// Claves del acceso remoto: crear --nombre <quien> [--recordar] | lista | revocar <nombre> | auditoria
    Clave {
        accion: String,
        objetivo: Option<String>,
        #[arg(long)]
        nombre: Option<String>,
        /// Además de leer, deja guardar notas (`recordar`).
        #[arg(long)]
        recordar: bool,
    },
    /// Hook de Claude Code u otro agente (`--agente <id>`): inicio | pedido | herramienta | antes | fin (lee el evento por stdin).
    Hook {
        evento: String,
        /// Lo que sobra de la línea de dos mitades de hooks.json; se ignora.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, hide = true)]
        resto: Vec<String>,
    },
}

fn main() {
    let cli = Cli::parse();
    if let Orden::Hook { evento, resto } = &cli.orden {
        // `--agente <id>`: el hook viene de otro agente (Codex, Gemini, Cursor…), no de Claude Code.
        let agente = resto.iter().position(|a| a == "--agente").and_then(|i| resto.get(i + 1)).map(String::as_str);
        hooks::correr(evento, agente);
        return;
    }
    if let Err(e) = correr(cli.orden) {
        eprintln!("brainhud: {e:#}");
        std::process::exit(1);
    }
}

/// Qué decir cuando el índice está vacío: o se está llenando en segundo plano, o hay que correr
/// `indexar` (el indexado de fondo de `iniciar` puede no arrancar en algunos entornos aislados).
fn aviso_indice_vacio(indexando: bool) -> &'static str {
    if indexando {
        "Se está indexando en segundo plano: espera unos segundos y vuelve a mirar `brainhud estado`."
    } else {
        "El índice está vacío. Si acabas de correr `iniciar`, espera unos segundos; si sigue en 0, corre `brainhud indexar` (lo hace en primer plano y muestra el avance)."
    }
}

/// `brainhud estado`: qué se indexó y, sobre todo, de dónde sale y qué falta para que funcione.
fn diagnostico(app: &App) -> Result<String> {
    use brainhud_infraestructura::config::carpeta_claude;
    use brainhud_infraestructura::fuente::carpetas_de_charlas;
    use std::fmt::Write;
    let mut o = String::new();
    let est = app.almacen.estadisticas().map_err(d)?;
    let n = |k: &str| est.get(k).copied().unwrap_or(0);
    let ruta_config = app.datos.join("config.json");
    writeln!(o, "BrainHUD {}", env!("CARGO_PKG_VERSION"))?;
    writeln!(o, "Datos:   {}", normalizar(&app.datos))?;
    writeln!(
        o,
        "Config:  {}{}",
        normalizar(&ruta_config),
        if ruta_config.exists() { "" } else { "  (no existe: valores de fábrica; `brainhud config --iniciar` la escribe)" }
    )?;
    let edad = match (app.edad_indice(), app::Cerrojo::ocupado(&app.datos)) {
        (_, true) => "indexando ahora…".to_string(),
        (Some(e), _) if e < 120 => "recién".to_string(),
        (Some(e), _) if e < 7200 => format!("hace {} min", e / 60),
        (Some(e), _) => format!("hace {} h", e / 3600),
        (None, _) => "nunca".to_string(),
    };
    writeln!(o, "Índice:  {edad}")?;
    for k in ["proyectos", "notas", "archivos", "simbolos", "habilidades", "toques", "lazos"] {
        writeln!(o, "  {k:<12} {}", n(k))?;
    }
    if n("proyectos") == 0 && n("notas") == 0 {
        writeln!(o, "  → {}", aviso_indice_vacio(app::Cerrojo::ocupado(&app.datos)))?;
    }

    let mut falta: Vec<String> = Vec::new();
    let proyectos = app.almacen.proyectos().map_err(d)?;
    let dentro = |raiz: &str| {
        let r = raiz.to_lowercase();
        proyectos.iter().filter(|p| p.proyecto.raiz.to_lowercase().starts_with(&format!("{r}/"))).count()
    };
    writeln!(o, "
Dónde busca proyectos (raices_proyectos):")?;
    if app.config.raices_proyectos.is_empty() {
        writeln!(o, "  (ninguna)")?;
    }
    for r in &app.config.raices_proyectos {
        if std::path::Path::new(r).is_dir() {
            writeln!(o, "  ✓ {r}  — {} proyectos", dentro(r))?;
        } else {
            writeln!(o, "  ✗ {r}  — no existe")?;
            falta.push(format!("La carpeta {r} de raices_proyectos no existe: corrígela en config.json."));
        }
    }
    let claude = carpeta_claude();
    if app.config.carpetas_de_claude {
        let mut cwds = carpetas_de_charlas(&claude);
        for c in app.carpetas_vistas() {
            if !cwds.iter().any(|x| x.eq_ignore_ascii_case(&c)) {
                cwds.push(c);
            }
        }
        writeln!(o, "  + {} carpetas donde se usó Claude Code (las que son proyecto se suman solas)", cwds.len())?;
    } else {
        writeln!(o, "  (carpetas_de_claude apagado: no se suman las carpetas donde se usó Claude Code)")?;
    }

    writeln!(o, "
Memoria de Claude Code ({}):", normalizar(&claude))?;
    let memorias = std::fs::read_dir(claude.join("projects"))
        .map(|rd| rd.flatten().filter(|e| e.path().join("memory").is_dir()).count())
        .unwrap_or(0);
    if !claude.is_dir() {
        writeln!(o, "  ✗ no existe (¿Claude Code no se usó nunca en esta cuenta, o CLAUDE_CONFIG_DIR apunta a otro lado?)")?;
    } else {
        writeln!(o, "  {memorias} carpetas de memoria, CLAUDE.md global: {}", if claude.join("CLAUDE.md").is_file() { "sí" } else { "no" })?;
    }
    writeln!(o, "
Contexto automático: {}  ·  Aprender del uso: {}",
        if app.config.contexto_automatico { "prendido" } else { "apagado" },
        if app.config.aprender { "prendido" } else { "apagado" })?;

    if app.edad_indice().is_none() && !app::Cerrojo::ocupado(&app.datos) {
        falta.push("Nunca se indexó: corre `brainhud indexar`.".into());
    }
    if n("proyectos") == 0 && app.edad_indice().is_some() {
        falta.push("No hay proyectos: agrega a raices_proyectos la carpeta donde guardas tu código, o abre Claude Code dentro de un proyecto.".into());
    }
    if n("notas") == 0 && memorias == 0 {
        falta.push("No hay notas: se llenan cuando Claude guarda memorias (pídele que recuerde algo, o /brainhud:recordar).".into());
    }
    if n("toques") == 0 && app.edad_indice().is_some() {
        falta.push("Todavía no aprendió nada del uso: los hooks del plugin registran lo que Claude lee y edita (si no instalaste el plugin, no se aprende).".into());
    }
    if falta.is_empty() {
        writeln!(o, "
Todo en orden.")?;
    } else {
        writeln!(o, "
Qué falta:")?;
        for f in falta {
            writeln!(o, "  - {f}")?;
        }
    }
    Ok(o)
}

fn d(e: brainhud_dominio::ErrorDominio) -> anyhow::Error {
    anyhow!("{e}")
}

fn correr(orden: Orden) -> Result<()> {
    let app = App::abrir()?;
    match orden {
        Orden::Analizar { proyecto } => {
            let solo = proyecto.map(|p| Proyectos { almacen: &app.almacen }.resolver(&p).map(|r| r.proyecto.id).unwrap_or(p));
            let n = analisis::analizar(&app, solo.as_deref())?;
            println!("Memoria escrita para {n} proyecto(s) en {}", normalizar(&brainhud_infraestructura::permiso::carpeta_memoria(&app.datos).join("proyectos")));
        }
        Orden::Indexar { proyecto, silencioso, analizar } => {
            let solo = match proyecto {
                Some(p) => Some(Proyectos { almacen: &app.almacen }.resolver(&p).map(|r| r.proyecto.id).unwrap_or(p)),
                None => None,
            };
            let mut prog = |etapa: &str| {
                if !silencioso {
                    eprint!("\r\x1b[2K… {etapa}");
                }
            };
            // Si ya hay uno en curso (el de la primera sesión, por ejemplo), se espera a que termine.
            if app::Cerrojo::ocupado(&app.datos) {
                if !silencioso {
                    eprintln!("Hay un indexado en curso; espero a que termine…");
                }
                let inicio = std::time::Instant::now();
                while app::Cerrojo::ocupado(&app.datos) && inicio.elapsed() < std::time::Duration::from_secs(30 * 60) {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
            }
            let inf = app.indexar(solo, &mut prog)?;
            if !silencioso {
                eprint!("\r\x1b[2K");
                println!("{}", formato::indexado(&inf));
            }
            if analizar && app.config.permiso().concedido {
                let n = analisis::analizar(&app, None)?;
                if !silencioso {
                    println!("Memoria de {n} proyecto(s) escrita.");
                }
            }
        }
        Orden::Sobre { tema, json, carpeta } => {
            let tema = tema.join(" ");
            let carpeta = carpeta.or_else(|| std::env::current_dir().ok().map(|c| normalizar(&c)));
            let proyectos = app.almacen.proyectos().map_err(d)?;
            let op = OpcionesSobre { proyecto_actual: proyecto_de_carpeta(&proyectos, carpeta.as_deref()), ..Default::default() };
            let inf = Sobre { almacen: &app.almacen, ahora: app.ahora() }.ejecutar(&tema, &op).map_err(d)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&inf)?);
            } else {
                print!("{}", formato::sobre(&inf, false));
            }
        }
        Orden::Codigo { consulta, proyecto, lenguaje, tipo, cuantos, json } => {
            let consulta = consulta.join(" ");
            let mut filtro = FiltroCodigo {
                proyecto: None,
                lenguaje: match lenguaje {
                    Some(l) => Some(Lenguaje::desde_texto(&l).ok_or_else(|| anyhow!("lenguaje desconocido: {l}"))?),
                    None => None,
                },
                tipo: match tipo {
                    Some(t) => Some(TipoSimbolo::desde_texto(&t.to_lowercase()).ok_or_else(|| anyhow!("tipo desconocido: {t}"))?),
                    None => None,
                },
            };
            if let Some(p) = proyecto {
                filtro.proyecto = Some(Proyectos { almacen: &app.almacen }.resolver(&p).map_err(d)?.proyecto.id);
            }
            let r = BuscarCodigo { almacen: &app.almacen }.ejecutar(&consulta, &filtro, None, cuantos).map_err(d)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                print!("{}", formato::codigo(&r, &consulta));
            }
        }
        Orden::Simbolo { nombre } => {
            let r = app.almacen.simbolos_por_nombre(&nombre, None, 30).map_err(d)?;
            if r.is_empty() {
                println!("No hay ningún símbolo llamado «{nombre}».");
            }
            for s in r {
                println!("- {} ({} {}, {}) — {}", s.simbolo.nombre, s.simbolo.tipo.como_texto(), s.lenguaje.como_texto(), s.proyecto, formato::ubicacion(&s));
                println!("    `{}`", s.simbolo.firma);
            }
        }
        Orden::Ver { ruta } => {
            let (r, a, b) = lectura::partir_ruta(&ruta);
            print!("{}", lectura::leer(&app, &r, a, b)?);
        }
        Orden::Proyectos { nombre, json } => {
            let p = Proyectos { almacen: &app.almacen };
            match (nombre, json) {
                (Some(n), true) => println!("{}", serde_json::to_string_pretty(&p.ficha(&n).map_err(d)?)?),
                (Some(n), false) => {
                    let f = p.ficha(&n).map_err(d)?;
                    print!("{}{}", formato::ficha(&f), formato::git(&f.resumen.proyecto.raiz, app.ahora()));
                }
                (None, true) => println!("{}", serde_json::to_string_pretty(&p.listar().map_err(d)?)?),
                (None, false) => print!("{}", formato::proyectos(&p.listar().map_err(d)?)),
            }
        }
        Orden::Habilidades { consulta } => {
            if consulta.is_empty() {
                for h in app.almacen.habilidades().map_err(d)? {
                    println!("- {} ({}) — {}", h.nombre, h.origen, texto::recortar(&h.descripcion, 120));
                }
            } else {
                let c = texto::expandir(&consulta.join(" "));
                let buscar = brainhud_aplicacion::habilidades::BuscarHabilidades { almacen: &app.almacen };
                for h in buscar.ejecutar(&c, 10, 0.0).map_err(d)? {
                    println!("- {} ({}) — {}\n    {}", h.nombre, h.origen, texto::recortar(&h.descripcion, 160), h.ruta);
                }
            }
        }
        Orden::Salud { json, rapido } => {
            let mut p = RevisarSalud { almacen: &app.almacen }.ejecutar().map_err(d)?;
            if !rapido {
                let repos = brainhud_infraestructura::git::LectorGit::default();
                p.extend(brainhud_aplicacion::medico::RevisarCitas { almacen: &app.almacen, repos: &repos }.ejecutar().map_err(d)?);
                p.sort_by_key(|x| x.severidad);
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&p)?);
            } else {
                print!("{}", formato::salud(&p));
            }
        }
        Orden::Parecidas { nota, minimo, cuantas, todas, json } => {
            let uc = Parecidas { almacen: &app.almacen };
            match nota {
                Some(q) => {
                    let ruta = uc.resolver(&q).map_err(d)?.ok_or_else(|| anyhow!("no encuentro la nota «{q}»"))?;
                    let v = uc.de_nota(&ruta, cuantas, minimo).map_err(d)?.unwrap_or_default();
                    if json {
                        println!("{}", serde_json::to_string_pretty(&v)?);
                    } else {
                        print!("{}", formato::parecidas(&ruta, &v));
                    }
                }
                None => {
                    let mut v = uc.pares(minimo, !todas).map_err(d)?;
                    v.truncate(cuantas);
                    if json {
                        println!("{}", serde_json::to_string_pretty(&v)?);
                    } else {
                        print!("{}", formato::pares(&v));
                    }
                }
            }
        }
        Orden::Aprendido { ruta } => match ruta {
            Some(r) => {
                let r = r.replace('\\', "/");
                let v = app.almacen.vecinos(&r, app.ahora(), 20).map_err(d)?;
                if v.is_empty() {
                    println!("Todavía no aprendí con qué se usa {r}.");
                }
                for (o, p) in v {
                    println!("{p:>6.2}  {o}");
                }
            }
            None => {
                let v = app.almacen.lazos_mas_fuertes(app.ahora(), 30).map_err(d)?;
                if v.is_empty() {
                    println!("Todavía no aprendí nada: se aprende mientras Claude lee y edita archivos (hooks del plugin).");
                }
                for l in v {
                    println!("{:>6.2}  {}  ⟷  {}", l.peso, l.a, l.b);
                }
            }
        },
        Orden::Olvidar { ruta, con } => {
            let n = app.almacen.olvidar(&ruta.replace('\\', "/"), con.as_deref()).map_err(d)?;
            println!("Olvidé {n} uniones.");
        }
        Orden::Estado => print!("{}", diagnostico(&app)?),
        Orden::Mapa { proyecto, archivos } => print!("{}", consultas_grafo::mapa(&app, &proyecto, archivos)?),
        Orden::Impacto { nombre, proyecto } => print!("{}", consultas_grafo::impacto(&app, &nombre, proyecto.as_deref())?),
        Orden::Iniciar { carpetas, memorias } if carpetas.is_empty() && memorias.is_empty() => permisos::asistente(&app)?,
        Orden::Iniciar { carpetas, memorias } => println!("{}", permisos::conceder(&app, carpetas, memorias)?),
        Orden::Instalar { agentes, todos, quitar, si } => {
            let casa = instalar::casa();
            let ids: Vec<String> = if todos {
                instalar::AGENTES.iter().filter(|a| a.detectado(&casa) && a.id != "claude").map(|a| a.id.to_string()).collect()
            } else {
                agentes
            };
            if ids.is_empty() {
                print!("{}", instalar::lista(&casa));
            } else {
                if !si {
                    use std::io::Write;
                    print!(
                        "Voy a {} BrainHUD en: {}.
Se edita su configuración MCP e instrucciones globales (con respaldo .brainhud-respaldo). ¿Seguir? [s/N] ",
                        if quitar { "quitar" } else { "conectar" },
                        ids.join(", ")
                    );
                    std::io::stdout().flush()?;
                    let mut l = String::new();
                    std::io::stdin().read_line(&mut l)?;
                    if !l.trim().to_lowercase().starts_with('s') {
                        println!("Nada cambió.");
                        return Ok(());
                    }
                }
                for id in &ids {
                    match instalar::instalar(&app.datos, &casa, id, quitar) {
                        Ok(t) => print!("{t}"),
                        Err(e) => println!("{id}: {e}"),
                    }
                }
            }
        }
        Orden::Dependencias { instalar, si } => {
            use brainhud_aplicacion::dependencias::{InstalarDependencias, RevisarDependencias};
            use brainhud_dominio::dependencias::{pasos, DEPENDENCIAS};
            use brainhud_infraestructura::dependencias::{EjecutorSistema, InspectorDisco};
            let inspector = InspectorDisco::new(&app.datos, app.ahora(), true);
            let estados = RevisarDependencias { inspector: &inspector, deps: DEPENDENCIAS }.ejecutar();
            if !instalar || estados.iter().all(|e| e.lista()) {
                print!("{}", formato::dependencias(&estados));
                return Ok(());
            }
            if !si {
                use std::io::Write;
                println!("Voy a correr:");
                for p in pasos(DEPENDENCIAS, &estados) {
                    println!("  {}", p.como_texto());
                }
                print!("(y lo que pidan los plugins recién instalados). ¿Seguir? [s/N] ");
                std::io::stdout().flush()?;
                let mut l = String::new();
                std::io::stdin().read_line(&mut l)?;
                if !l.trim().to_lowercase().starts_with('s') {
                    println!("Nada cambió.");
                    return Ok(());
                }
            }
            let inf = InstalarDependencias { inspector: &inspector, ejecutor: &EjecutorSistema, deps: DEPENDENCIAS }.ejecutar();
            print!("{}", formato::instalacion(&inf));
        }
        Orden::Contexto { accion } => {
            let mut app = app;
            match accion {
                AccionContexto::Ver => print!("{}", contexto::mostrar(&app, &contexto::plan(&app))),
                AccionContexto::Subir { si, silencioso } => match contexto::subir(&mut app, si) {
                    Ok(l) if !silencioso => println!("{l}"),
                    Ok(_) => {}
                    Err(e) if silencioso => contexto::anotar_error(&app, &e),
                    Err(e) => return Err(e),
                },
                AccionContexto::Bajar { repo, pisar } => println!("{}", contexto::bajar(&mut app, &repo, pisar)?),
                AccionContexto::Crear { repo } => println!("{}", contexto::crear(&mut app, &repo)?),
            }
        }
        Orden::Equipo { al_dia, modo } => {
            let mut app = app;
            let t = match modo {
                None => equipo::ver(&app, al_dia)?,
                Some(ModoEquipo::Conjunto { horas }) => equipo::poner(&mut app, Some(horas))?,
                Some(ModoEquipo::Solo) => equipo::poner(&mut app, None)?,
            };
            println!("{t}");
        }
        Orden::Desinstalar { si } => {
            if !si {
                use std::io::Write;
                print!("Voy a quitar BrainHUD de todos los agentes donde esté (con respaldo .brainhud-respaldo). Tus datos no se tocan. ¿Seguir? [s/N] ");
                std::io::stdout().flush()?;
                let mut l = String::new();
                std::io::stdin().read_line(&mut l)?;
                if !l.trim().to_lowercase().starts_with('s') {
                    println!("Nada cambió.");
                    return Ok(());
                }
            }
            print!("{}", instalar::desinstalar(&app.datos, &instalar::casa()));
        }
        Orden::Permiso { conceder, carpetas, memorias, revocar } => {
            if revocar {
                println!("{}", permisos::revocar(&app)?);
            } else if conceder {
                println!("{}", permisos::conceder(&app, carpetas, memorias)?);
            } else {
                print!("{}", permisos::texto(&app));
            }
        }
        Orden::Metricas { dias, json } => {
            if json {
                println!("{}", serde_json::to_string_pretty(&app.metricas_json(dias)?)?);
            } else {
                print!("{}", formato::metricas(&app.metricas(dias)?, dias));
                if let Some(c) = app.costos(dias) {
                    print!("{}", formato::costos(&c));
                }
            }
        }
        Orden::Arquitectura { proyecto, proponer } => print!("{}", consultas_grafo::arquitectura(&app, &proyecto, proponer)?),
        Orden::Arquitecturas { accion } => print!("{}", patrones::correr(&app.datos, accion)?),
        Orden::Pruebas { proyecto, archivos } => print!("{}", consultas_grafo::pruebas(&app, &proyecto, &archivos)?),
        Orden::Config { iniciar } => {
            let ruta = app.datos.join("config.json");
            if iniciar {
                if ruta.exists() {
                    println!("Ya existe {}; no lo piso.", normalizar(&ruta));
                } else {
                    Config::default().guardar(&app.datos)?;
                    println!("Escribí {}", normalizar(&ruta));
                }
            } else {
                println!("{}\n{}", normalizar(&ruta), serde_json::to_string_pretty(&app.config)?);
            }
        }
        Orden::Mcp => mcp::servir(&app)?,
        Orden::Serve { puerto, escuchar, permitir_red, proyectos, sin_memoria } => {
            let puerto = puerto.unwrap_or(app.config.remoto.puerto);
            serve::servir(&app, serve::OpcionesServe { puerto, escuchar, permitir_red, proyectos, sin_memoria })?
        }
        Orden::Bandeja { accion, id } => println!("{}", serve::bandeja(&app, &accion, id.as_deref())?),
        Orden::Respaldo { accion, objetivo, a, con_indice } => {
            let pedido = respaldos::Pedido { accion: &accion, objetivo: objetivo.as_deref(), a: a.as_deref(), con_indice };
            println!("{}", respaldos::ejecutar(&app.datos, app.ahora(), pedido)?)
        }
        Orden::Clave { accion, objetivo, nombre, recordar } => {
            let nombre = nombre.or(objetivo);
            println!("{}", serve::clave(&app.datos, &accion, nombre.as_deref(), recordar)?)
        }
        Orden::Hud { auto: true, .. } => hud::abrir_automatico(&app)?,
        Orden::Hud { puerto, sin_navegador, quedarse, fondo, .. } => hud::servir(app, puerto, !sin_navegador, quedarse, fondo)?,
        Orden::Anexar { archivo, agente, proyecto, titulo } => {
            let texto = match archivo.as_deref() {
                None | Some("-") => {
                    let mut t = String::new();
                    std::io::Read::read_to_string(&mut std::io::stdin(), &mut t)?;
                    t
                }
                Some(f) => std::fs::read_to_string(f).map_err(|e| anyhow!("no pude leer {f}: {e}"))?,
            };
            let r = anexar::anexar(&app, &agente, proyecto.as_deref(), titulo.as_deref(), &texto)?;
            println!("Anexado a la memoria de BrainHUD: {r}");
        }
        Orden::PromptMemoria { agente } => println!("{}", anexar::prompt(&app, &agente)),
        Orden::AbrirHud { estado } => {
            let mut c = Config::cargar(&app.datos);
            match estado.as_deref().map(str::to_lowercase).as_deref() {
                Some("on" | "si" | "sí" | "prender" | "true") => c.abrir_hud = true,
                Some("off" | "no" | "apagar" | "false") => c.abrir_hud = false,
                Some(x) => anyhow::bail!("usa `on` u `off` (no «{x}»)"),
                None => {}
            }
            if estado.is_some() {
                c.guardar(&app.datos)?;
            }
            println!(
                "Abrir el HUD al iniciar un editor de IA: {}. {}",
                if c.abrir_hud { "PRENDIDO" } else { "APAGADO" },
                if c.abrir_hud { "Para apagarlo: `brainhud abrir-hud off`." } else { "Para prenderlo: `brainhud abrir-hud on`." }
            );
        }
        Orden::Hook { .. } => unreachable!(),
    }
    Ok(())
}
