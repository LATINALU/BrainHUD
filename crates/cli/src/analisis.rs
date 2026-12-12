//! El análisis de la primera vez (y de cuando se pida): una memoria por proyecto, sin LLM ni
//! tokens, con lo que BrainHUD ya sabe de él (README, lenguajes, git, capas, archivos centrales,
//! cómo probarlo, qué instrucciones tiene). Va a `<datos>/memory/proyectos/<id>.md`: la leen
//! `sobre`, el contexto automático y cualquier agente. Se reescribe en cada análisis; lo que la
//! persona anote va en notas aparte.

use std::fmt::Write as _;
use std::path::Path;

use brainhud_aplicacion::{arquitectura, grafo};
use brainhud_dominio::nota::Nota;
use brainhud_dominio::proyecto::ResumenProyecto;
use brainhud_dominio::puertos::{DocumentoCrudo, RepositorioNotas, RepositorioProyectos};
use brainhud_dominio::texto::recortar;
use brainhud_infraestructura::config::normalizar;

use crate::app::App;

const MARCA: &str = brainhud_dominio::nota::MARCA_GENERADA;

fn leer(r: &str) -> Option<String> {
    std::fs::read_to_string(r).ok()
}

/// El primer párrafo con texto del README (sin títulos, insignias ni HTML).
fn de_que_trata(raiz: &Path) -> String {
    for n in ["README.md", "README.es.md", "LEEME.md", "readme.md"] {
        let Some(t) = leer(&raiz.join(n).to_string_lossy()) else { continue };
        let mut parrafo = Vec::new();
        for l in t.lines() {
            let l = l.trim();
            let ruido = l.starts_with('#') || l.starts_with('<') || l.starts_with("![") || l.starts_with("[![") || l.starts_with("```") || l.starts_with('|') || l.starts_with("---");
            if l.is_empty() || ruido {
                if !parrafo.is_empty() {
                    break;
                }
                continue;
            }
            parrafo.push(l);
        }
        if !parrafo.is_empty() {
            return recortar(&parrafo.join(" ").replace("**", ""), 400);
        }
    }
    String::new()
}

/// Cómo se prueba (y se arranca) el proyecto, por sus marcadores.
fn comandos(raiz: &Path) -> Vec<String> {
    let mut v = Vec::new();
    let hay = |n: &str| raiz.join(n).exists();
    if hay("Cargo.toml") {
        v.push("`cargo test` (y `cargo clippy`)".into());
    }
    if let Some(p) = leer(&raiz.join("pubspec.yaml").to_string_lossy()) {
        v.push(if p.contains("flutter") { "`flutter test` (y `flutter analyze`)".into() } else { "`dart test`".into() });
    }
    if hay("project.godot") {
        for d in ["test", "tests", "pruebas"] {
            let Ok(rd) = std::fs::read_dir(raiz.join(d)) else { continue };
            let mut gd: Vec<String> = rd
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.ends_with(".gd") && !n.starts_with("diag"))
                .collect();
            // Primero las pruebas de verdad (prueba_*, test_*), después mediciones y demás.
            gd.sort_by_key(|n| (!(n.starts_with("prueba") || n.starts_with("test")), n.clone()));
            if !gd.is_empty() {
                let ej: Vec<String> = gd.iter().take(3).map(|n| format!("`godot --headless --path . -s res://{d}/{n}`")).collect();
                v.push(format!("{} ({} scripts de prueba en {d}/)", ej.join(", "), gd.len()));
            }
        }
    }
    if let Some(p) = leer(&raiz.join("package.json").to_string_lossy()) {
        if let Ok(j) = serde_json::from_str::<serde_json::Value>(&p) {
            if let Some(s) = j.get("scripts").and_then(|s| s.as_object()) {
                let utiles: Vec<String> = ["test", "dev", "build", "start", "lint", "typecheck"]
                    .iter()
                    .filter(|k| s.contains_key(**k))
                    .map(|k| format!("`npm run {k}`"))
                    .collect();
                if !utiles.is_empty() {
                    v.push(utiles.join(", "));
                }
            }
        }
    }
    if hay("pyproject.toml") || hay("pytest.ini") || hay("tests") && hay("requirements.txt") {
        v.push("`python -m pytest`".into());
    }
    if hay("go.mod") {
        v.push("`go test ./...`".into());
    }
    if std::fs::read_dir(raiz).is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".sln"))) {
        v.push("`dotnet test`".into());
    }
    v
}

/// La memoria de un proyecto, como texto.
fn memoria(app: &App, r: &ResumenProyecto) -> String {
    let p = &r.proyecto;
    let raiz = Path::new(&p.raiz);
    let ahora = app.ahora();
    let resumen = de_que_trata(raiz);
    let lenguajes = if p.lenguajes.is_empty() { "sin lenguaje detectado".into() } else { p.lenguajes.join(", ") };
    let desc = recortar(
        &format!("{}: {lenguajes}; {} archivos de código, {} símbolos. {}", p.nombre, r.archivos, r.simbolos, resumen).replace('"', "'"),
        240,
    );
    let mut t = format!(
        "---\nname: proyecto-{}\ndescription: \"{desc}\"\nmetadata:\n  type: project\n  proyecto: {}\n  generado: brainhud-analizar\n---\n\n# {}\n\n> {MARCA} el {}: se reescribe en cada análisis. Lo tuyo, anótalo en notas aparte (`recordar`).\n\n",
        p.id,
        p.id,
        p.nombre,
        brainhud_dominio::metricas::dia_utc(ahora)
    );
    let _ = writeln!(t, "- Carpeta: `{}`", p.raiz);
    let _ = writeln!(t, "- Lenguajes: {lenguajes} · {} archivos de código · {} símbolos", r.archivos, r.simbolos);
    if let Some(g) = brainhud_infraestructura::git::estado(raiz) {
        let _ = writeln!(t, "- Git: {}", g.resumen(ahora));
    }
    if let Some(rm) = &p.remoto {
        let _ = writeln!(t, "- Remoto: {rm}");
    }
    if !resumen.is_empty() {
        let _ = writeln!(t, "\n## De qué trata\n\n{resumen}");
    }
    // Arquitectura: capas y salud.
    if let Ok(inf) = arquitectura::auditar(&app.almacen, &p.id, &leer) {
        if let Some(reg) = &inf.reglas {
            let capas: Vec<String> = inf.capas.iter().map(|(c, n)| format!("{c} ({n})")).collect();
            let _ = writeln!(t, "\n## Arquitectura\n\nCapas ({}): {}.", reg.origen, if capas.is_empty() { "sin archivos en capas".into() } else { capas.join(", ") });
            let _ = writeln!(
                t,
                "{}",
                if inf.violaciones.is_empty() {
                    "Sin violaciones de dependencias entre capas.".to_string()
                } else {
                    format!("{} violación(es) de dependencias; la primera: {}", inf.violaciones.len(), inf.violaciones[0].resumen())
                }
            );
        }
    }
    // Archivos centrales.
    if let Ok(m) = grafo::mapa(&app.almacen, &p.id, 8) {
        if !m.entradas.is_empty() {
            let _ = writeln!(t, "\n## Archivos centrales\n");
            for e in m.entradas.iter().take(8) {
                let rel = e.ruta.strip_prefix(&format!("{}/", p.raiz)).unwrap_or(&e.ruta);
                // Primero los tipos (clases, structs…), y sin nombres genéricos que dicen poco.
                let mut syms: Vec<&brainhud_dominio::simbolo::SimboloUbicado> =
                    e.simbolos.iter().map(|(s, _)| s).filter(|s| !generico(&s.simbolo.nombre)).collect();
                syms.sort_by_key(|s| !es_tipo(s.simbolo.tipo));
                syms.dedup_by(|a, b| a.simbolo.nombre == b.simbolo.nombre);
                let nombres: Vec<String> = syms.iter().take(4).map(|s| format!("`{}`", s.simbolo.nombre)).collect();
                let _ = writeln!(t, "- `{rel}` (lo usan {}): {}", e.usado_por, nombres.join(", "));
            }
        }
    }
    actividad(app, &p.raiz, &mut t);
    let cmds = comandos(raiz);
    if !cmds.is_empty() {
        let _ = writeln!(t, "\n## Cómo probarlo\n");
        for c in cmds {
            let _ = writeln!(t, "- {c}");
        }
        let _ = writeln!(t, "- Solo lo que cambiaste: `brainhud pruebas {}` (o la herramienta MCP `pruebas`).", p.id);
    }
    let instrucciones: Vec<String> = brainhud_infraestructura::permiso::INSTRUCCIONES_PROYECTO
        .iter()
        .flat_map(|r| brainhud_infraestructura::permiso::archivos_de(raiz, r))
        .map(|a| normalizar(&a).strip_prefix(&format!("{}/", p.raiz)).map(str::to_string).unwrap_or_default())
        .filter(|a| !a.is_empty())
        .collect();
    if !instrucciones.is_empty() {
        let _ = writeln!(t, "\n## Instrucciones para agentes\n\nEl proyecto tiene: {}. Léelas antes de cambiar algo.", instrucciones.join(", "));
    }
    t
}

/// Quién trabajó en el proyecto los últimos 7 días (Claude y cualquier otro agente) y en qué.
fn actividad(app: &App, raiz: &str, t: &mut String) {
    use brainhud_dominio::aprendizaje::Accion;
    use brainhud_dominio::puertos::RepositorioAprendizaje;
    let prefijo = format!("{}/", raiz.to_lowercase());
    let toques = app.almacen.toques_recientes(0, app.ahora() - 7 * 86_400, 20_000).unwrap_or_default();
    // agente → (creados, modificados, últimos archivos tocados, último momento)
    let mut por: std::collections::BTreeMap<String, (usize, usize, Vec<String>, i64)> = std::collections::BTreeMap::new();
    for (_, x) in toques.iter().rev() {
        if !x.ruta.to_lowercase().starts_with(&prefijo) || x.accion == Accion::Leer {
            continue;
        }
        let quien = x.sesion.strip_prefix("agente:").map(str::to_string).unwrap_or_else(|| "Claude Code".into());
        let e = por.entry(quien).or_insert((0, 0, Vec::new(), x.cuando));
        if x.accion == Accion::Crear { e.0 += 1 } else { e.1 += 1 }
        let rel = x.ruta[prefijo.len()..].to_string();
        if e.2.len() < 5 && !e.2.contains(&rel) {
            e.2.push(rel);
        }
    }
    if por.is_empty() {
        return;
    }
    let _ = writeln!(t, "\n## Actividad reciente (7 días)\n");
    for (quien, (c, m, archivos, cuando)) in por {
        let hace = brainhud_dominio::git::hace(app.ahora() - cuando);
        let lista: Vec<String> = archivos.iter().map(|a| format!("`{a}`")).collect();
        let _ = writeln!(t, "- {quien}: {c} creados, {m} modificados ({hace}); {}", lista.join(", "));
    }
}

fn es_tipo(t: brainhud_dominio::simbolo::TipoSimbolo) -> bool {
    use brainhud_dominio::simbolo::TipoSimbolo::*;
    matches!(t, Clase | Estructura | Enumeracion | Rasgo | Interfaz | Tipo | Modulo)
}

/// Nombres que están en todos lados y no dicen de qué trata un archivo.
fn generico(n: &str) -> bool {
    n.len() < 4
        || matches!(
            n,
            "isEmpty" | "isNotEmpty" | "toString" | "toJson" | "fromJson" | "copyWith" | "build" | "dispose" | "initState" | "init"
                | "_init" | "_ready" | "_process" | "_physics_process" | "main" | "default" | "constructor" | "render" | "update"
                | "length" | "clear" | "remove" | "equals" | "hashCode" | "props"
        )
}

/// Analiza todos los proyectos (o uno) y guarda su memoria. Devuelve cuántos.
pub fn analizar(app: &App, solo: Option<&str>) -> anyhow::Result<usize> {
    let carpeta = brainhud_infraestructura::permiso::carpeta_memoria(&app.datos).join("proyectos");
    std::fs::create_dir_all(&carpeta)?;
    let proyectos = app.almacen.proyectos().map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut n = 0;
    let mut indice = String::from("# Proyectos (análisis automático de BrainHUD)\n\n");
    for r in proyectos.iter().filter(|r| solo.is_none_or(|s| r.proyecto.id == s)) {
        let texto = memoria(app, r);
        let ruta = carpeta.join(format!("{}.md", r.proyecto.id));
        std::fs::write(&ruta, &texto)?;
        let doc = DocumentoCrudo { ruta: normalizar(&ruta), texto, modificada: app.ahora(), tipo: None, proyecto: Some(r.proyecto.id.clone()) };
        let _ = app.almacen.guardar_nota(&Nota::desde_documento(&doc));
        let _ = writeln!(indice, "- [{}]({}.md) — {}", r.proyecto.nombre, r.proyecto.id, recortar(&r.proyecto.lenguajes.join(", "), 60));
        n += 1;
    }
    if solo.is_none() {
        std::fs::write(carpeta.join("MEMORY.md"), indice)?;
    }
    Ok(n)
}

/// Si nunca se analizó (instalación anterior a esto, o permiso recién dado).
pub fn falta(app: &App) -> bool {
    let c = brainhud_infraestructura::permiso::carpeta_memoria(&app.datos).join("proyectos");
    app.config.permiso().concedido && !c.join("MEMORY.md").exists() && app.almacen.proyectos().is_ok_and(|p| !p.is_empty())
}
