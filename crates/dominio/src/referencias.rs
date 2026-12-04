//! Grafo de referencias de un proyecto, sin gramáticas: cada archivo guarda los identificadores
//! que usa; un archivo A «depende» de B si usa un nombre que B define. Sobre ese grafo:
//! quién usa un símbolo (impacto), qué archivos son centrales (PageRank) y el mapa del repo.
//! Es la idea de los «tags» del repo-map de Aider, hecha léxica para servir a cualquier lenguaje.

use std::collections::{HashMap, HashSet};

use crate::simbolo::{SimboloUbicado, TipoSimbolo};

/// Más de esto por archivo no aporta (archivos de datos o generados).
const MAX_IDENTIFICADORES: usize = 4000;

/// Un nombre definido en más archivos que esto es genérico (`init`, `update`, `_ready`):
/// no sirve para decir quién depende de quién.
pub const MAX_DEFINICIONES: usize = 4;

const COMUNES: &[&str] = &[
    "the", "and", "for", "not", "let", "mut", "pub", "use", "mod", "impl", "self", "Self", "super", "crate", "struct",
    "enum", "trait", "type", "where", "match", "return", "true", "false", "None", "Some", "Ok", "Err", "if", "else",
    "while", "loop", "break", "continue", "fn", "const", "static", "async", "await", "move", "ref", "dyn", "var",
    "function", "class", "new", "this", "import", "export", "from", "default", "extends", "implements", "interface",
    "public", "private", "protected", "void", "int", "bool", "string", "String", "str", "float", "double", "null",
    "undefined", "func", "extends", "signal", "onready", "export", "def", "lambda", "pass", "elif", "with", "try",
    "except", "finally", "raise", "yield", "final", "late", "required", "override", "get", "set", "Vec", "Option",
    "Result", "Box", "len", "print", "println", "format", "assert", "assert_eq", "unwrap", "clone", "into", "iter",
    "map", "filter", "collect", "push", "await", "case", "switch", "throw", "catch", "typeof", "instanceof", "array",
    "Array", "Dictionary", "Vector2", "Vector3", "Color", "Node", "Node2D", "List", "Map", "dynamic", "Future",
    "Widget", "BuildContext", "context", "value", "index", "item", "data", "result", "args", "kwargs", "cls",
];

fn comunes() -> &'static HashSet<&'static str> {
    static C: std::sync::OnceLock<HashSet<&'static str>> = std::sync::OnceLock::new();
    C.get_or_init(|| COMUNES.iter().copied().collect())
}

/// Identificadores distintos de un archivo de código (3 letras o más, sin palabras del lenguaje).
pub fn identificadores(texto: &str) -> Vec<String> {
    let mut vistos: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    let b = texto.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic() || c == b'_' {
            let ini = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let w = &texto[ini..i];
            // Un nombre simple en minúscula («ruta», «nota») suele ser una variable: solo cuenta
            // como uso si se lo llama (`ruta(`). Los compuestos y los tipos cuentan siempre.
            let llamada = || {
                let mut j = i;
                while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
                    j += 1;
                }
                j < b.len() && (b[j] == b'(' || (b[j] == b'!' && matches!(b.get(j + 1), Some(b'(' | b'[' | b'{'))))
            };
            let especifico = w.trim_start_matches('_').contains('_') || w.bytes().any(|c| c.is_ascii_uppercase());
            if w.len() >= 3 && w.len() <= 60 && !comunes().contains(w) && (especifico || llamada()) && vistos.insert(w) {
                out.push(w.to_string());
                if out.len() >= MAX_IDENTIFICADORES {
                    break;
                }
            }
        } else if c.is_ascii_digit() {
            // Números con letras (0x1f, 3d) no son identificadores.
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Los usos de un archivo sin contar lo que cae en `tapar`: rangos de bytes `[desde, hasta)` de
/// comentarios y textos, que da quien entiende la sintaxis (el árbol de tree-sitter). Un nombre
/// mencionado en `// revisar GuardarPartida` o en `"GuardarPartida falló"` no es un uso.
///
/// Lo tapado se vuelve espacios (los saltos de línea se conservan) y después valen las mismas reglas
/// léxicas de [`identificadores`]: el resultado solo puede tener menos falsos usos, nunca otros.
pub fn identificadores_sin(texto: &str, tapar: &[(usize, usize)]) -> Vec<String> {
    if tapar.is_empty() {
        return identificadores(texto);
    }
    identificadores(&tapado(texto, tapar))
}

/// Líneas (desde 1) donde `nombre` aparece como palabra entera fuera de lo tapado, hasta `max`.
/// Es lo que muestra `impacto` en cada archivo: una mención en un comentario no es una línea de uso.
pub fn lineas_de_uso(texto: &str, nombre: &str, tapar: &[(usize, usize)], max: usize) -> Vec<usize> {
    let t = if tapar.is_empty() { std::borrow::Cow::Borrowed(texto) } else { std::borrow::Cow::Owned(tapado(texto, tapar)) };
    let es_id = |c: char| c.is_alphanumeric() || c == '_';
    t.lines()
        .enumerate()
        .filter(|(_, l)| {
            l.match_indices(nombre).any(|(i, _)| {
                let antes = l[..i].chars().next_back().is_none_or(|c| !es_id(c));
                let despues = l[i + nombre.len()..].chars().next().is_none_or(|c| !es_id(c));
                antes && despues
            })
        })
        .map(|(i, _)| i + 1)
        .take(max)
        .collect()
}

/// El texto con los rangos tapados por espacios (los saltos de línea se conservan, así que las
/// líneas no se mueven). Los rangos se llevan a bordes de letra: el resultado siempre es UTF-8.
fn tapado(texto: &str, tapar: &[(usize, usize)]) -> String {
    let mut b = texto.as_bytes().to_vec();
    for &(desde, hasta) in tapar {
        // Hasta bordes de letra: tapar media letra de varios bytes dejaría UTF-8 roto.
        let mut a = desde.min(texto.len());
        while !texto.is_char_boundary(a) {
            a -= 1;
        }
        let mut z = hasta.min(texto.len());
        while !texto.is_char_boundary(z) {
            z += 1;
        }
        for c in &mut b[a..z] {
            if *c != b'\n' {
                *c = b' ';
            }
        }
    }
    // Solo se cambiaron letras enteras por espacios: sigue siendo UTF-8 válido.
    String::from_utf8_lossy(&b).into_owned()
}

/// Familia de lenguaje por la extensión: solo se unen archivos de la misma familia
/// (una variable `base` en Rust no usa la función `base` de un .js).
pub fn familia(ruta: &str) -> &'static str {
    let ext = ruta.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "rs" => "rust",
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "vue" | "svelte" => "js",
        "dart" => "dart",
        "gd" => "gd",
        "py" => "py",
        "cs" => "cs",
        "go" => "go",
        "java" | "kt" | "kts" => "jvm",
        "c" | "h" | "cc" | "cpp" | "hpp" | "cxx" => "c",
        "swift" => "swift",
        "rb" => "rb",
        "php" => "php",
        _ => "otro",
    }
}

/// Si un archivo es de pruebas, por su ruta.
pub fn es_prueba(ruta: &str) -> bool {
    let r = ruta.replace('\\', "/").to_lowercase();
    let nombre = r.rsplit('/').next().unwrap_or(&r);
    r.contains("/test/")
        || r.contains("/tests/")
        || r.contains("/spec/")
        || r.contains("/pruebas/")
        || r.contains("/__tests__/")
        || nombre.starts_with("test_")
        || nombre.starts_with("prueba_")
        || nombre.contains("_test.")
        || nombre.contains(".test.")
        || nombre.contains(".spec.")
        || nombre.contains("_spec.")
}

/// Tipos que vale la pena mostrar en un mapa (no variables ni constantes sueltas).
fn mostrable(t: TipoSimbolo) -> bool {
    !matches!(t, TipoSimbolo::Constante | TipoSimbolo::Senal)
}

#[derive(Debug, Clone)]
pub struct Grafo {
    pub rutas: Vec<String>,
    /// Por archivo: a qué archivos apunta y con cuántos nombres.
    salidas: Vec<HashMap<usize, f64>>,
    /// Nombre definido → archivos que lo definen.
    definidos: HashMap<String, Vec<usize>>,
    /// Nombre → archivos que lo usan (sin contar los que lo definen).
    /// (nombre, archivo que lo define) → archivos que lo usan.
    usuarios: HashMap<(String, usize), Vec<usize>>,
    pos: HashMap<String, usize>,
    simbolos: Vec<SimboloUbicado>,
}

impl Grafo {
    /// `archivos`: ruta y sus identificadores; `simbolos`: lo definido en el proyecto.
    pub fn armar(archivos: &[(String, Vec<String>)], simbolos: Vec<SimboloUbicado>) -> Self {
        let rutas: Vec<String> = archivos.iter().map(|(r, _)| r.clone()).collect();
        let pos: HashMap<&str, usize> = rutas.iter().enumerate().map(|(i, r)| (r.as_str(), i)).collect();
        let mut definidos: HashMap<String, Vec<usize>> = HashMap::new();
        for s in &simbolos {
            if let Some(&i) = pos.get(s.ruta.as_str()) {
                let v = definidos.entry(s.simbolo.nombre.clone()).or_default();
                if !v.contains(&i) {
                    v.push(i);
                }
            }
        }
        definidos.retain(|_, v| v.len() <= MAX_DEFINICIONES);
        let mut salidas = vec![HashMap::new(); rutas.len()];
        let mut usuarios: HashMap<(String, usize), Vec<usize>> = HashMap::new();
        let familias: Vec<&str> = rutas.iter().map(|r| familia(r)).collect();
        for (a, (_, ids)) in archivos.iter().enumerate() {
            for id in ids {
                let Some(defs) = definidos.get(id) else { continue };
                if defs.contains(&a) {
                    continue;
                }
                let defs: Vec<usize> = defs.iter().copied().filter(|&b| familias[b] == familias[a]).collect();
                if defs.is_empty() {
                    continue;
                }
                for &b in &defs {
                    usuarios.entry((id.clone(), b)).or_default().push(a);
                }
                // Un nombre definido en varios archivos reparte su peso.
                let w = 1.0 / defs.len() as f64;
                for &b in &defs {
                    *salidas[a].entry(b).or_insert(0.0) += w;
                }
            }
        }
        let pos = rutas.iter().enumerate().map(|(i, r)| (r.clone(), i)).collect();
        Self { rutas, salidas, definidos, usuarios, simbolos, pos }
    }

    /// PageRank de cada archivo (suman 1).
    pub fn rango(&self) -> Vec<f64> {
        let n = self.rutas.len();
        if n == 0 {
            return Vec::new();
        }
        let d = 0.85;
        let mut r = vec![1.0 / n as f64; n];
        let totales: Vec<f64> = self.salidas.iter().map(|s| s.values().sum()).collect();
        for _ in 0..40 {
            let mut nuevo = vec![(1.0 - d) / n as f64; n];
            let mut colgado = 0.0;
            for a in 0..n {
                if totales[a] <= 0.0 {
                    colgado += r[a];
                    continue;
                }
                for (&b, &w) in &self.salidas[a] {
                    nuevo[b] += d * r[a] * w / totales[a];
                }
            }
            let reparto = d * colgado / n as f64;
            for x in nuevo.iter_mut() {
                *x += reparto;
            }
            r = nuevo;
        }
        r
    }

    /// Archivos que usan un nombre (sin los que lo definen).
    pub fn usan(&self, nombre: &str) -> Vec<&str> {
        let mut v: Vec<usize> = self
            .definidos
            .get(nombre)
            .into_iter()
            .flatten()
            .flat_map(|&b| self.usuarios.get(&(nombre.to_string(), b)).into_iter().flatten().copied())
            .collect();
        v.sort_unstable();
        v.dedup();
        v.into_iter().map(|i| self.rutas[i].as_str()).collect()
    }

    /// Cuántos archivos usan un nombre.
    pub fn usos(&self, nombre: &str) -> usize {
        self.usan(nombre).len()
    }

    /// Archivos que usan el nombre tal como lo define `ruta` (no el homónimo de otro lenguaje).
    pub fn usan_de(&self, nombre: &str, ruta: &str) -> Vec<&str> {
        let Some(&b) = self.pos.get(ruta) else { return Vec::new() };
        self.usuarios.get(&(nombre.to_string(), b)).map(|v| v.iter().map(|&i| self.rutas[i].as_str()).collect()).unwrap_or_default()
    }

    /// Si un nombre es lo bastante específico para seguirlo (definido en pocos archivos).
    pub fn rastreable(&self, nombre: &str) -> bool {
        self.definidos.contains_key(nombre)
    }

    /// El mapa: archivos de más a menos centrales, cada uno con sus símbolos más usados.
    /// Se corta al llegar a `max_archivos`; las pruebas no entran.
    pub fn mapa(&self, max_archivos: usize, por_archivo: usize) -> Vec<EntradaMapa> {
        let rango = self.rango();
        let mut orden: Vec<usize> = (0..self.rutas.len()).filter(|&i| !es_prueba(&self.rutas[i])).collect();
        orden.sort_by(|&a, &b| rango[b].total_cmp(&rango[a]));
        let mut por_ruta: HashMap<&str, Vec<&SimboloUbicado>> = HashMap::new();
        for s in &self.simbolos {
            por_ruta.entry(s.ruta.as_str()).or_default().push(s);
        }
        let mut out = Vec::new();
        for i in orden.into_iter().take(max_archivos) {
            let ruta = &self.rutas[i];
            let mut syms: Vec<(&SimboloUbicado, usize)> = por_ruta
                .get(ruta.as_str())
                .map(|v| v.iter().filter(|s| mostrable(s.simbolo.tipo)).map(|s| (*s, self.usan_de(&s.simbolo.nombre, ruta).len())).collect())
                .unwrap_or_default();
            // Los más usados primero; a igualdad, los contenedores (clases, structs) antes.
            syms.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.simbolo.linea.cmp(&b.0.simbolo.linea)));
            let usado_por: HashSet<&str> = syms.iter().flat_map(|(s, _)| self.usan_de(&s.simbolo.nombre, ruta)).collect();
            out.push(EntradaMapa {
                ruta: ruta.clone(),
                rango: rango[i],
                usado_por: usado_por.len(),
                simbolos: syms.into_iter().take(por_archivo).map(|(s, n)| (s.clone(), n)).collect(),
            });
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct EntradaMapa {
    pub ruta: String,
    pub rango: f64,
    /// Cuántos archivos usan algo de este.
    pub usado_por: usize,
    /// Símbolo y cuántos archivos lo usan.
    pub simbolos: Vec<(SimboloUbicado, usize)>,
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::simbolo::{Lenguaje, Simbolo};

    fn sym(ruta: &str, nombre: &str, tipo: TipoSimbolo) -> SimboloUbicado {
        SimboloUbicado {
            proyecto: "p".into(),
            ruta: ruta.into(),
            lenguaje: Lenguaje::Rust,
            simbolo: Simbolo { nombre: nombre.into(), tipo, linea: 1, linea_fin: None, firma: format!("fn {nombre}()"), doc: String::new(), contenedor: None },
        }
    }

    #[test]
    fn lo_tapado_no_cuenta_como_uso_y_las_lineas_no_se_mueven() {
        let t = "// revisar GuardarPartida
let a = \"GuardarPartida falló\";
CargarPartida::new();
";
        let com = (0, t.find("\n").unwrap());
        let a = t.find('"').unwrap();
        let tex = (a, t[a + 1..].find('"').unwrap() + a + 2);
        assert_eq!(identificadores_sin(t, &[com, tex]), vec!["CargarPartida"]);
        // Sin rangos es lo léxico de siempre.
        assert_eq!(identificadores_sin(t, &[]), identificadores(t));
        // Las líneas de uso tampoco cuentan lo tapado.
        assert_eq!(lineas_de_uso(t, "GuardarPartida", &[com, tex], 4), Vec::<usize>::new());
        assert_eq!(lineas_de_uso(t, "GuardarPartida", &[], 4), vec![1, 2]);
        assert_eq!(lineas_de_uso(t, "CargarPartida", &[com, tex], 4), vec![3]);
        // Un rango que corta una letra de varios bytes no rompe el texto.
        let u = "x = ñandú(); Real();";
        assert_eq!(identificadores_sin(u, &[(4, 5)]), vec!["Real"]);
    }

    #[test]
    fn extrae_identificadores() {
        let ids = identificadores("fn guardar_partida(p: &Partida) -> Result<()> { let x = 0x1f; guardar_partida(p) }");
        assert_eq!(ids, vec!["guardar_partida", "Partida"]);
        // «ruta» como variable no cuenta; como llamada sí.
        assert!(identificadores("let ruta = otra.ruta;").is_empty());
        assert_eq!(identificadores("let r = ruta(x);"), vec!["ruta"]);
    }

    #[test]
    fn no_cruza_lenguajes() {
        let archivos = vec![
            ("web/app.js".to_string(), identificadores("function base_url() {}")),
            ("src/main.rs".to_string(), identificadores("let u = base_url(); ")),
            ("web/otro.ts".to_string(), identificadores("base_url();")),
        ];
        let g = Grafo::armar(&archivos, vec![sym("web/app.js", "base_url", TipoSimbolo::Funcion)]);
        assert_eq!(g.usan("base_url"), vec!["web/otro.ts"]);
    }

    #[test]
    fn grafo_centralidad_y_usos() {
        let archivos = vec![
            ("src/texto.rs".to_string(), identificadores("pub fn expandir() {} pub fn raiz() {}")),
            ("src/sobre.rs".to_string(), identificadores("use texto::expandir; fn ejecutar() { expandir() }")),
            ("src/hooks.rs".to_string(), identificadores("fn pedido() { expandir(); ejecutar(); raiz() }")),
            ("tests/texto_test.rs".to_string(), identificadores("#[test] fn t() { expandir() }")),
        ];
        let simbolos = vec![
            sym("src/texto.rs", "expandir", TipoSimbolo::Funcion),
            sym("src/texto.rs", "raiz", TipoSimbolo::Funcion),
            sym("src/sobre.rs", "ejecutar", TipoSimbolo::Funcion),
            sym("src/hooks.rs", "pedido", TipoSimbolo::Funcion),
        ];
        let g = Grafo::armar(&archivos, simbolos);
        assert_eq!(g.usan("expandir"), vec!["src/sobre.rs", "src/hooks.rs", "tests/texto_test.rs"]);
        let r = g.rango();
        assert!(r[0] > r[1] && r[1] > r[2], "{r:?}");
        let m = g.mapa(10, 3);
        assert_eq!(m[0].ruta, "src/texto.rs");
        assert_eq!(m[0].simbolos[0].0.simbolo.nombre, "expandir");
        assert_eq!(m[0].simbolos[0].1, 3);
        assert!(m.iter().all(|e| !es_prueba(&e.ruta)));
    }

    #[test]
    fn reconoce_pruebas() {
        for r in ["test/test_combate.gd", "crates/x/tests/e2e.rs", "lib/foo_test.dart", "src/a.spec.ts", "pruebas/prueba_x.py"] {
            assert!(es_prueba(r), "{r}");
        }
        assert!(!es_prueba("src/testigo.rs"));
    }
}
