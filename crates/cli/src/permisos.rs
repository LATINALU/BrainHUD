//! Dar, ver y quitar el permiso: desde la consola, el MCP (un agente que le pregunta a la persona)
//! o el HUD. Sin permiso BrainHUD no lee proyectos ni memorias de la persona.

use std::fmt::Write as _;

use brainhud_infraestructura::config::Config;
use brainhud_infraestructura::permiso::{candidatos, Candidatos, Permiso, FUENTES};

use crate::app::App;

fn guardar_permiso(
    datos: &std::path::Path,
    ahora: i64,
    carpetas: Vec<String>,
    memorias: Vec<String>,
) -> anyhow::Result<Config> {
    let mut c = Config::cargar(datos);
    let pidio_carpetas = !carpetas.is_empty();
    let validas: Vec<String> = carpetas
        .into_iter()
        .map(|x| x.replace('\\', "/").trim_end_matches('/').to_string())
        .filter(|x| std::path::Path::new(x).is_dir())
        .collect();
    anyhow::ensure!(
        !pidio_carpetas || !validas.is_empty(),
        "ninguna de las carpetas indicadas existe"
    );
    c.raices_proyectos = validas;
    let memorias: Vec<String> = memorias.into_iter().filter(|m| FUENTES.iter().any(|f| f.id == m)).collect();
    c.permiso = Some(Permiso { concedido: true, cuando: ahora, memorias });
    c.guardar(datos)?;
    Ok(c)
}

/// Concede el permiso: estas carpetas de proyectos y estas memorias de agentes. Lanza el indexado.
pub fn conceder(app: &App, carpetas: Vec<String>, memorias: Vec<String>) -> anyhow::Result<String> {
    let c = guardar_permiso(&app.datos, app.ahora(), carpetas, memorias)?;
    let memorias = c.permiso().memorias;
    // Indexar ya, en segundo plano.
    App::abrir()?.indexar_y_analizar_en_fondo();
    Ok(format!(
        "Permiso concedido. BrainHUD va a crear tu cerebro con {} carpeta(s) de proyectos y la memoria de: {}. Ahora indexa y analiza cada proyecto en segundo plano (unos minutos): de cada uno queda una memoria (de qué trata, arquitectura, archivos centrales, cómo probarlo). Mira el avance con `brainhud estado`; si tras un minuto sigue en 0, corre `brainhud indexar`.",
        c.raices_proyectos.len(),
        if memorias.is_empty() { "ningún agente (solo la de BrainHUD)".into() } else { memorias.join(", ") }
    ))
}

/// Quita el permiso y borra lo indexado (la memoria propia de BrainHUD queda en su carpeta).
pub fn revocar(app: &App) -> anyhow::Result<String> {
    let mut c = Config::cargar(&app.datos);
    c.permiso = Some(Permiso { concedido: false, cuando: app.ahora(), memorias: Vec::new() });
    c.guardar(&app.datos)?;
    app.almacen.vaciar().map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok("Permiso quitado: BrainHUD borró su índice y ya no lee tus proyectos ni memorias.".into())
}

pub fn estado(app: &App) -> Candidatos {
    candidatos(app.config.permiso.clone())
}

/// El estado y lo que se puede permitir, para mostrárselo a la persona.
pub fn texto(app: &App) -> String {
    let c = estado(app);
    let mut out = String::new();
    match &c.permiso {
        Some(p) if p.concedido => {
            let _ = writeln!(out, "Permiso: CONCEDIDO. Memorias que se leen: {}.", if p.memorias.is_empty() { "solo la de BrainHUD".into() } else { p.memorias.join(", ") });
            let _ = writeln!(out, "Carpetas de proyectos: {}", app.config.raices_proyectos.join(", "));
        }
        Some(_) => {
            let _ = writeln!(out, "Permiso: QUITADO. BrainHUD no lee nada de la persona.");
        }
        None => {
            let _ = writeln!(out, "Permiso: TODAVÍA NO SE PIDIÓ. BrainHUD está instalado pero no leyó nada de la persona.");
        }
    }
    let _ = writeln!(out, "\nCarpetas donde podría haber proyectos (se leen sus subcarpetas con código):");
    for (r, n) in &c.carpetas {
        let _ = writeln!(out, "  - {r}  ({n} carpetas)");
    }
    if c.carpetas.is_empty() {
        let _ = writeln!(out, "  (no encontré ninguna de las habituales; se pueden indicar a mano)");
    }
    let _ = writeln!(out, "\nMemorias de agentes encontradas en esta máquina:");
    for (id, nombre, n) in &c.memorias {
        let _ = writeln!(out, "  - {id}: {nombre} ({n} archivos)");
    }
    if c.memorias.is_empty() {
        let _ = writeln!(out, "  (ninguna)");
    }
    out
}

/// Asistente de la consola: pregunta y concede.
pub fn asistente(app: &App) -> anyhow::Result<()> {
    use std::io::{BufRead, Write};
    let c = estado(app);
    println!("BrainHUD crea un «cerebro» local con tus proyectos y la memoria de tus agentes de IA.");
    println!("Todo queda en esta máquina ({}); nada se sube a ningún lado.\n", app.datos.display());
    let stdin = std::io::stdin();
    let leer = |pregunta: &str| -> String {
        print!("{pregunta}");
        let _ = std::io::stdout().flush();
        let mut l = String::new();
        let _ = stdin.lock().read_line(&mut l);
        l.trim().to_string()
    };
    let mut carpetas = Vec::new();
    println!("Carpetas de proyectos:");
    for (r, n) in &c.carpetas {
        if leer(&format!("  ¿Leer {r} ({n} carpetas)? [s/N] ")).to_lowercase().starts_with('s') {
            carpetas.push(r.clone());
        }
    }
    let extra = leer("  ¿Otra carpeta? (ruta, o Enter para seguir) ");
    if !extra.is_empty() {
        carpetas.push(extra);
    }
    let mut memorias = Vec::new();
    if !c.memorias.is_empty() {
        println!("\nMemorias de agentes:");
        for (id, nombre, n) in &c.memorias {
            if leer(&format!("  ¿Leer la memoria de {nombre} ({n} archivos)? [s/N] ")).to_lowercase().starts_with('s') {
                memorias.push(id.clone());
            }
        }
    }
    if carpetas.is_empty() && memorias.is_empty() {
        println!("\nNo elegiste nada: BrainHUD queda sin permiso. Puedes volver con `brainhud iniciar`.");
        return Ok(());
    }
    println!("\n{}", conceder(app, carpetas, memorias)?);
    println!("Siguiente paso: conectar tus agentes con `brainhud instalar` (lista los que encontró).");
    Ok(())
}

/// La memoria universal: una nota en `<datos>/memory` que cualquier agente escribe y todos leen.
/// Mismo formato que la memoria de Claude Code (frontmatter `name`/`description`/`metadata.type`).
/// Si ya existe una con ese nombre, se le agrega una sección fechada en vez de pisarla.
pub fn recordar(app: &App, nombre: &str, descripcion: &str, cuerpo: &str, tipo: &str, proyecto: Option<&str>, agente: &str) -> anyhow::Result<String> {
    use brainhud_dominio::nota::Nota;
    use brainhud_dominio::puertos::{DocumentoCrudo, RepositorioNotas};
    let tipo = match tipo {
        "user" | "usuario" => "user",
        "feedback" | "regla" => "feedback",
        "reference" | "referencia" => "reference",
        _ => "project",
    };
    let slug: String = nombre
        .to_lowercase()
        .chars()
        .map(brainhud_dominio::texto::plegar)
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    anyhow::ensure!(!slug.is_empty(), "el nombre de la nota está vacío");
    let carpeta = brainhud_infraestructura::permiso::carpeta_memoria(&app.datos);
    std::fs::create_dir_all(&carpeta)?;
    let ruta = carpeta.join(format!("{slug}.md"));
    let hoy = brainhud_dominio::metricas::dia_utc(app.ahora());
    let una_linea = |s: &str| s.replace(['\n', '\r'], " ").replace('"', "'");
    let texto = if ruta.exists() {
        let viejo = std::fs::read_to_string(&ruta)?;
        format!("{}\n\n## {hoy} ({agente})\n\n{}\n", viejo.trim_end(), cuerpo.trim())
    } else {
        format!(
            "---\nname: {slug}\ndescription: \"{}\"\nmetadata:\n  type: {tipo}\n  agente: {}\n{}---\n\n{}\n",
            una_linea(descripcion),
            una_linea(agente),
            proyecto.map(|p| format!("  proyecto: {}\n", una_linea(p))).unwrap_or_default(),
            cuerpo.trim()
        )
    };
    brainhud_infraestructura::disco::escribir_atomico(&ruta, texto.as_bytes())?;
    // Índice de la memoria propia, una línea por nota.
    let indice = carpeta.join("MEMORY.md");
    let mut idx = std::fs::read_to_string(&indice).unwrap_or_else(|_| "# Memoria de BrainHUD (todos los agentes)\n\n".into());
    if !idx.contains(&format!("({slug}.md)")) {
        idx.push_str(&format!("- [{}]({slug}.md) — {}\n", una_linea(nombre), brainhud_dominio::texto::recortar(&una_linea(descripcion), 150)));
        brainhud_infraestructura::disco::escribir_atomico(&indice, idx.as_bytes())?;
    }
    // Se indexa ya, para que la próxima búsqueda de cualquier agente la vea.
    let r = brainhud_infraestructura::config::normalizar(&ruta);
    let doc = DocumentoCrudo { ruta: r.clone(), texto, modificada: app.ahora(), tipo: None, proyecto: None };
    let _ = app.almacen.guardar_nota(&Nota::desde_documento(&doc));
    Ok(format!("Guardado en la memoria universal: {r}"))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn conceder_solo_memorias_no_hereda_raices_de_fabrica() {
        let tmp = tempfile::tempdir().unwrap();
        let c = guardar_permiso(tmp.path(), 100, Vec::new(), vec!["claude".into()]).unwrap();
        assert!(
            c.raices_proyectos.is_empty(),
            "sin carpetas elegidas no debe indexar las de fábrica: {:?}",
            c.raices_proyectos
        );
        assert!(c.permiso().concedido);
        assert_eq!(c.permiso().memorias, vec!["claude"]);

        let recargada = Config::cargar(tmp.path());
        assert!(recargada.raices_proyectos.is_empty());
        assert_eq!(recargada.permiso().memorias, vec!["claude"]);
    }

    #[test]
    fn conceder_rechaza_si_ninguna_carpeta_existe() {
        let tmp = tempfile::tempdir().unwrap();
        let inexistente = tmp.path().join("no_existe").to_string_lossy().into_owned();
        let res = guardar_permiso(tmp.path(), 100, vec![inexistente], Vec::new());
        assert!(res.is_err());
        assert!(!Config::cargar(tmp.path()).permiso().concedido);
    }

    #[test]
    fn conceder_guarda_solo_carpetas_validas_elegidas() {
        let tmp = tempfile::tempdir().unwrap();
        let codigo = tmp.path().join("mi_codigo");
        std::fs::create_dir_all(&codigo).unwrap();
        let ruta = codigo.to_string_lossy().into_owned();
        let c = guardar_permiso(tmp.path(), 200, vec![ruta], vec!["codex".into(), "desconocida".into()]).unwrap();
        assert_eq!(c.raices_proyectos.len(), 1);
        assert!(c.raices_proyectos[0].ends_with("mi_codigo"));
        assert_eq!(c.permiso().memorias, vec!["codex"]);
    }
}
