//! Anexar memoria desde cualquier editor: el contexto de un proyecto, escrito por la IA de ese editor
//! (Windsurf, Devin, NodeCode, OpenCode, Codex, Cursor…), entra a la memoria universal. Desde la
//! terminal (`brainhud anexar`) o por MCP (`anexar_contexto`). Queda en
//! `<datos>/memory/agentes/<editor>/<proyecto>.md`: un contexto vigente por editor y proyecto (si lo
//! vuelve a anexar, se reemplaza), indexado al momento para que lo vean todos los demás.

use std::fmt::Write as _;

use brainhud_dominio::actividad::{Actividad, TipoActividad};
use brainhud_dominio::nota::Nota;
use brainhud_dominio::puertos::{DocumentoCrudo, RepositorioNotas, RepositorioProyectos};
use brainhud_infraestructura::config::normalizar;

use crate::app::App;

fn slug(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(brainhud_dominio::texto::plegar)
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Saca el frontmatter que traiga el texto (se pone el nuestro) y devuelve (descripción suya, cuerpo).
fn sin_encabezado(texto: &str) -> (Option<String>, String) {
    let t = texto.trim_start_matches('\u{feff}').trim_start();
    if let Some(resto) = t.strip_prefix("---") {
        if let Some(fin) = resto.find("\n---") {
            let enc = &resto[..fin];
            let cuerpo = resto[fin + 4..].trim_start().to_string();
            let desc = enc
                .lines()
                .find_map(|l| l.trim().strip_prefix("description:"))
                .map(|d| d.trim().trim_matches('"').to_string())
                .filter(|d| !d.is_empty());
            return (desc, cuerpo);
        }
    }
    (None, t.to_string())
}

/// El proyecto: el que se nombra, o el de la carpeta actual, o el que el texto menciona primero.
fn proyecto(app: &App, pedido: Option<&str>, cuerpo: &str) -> Option<(String, String)> {
    let proyectos = app.almacen.proyectos().ok()?;
    if let Some(p) = pedido {
        let id = brainhud_aplicacion::proyectos::Proyectos { almacen: &app.almacen }.resolver(p).ok()?.proyecto;
        return Some((id.id, id.nombre));
    }
    let cwd = std::env::current_dir().ok().map(|c| normalizar(&c));
    if let Some(id) = brainhud_aplicacion::proyecto_de_carpeta(&proyectos, cwd.as_deref()) {
        let n = proyectos.iter().find(|r| r.proyecto.id == id).map(|r| r.proyecto.nombre.clone()).unwrap_or(id.clone());
        return Some((id, n));
    }
    let lista: Vec<_> = proyectos.iter().map(|r| r.proyecto.clone()).collect();
    let id = brainhud_dominio::proyecto::mencionados(cuerpo, &lista).into_iter().next()?;
    let n = lista.iter().find(|p| p.id == id).map(|p| p.nombre.clone()).unwrap_or(id.clone());
    Some((id, n))
}

/// Guarda el contexto. Devuelve la ruta escrita.
pub fn anexar(app: &App, agente: &str, pedido: Option<&str>, titulo: Option<&str>, texto: &str) -> anyhow::Result<String> {
    let agente = slug(agente);
    anyhow::ensure!(!agente.is_empty(), "falta el nombre del editor (--agente windsurf, devin, nodecode…)");
    let (desc_suya, cuerpo) = sin_encabezado(texto);
    anyhow::ensure!(cuerpo.trim().len() >= 20, "el contexto está vacío");
    let pr = proyecto(app, pedido, &cuerpo);
    let base = match (&pr, titulo) {
        (Some((id, _)), Some(t)) => format!("{id}-{}", slug(t)),
        (Some((id, _)), None) => id.clone(),
        (None, Some(t)) => slug(t),
        (None, None) => "general".into(),
    };
    let carpeta = brainhud_infraestructura::permiso::carpeta_memoria(&app.datos).join("agentes").join(&agente);
    std::fs::create_dir_all(&carpeta)?;
    let ruta = carpeta.join(format!("{base}.md"));
    // Descripción: la que trae, o el primer título/línea del texto.
    // La primera línea con contenido (no un título).
    let primera = cuerpo.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("contexto");
    let nombre_p = pr.as_ref().map(|(_, n)| n.clone()).unwrap_or_else(|| "varios proyectos".into());
    let desc = brainhud_dominio::texto::recortar(
        &format!("Contexto de {nombre_p} escrito por {agente}: {}", desc_suya.as_deref().unwrap_or(primera)).replace('"', "'"),
        220,
    );
    let hoy = brainhud_dominio::metricas::dia_utc(app.ahora());
    let mut t = format!("---\nname: {agente}-{base}\ndescription: \"{desc}\"\nmetadata:\n  type: project\n  agente: {agente}\n");
    if let Some((id, _)) = &pr {
        let _ = writeln!(t, "  proyecto: {id}");
    }
    let _ = write!(t, "  actualizado: {hoy}\n---\n\n{}\n", cuerpo.trim());
    brainhud_infraestructura::disco::escribir_atomico(&ruta, t.as_bytes())?;
    // Índice de lo que anexaron los editores.
    let indice = carpeta.parent().unwrap().join("MEMORY.md");
    let mut idx = std::fs::read_to_string(&indice).unwrap_or_else(|_| "# Contexto que anexaron los editores de IA\n\n".into());
    let rel = format!("{agente}/{base}.md");
    if !idx.contains(&format!("({rel})")) {
        let _ = writeln!(idx, "- [{agente} · {nombre_p}]({rel}) — {}", brainhud_dominio::texto::recortar(&desc, 150));
        brainhud_infraestructura::disco::escribir_atomico(&indice, idx.as_bytes())?;
    }
    let r = normalizar(&ruta);
    let doc = DocumentoCrudo { ruta: r.clone(), texto: t, modificada: app.ahora(), tipo: None, proyecto: pr.as_ref().map(|(id, _)| id.clone()) };
    let _ = app.almacen.guardar_nota(&Nota::desde_documento(&doc));
    // El HUD lo ve como «recuerda» de ese editor.
    let _ = app.almacen.registrar_actividad(&Actividad {
        sesion: format!("agente:{agente}"),
        tipo: TipoActividad::Recordar,
        detalle: format!("anexó el contexto de {nombre_p}"),
        rutas: vec![r.clone()],
        cuando: app.ahora(),
    });
    Ok(r)
}

/// El pedido que se le hace a la IA de cualquier editor para que escriba y anexe su contexto.
pub fn prompt(app: &App, agente: &str) -> String {
    let bin = crate::instalar::binario_estable(&app.datos).map(|b| normalizar(&b)).unwrap_or_else(|_| "brainhud".into());
    prompt_con(&bin, agente)
}

pub fn prompt_con(bin: &str, agente: &str) -> String {
    format!(
        "Guarda en BrainHUD (la memoria compartida por todos mis editores de IA) el contexto del proyecto en el que estamos.

1. Escribe un markdown con estas secciones, en español, concreto y sin relleno (máx. ~150 líneas):
   # <nombre del proyecto>
   ## Propósito — qué es y para quién.
   ## Estado actual — qué funciona, qué está a medias, último trabajo hecho en esta sesión.
   ## Arquitectura y decisiones — capas, módulos clave, por qué se eligió así.
   ## Reglas y preferencias del usuario — lo que pidió hacer o NO hacer.
   ## Cómo correrlo y probarlo — comandos exactos.
   ## Pendientes — próximos pasos.
   ## Archivos clave — rutas relativas con una línea cada una.
2. Guárdalo en un archivo temporal (p. ej. `brainhud-contexto.md` en la carpeta temporal del sistema).
3. Ejecuta en la terminal, desde la carpeta del proyecto:
   \"{bin}\" anexar <ese-archivo> --agente {agente}
   (si sabes el nombre del proyecto, agrega --proyecto <nombre>). Si tienes la herramienta MCP `anexar_contexto` de brainhud, puedes usarla en su lugar.
4. Confírmame en una línea dónde quedó."
    )
}
