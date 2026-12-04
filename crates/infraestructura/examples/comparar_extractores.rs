//! Compara el extractor por regex con el de tree-sitter sobre los archivos indexados.
//! Uso: cargo run --release -p brainhud-infraestructura --example comparar_extractores [lenguaje] [ejemplos]
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use brainhud_dominio::puertos::ExtractorSimbolos;
use brainhud_dominio::simbolo::{Lenguaje, Simbolo};
use brainhud_infraestructura::arbol::ExtractorArbol;
use brainhud_infraestructura::extractores::ExtractorRegex;

#[derive(Default)]
struct Cuenta { archivos: usize, regex: usize, arbol: usize, solo_regex: usize, solo_arbol: usize, fin_distinto: usize, t_regex: Duration, t_arbol: Duration }

fn clave(s: &Simbolo) -> (String, u32) { (s.nombre.clone(), s.linea) }
fn esta(v: &[Simbolo], s: &Simbolo) -> Option<usize> {
    v.iter().position(|x| x.nombre == s.nombre && (x.linea as i64 - s.linea as i64).abs() <= 3)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let solo = args.get(1).cloned();
    let ejemplos: usize = args.get(2).and_then(|x| x.parse().ok()).unwrap_or(0);
    let db = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap()).join(".brainhud/brainhud.db");
    let con = rusqlite::Connection::open(db).unwrap();
    let mut st = con.prepare("SELECT ruta, lenguaje FROM archivos ORDER BY ruta").unwrap();
    let filas: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect();
    let (rx, ar) = (ExtractorRegex::new(), ExtractorArbol::new());
    let mut por: BTreeMap<String, Cuenta> = BTreeMap::new();
    let mut muestras: Vec<String> = Vec::new();
    for (ruta, leng) in filas {
        if solo.as_ref().is_some_and(|s| s != &leng) { continue; }
        let Some(l) = Lenguaje::desde_texto(&leng) else { continue };
        let Ok(t) = std::fs::read_to_string(&ruta) else { continue };
        let c = por.entry(leng.clone()).or_default();
        c.archivos += 1;
        let i = Instant::now(); let a = rx.extraer(l, &t); c.t_regex += i.elapsed();
        let i = Instant::now(); let b = ar.extraer(l, &t); c.t_arbol += i.elapsed();
        c.regex += a.len(); c.arbol += b.len();
        for s in &a { if esta(&b, s).is_none() { c.solo_regex += 1; if muestras.len() < ejemplos * 2 && muestras.iter().filter(|m| m.starts_with("REGEX")).count() < ejemplos { muestras.push(format!("REGEX {ruta}:{} {} [{}] {}", s.linea, s.nombre, s.tipo.como_texto(), s.firma)); } } }
        for s in &b {
            match esta(&a, s) {
                None => { c.solo_arbol += 1; if muestras.iter().filter(|m| m.starts_with("ARBOL")).count() < ejemplos { muestras.push(format!("ARBOL {ruta}:{} {} [{}] {}", s.linea, s.nombre, s.tipo.como_texto(), s.firma)); } }
                Some(j) => if a[j].linea_fin != s.linea_fin { c.fin_distinto += 1 },
            }
        }
        let _ = clave;
    }
    println!("{:<11} {:>6} {:>8} {:>8} {:>10} {:>10} {:>9} {:>9} {:>9}", "lenguaje", "archs", "regex", "árbol", "solo_regex", "solo_árbol", "fin_dist", "ms_regex", "ms_árbol");
    for (l, c) in &por {
        println!("{:<11} {:>6} {:>8} {:>8} {:>10} {:>10} {:>9} {:>9} {:>9}", l, c.archivos, c.regex, c.arbol, c.solo_regex, c.solo_arbol, c.fin_distinto, c.t_regex.as_millis(), c.t_arbol.as_millis());
    }
    // Las rutas, relativas a la carpeta personal (más cortas de leer).
    let casa = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default().replace('\\', "/");
    for m in muestras { println!("{}", brainhud_dominio::texto::recortar(&m.replace(&format!("{casa}/"), "~/"), 190)); }
}
