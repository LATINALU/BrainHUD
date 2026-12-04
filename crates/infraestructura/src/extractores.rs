//! Extractores de símbolos por expresiones regulares, uno por lenguaje.
//!
//! No es un parser: lee línea por línea las declaraciones típicas (funciones,
//! clases, structs…), toma el comentario de documentación de arriba y estima
//! dónde termina cada una (por llaves o por sangría). Alcanza para encontrar
//! código y decir `archivo:línea`; para leerlo, Claude abre el archivo.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use brainhud_dominio::puertos::ExtractorSimbolos;
use brainhud_dominio::simbolo::{Lenguaje, Simbolo, TipoSimbolo};
use brainhud_dominio::texto::recortar;

struct Regla {
    re: Regex,
    tipo: TipoSimbolo,
    /// Solo cuenta si cae dentro de una clase/struct/impl (métodos sin palabra clave).
    solo_dentro: bool,
    /// Bloque contenedor que no se guarda como símbolo (`impl X`).
    solo_contenedor: bool,
}

fn r(patron: &str, tipo: TipoSimbolo) -> Regla {
    Regla { re: Regex::new(patron).expect(patron), tipo, solo_dentro: false, solo_contenedor: false }
}
fn metodo(patron: &str) -> Regla {
    Regla { solo_dentro: true, ..r(patron, TipoSimbolo::Funcion) }
}
fn contenedor(patron: &str) -> Regla {
    Regla { solo_contenedor: true, ..r(patron, TipoSimbolo::Clase) }
}

/// Tipo según la palabra clave capturada en el grupo `k`.
fn tipo_por_palabra(k: &str) -> Option<TipoSimbolo> {
    Some(match k {
        "class" | "object" | "record" => TipoSimbolo::Clase,
        "struct" => TipoSimbolo::Estructura,
        "interface" => TipoSimbolo::Interfaz,
        "enum" => TipoSimbolo::Enumeracion,
        "trait" => TipoSimbolo::Rasgo,
        _ => return None,
    })
}

const PALABRAS_RESERVADAS: &[&str] = &[
    "if", "for", "while", "switch", "catch", "return", "else", "do", "try", "new", "delete", "sizeof", "typeof",
    "super", "this", "function", "using", "lock", "foreach", "when", "match", "print", "assert", "throw", "await",
    "yield", "case", "default", "elif", "with", "constructor", "operator", "fixed", "checked", "unchecked",
];

fn reglas(l: Lenguaje) -> &'static [Regla] {
    static TABLA: OnceLock<HashMap<Lenguaje, Vec<Regla>>> = OnceLock::new();
    let t = TABLA.get_or_init(|| {
        use TipoSimbolo::*;
        let mut m: HashMap<Lenguaje, Vec<Regla>> = HashMap::new();
        let vis = r"(?:pub(?:\s*\([^)]*\))?\s+)?";
        m.insert(
            Lenguaje::Rust,
            vec![
                r(&format!(r#"^\s*{vis}(?:default\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+"[^"]*"\s+)?fn\s+(?P<n>[A-Za-z_]\w*)"#), Funcion),
                r(&format!(r"^\s*{vis}struct\s+(?P<n>[A-Za-z_]\w*)"), Estructura),
                r(&format!(r"^\s*{vis}enum\s+(?P<n>[A-Za-z_]\w*)"), Enumeracion),
                r(&format!(r"^\s*{vis}(?:unsafe\s+)?trait\s+(?P<n>[A-Za-z_]\w*)"), Rasgo),
                r(&format!(r"^\s*{vis}type\s+(?P<n>[A-Za-z_]\w*)"), Tipo),
                r(&format!(r"^\s*{vis}mod\s+(?P<n>[A-Za-z_]\w*)\s*\{{"), Modulo),
                r(r"^\s*macro_rules!\s*(?P<n>[A-Za-z_]\w*)", Funcion),
                r(&format!(r"^\s*{vis}(?:const|static)\s+(?:mut\s+)?(?P<n>[A-Z_][A-Z0-9_]+)\s*:"), Constante),
                contenedor(r"^\s*(?:unsafe\s+)?impl\b(?:\s*<.*?>)?\s+(?:.*?\s+for\s+)?&?(?:dyn\s+)?(?P<n>[A-Za-z_]\w*)"),
            ],
        );
        let ts = vec![
            r(r"^\s*(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:async\s+)?function\s*\*?\s*(?P<n>[A-Za-z_$][\w$]*)", Funcion),
            r(r"^\s*(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?class\s+(?P<n>[A-Za-z_$][\w$]*)", Clase),
            r(r"^\s*(?:export\s+)?(?:declare\s+)?interface\s+(?P<n>[A-Za-z_$][\w$]*)", Interfaz),
            r(r"^\s*(?:export\s+)?(?:declare\s+)?type\s+(?P<n>[A-Za-z_$][\w$]*)\s*(?:<[^=]*>)?\s*=", Tipo),
            r(r"^\s*(?:export\s+)?(?:declare\s+)?(?:const\s+)?enum\s+(?P<n>[A-Za-z_$][\w$]*)", Enumeracion),
            r(r"^\s*(?:export\s+)?(?:const|let|var)\s+(?P<n>[A-Za-z_$][\w$]*)\s*(?::\s*[^=]+)?=\s*(?:async\s+)?(?:function\b|\([^)]*\)\s*(?::\s*[^=]+)?=>|[A-Za-z_$][\w$]*\s*=>)", Funcion),
            metodo(r"^\s+(?:(?:public|private|protected|static|readonly|override|abstract|async|get|set)\s+)*(?P<n>[A-Za-z_$][\w$]*)\s*(?:<[^>]*>)?\s*\([^;]*\)\s*(?::\s*[^{;]+)?\{\s*$"),
        ];
        m.insert(Lenguaje::TypeScript, ts);
        m.insert(
            Lenguaje::JavaScript,
            vec![
                r(r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s*(?P<n>[A-Za-z_$][\w$]*)", Funcion),
                r(r"^\s*(?:export\s+)?(?:default\s+)?class\s+(?P<n>[A-Za-z_$][\w$]*)", Clase),
                r(r"^\s*(?:export\s+)?(?:const|let|var)\s+(?P<n>[A-Za-z_$][\w$]*)\s*=\s*(?:async\s+)?(?:function\b|\([^)]*\)\s*=>|[A-Za-z_$][\w$]*\s*=>)", Funcion),
                r(r"^\s*(?:module\.)?exports\.(?P<n>[A-Za-z_$][\w$]*)\s*=\s*(?:async\s+)?(?:function|\()", Funcion),
                metodo(r"^\s+(?:(?:static|async|get|set)\s+)*(?P<n>[A-Za-z_$][\w$]*)\s*\([^;]*\)\s*\{\s*$"),
            ],
        );
        m.insert(
            Lenguaje::Dart,
            vec![
                r(r"^\s*(?:(?:abstract|sealed|base|final|interface|mixin)\s+)*class\s+(?P<n>[A-Za-z_]\w*)", Clase),
                r(r"^\s*mixin\s+(?P<n>[A-Za-z_]\w*)", Rasgo),
                r(r"^\s*extension\s+(?P<n>[A-Za-z_]\w*)\s+on\b", Clase),
                r(r"^\s*enum\s+(?P<n>[A-Za-z_]\w*)", Enumeracion),
                r(r"^\s*typedef\s+(?P<n>[A-Za-z_]\w*)", Tipo),
                r(r"^\s*(?:@\w+\s+)?(?:(?:static|external|abstract)\s+)*(?:Future|FutureOr|Stream|Iterable|void|bool|int|double|num|String|dynamic|Object|Widget|List|Map|Set|[A-Z]\w*)(?:<.*?>)?\??\s+(?P<n>[a-z_][\w]*)\s*(?:<[^>]*>)?\s*\(", Funcion),
                r(r"^\s*(?:static\s+)?(?:[A-Z]\w*(?:<.*?>)?\??\s+)?get\s+(?P<n>[a-z_]\w*)\s*(?:=>|\{)", Funcion),
                metodo(r"^\s+(?P<n>[a-z_]\w*)\s*\([^;]*\)\s*(?:async\s*)?\{\s*$"),
            ],
        );
        m.insert(
            Lenguaje::GdScript,
            vec![
                r(r"^(?P<i>\s*)(?:static\s+)?func\s+(?P<n>[A-Za-z_]\w*)", Funcion),
                r(r"^class_name\s+(?P<n>[A-Za-z_]\w*)", Clase),
                r(r"^(?P<i>\s*)class\s+(?P<n>[A-Za-z_]\w*)", Clase),
                r(r"^\s*signal\s+(?P<n>[A-Za-z_]\w*)", Senal),
                r(r"^\s*const\s+(?P<n>[A-Za-z_]\w*)", Constante),
                r(r"^\s*enum\s+(?P<n>[A-Za-z_]\w*)", Enumeracion),
            ],
        );
        m.insert(
            Lenguaje::Python,
            vec![
                r(r"^(?P<i>\s*)(?:async\s+)?def\s+(?P<n>[A-Za-z_]\w*)", Funcion),
                r(r"^(?P<i>\s*)class\s+(?P<n>[A-Za-z_]\w*)", Clase),
                r(r"^(?P<n>[A-Z][A-Z0-9_]{2,})\s*(?::[^=]+)?=", Constante),
            ],
        );
        let mods_cs = r"(?:(?:public|private|protected|internal|static|abstract|sealed|partial|readonly|unsafe|new|file|virtual|override|async|extern)\s+)";
        m.insert(
            Lenguaje::CSharp,
            vec![
                r(&format!(r"^\s*{mods_cs}*(?P<k>class|struct|interface|enum|record)\s+(?:struct\s+|class\s+)?(?P<n>[A-Za-z_]\w*)"), Clase),
                r(&format!(r"^\s*{mods_cs}+[\w<>\[\],.?\s]+?\s+(?P<n>[A-Za-z_]\w*)\s*(?:<[^>]*>)?\s*\("), Funcion),
            ],
        );
        let mods_java = r"(?:(?:public|private|protected|static|final|abstract|synchronized|native|default|sealed|non-sealed|strictfp)\s+)";
        m.insert(
            Lenguaje::Java,
            vec![
                r(&format!(r"^\s*{mods_java}*(?P<k>class|interface|enum|record)\s+(?P<n>[A-Za-z_]\w*)"), Clase),
                r(&format!(r"^\s*{mods_java}+(?:<[^>]*>\s*)?[\w<>\[\],.?\s]+?\s+(?P<n>[A-Za-z_]\w*)\s*\("), Funcion),
            ],
        );
        m.insert(
            Lenguaje::Kotlin,
            vec![
                r(r"^\s*(?:(?:public|private|internal|protected|open|abstract|sealed|data|enum|inner|annotation|value)\s+)*(?P<k>class|interface|object)\s+(?P<n>[A-Za-z_]\w*)", Clase),
                r(r"^\s*(?:(?:public|private|internal|protected|override|open|suspend|inline|operator|infix|tailrec|abstract)\s+)*fun\s+(?:<[^>]*>\s*)?(?:[\w.]+\.)?(?P<n>[A-Za-z_]\w*)", Funcion),
            ],
        );
        m.insert(
            Lenguaje::Go,
            vec![
                r(r"^func\s+\(\s*\w*\s*\*?(?P<c>\w+)[^)]*\)\s*(?P<n>[A-Za-z_]\w*)", Funcion),
                r(r"^func\s+(?P<n>[A-Za-z_]\w*)", Funcion),
                r(r"^type\s+(?P<n>[A-Za-z_]\w*)\s+(?P<k>struct|interface)", Estructura),
                r(r"^type\s+(?P<n>[A-Za-z_]\w*)\s+", Tipo),
            ],
        );
        let c_like = vec![
            r(r"^(?:template\s*<[^>]*>\s*)?(?P<k>class|struct)\s+(?:\w+\s+)?(?P<n>[A-Za-z_]\w*)\s*(?:final\s*)?(?::[^;]*|\{[^;]*)?$", Estructura),
            r(r"^(?:typedef\s+)?enum\s+(?:class\s+)?(?P<n>[A-Za-z_]\w*)", Enumeracion),
            r(r"^(?:(?:static|inline|extern|virtual|constexpr|explicit|unsigned|signed|const)\s+)*[A-Za-z_][\w:<>,]*[\s\*&]+(?:(?P<c>[A-Za-z_]\w*)::)?(?P<n>~?[A-Za-z_]\w*)\s*\([^;]*$", Funcion),
        ];
        m.insert(Lenguaje::C, c_like);
        m.insert(
            Lenguaje::Cpp,
            vec![
                r(r"^\s*(?:template\s*<[^>]*>\s*)?(?P<k>class|struct)\s+(?:\w+\s+)?(?P<n>[A-Za-z_]\w*)\s*(?:final\s*)?(?::[^;]*|\{[^;]*)?$", Estructura),
                r(r"^\s*(?:typedef\s+)?enum\s+(?:class\s+)?(?P<n>[A-Za-z_]\w*)", Enumeracion),
                r(r"^\s*namespace\s+(?P<n>[A-Za-z_]\w*)", Modulo),
                r(r"^(?:(?:static|inline|extern|virtual|constexpr|explicit|unsigned|signed|const)\s+)*[A-Za-z_][\w:<>,]*[\s\*&]+(?:(?P<c>[A-Za-z_]\w*)::)?(?P<n>~?[A-Za-z_]\w*)\s*\([^;]*$", Funcion),
                metodo(r"^\s+(?:(?:static|inline|virtual|constexpr|explicit)\s+)*[A-Za-z_][\w:<>,]*[\s\*&]+(?P<n>~?[A-Za-z_]\w*)\s*\([^;]*\)\s*(?:const\s*)?(?:override\s*)?\{"),
            ],
        );
        m.insert(
            Lenguaje::Lua,
            vec![
                r(r"^\s*(?:local\s+)?function\s+(?:(?P<c>[\w.]+)[.:])?(?P<n>[A-Za-z_]\w*)\s*\(", Funcion),
                r(r"^\s*(?:local\s+)?(?:(?P<c>[\w.]+)\.)?(?P<n>[A-Za-z_]\w*)\s*=\s*function\b", Funcion),
            ],
        );
        m
    });
    t.get(&l).map(|v| v.as_slice()).unwrap_or(&[])
}

fn usa_llaves(l: Lenguaje) -> bool {
    !matches!(l, Lenguaje::Python | Lenguaje::GdScript | Lenguaje::Lua)
}

fn por_sangria(l: Lenguaje) -> bool {
    matches!(l, Lenguaje::Python | Lenguaje::GdScript)
}

fn es_comentario(l: Lenguaje, t: &str) -> Option<String> {
    let t = t.trim();
    let prefijos: &[&str] = match l {
        Lenguaje::Python | Lenguaje::GdScript => &["##", "#"],
        Lenguaje::Lua => &["---", "--"],
        _ => &["///", "//!", "//", "/**", "/*", "*/", "*"],
    };
    for p in prefijos {
        if let Some(r) = t.strip_prefix(p) {
            return Some(r.trim().trim_end_matches("*/").trim().to_string());
        }
    }
    None
}

fn es_atributo(l: Lenguaje, t: &str) -> bool {
    let t = t.trim();
    match l {
        Lenguaje::Rust => t.starts_with("#[") || t.starts_with("#!["),
        Lenguaje::Python | Lenguaje::Dart | Lenguaje::Java | Lenguaje::Kotlin | Lenguaje::TypeScript | Lenguaje::GdScript => {
            t.starts_with('@')
        }
        Lenguaje::CSharp => t.starts_with('[') && t.ends_with(']'),
        _ => false,
    }
}

/// Saldo de llaves de una línea, sin contar las de textos ni comentarios de línea.
fn saldo_llaves(linea: &str) -> (i32, bool) {
    let mut saldo = 0;
    let mut abrio = false;
    let mut en_texto: Option<char> = None;
    let mut escape = false;
    let mut prev = ' ';
    for c in linea.chars() {
        if let Some(q) = en_texto {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == q {
                en_texto = None;
            }
            prev = c;
            continue;
        }
        match c {
            '/' if prev == '/' => break,
            '"' | '`' => en_texto = Some(c),
            '\'' if !prev.is_alphanumeric() => en_texto = Some(c),
            '{' => {
                saldo += 1;
                abrio = true;
            }
            '}' => saldo -= 1,
            _ => {}
        }
        prev = c;
    }
    (saldo, abrio)
}

fn sangria(l: &str) -> usize {
    let mut n = 0;
    for c in l.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n += 4,
            _ => break,
        }
    }
    n
}

/// Línea (índice) donde termina el bloque que empieza en `i`.
fn fin_de_bloque(l: Lenguaje, lineas: &[&str], i: usize) -> Option<usize> {
    if usa_llaves(l) {
        let mut saldo = 0;
        let mut abierto = false;
        for (j, linea) in lineas.iter().enumerate().skip(i).take(4000) {
            let (s, abrio) = saldo_llaves(linea);
            saldo += s;
            abierto |= abrio;
            if !abierto {
                let t = linea.trim_end();
                if t.ends_with(';') {
                    return Some(j);
                }
                if j > i + 8 {
                    return None;
                }
                continue;
            }
            if saldo <= 0 {
                return Some(j);
            }
        }
        None
    } else if por_sangria(l) {
        let base = sangria(lineas[i]);
        let mut fin = i;
        for (j, linea) in lineas.iter().enumerate().skip(i + 1) {
            if linea.trim().is_empty() {
                continue;
            }
            if sangria(linea) <= base {
                break;
            }
            fin = j;
        }
        Some(fin)
    } else {
        None
    }
}

#[derive(Default)]
pub struct ExtractorRegex;

impl ExtractorRegex {
    pub fn new() -> Self {
        Self
    }
}

struct Hallazgo {
    simbolo: Simbolo,
    i: usize,
    fin: Option<usize>,
    es_contenedor: bool,
    solo_contenedor: bool,
    solo_dentro: bool,
    contenedor_explicito: Option<String>,
}

impl ExtractorSimbolos for ExtractorRegex {
    fn extraer(&self, lenguaje: Lenguaje, texto: &str) -> Vec<Simbolo> {
        let lineas: Vec<&str> = texto.lines().collect();
        if lineas.is_empty() {
            return Vec::new();
        }
        // Minificado o de datos: no hay nada que leer.
        let largas = lineas.iter().filter(|l| l.len() > 1000).count();
        if largas > 3 || texto.len() / lineas.len() > 250 {
            return Vec::new();
        }
        let reglas = reglas(lenguaje);
        let mut hallazgos: Vec<Hallazgo> = Vec::new();
        let mut en_bloque_comentario = false;
        let mut clase_archivo: Option<String> = None;

        for (i, linea) in lineas.iter().enumerate() {
            let t = linea.trim_start();
            if usa_llaves(lenguaje) {
                if en_bloque_comentario {
                    if t.contains("*/") {
                        en_bloque_comentario = false;
                    }
                    continue;
                }
                if t.starts_with("/*") && !t.contains("*/") {
                    en_bloque_comentario = true;
                    continue;
                }
            }
            if t.is_empty() || t.starts_with("//") || (por_sangria(lenguaje) && t.starts_with('#')) {
                continue;
            }
            for regla in reglas {
                let Some(m) = regla.re.captures(linea) else { continue };
                let Some(n) = m.name("n") else { continue };
                let nombre = n.as_str().to_string();
                if PALABRAS_RESERVADAS.contains(&nombre.as_str()) {
                    continue;
                }
                let mut tipo = m.name("k").and_then(|k| tipo_por_palabra(k.as_str())).unwrap_or(regla.tipo);
                if tipo == TipoSimbolo::Funcion
                    && matches!(lenguaje, Lenguaje::TypeScript | Lenguaje::JavaScript)
                    && nombre.chars().next().is_some_and(|c| c.is_uppercase())
                    && regla.re.as_str().contains("=>")
                {
                    tipo = TipoSimbolo::Componente;
                }
                if tipo == TipoSimbolo::Clase
                    && lenguaje == Lenguaje::Dart
                    && (linea.contains("extends StatelessWidget") || linea.contains("extends StatefulWidget") || linea.contains("extends State<"))
                {
                    tipo = TipoSimbolo::Componente;
                }
                if lenguaje == Lenguaje::GdScript && linea.starts_with("class_name") {
                    clase_archivo = Some(nombre.clone());
                }
                let fin = fin_de_bloque(lenguaje, &lineas, i);
                let es_contenedor = matches!(
                    tipo,
                    TipoSimbolo::Clase
                        | TipoSimbolo::Estructura
                        | TipoSimbolo::Rasgo
                        | TipoSimbolo::Interfaz
                        | TipoSimbolo::Componente
                        | TipoSimbolo::Modulo
                ) || regla.solo_contenedor;
                hallazgos.push(Hallazgo {
                    simbolo: Simbolo {
                        nombre,
                        tipo,
                        linea: i as u32 + 1,
                        linea_fin: fin.map(|f| f as u32 + 1),
                        firma: recortar(linea.trim(), 200),
                        doc: documentacion(lenguaje, &lineas, i),
                        contenedor: None,
                    },
                    i,
                    fin,
                    es_contenedor,
                    solo_contenedor: regla.solo_contenedor,
                    solo_dentro: regla.solo_dentro,
                    contenedor_explicito: m.name("c").map(|c| c.as_str().to_string()),
                });
                break;
            }
        }

        // Contenedores: el bloque más chico que encierra a cada símbolo.
        let cajas: Vec<(usize, usize, String)> = hallazgos
            .iter()
            .filter(|h| h.es_contenedor)
            .filter_map(|h| h.fin.map(|f| (h.i, f, h.simbolo.nombre.clone())))
            .filter(|(a, b, _)| b > a)
            .collect();
        let mut out = Vec::with_capacity(hallazgos.len());
        for mut h in hallazgos {
            let dentro = cajas
                .iter()
                .filter(|(a, b, _)| *a < h.i && h.i <= *b)
                .min_by_key(|(a, b, _)| b - a)
                .map(|(_, _, n)| n.clone());
            let cont = h.contenedor_explicito.take().or(dentro);
            if h.solo_contenedor || (h.solo_dentro && cont.is_none()) {
                continue;
            }
            if h.simbolo.tipo == TipoSimbolo::Funcion && cont.is_some() {
                h.simbolo.tipo = TipoSimbolo::Metodo;
            }
            h.simbolo.contenedor = cont.or_else(|| {
                // En GDScript las funciones de arriba son de la clase del archivo.
                (lenguaje == Lenguaje::GdScript && h.simbolo.tipo != TipoSimbolo::Clase)
                    .then(|| clase_archivo.clone())
                    .flatten()
            });
            out.push(h.simbolo);
        }
        out
    }
}

/// Comentario de documentación pegado arriba de la línea `i` (o docstring abajo en Python).
fn documentacion(l: Lenguaje, lineas: &[&str], i: usize) -> String {
    let mut partes: Vec<String> = Vec::new();
    let mut j = i;
    while j > 0 {
        j -= 1;
        let t = lineas[j].trim();
        if t.is_empty() {
            break;
        }
        if es_atributo(l, t) {
            continue;
        }
        match es_comentario(l, t) {
            Some(c) => {
                if !c.is_empty() && !c.starts_with("region") && !c.starts_with("endregion") {
                    partes.push(c);
                }
            }
            None => break,
        }
        if partes.len() >= 8 {
            break;
        }
    }
    partes.reverse();
    if partes.is_empty() && l == Lenguaje::Python {
        if let Some(sig) = lineas.get(i + 1) {
            let t = sig.trim();
            for q in ["\"\"\"", "'''"] {
                if let Some(r) = t.strip_prefix(q) {
                    partes.push(r.trim_end_matches(q).trim().to_string());
                }
            }
        }
    }
    recortar(&partes.join(" "), 300)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn nombres(l: Lenguaje, t: &str) -> Vec<(String, TipoSimbolo, Option<String>)> {
        ExtractorRegex.extraer(l, t).into_iter().map(|s| (s.nombre, s.tipo, s.contenedor)).collect()
    }

    #[test]
    fn rust() {
        let t = "/// Guarda la partida.\n#[inline]\npub fn guardar_partida(x: u8) -> bool {\n    true\n}\n\npub struct Jugador {\n    vida: u32,\n}\n\nimpl Jugador {\n    pub fn curar(&mut self) {}\n}\n";
        let s = ExtractorRegex.extraer(Lenguaje::Rust, t);
        assert_eq!(s[0].nombre, "guardar_partida");
        assert_eq!(s[0].doc, "Guarda la partida.");
        assert_eq!(s[0].linea, 3);
        assert_eq!(s[0].linea_fin, Some(5));
        assert_eq!(s[1].nombre, "Jugador");
        assert_eq!(s[1].tipo, TipoSimbolo::Estructura);
        assert_eq!(s[2].nombre, "curar");
        assert_eq!(s[2].tipo, TipoSimbolo::Metodo);
        assert_eq!(s[2].contenedor.as_deref(), Some("Jugador"));
        assert_eq!(s.len(), 3, "el impl no se guarda: {s:?}");
    }

    #[test]
    fn typescript() {
        let t = "export class Caja {\n  cobrar(monto: number): void {\n    if (x) {\n    }\n  }\n}\nexport const BotonPago = ({a}: P) => {\n  return null;\n};\nexport async function cargarVentas() {}\n";
        let n = nombres(Lenguaje::TypeScript, t);
        assert!(n.contains(&("Caja".into(), TipoSimbolo::Clase, None)));
        assert!(n.contains(&("cobrar".into(), TipoSimbolo::Metodo, Some("Caja".into()))));
        assert!(n.contains(&("BotonPago".into(), TipoSimbolo::Componente, None)));
        assert!(n.contains(&("cargarVentas".into(), TipoSimbolo::Funcion, None)));
        assert!(!n.iter().any(|x| x.0 == "if"));
    }

    #[test]
    fn gdscript() {
        let t = "class_name Jugador\nextends CharacterBody2D\n\nsignal murio\nconst VELOCIDAD = 200\n\n## Salta si está en el piso.\nfunc saltar() -> void:\n\tvelocity.y = -400\n";
        let s = ExtractorRegex.extraer(Lenguaje::GdScript, t);
        let saltar = s.iter().find(|x| x.nombre == "saltar").unwrap();
        assert_eq!(saltar.doc, "Salta si está en el piso.");
        assert_eq!(saltar.contenedor.as_deref(), Some("Jugador"));
        assert_eq!(saltar.linea_fin, Some(9));
        assert!(s.iter().any(|x| x.nombre == "murio" && x.tipo == TipoSimbolo::Senal));
    }

    #[test]
    fn python_y_dart() {
        let py = "class Caja:\n    def cobrar(self, m):\n        \"\"\"Cobra un monto.\"\"\"\n        pass\n\ndef suelta():\n    pass\n";
        let s = ExtractorRegex.extraer(Lenguaje::Python, py);
        let c = s.iter().find(|x| x.nombre == "cobrar").unwrap();
        assert_eq!(c.tipo, TipoSimbolo::Metodo);
        assert_eq!(c.doc, "Cobra un monto.");
        assert!(s.iter().any(|x| x.nombre == "suelta" && x.contenedor.is_none()));

        let dart = "class SocioPage extends StatelessWidget {\n  Widget build(BuildContext context) {\n    return Container();\n  }\n}\nFuture<void> sincronizar(String id) async {\n}\n";
        let n = nombres(Lenguaje::Dart, dart);
        assert!(n.contains(&("SocioPage".into(), TipoSimbolo::Componente, None)));
        assert!(n.contains(&("build".into(), TipoSimbolo::Metodo, Some("SocioPage".into()))));
        assert!(n.contains(&("sincronizar".into(), TipoSimbolo::Funcion, None)));
    }

    #[test]
    fn csharp_y_go() {
        let cs = "public class Inventario\n{\n    public async Task<int> Contar(string id)\n    {\n        return 0;\n    }\n}\n";
        let n = nombres(Lenguaje::CSharp, cs);
        assert!(n.contains(&("Inventario".into(), TipoSimbolo::Clase, None)));
        assert!(n.contains(&("Contar".into(), TipoSimbolo::Metodo, Some("Inventario".into()))));
        let go = "type Server struct {\n}\nfunc (s *Server) Start() error {\n\treturn nil\n}\n";
        let n = nombres(Lenguaje::Go, go);
        assert!(n.contains(&("Start".into(), TipoSimbolo::Metodo, Some("Server".into()))));
    }

    #[test]
    fn minificado_no() {
        let t = "a".repeat(5000);
        assert!(ExtractorRegex.extraer(Lenguaje::JavaScript, &t).is_empty());
    }
}
