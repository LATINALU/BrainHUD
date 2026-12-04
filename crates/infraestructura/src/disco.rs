//! Escritura segura en disco: atómica (archivo temporal + renombrar) y con respaldo opcional.
//!
//! Un corte a mitad de escritura nunca deja un archivo a medias: o queda el viejo o queda el nuevo.
//! Lo usan el estado de los hooks, la configuración y el instalador (que toca configs ajenas).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Escribe `contenido` en `ruta` de forma atómica (crea las carpetas que falten).
pub fn escribir_atomico(ruta: &Path, contenido: &[u8]) -> io::Result<()> {
    if let Some(padre) = ruta.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(padre)?;
    }
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "archivo".into());
    // Temporal en la misma carpeta (renombrar entre discos no es atómico), único por proceso.
    let temporal = ruta.with_file_name(format!(".{nombre}.{}.tmp", std::process::id()));
    let resultado = (|| {
        let mut f = fs::File::create(&temporal)?;
        f.write_all(contenido)?;
        f.sync_all()?;
        drop(f);
        // En Windows `rename` reemplaza el destino (MoveFileEx con REPLACE_EXISTING).
        fs::rename(&temporal, ruta)
    })();
    if resultado.is_err() {
        let _ = fs::remove_file(&temporal);
    }
    resultado
}

/// Copia `ruta` a `<ruta>.brainhud-respaldo-<segundos>` si existe. Devuelve la copia.
pub fn respaldar(ruta: &Path, ahora: i64) -> io::Result<Option<PathBuf>> {
    if !ruta.is_file() {
        return Ok(None);
    }
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let copia = ruta.with_file_name(format!("{nombre}.brainhud-respaldo-{ahora}"));
    fs::copy(ruta, &copia)?;
    Ok(Some(copia))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn carpeta(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("brainhud-disco-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn escribe_reemplaza_y_no_deja_temporales() {
        let d = carpeta("atomico");
        let r = d.join("sub/estado.json");
        escribir_atomico(&r, b"uno").unwrap();
        escribir_atomico(&r, b"dos").unwrap();
        assert_eq!(fs::read_to_string(&r).unwrap(), "dos");
        let sobras: Vec<_> = fs::read_dir(r.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name() != "estado.json").collect();
        assert!(sobras.is_empty(), "{sobras:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn respalda_solo_lo_que_existe() {
        let d = carpeta("respaldo");
        let r = d.join("config.json");
        assert_eq!(respaldar(&r, 7).unwrap(), None);
        escribir_atomico(&r, b"{}").unwrap();
        let c = respaldar(&r, 7).unwrap().unwrap();
        assert!(c.ends_with("config.json.brainhud-respaldo-7"));
        assert_eq!(fs::read_to_string(c).unwrap(), "{}");
        let _ = fs::remove_dir_all(&d);
    }
}
