//! `brainhud respaldo crear | lista | verificar <carpeta> | restaurar <carpeta> | podar`.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};
use brainhud_dominio::respaldo::{Motivo, Rotacion};
use brainhud_infraestructura::respaldo::{self, Respaldo};

/// Opciones de la orden.
pub struct Pedido<'a> {
    pub accion: &'a str,
    pub objetivo: Option<&'a str>,
    /// Carpeta donde están (o van) los respaldos; por defecto `<datos>/respaldos`.
    pub a: Option<&'a Path>,
    pub con_indice: bool,
}

pub fn ejecutar(datos: &Path, ahora: i64, p: Pedido<'_>) -> Result<String> {
    let raiz = p.a.map(Path::to_path_buf).unwrap_or_else(|| respaldo::carpeta_por_defecto(datos));
    match p.accion {
        "crear" => {
            let r = respaldo::crear(datos, &raiz, Motivo::Manual, p.con_indice, ahora)?;
            Ok(format!("Respaldo hecho en {}\n{}", r.carpeta.display(), resumen(&r)))
        }
        "lista" | "listar" => Ok(lista(&raiz)),
        "verificar" => {
            let carpeta = elegir(&raiz, p.objetivo)?;
            let informe = respaldo::verificar(&carpeta)?;
            if informe.problemas.is_empty() {
                Ok(format!("Sano: {} ({} archivos comprobados con SHA-256)", carpeta.display(), informe.manifiesto.archivos.len()))
            } else {
                let lista: Vec<String> = informe.problemas.iter().map(|x| format!("  - {x}")).collect();
                bail!("{} tiene problemas:\n{}", carpeta.display(), lista.join("\n"))
            }
        }
        "restaurar" => {
            let Some(objetivo) = p.objetivo else {
                bail!("¿cuál? `brainhud respaldo restaurar <nombre o carpeta>` (ver `brainhud respaldo lista`)")
            };
            let carpeta = elegir(&raiz, Some(objetivo))?;
            let hecho = respaldo::restaurar(&carpeta, datos, ahora)?;
            let filas: Vec<String> = hecho.filas.iter().map(|(t, n)| format!("{t} {n}")).collect();
            Ok(format!(
                "Restaurado {}: {} archivos{}.\nLo de antes quedó en {} (para deshacer).\nEl índice no se toca: si hace falta, `brainhud indexar`.",
                carpeta.display(),
                hecho.archivos,
                if filas.is_empty() { String::new() } else { format!("; aprendido: {}", filas.join(", ")) },
                hecho.previo.carpeta.display()
            ))
        }
        "podar" => {
            let borrados = respaldo::podar(&raiz, Rotacion::default(), ahora)?;
            Ok(if borrados.is_empty() {
                "Nada que podar (los manuales nunca se podan).".into()
            } else {
                format!("Podados {} respaldos automáticos:\n  {}", borrados.len(), borrados.join("\n  "))
            })
        }
        otra => Err(anyhow!("acción desconocida «{otra}»: crear [--con-indice] | lista | verificar [nombre] | restaurar <nombre> | podar")),
    }
}

/// Un nombre de la lista, una carpeta, o (sin nada) el más reciente.
fn elegir(raiz: &Path, objetivo: Option<&str>) -> Result<PathBuf> {
    match objetivo {
        Some(o) if Path::new(o).is_dir() => Ok(PathBuf::from(o)),
        Some(o) if raiz.join(o).is_dir() => Ok(raiz.join(o)),
        Some(o) => bail!("no encuentro el respaldo «{o}» (ni como carpeta ni en {})", raiz.display()),
        None => respaldo::listar(raiz)
            .into_iter()
            .next()
            .map(|r| r.carpeta)
            .ok_or_else(|| anyhow!("no hay respaldos en {}", raiz.display())),
    }
}

fn lista(raiz: &Path) -> String {
    let todos = respaldo::listar(raiz);
    if todos.is_empty() {
        return format!("No hay respaldos en {}. Haz uno con `brainhud respaldo crear`.", raiz.display());
    }
    let filas: Vec<String> = todos
        .iter()
        .map(|r| {
            let nombre = r.carpeta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            format!("  {nombre}  ·  {}", resumen(r))
        })
        .collect();
    format!("Respaldos en {}:\n{}", raiz.display(), filas.join("\n"))
}

fn resumen(r: &Respaldo) -> String {
    let m = &r.manifiesto;
    let bytes: u64 = m.archivos.iter().map(|e| e.bytes).sum();
    let conteos: Vec<String> = m.conteos.iter().filter(|(_, n)| **n > 0).map(|(k, n)| format!("{k} {n}")).collect();
    format!(
        "{} · v{} · esquema {} · {} archivos, {:.1} MB{}{}",
        m.motivo.etiqueta(),
        m.version_brainhud,
        m.esquema,
        m.archivos.len(),
        bytes as f64 / 1_048_576.0,
        if m.con_indice { " · con índice" } else { "" },
        if conteos.is_empty() { String::new() } else { format!(" · {}", conteos.join(", ")) }
    )
}
