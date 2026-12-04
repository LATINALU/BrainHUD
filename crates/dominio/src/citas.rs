//! Lo que una nota cita del código y de git: hashes de commits y anclas `archivo:línea`.
//! El médico las compara con los repositorios reales para encontrar las que quedaron viejas.

/// Un `archivo[:desde[-hasta]]` citado en una nota, con el símbolo que nombra cerca (si hay).
#[derive(Debug, Clone, PartialEq)]
pub struct Ancla {
    /// Línea de la nota (desde 1).
    pub linea_nota: u32,
    /// Ruta tal como se escribió, con `/`.
    pub ruta: String,
    pub desde: Option<u32>,
    pub hasta: Option<u32>,
    /// Identificador entre comillas invertidas en la misma línea de la nota (`guardar_partida`).
    pub nombre: Option<String>,
}

const EXT_CODIGO: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "dart", "gd", "py", "cs", "go", "java", "kt", "kts", "c", "h", "cc", "cpp", "hpp",
    "lua", "vue", "svelte", "swift", "rb", "php", "sql", "toml", "json", "yaml", "yml", "gdshader", "glsl", "wgsl", "sh", "ps1",
];

fn separadores(c: char) -> bool {
    c.is_whitespace() || matches!(c, '`' | '(' | ')' | '[' | ']' | ',' | ';' | '"' | '\'' | '«' | '»' | '<' | '>' | '|')
}

/// Si la ruta citada es en realidad una lista (`cartas.gd/almas.gd`) o un ejemplo (`/ruta/a/…`).
pub fn es_ruta_dudosa(ruta: &str) -> bool {
    let partes: Vec<&str> = ruta.split('/').filter(|p| !p.is_empty()).collect();
    let carpeta_con_ext = partes
        .iter()
        .rev()
        .skip(1)
        .any(|p| p.rsplit_once('.').is_some_and(|(b, e)| !b.is_empty() && EXT_CODIGO.contains(&e.to_ascii_lowercase().as_str())));
    let l = ruta.to_lowercase();
    // Comodines, atajos, variables, imports de paquetes y carpetas ocultas o de compilación.
    let raro = ruta.contains(['*', '…', '+', '$', '{', '<', '?']) || l.starts_with("package:") || l.contains("node_modules");
    let oculta = partes.iter().any(|p| p.starts_with('.') && *p != "." && *p != "..");
    let libreria = ["three.js", "node.js", "vue.js", "next.js", "p5.js", "d3.js", "chart.js", "socket.io", "pixi.js", "babylon.js"]
        .iter()
        .any(|x| l.ends_with(x));
    carpeta_con_ext || raro || oculta || libreria || l.starts_with("/ruta") || l.starts_with("/path") || l.contains("/to/") || l.starts_with("~/")
}

/// Si `rel` (como se citó) puede ser `ruta` (la real): mismo archivo y las carpetas citadas aparecen
/// en orden en la real (`aplicacion/grafo.rs` ↔ `crates/aplicacion/src/grafo.rs`).
pub fn calza(rel: &str, ruta: &str) -> bool {
    let a: Vec<String> = rel.split('/').filter(|p| !p.is_empty() && *p != ".").map(|p| p.to_lowercase()).collect();
    let b: Vec<String> = ruta.split('/').map(|p| p.to_lowercase()).collect();
    if a.is_empty() || a.last() != b.last() {
        return false;
    }
    let mut j = 0;
    for p in &b[..b.len() - 1] {
        if j < a.len() - 1 && *p == a[j] {
            j += 1;
        }
    }
    j == a.len() - 1
}

/// Extensiones que el índice de código conoce (de lo demás no se puede afirmar que falte).
pub fn es_codigo_indexable(ruta: &str) -> bool {
    ruta.rsplit_once('.').is_some_and(|(_, e)| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "dart" | "gd" | "py" | "cs" | "go" | "java" | "kt" | "c" | "h" | "cc" | "cpp" | "hpp" | "lua"
        )
    })
}

/// Anclas a código citadas en una nota, línea por línea.
pub fn anclas(texto: &str) -> Vec<Ancla> {
    let mut out = Vec::new();
    for (i, linea) in texto.lines().enumerate() {
        // Los nombres entre `comillas` de la línea, para saber de qué símbolo habla el ancla.
        let nombres: Vec<&str> = linea
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|n| !n.is_empty() && n.len() <= 60 && n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':'))
            .collect();
        for trozo in linea.split(separadores) {
            let t = trozo.trim_end_matches(['.', ':', '!', '?']);
            if t.len() < 4 || t.contains("://") {
                continue;
            }
            let (ruta, rango) = match t.rsplit_once(':') {
                Some((r, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '-') => (r, Some(n)),
                _ => (t, None),
            };
            let Some((base, ext)) = ruta.rsplit_once('.') else { continue };
            if base.is_empty() || !EXT_CODIGO.contains(&ext.to_ascii_lowercase().as_str()) {
                continue;
            }
            // Una ruta (con carpeta) o un nombre de archivo con línea; `config.json` suelto no es ancla.
            if !(ruta.contains('/') || ruta.contains('\\') || rango.is_some()) {
                continue;
            }
            let (desde, hasta) = match rango {
                Some(r) => {
                    let mut p = r.splitn(2, '-');
                    let d = p.next().and_then(|x| x.parse().ok());
                    let h = p.next().and_then(|x| x.parse().ok()).or(d);
                    (d, h)
                }
                None => (None, None),
            };
            let archivo = ruta.rsplit(['/', '\\']).next().unwrap_or(ruta);
            // El nombre que no es el propio archivo.
            let nombre = nombres
                .iter()
                .map(|n| n.rsplit("::").next().unwrap_or(n))
                .find(|n| !archivo.starts_with(*n) && n.chars().any(|c| c.is_alphabetic()))
                .map(str::to_string);
            out.push(Ancla { linea_nota: i as u32 + 1, ruta: ruta.replace('\\', "/"), desde, hasta, nombre });
        }
    }
    out
}

/// Hashes de commits citados: 7 a 10 caracteres hexadecimales (el corto de git) o 40 (el completo),
/// con al menos una letra y un dígito, sueltos (no dentro de otra palabra, ni colores `#22d3ee`, ni
/// `0x1f`). Las líneas que hablan de excepciones o direcciones (`0x…`) no cuentan.
pub fn hashes(texto: &str) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    for (i, linea) in texto.lines().enumerate() {
        let l = linea.to_lowercase();
        if l.contains("0x") || l.contains("excep") || l.contains("exception") {
            continue;
        }
        let cs: Vec<char> = linea.chars().collect();
        let mut j = 0;
        while j < cs.len() {
            if !cs[j].is_ascii_alphanumeric() {
                j += 1;
                continue;
            }
            let ini = j;
            while j < cs.len() && (cs[j].is_ascii_alphanumeric() || cs[j] == '_') {
                j += 1;
            }
            let palabra: String = cs[ini..j].iter().collect();
            let previo = if ini > 0 { cs[ini - 1] } else { ' ' };
            let hex = palabra.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
            let mezcla = palabra.chars().any(|c| c.is_ascii_digit()) && palabra.chars().any(|c| c.is_ascii_alphabetic());
            let largo = (7..=10).contains(&palabra.len()) || palabra.len() == 40;
            let suelto = previo != '#' && previo != '-' && previo != '.' && !palabra.starts_with("0x");
            if hex && mezcla && largo && suelto && !out.iter().any(|(_, h)| *h == palabra) {
                out.push((i as u32 + 1, palabra));
            }
        }
    }
    out
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn encuentra_anclas_con_su_simbolo() {
        let t = "El guardado está en `guardar_partida` (scripts/guardado.gd:12-30).\nVer config.json y `Combate` en juego/combate.gd.\nhttps://x.com/a/b.rs no cuenta";
        let a = anclas(t);
        assert_eq!(a.len(), 2, "{a:?}");
        assert_eq!((a[0].ruta.as_str(), a[0].desde, a[0].hasta), ("scripts/guardado.gd", Some(12), Some(30)));
        assert_eq!(a[0].nombre.as_deref(), Some("guardar_partida"));
        assert_eq!((a[1].ruta.as_str(), a[1].desde, a[1].linea_nota), ("juego/combate.gd", None, 2));
        assert_eq!(a[1].nombre.as_deref(), Some("Combate"));
    }

    #[test]
    fn rutas_dudosas_y_calce() {
        assert!(es_ruta_dudosa("cartas.gd/almas.gd"));
        assert!(es_ruta_dudosa("/ruta/a/MiProyecto/mcp/servidor.ts"));
        for r in ["test/**/*.test.ts", "python/…/datos.py", "a/extraer.py+armar.py", "${CLAUDE_PLUGIN_ROOT}/hook.py", "package:flutter/material.dart", ".next/standalone/server.js", "Canvas/WebGL/Three.js"] {
            assert!(es_ruta_dudosa(r), "{r}");
        }
        assert!(!es_ruta_dudosa("crates/cli/src/main.rs"));
        assert!(calza("aplicacion/grafo.rs", "C:/x/BrainHUD/crates/aplicacion/src/grafo.rs"));
        assert!(calza("domain/entities/logros.dart", "C:/g/lib/src/domain/entities/logros.dart"));
        assert!(!calza("dominio/grafo.rs", "C:/x/crates/aplicacion/src/grafo.rs"));
    }

    #[test]
    fn encuentra_hashes_sin_ruido() {
        let t = "commit local 4166be0 y (e17c112); color #22d3ee; año 2026; decade; abcdef12345678901234567890abcdef12345678\nrama-a1b2c3d4; migración a1f0c3d2e4b5\ncrash 0xC00000FD (c00000fd)";
        let h: Vec<String> = hashes(t).into_iter().map(|x| x.1).collect();
        assert_eq!(h, vec!["4166be0", "e17c112", "abcdef12345678901234567890abcdef12345678"]);
    }
}
