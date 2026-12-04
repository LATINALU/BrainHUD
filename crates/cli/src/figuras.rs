//! Figuras de anatomy: las páginas HTML interactivas que hace la skill `anatomy` y que el HUD muestra como
//! hologramas a un lado del cerebro.
//!
//! Se reconocen por las variables CSS del kit (`--anatomy-page`). Se anotan en `<datos>/figuras.json` cuando
//! un agente escribe una (Write/Edit de un `.html`) o corre el build de una (`node …/build.mjs`, que la escribe
//! al lado del script). También cuentan las de `<datos>/figuras/` y los ejemplos que trae la skill.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use brainhud_infraestructura::config::normalizar;

/// Lo que marca una página hecha con el kit de anatomy.
const MARCA: &str = "--anatomy-page";
/// Una figura más grande que esto no se sirve (las del kit pesan de 100 KB a 2 MB).
pub const TOPE: u64 = 24 * 1024 * 1024;
/// Cuántas figuras recordar.
const MAX: usize = 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Figura {
    pub ruta: String,
    pub titulo: String,
    pub cuando: i64,
    /// Un ejemplo que trae la skill (no una figura del usuario).
    #[serde(default)]
    pub ejemplo: bool,
}

pub fn es_figura(texto: &str) -> bool {
    texto.contains(MARCA)
}

/// El `<title>` de la página, o el nombre del archivo.
pub fn titulo(texto: &str, ruta: &str) -> String {
    let t = texto
        .find("<title>")
        .and_then(|i| texto[i + 7..].find("</title>").map(|f| texto[i + 7..i + 7 + f].trim().to_string()))
        .filter(|t| !t.is_empty());
    t.unwrap_or_else(|| ruta.rsplit('/').next().unwrap_or(ruta).trim_end_matches(".html").replace(['-', '_'], " "))
}

fn archivo(datos: &Path) -> PathBuf {
    datos.join("figuras.json")
}

fn leer(datos: &Path) -> Vec<Figura> {
    fs::read_to_string(archivo(datos)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Si `ruta` es una figura de anatomy, la anota (o la sube al principio). Devuelve si lo era.
pub fn anotar(datos: &Path, ruta: &Path, ahora: i64) -> bool {
    let es_html = ruta.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
    if !es_html || fs::metadata(ruta).map(|m| m.len() > TOPE).unwrap_or(true) {
        return false;
    }
    let Ok(texto) = fs::read_to_string(ruta) else { return false };
    if !es_figura(&texto) {
        return false;
    }
    let r = normalizar(ruta);
    let mut lista = leer(datos);
    lista.retain(|f| f.ruta != r);
    lista.insert(0, Figura { titulo: titulo(&texto, &r), ruta: r, cuando: ahora, ejemplo: false });
    lista.truncate(MAX);
    let _ = fs::write(archivo(datos), serde_json::to_string(&lista).unwrap_or_default());
    true
}

/// Un comando de terminal que corrió un build de anatomy: anota las páginas que dejó (modificadas hace
/// menos de 3 minutos) en la carpeta de cada script `.mjs` que nombra. Devuelve cuántas anotó.
pub fn anotar_de_comando(datos: &Path, comando: &str, cwd: Option<&str>, ahora: i64) -> usize {
    if !comando.contains("node") || !comando.contains(".mjs") {
        return 0;
    }
    let mut n = 0;
    for palabra in comando.split_whitespace() {
        let p = palabra.trim_matches(|c| c == '"' || c == '\'');
        if !p.ends_with(".mjs") {
            continue;
        }
        let script = match cwd {
            Some(c) if Path::new(p).is_relative() => Path::new(c).join(p),
            _ => PathBuf::from(p),
        };
        let Some(carpeta) = script.parent() else { continue };
        let Ok(entradas) = fs::read_dir(carpeta) else { continue };
        for e in entradas.flatten() {
            let f = e.path();
            let reciente = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|d| d.as_secs() < 180);
            if reciente && anotar(datos, &f, ahora) {
                n += 1;
            }
        }
    }
    n
}

/// Las figuras para el HUD: las anotadas que siguen existiendo, las de `<datos>/figuras/` y los ejemplos de
/// la skill (`skills/anatomy/examples/*/*.html`), las del usuario primero y las más nuevas arriba.
pub fn listar(datos: &Path, skills: Option<&Path>) -> Vec<Figura> {
    let mut lista: Vec<Figura> = leer(datos).into_iter().filter(|f| Path::new(&f.ruta).is_file()).collect();
    let mut sumar = |p: PathBuf, ejemplo: bool| {
        let r = normalizar(&p);
        if lista.iter().any(|f| f.ruta == r) {
            return;
        }
        let cuando = fs::metadata(&p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if let Ok(t) = fs::read_to_string(&p) {
            if es_figura(&t) {
                lista.push(Figura { titulo: titulo(&t, &r), ruta: r, cuando, ejemplo });
            }
        }
    };
    if let Ok(es) = fs::read_dir(datos.join("figuras")) {
        for e in es.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "html") {
                sumar(p, false);
            }
        }
    }
    if let Some(s) = skills {
        if let Ok(es) = fs::read_dir(s.join("anatomy").join("examples")) {
            for e in es.flatten() {
                if let Ok(hs) = fs::read_dir(e.path()) {
                    for h in hs.flatten() {
                        let p = h.path();
                        let nombre = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        if nombre.ends_with(".html") && !nombre.contains("-light") && !nombre.contains("verify") {
                            sumar(p, true);
                        }
                    }
                }
            }
        }
    }
    lista.sort_by_key(|f| (f.ejemplo, std::cmp::Reverse(f.cuando)));
    lista
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_anota_y_lista() {
        let tmp = std::env::temp_dir().join(format!("brainhud-figuras-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("obra")).unwrap();
        let fig = tmp.join("obra").join("limitador.html");
        fs::write(&fig, "<!doctype html><title>Limitador de tokens</title><style>.iso{--anatomy-page:#0b0b0b}</style>").unwrap();
        fs::write(tmp.join("obra").join("otra.html"), "<html>nada</html>").unwrap();
        assert!(!anotar(&tmp, &tmp.join("obra").join("otra.html"), 1));
        // Un build por terminal deja la página al lado del script.
        assert_eq!(anotar_de_comando(&tmp, "node obra/build.mjs --light", Some(&normalizar(&tmp)), 5), 1);
        let l = listar(&tmp, None);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].titulo, "Limitador de tokens");
        assert!(!l[0].ejemplo);
        // Si se borra, ya no aparece.
        fs::remove_file(&fig).unwrap();
        assert!(listar(&tmp, None).is_empty());
        assert_eq!(anotar_de_comando(&tmp, "cargo test", None, 6), 0);
        let _ = fs::remove_dir_all(&tmp);
    }
}
