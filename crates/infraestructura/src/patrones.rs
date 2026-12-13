//! Arquitecturas en disco: las propias de la persona (`<datos>/arquitecturas/*.json`) y la carpeta
//! del proyecto donde se aplica una.

use std::path::{Component, Path, PathBuf};

use brainhud_aplicacion::patrones::{Obra, Repertorio};

/// Las arquitecturas propias, una por archivo JSON.
pub struct RepertorioDisco {
    carpeta: PathBuf,
}

impl RepertorioDisco {
    /// `datos` es la carpeta de datos de BrainHUD (`~/.brainhud`).
    pub fn en(datos: &Path) -> Self {
        Self { carpeta: datos.join("arquitecturas") }
    }
}

impl Repertorio for RepertorioDisco {
    fn propias(&self) -> Vec<(String, String)> {
        let Ok(entradas) = std::fs::read_dir(&self.carpeta) else { return Vec::new() };
        let mut v: Vec<(String, String)> = entradas
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
            .map(|p| {
                let texto = std::fs::read_to_string(&p).unwrap_or_else(|e| format!("«no se pudo leer: {e}»"));
                (p.display().to_string(), texto)
            })
            .collect();
        v.sort();
        v
    }

    fn guardar(&self, id: &str, json: &str) -> Result<String, String> {
        // El id ya viene validado (minúsculas, números y guiones): no puede salirse de la carpeta.
        let ruta = self.carpeta.join(format!("{id}.json"));
        std::fs::create_dir_all(&self.carpeta).map_err(|e| format!("{}: {e}", self.carpeta.display()))?;
        crate::disco::escribir_atomico(&ruta, json.as_bytes()).map_err(|e| format!("{}: {e}", ruta.display()))?;
        Ok(ruta.display().to_string())
    }
}

/// La carpeta de un proyecto. Solo toca rutas dentro de su raíz.
pub struct ObraDisco {
    raiz: PathBuf,
}

impl ObraDisco {
    pub fn en(raiz: impl Into<PathBuf>) -> Self {
        Self { raiz: raiz.into() }
    }

    fn ruta(&self, rel: &str) -> Result<PathBuf, String> {
        let r = Path::new(rel);
        let dentro = r.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        if !dentro {
            return Err(format!("«{rel}» se sale de la carpeta del proyecto"));
        }
        Ok(self.raiz.join(r))
    }
}

impl Obra for ObraDisco {
    fn existe(&self, rel: &str) -> bool {
        self.ruta(rel).is_ok_and(|p| p.exists())
    }

    fn crear_carpeta(&self, rel: &str) -> Result<(), String> {
        let p = self.ruta(rel)?;
        std::fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))
    }

    fn escribir(&self, rel: &str, contenido: &str) -> Result<(), String> {
        let p = self.ruta(rel)?;
        if let Some(padre) = p.parent() {
            std::fs::create_dir_all(padre).map_err(|e| format!("{}: {e}", padre.display()))?;
        }
        escribir_sin_pisar(&p, contenido.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))
    }
}

/// Escribe `destino` solo si no existe, de forma atómica: el contenido va a un temporal y se publica
/// con un enlace duro, que falla si el destino ya existe (aunque otro proceso lo haya creado justo
/// antes). Así `aplicar` nunca pisa un archivo, ni siquiera en una carrera.
fn escribir_sin_pisar(destino: &Path, contenido: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let nombre = destino.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temporal = destino.with_file_name(format!(".{nombre}.{}.tmp", std::process::id()));
    {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporal)?;
        f.write_all(contenido)?;
        f.sync_all()?;
    }
    let publicado = std::fs::hard_link(&temporal, destino);
    let _ = std::fs::remove_file(&temporal);
    match publicado {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
            // Sistemas de archivos sin enlaces duros: `create_new` tampoco pisa nunca.
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(destino)?;
            f.write_all(contenido)?;
            f.sync_all()
        }
        otro => otro,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn temporal(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("brainhud-patrones-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn guarda_y_vuelve_a_leer_las_propias() {
        let d = temporal("repertorio");
        let r = RepertorioDisco::en(&d);
        assert!(r.propias().is_empty());
        r.guardar("mia", "{}").unwrap();
        let v = r.propias();
        assert_eq!(v.len(), 1);
        assert!(v[0].0.ends_with("mia.json") && v[0].1 == "{}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn la_obra_no_sale_de_la_raiz() {
        let d = temporal("obra");
        let o = ObraDisco::en(&d);
        o.crear_carpeta("src/core").unwrap();
        o.escribir(".brainhud/arquitectura.json", "{}").unwrap();
        assert!(o.existe("src/core") && o.existe(".brainhud/arquitectura.json"));
        assert!(o.escribir("../fuera.txt", "x").is_err());
        assert!(o.crear_carpeta("/abs").is_err());
        assert!(!o.existe("../"));
        // Nunca pisa: si el archivo ya existe, escribir falla y el contenido queda igual.
        assert!(o.escribir(".brainhud/arquitectura.json", "otro").is_err());
        assert_eq!(std::fs::read_to_string(d.join(".brainhud/arquitectura.json")).unwrap(), "{}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
