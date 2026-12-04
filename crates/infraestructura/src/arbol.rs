//! Extractor de símbolos con tree-sitter: el árbol sintáctico real de cada archivo.
//!
//! Frente a las expresiones regulares (línea por línea) da el final exacto de cada bloque, firmas
//! de varias líneas, el comentario de documentación correcto, el contenedor (clase, impl, el
//! `class_name` de un script de Godot) y no confunde funciones locales con símbolos del archivo.
//! Si un archivo no se puede analizar, o el lenguaje no tiene gramática, usa las regex.

use std::cell::RefCell;
use std::collections::HashMap;

use tree_sitter::{Language, Node, Parser, Tree};

use brainhud_dominio::puertos::ExtractorSimbolos;
use brainhud_dominio::referencias::identificadores_sin;
use brainhud_dominio::simbolo::{Lenguaje, Simbolo, TipoSimbolo};
use brainhud_dominio::texto::recortar;

use crate::extractores::ExtractorRegex;

pub struct ExtractorArbol {
    regex: ExtractorRegex,
}

impl Default for ExtractorArbol {
    fn default() -> Self {
        Self::new()
    }
}

impl ExtractorArbol {
    pub fn new() -> Self {
        Self { regex: ExtractorRegex::new() }
    }
}

fn gramatica(l: Lenguaje, tsx: bool) -> Option<Language> {
    Some(match l {
        Lenguaje::Rust => tree_sitter_rust::LANGUAGE.into(),
        Lenguaje::TypeScript if tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        Lenguaje::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        Lenguaje::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        Lenguaje::Python => tree_sitter_python::LANGUAGE.into(),
        Lenguaje::Go => tree_sitter_go::LANGUAGE.into(),
        Lenguaje::C => tree_sitter_c::LANGUAGE.into(),
        Lenguaje::Cpp => tree_sitter_cpp::LANGUAGE.into(),
        Lenguaje::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
        Lenguaje::Java => tree_sitter_java::LANGUAGE.into(),
        Lenguaje::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
        Lenguaje::Lua => tree_sitter_lua::LANGUAGE.into(),
        Lenguaje::GdScript => tree_sitter_gdscript::LANGUAGE.into(),
        Lenguaje::Dart => tree_sitter_dart::LANGUAGE.into(),
    })
}

thread_local! {
    /// Un parser por hilo y por gramática (crearlos cuesta; el indexado usa varios hilos).
    static PARSERS: RefCell<HashMap<(Lenguaje, bool), Parser>> = RefCell::new(HashMap::new());
}

fn analizar(l: Lenguaje, texto: &str, tsx: bool) -> Option<Tree> {
    PARSERS.with(|p| {
        let mut p = p.borrow_mut();
        let parser = match p.entry((l, tsx)) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let mut nuevo = Parser::new();
                nuevo.set_language(&gramatica(l, tsx)?).ok()?;
                e.insert(nuevo)
            }
        };
        parser.parse(texto, None)
    })
}

/// Qué es cada nodo en cada lenguaje: (tipo, si es contenedor de métodos).
fn clase_de(l: Lenguaje, n: &Node, src: &[u8]) -> Option<(TipoSimbolo, bool)> {
    use TipoSimbolo::*;
    let k = n.kind();
    Some(match (l, k) {
        (Lenguaje::Rust, "function_item" | "function_signature_item") => (Funcion, false),
        (Lenguaje::Rust, "macro_definition") => (Funcion, false),
        (Lenguaje::Rust, "struct_item" | "union_item") => (Estructura, true),
        (Lenguaje::Rust, "enum_item") => (Enumeracion, true),
        (Lenguaje::Rust, "trait_item") => (Rasgo, true),
        (Lenguaje::Rust, "type_item") => (Tipo, false),
        (Lenguaje::Rust, "mod_item") if n.child_by_field_name("body").is_some() => (Modulo, true),
        (Lenguaje::Rust, "const_item" | "static_item") => (Constante, false),

        (Lenguaje::TypeScript | Lenguaje::JavaScript, "function_declaration" | "generator_function_declaration" | "function_signature") => (Funcion, false),
        (Lenguaje::TypeScript | Lenguaje::JavaScript, "class_declaration" | "abstract_class_declaration" | "class") => (Clase, true),
        (Lenguaje::TypeScript, "interface_declaration") => (Interfaz, true),
        (Lenguaje::TypeScript, "type_alias_declaration") => (Tipo, false),
        (Lenguaje::TypeScript, "enum_declaration") => (Enumeracion, false),
        (Lenguaje::TypeScript, "module" | "internal_module") => (Modulo, true),
        (Lenguaje::TypeScript | Lenguaje::JavaScript, "method_definition" | "method_signature" | "abstract_method_signature") => (Metodo, false),
        // `const f = () => …` / `const f = function …` y campos `f = () => …` de una clase.
        (Lenguaje::TypeScript | Lenguaje::JavaScript, "variable_declarator" | "public_field_definition" | "field_definition") => {
            let v = n.child_by_field_name("value")?;
            if matches!(v.kind(), "arrow_function" | "function_expression" | "function" | "generator_function") {
                (if k == "variable_declarator" { Funcion } else { Metodo }, false)
            } else {
                return None;
            }
        }

        (Lenguaje::Python, "function_definition") => (Funcion, false),
        // `MAYUSCULAS = …` a nivel de módulo.
        (Lenguaje::Python, "assignment")
            if n.parent().and_then(|p| p.parent()).is_some_and(|m| m.kind() == "module")
                && n.child_by_field_name("left").is_some_and(|x| x.kind() == "identifier" && {
                    let t = x.utf8_text(src).unwrap_or("");
                    t.len() >= 3 && t.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                }) =>
        {
            (Constante, false)
        }
        (Lenguaje::Python, "class_definition") => (Clase, true),

        (Lenguaje::Go, "function_declaration") => (Funcion, false),
        (Lenguaje::Go, "method_declaration") => (Metodo, false),
        (Lenguaje::Go, "type_spec") => match n.child_by_field_name("type").map(|t| t.kind()) {
            Some("struct_type") => (Estructura, false),
            Some("interface_type") => (Interfaz, false),
            _ => (Tipo, false),
        },

        (Lenguaje::C | Lenguaje::Cpp, "function_definition") => (Funcion, false),
        (Lenguaje::C | Lenguaje::Cpp, "struct_specifier" | "union_specifier") if n.child_by_field_name("body").is_some() => (Estructura, true),
        (Lenguaje::C | Lenguaje::Cpp, "enum_specifier") if n.child_by_field_name("body").is_some() => (Enumeracion, false),
        (Lenguaje::Cpp, "class_specifier") if n.child_by_field_name("body").is_some() => (Clase, true),
        (Lenguaje::Cpp, "namespace_definition") => (Modulo, true),
        // Declaración de un método dentro de la clase (`int cobrar(int) const;`).
        (Lenguaje::Cpp, "field_declaration") if hijo_de_tipo(n, "function_declarator", 2).is_some() => (Metodo, false),

        (Lenguaje::CSharp, "class_declaration" | "record_declaration") => (Clase, true),
        (Lenguaje::CSharp, "struct_declaration") => (Estructura, true),
        (Lenguaje::CSharp, "interface_declaration") => (Interfaz, true),
        (Lenguaje::CSharp, "enum_declaration") => (Enumeracion, false),
        (Lenguaje::CSharp, "method_declaration" | "constructor_declaration") => (Metodo, false),

        (Lenguaje::Java, "class_declaration" | "record_declaration") => (Clase, true),
        (Lenguaje::Java, "interface_declaration") => (Interfaz, true),
        (Lenguaje::Java, "enum_declaration") => (Enumeracion, true),
        (Lenguaje::Java, "method_declaration" | "constructor_declaration") => (Metodo, false),

        (Lenguaje::Kotlin, "class_declaration") => {
            let txt = n.utf8_text(src).unwrap_or("");
            let cabeza = txt.split(['{', '(']).next().unwrap_or("");
            (if cabeza.split_whitespace().any(|w| w == "interface") { Interfaz } else { Clase }, true)
        }
        (Lenguaje::Kotlin, "object_declaration") => (Clase, true),
        (Lenguaje::Kotlin, "function_declaration") => (Funcion, false),

        (Lenguaje::Lua, "function_declaration" | "local_function") => (Funcion, false),

        (Lenguaje::GdScript, "function_definition" | "constructor_definition") => (Funcion, false),
        (Lenguaje::GdScript, "class_definition") => (Clase, true),
        (Lenguaje::GdScript, "class_name_statement") => (Clase, false),
        (Lenguaje::GdScript, "signal_statement") => (Senal, false),
        (Lenguaje::GdScript, "const_statement") => (Constante, false),
        (Lenguaje::GdScript, "enum_definition") => (Enumeracion, false),

        (Lenguaje::Dart, "class_declaration" | "class_definition" | "extension_declaration" | "extension_type_declaration") => (Clase, true),
        (Lenguaje::Dart, "mixin_declaration") => (Rasgo, true),
        (Lenguaje::Dart, "enum_declaration") => (Enumeracion, true),
        (Lenguaje::Dart, "type_alias") => (Tipo, false),
        (Lenguaje::Dart, "function_declaration" | "top_level_definition") if hijo_de_tipo(n, "function_signature", 1).is_some() || hijo_de_tipo(n, "getter_signature", 1).is_some() => (Funcion, false),
        (Lenguaje::Dart, "method_declaration") => (Metodo, false),
        // Métodos abstractos (`Future<X> buscar();`): una declaración que es solo firma.
        (Lenguaje::Dart, "declaration") if hijo_de_tipo(n, "function_signature", 1).is_some() || hijo_de_tipo(n, "getter_signature", 1).is_some() => (Metodo, false),
        _ => return None,
    })
}

/// Funciones cuyo cuerpo no se recorre (sus funciones internas no son símbolos del archivo).
fn es_cuerpo_de_funcion(l: Lenguaje, k: &str) -> bool {
    matches!(
        (l, k),
        (_, "function_item" | "function_definition" | "function_declaration" | "method_declaration" | "method_definition" | "constructor_declaration" | "constructor_definition")
            | (Lenguaje::TypeScript | Lenguaje::JavaScript, "arrow_function" | "function_expression" | "function" | "generator_function_declaration")
            | (Lenguaje::Lua, "local_function")
    )
}

fn hijo_de_tipo<'a>(n: &Node<'a>, kind: &str, prof: usize) -> Option<Node<'a>> {
    let mut c = n.walk();
    for h in n.named_children(&mut c) {
        if h.kind() == kind {
            return Some(h);
        }
        if prof > 1 {
            if let Some(x) = hijo_de_tipo(&h, kind, prof - 1) {
                return Some(x);
            }
        }
    }
    None
}

fn es_identificador(k: &str) -> bool {
    matches!(
        k,
        "identifier" | "type_identifier" | "field_identifier" | "property_identifier" | "name" | "simple_identifier" | "constant"
            | "namespace_identifier" | "destructor_name" | "operator_name" | "private_property_identifier" | "word"
    )
}

/// El último identificador dentro de un nodo compuesto (`a::b::c`, `obj:metodo`, `M.f`).
fn ultimo_identificador(n: Node, src: &[u8]) -> Option<String> {
    if es_identificador(n.kind()) || n.named_child_count() == 0 {
        return n.utf8_text(src).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    }
    let mut c = n.walk();
    let hijos: Vec<Node> = n.named_children(&mut c).collect();
    hijos.into_iter().rev().find_map(|h| ultimo_identificador(h, src))
}

/// El nombre de una declaración, mirando los campos habituales de cada gramática.
/// Si la gramática cortó el identificador en una letra que no entiende (`_golpe_daña`), se completa.
fn nombre_de(n: Node, src: &[u8]) -> Option<String> {
    if n.kind() == "constructor_definition" {
        return Some("_init".into());
    }
    let base = nombre_crudo(n, src)?;
    Some(completar(n, src, base))
}

fn completar(n: Node, src: &[u8], base: String) -> String {
    let texto = std::str::from_utf8(&src[n.start_byte()..n.end_byte()]).unwrap_or("");
    let Some(i) = texto.find(&base) else { return base };
    let resto = &texto[i + base.len()..];
    let extra: String = resto.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    base + &extra
}

fn nombre_crudo(n: Node, src: &[u8]) -> Option<String> {
    if let Some(x) = n.child_by_field_name("name") {
        return ultimo_identificador(x, src);
    }
    // C/C++: el nombre vive en el declarador (`int *f(...)`, `A::f`).
    if let Some(d) = n.child_by_field_name("declarator") {
        return nombre_crudo(d, src).or_else(|| ultimo_identificador(d, src));
    }
    // Dart: dentro de la firma; GDScript class_name; lo que sea el primer identificador.
    let mut c = n.walk();
    for h in n.named_children(&mut c) {
        if h.kind().ends_with("_signature") || h.kind() == "function_declarator" {
            if let Some(x) = nombre_crudo(h, src) {
                return Some(x);
            }
        }
        if es_identificador(h.kind()) {
            return h.utf8_text(src).ok().map(str::to_string);
        }
    }
    None
}

/// La declaración hasta donde empieza el cuerpo, en una línea (aunque ocupe varias).
fn firma_de(n: Node, src: &str) -> String {
    let texto = &src[n.byte_range()];
    let corte = match n.child_by_field_name("body") {
        Some(b) if b.start_byte() > n.start_byte() => b.start_byte() - n.start_byte(),
        _ => texto.find('\n').unwrap_or(texto.len()),
    };
    let cabeza = &texto[..corte.min(texto.len())];
    // Firmas de varias líneas: hasta 6 líneas, juntas en una.
    let unida: String = cabeza.lines().take(6).map(str::trim).collect::<Vec<_>>().join(" ");
    recortar(unida.trim_end_matches(['{', ':', ' ', '=']).trim(), 200)
}

/// El comentario de documentación pegado arriba (o el docstring de Python).
fn doc_de(l: Lenguaje, n: Node, src: &str) -> String {
    // Lo que envuelve a la declaración (export, decoradores, atributos) cuenta como parte de ella.
    let mut base = n;
    while let Some(p) = base.parent() {
        if matches!(p.kind(), "export_statement" | "decorated_definition" | "lexical_declaration" | "variable_declaration" | "annotated_definition") {
            base = p;
        } else {
            break;
        }
    }
    let mut lineas: Vec<String> = Vec::new();
    let mut fila = base.start_position().row;
    let mut prev = base.prev_sibling();
    while let Some(p) = prev {
        let es_coment = p.kind().contains("comment");
        let es_atributo = matches!(p.kind(), "attribute_item" | "decorator" | "annotation" | "marker_annotation");
        if !(es_coment || es_atributo) || p.end_position().row + 1 < fila {
            break;
        }
        if es_coment {
            lineas.push(src[p.byte_range()].to_string());
        }
        fila = p.start_position().row;
        prev = p.prev_sibling();
    }
    lineas.reverse();
    let mut doc = limpiar_comentario(&lineas.join("\n"));
    if doc.is_empty() && l == Lenguaje::Python {
        // Docstring: primera sentencia del cuerpo, si es un texto.
        if let Some(b) = n.child_by_field_name("body") {
            if let Some(s) = b.named_child(0).filter(|s| s.kind() == "expression_statement").and_then(|s| s.named_child(0)).filter(|s| s.kind() == "string") {
                doc = src[s.byte_range()].trim_matches(|c| c == '"' || c == '\'').trim().to_string();
            }
        }
    }
    recortar(doc.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ").as_str(), 300)
}

fn limpiar_comentario(t: &str) -> String {
    t.lines()
        .map(|l| {
            let l = l.trim();
            let l = l.trim_start_matches("/**").trim_start_matches("/*!").trim_start_matches("/*").trim_end_matches("*/");
            let l = l.trim_start_matches("///").trim_start_matches("//!").trim_start_matches("//");
            let l = l.trim_start_matches("##").trim_start_matches('#').trim_start_matches("--").trim_start_matches('*');
            l.trim().to_string()
        })
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

struct Recorrido<'a> {
    l: Lenguaje,
    src: &'a str,
    out: Vec<Simbolo>,
    /// GDScript: el `class_name` del archivo, contenedor de sus funciones.
    clase_archivo: Option<String>,
}

impl Recorrido<'_> {
    fn visitar(&mut self, n: Node, contenedor: Option<&str>) {
        let bytes = self.src.as_bytes();
        let mut nuevo_contenedor: Option<String> = None;
        if let Some((mut tipo, contiene)) = clase_de(self.l, &n, bytes) {
            if let Some(nombre) = nombre_de(n, bytes).filter(|x| !x.is_empty() && x.len() <= 80) {
                // Una función dentro de una clase es un método.
                if tipo == TipoSimbolo::Funcion && contenedor.is_some() && self.l != Lenguaje::GdScript {
                    tipo = TipoSimbolo::Metodo;
                }
                // C++ fuera de la clase: `int Caja::cobrar() {…}` es un método de Caja.
                let mut cont = contenedor.map(str::to_string);
                if let Some(d) = n.child_by_field_name("declarator").and_then(|d| hijo_de_tipo(&d, "qualified_identifier", 3).or(Some(d).filter(|d| d.kind() == "function_declarator").and_then(|d| d.child_by_field_name("declarator")).filter(|q| q.kind() == "qualified_identifier"))) {
                    if let Some(scope) = d.child_by_field_name("scope").and_then(|s| ultimo_identificador(s, bytes)) {
                        cont = Some(scope);
                        tipo = TipoSimbolo::Metodo;
                    }
                }
                // Go: el receptor del método.
                if self.l == Lenguaje::Go && n.kind() == "method_declaration" {
                    cont = n.child_by_field_name("receiver").and_then(|r| hijo_de_tipo(&r, "type_identifier", 4)).and_then(|t| t.utf8_text(bytes).ok()).map(str::to_string);
                }
                // Lua: `function obj:metodo()` / `function M.f()`.
                if self.l == Lenguaje::Lua {
                    if let Some(x) = n.child_by_field_name("name").filter(|x| x.kind() != "identifier") {
                        if let Some(t) = x.child_by_field_name("table").and_then(|t| ultimo_identificador(t, bytes)) {
                            cont = Some(t);
                            tipo = TipoSimbolo::Metodo;
                        }
                    }
                }
                // `const f = () => {}`: posición, firma y doc de la declaración entera.
                let nodo = if n.kind() == "variable_declarator" {
                    n.parent().filter(|p| matches!(p.kind(), "lexical_declaration" | "variable_declaration")).unwrap_or(n)
                } else {
                    n
                };
                self.out.push(Simbolo {
                    nombre: nombre.clone(),
                    tipo,
                    linea: inicio_real(nodo) as u32 + 1,
                    linea_fin: Some(nodo.end_position().row as u32 + 1),
                    firma: firma_de(nodo, self.src),
                    doc: doc_de(self.l, nodo, self.src),
                    contenedor: cont,
                });
                // En GDScript, `class_name X` es el contenedor de todo el archivo.
                if self.l == Lenguaje::GdScript && n.kind() == "class_name_statement" {
                    self.clase_archivo = Some(nombre.clone());
                }
                if contiene {
                    nuevo_contenedor = Some(nombre);
                }
            }
            if es_cuerpo_de_funcion(self.l, n.kind()) {
                return; // lo de adentro de una función no es un símbolo del archivo
            }
        }
        // `impl X { … }` de Rust: contenedor que no se guarda como símbolo.
        if self.l == Lenguaje::Rust && n.kind() == "impl_item" {
            nuevo_contenedor = n.child_by_field_name("type").and_then(|t| ultimo_identificador(t, bytes));
        }
        if es_cuerpo_de_funcion(self.l, n.kind()) && clase_de(self.l, &n, bytes).is_none() {
            return;
        }
        let cont = nuevo_contenedor.as_deref().or(contenedor);
        let mut c = n.walk();
        let hijos: Vec<Node> = n.children(&mut c).collect();
        for h in hijos {
            let cont_h = cont.or(self.clase_archivo.as_deref()).map(str::to_string);
            self.visitar(h, cont_h.as_deref());
        }
    }
}

impl ExtractorArbol {
    /// Los símbolos y el árbol, si se puede confiar en él (si el archivo cayó a las regex, `None`).
    fn simbolos_y_arbol(&self, lenguaje: Lenguaje, texto: &str) -> (Vec<Simbolo>, Option<Tree>) {
        if texto.len() > 2_000_000 {
            return (self.regex.extraer(lenguaje, texto), None);
        }
        let tsx = lenguaje == Lenguaje::TypeScript && (texto.contains("/>") || texto.contains("</"));
        let Some(arbol) = analizar(lenguaje, texto, tsx).or_else(|| if tsx { analizar(lenguaje, texto, false) } else { None }) else {
            return (self.regex.extraer(lenguaje, texto), None);
        };
        let raiz = arbol.root_node();
        let mut r = Recorrido { l: lenguaje, src: texto, out: Vec::new(), clase_archivo: None };
        r.visitar(raiz, None);
        // Donde la gramática no entendió (sintaxis nueva, macros), lo que vea la regex en esa zona se suma.
        if raiz.has_error() {
            let mut zonas = Vec::new();
            zonas_con_error(raiz, &mut zonas);
            if !zonas.is_empty() {
                for s in self.regex.extraer(lenguaje, texto) {
                    let dentro = zonas.iter().any(|(a, b)| s.linea >= *a && s.linea <= *b);
                    let ya = r.out.iter().any(|x| x.nombre == s.nombre && x.linea.abs_diff(s.linea) <= 3);
                    if dentro && !ya {
                        r.out.push(s);
                    }
                }
                r.out.sort_by_key(|s| s.linea);
            }
        }
        // Si el árbol salió muy roto (gramática que no entiende el archivo), las regex lo hacen mejor.
        let errores = raiz.has_error() && contar_errores(raiz) * 20 > texto.lines().count().max(1);
        if errores || (r.out.is_empty() && texto.lines().count() > 30) {
            let por_regex = self.regex.extraer(lenguaje, texto);
            if por_regex.len() > r.out.len() {
                return (por_regex, None);
            }
        }
        let confiable = !errores;
        (r.out, confiable.then_some(arbol))
    }
}

impl ExtractorSimbolos for ExtractorArbol {
    fn extraer(&self, lenguaje: Lenguaje, texto: &str) -> Vec<Simbolo> {
        self.simbolos_y_arbol(lenguaje, texto).0
    }

    /// Con el mismo árbol de los símbolos, los usos saltan comentarios y textos. Sin árbol confiable
    /// (sin gramática, archivo enorme o muy roto), los usos son léxicos como siempre.
    fn analizar(&self, lenguaje: Lenguaje, texto: &str) -> (Vec<Simbolo>, Vec<String>) {
        let (simbolos, arbol) = self.simbolos_y_arbol(lenguaje, texto);
        let mut tapar = Vec::new();
        if let Some(a) = &arbol {
            rangos_sin_codigo(a.root_node(), &mut tapar);
        }
        (simbolos, identificadores_sin(texto, &tapar))
    }

    fn sin_codigo(&self, lenguaje: Lenguaje, texto: &str) -> Vec<(usize, usize)> {
        let mut tapar = Vec::new();
        if let (_, Some(a)) = self.simbolos_y_arbol(lenguaje, texto) {
            rangos_sin_codigo(a.root_node(), &mut tapar);
        }
        tapar
    }
}

/// Si un nodo es un comentario.
fn es_comentario(k: &str) -> bool {
    k.contains("comment")
}

/// Si un nodo es un texto literal (cadena, docstring, bloque de texto).
fn es_texto(k: &str) -> bool {
    (k.contains("string") && !es_incrustado(k)) || k == "text_block" || k == "char_literal"
}

/// Si el nodo es código incrustado en un texto (`${f()}`, `{x}` de f-strings, `$x` de Dart/Kotlin).
/// Las gramáticas lo llaman `*interpolation*` o `*substitution*`; `template_chars` (Dart) es texto.
fn es_incrustado(k: &str) -> bool {
    k.contains("interpolation") || k.contains("substitution")
}

/// Si dentro del nodo hay código incrustado, a cualquier profundidad.
fn tiene_codigo_dentro(n: Node) -> bool {
    let mut c = n.walk();
    let hijos: Vec<Node> = n.named_children(&mut c).collect();
    hijos.into_iter().any(|h| es_incrustado(h.kind()) || tiene_codigo_dentro(h))
}

/// Rangos de bytes que no son código: comentarios enteros y textos (salvo su código incrustado).
fn rangos_sin_codigo(n: Node, out: &mut Vec<(usize, usize)>) {
    let k = n.kind();
    let mut c = n.walk();
    if es_comentario(k) || (es_texto(k) && !tiene_codigo_dentro(n)) {
        out.push((n.start_byte(), n.end_byte()));
    } else if es_texto(k) {
        // Texto con código adentro: se tapa todo menos lo incrustado (y los envoltorios que lo contienen).
        for h in n.children(&mut c) {
            if es_incrustado(h.kind()) || (es_texto(h.kind()) && tiene_codigo_dentro(h)) {
                rangos_sin_codigo(h, out);
            } else {
                out.push((h.start_byte(), h.end_byte()));
            }
        }
    } else {
        // Código (también lo incrustado): se recorre.
        for h in n.children(&mut c) {
            rangos_sin_codigo(h, out);
        }
    }
}

fn contar_errores(n: Node) -> usize {
    let mut total = usize::from(n.is_error() || n.is_missing());
    let mut c = n.walk();
    for h in n.children(&mut c) {
        if h.has_error() || h.is_error() || h.is_missing() {
            total += contar_errores(h);
        }
    }
    total
}

/// Filas (desde 1) de los nodos con error del árbol, sin abrir los que ya son error.
fn zonas_con_error(n: Node, out: &mut Vec<(u32, u32)>) {
    if n.is_error() || n.is_missing() {
        // La gramática suele romper la declaración entera que contiene el error: se toma su contenedor.
        let z = n.parent().filter(|p| p.parent().is_some()).unwrap_or(n);
        out.push((z.start_position().row as u32 + 1, z.end_position().row as u32 + 1));
        return;
    }
    let mut c = n.walk();
    for h in n.children(&mut c) {
        if h.has_error() || h.is_error() || h.is_missing() {
            zonas_con_error(h, out);
        }
    }
}

/// Fila donde empieza la declaración en sí, sin los atributos, anotaciones o comentarios que el
/// nodo incluye adelante (`[Theory]` de C#, `@Override` de Java dentro de `modifiers`).
fn inicio_real(n: Node) -> usize {
    let mut c = n.walk();
    for h in n.children(&mut c) {
        let k = h.kind();
        let adorno = k.contains("attribute") || k.contains("annotation") || k.contains("decorator") || k.contains("comment");
        if k == "modifiers" {
            // Java/Kotlin: las anotaciones van dentro de los modificadores.
            let mut c2 = h.walk();
            let primero = h.children(&mut c2).find(|x| !(x.kind().contains("annotation") || x.kind().contains("comment")));
            return primero.map(|x| x.start_position().row).unwrap_or(h.end_position().row);
        }
        if !adorno {
            return h.start_position().row;
        }
    }
    n.start_position().row
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn usos(l: Lenguaje, t: &str) -> Vec<String> {
        ExtractorArbol::new().analizar(l, t).1
    }

    #[test]
    fn los_usos_no_cuentan_comentarios_ni_textos() {
        let rust = "/// Llama a DocTipo.
fn f() {
    // revisar GuardarPartida
    let a = \"GuardarPartida falló\";
    CargarPartida::new();
}
";
        let u = usos(Lenguaje::Rust, rust);
        assert!(u.contains(&"CargarPartida".to_string()), "{u:?}");
        assert!(!u.iter().any(|x| x == "GuardarPartida" || x == "DocTipo"), "{u:?}");
    }

    #[test]
    fn la_interpolacion_si_es_codigo() {
        let js = "// MencionTipo
const t = `total: ${CalcularTotal()} de TextoSuelto`;
";
        let u = usos(Lenguaje::JavaScript, js);
        assert!(u.contains(&"CalcularTotal".to_string()), "{u:?}");
        assert!(!u.iter().any(|x| x == "MencionTipo" || x == "TextoSuelto"), "{u:?}");
    }

    #[test]
    fn docstrings_y_comentarios_de_otros_lenguajes() {
        let py = "def f():
    \"\"\"Usa ViejaClase.\"\"\"
    # OtraMencion
    return NuevaClase()
";
        let u = usos(Lenguaje::Python, py);
        assert_eq!(u, vec!["NuevaClase"], "{u:?}");
        let dart = "void f() {
  // MencionDart
  print('TextoDart');
  final x = UsoDart();
}
";
        let u = usos(Lenguaje::Dart, dart);
        assert!(u.contains(&"UsoDart".to_string()) && !u.iter().any(|x| x == "MencionDart" || x == "TextoDart"), "{u:?}");
    }

    #[test]
    fn interpolacion_en_cada_lenguaje() {
        // (lenguaje, código, uso real dentro del texto, mención que no es uso)
        let casos = [
            (Lenguaje::Python, "x = f\"total {CalcularPy()} en MencionPy\"\n", "CalcularPy", "MencionPy"),
            (Lenguaje::Dart, "void f() { print('total ${CalcularDart()} en MencionDart'); }\n", "CalcularDart", "MencionDart"),
            (Lenguaje::Kotlin, "fun f() { println(\"total ${CalcularKt()} en MencionKt\") }\n", "CalcularKt", "MencionKt"),
            (Lenguaje::CSharp, "class A { void F() { var s = $\"total {CalcularCs()} en MencionCs\"; } }\n", "CalcularCs", "MencionCs"),
            (Lenguaje::TypeScript, "const s: string = `total ${CalcularTs()} en MencionTs`;\n", "CalcularTs", "MencionTs"),
        ];
        for (l, codigo, uso, mencion) in casos {
            let u = usos(l, codigo);
            assert!(u.iter().any(|x| x == uso), "{l:?}: falta {uso} en {u:?}");
            assert!(!u.iter().any(|x| x == mencion), "{l:?}: {mencion} es texto, no uso: {u:?}");
        }
    }

    #[test]
    fn comentarios_y_textos_de_go_gdscript_y_lua() {
        let casos = [
            (Lenguaje::Go, "package m\n// MencionGo\nfunc f() { s := \"TextoGo\"; UsoGo() }\n", "UsoGo", ["MencionGo", "TextoGo"]),
            (Lenguaje::GdScript, "extends Node\n# MencionGd\nfunc f():\n\tvar s = \"TextoGd\"\n\tUsoGd.new()\n", "UsoGd", ["MencionGd", "TextoGd"]),
            (Lenguaje::Lua, "-- MencionLua\nlocal s = \"TextoLua\"\nUsoLua.crear()\n", "UsoLua", ["MencionLua", "TextoLua"]),
        ];
        for (l, codigo, uso, no) in casos {
            let u = usos(l, codigo);
            assert!(u.iter().any(|x| x == uso), "{l:?}: falta {uso} en {u:?}");
            assert!(!u.iter().any(|x| no.contains(&x.as_str())), "{l:?}: {u:?}");
        }
    }

    #[test]
    fn analizar_da_los_mismos_simbolos_que_extraer() {
        let rust = "pub struct Caja;
impl Caja {
    pub fn cobrar(&self) {}
}
";
        let e = ExtractorArbol::new();
        assert_eq!(e.analizar(Lenguaje::Rust, rust).0, e.extraer(Lenguaje::Rust, rust));
    }

    fn sacar(l: Lenguaje, t: &str) -> Vec<Simbolo> {
        ExtractorArbol::new().extraer(l, t)
    }
    fn buscar<'a>(v: &'a [Simbolo], n: &str) -> &'a Simbolo {
        v.iter().find(|s| s.nombre == n).unwrap_or_else(|| panic!("falta {n}: {v:#?}"))
    }

    #[test]
    fn gdscript_clase_del_archivo_y_nombres_con_enie() {
        let t = "class_name Jugador\nextends Node\n\nsignal murio\nconst VIDA := 3\n\n## Recibe daño.\nfunc recibir_daño(d: int) -> void:\n\tvar x = 1\n\tpass\n\nfunc _init() -> void:\n\tpass\n";
        let v = sacar(Lenguaje::GdScript, t);
        let f = buscar(&v, "recibir_daño");
        assert_eq!((f.linea, f.linea_fin, f.contenedor.as_deref()), (8, Some(10), Some("Jugador")));
        assert_eq!(f.doc, "Recibe daño.");
        assert_eq!(buscar(&v, "murio").tipo, TipoSimbolo::Senal);
        buscar(&v, "_init");
    }

    #[test]
    fn dart_abstractos_y_getters() {
        let t = "abstract class Repo {\n  Future<List<int>> todos();\n  int get total => 3;\n}\n";
        let v = sacar(Lenguaje::Dart, t);
        assert_eq!(buscar(&v, "todos").contenedor.as_deref(), Some("Repo"));
        buscar(&v, "total");
    }

    #[test]
    fn typescript_sin_funciones_locales() {
        let t = "/** Suma. */\nexport const sumar = (a: number, b: number) =>\n  a + b;\nexport function pagina() {\n  const local = () => 1;\n  return local();\n}\nclass Caja {\n  #privado() {}\n  cobrar = () => {};\n}\n";
        let v = sacar(Lenguaje::TypeScript, t);
        let s = buscar(&v, "sumar");
        assert_eq!((s.linea, s.linea_fin, s.doc.as_str()), (2, Some(3), "Suma."));
        assert!(s.firma.starts_with("export const sumar") || s.firma.starts_with("const sumar"), "{}", s.firma);
        assert!(!v.iter().any(|x| x.nombre == "local"), "{v:#?}");
        assert_eq!(buscar(&v, "#privado").contenedor.as_deref(), Some("Caja"));
        assert_eq!(buscar(&v, "cobrar").tipo, TipoSimbolo::Metodo);
    }

    #[test]
    fn python_constantes_y_docstring() {
        let t = "LIMITE = 10\nx = 1\n\nclass Caja:\n    def cobrar(self, m):\n        \"\"\"Cobra un monto.\"\"\"\n        def interna():\n            pass\n        return m\n";
        let v = sacar(Lenguaje::Python, t);
        assert_eq!(buscar(&v, "LIMITE").tipo, TipoSimbolo::Constante);
        assert!(!v.iter().any(|x| x.nombre == "x" || x.nombre == "interna"));
        let c = buscar(&v, "cobrar");
        assert_eq!((c.tipo, c.doc.as_str(), c.contenedor.as_deref()), (TipoSimbolo::Metodo, "Cobra un monto.", Some("Caja")));
    }

    #[test]
    fn cpp_metodo_fuera_de_la_clase_y_csharp_con_atributos() {
        let v = sacar(Lenguaje::Cpp, "class Caja {\n  int cobrar(int m);\n};\nint Caja::cobrar(int m) {\n  return m;\n}\n");
        assert!(v.iter().any(|s| s.nombre == "cobrar" && s.linea == 4 && s.contenedor.as_deref() == Some("Caja")), "{v:#?}");
        let v = sacar(Lenguaje::CSharp, "public class T {\n  [Fact]\n  [InlineData(1)]\n  public void Prueba(int x) { }\n}\n");
        assert_eq!(buscar(&v, "Prueba").linea, 4);
    }

    #[test]
    fn rust_metodos_de_impl() {
        let v = sacar(Lenguaje::Rust, "/// Una caja.\npub struct Caja;\n\nimpl Caja {\n    /// Cobra.\n    pub fn cobrar(&self) -> u32 {\n        fn ayuda() {}\n        1\n    }\n}\n");
        let c = buscar(&v, "cobrar");
        assert_eq!((c.tipo, c.contenedor.as_deref(), c.doc.as_str(), c.linea_fin), (TipoSimbolo::Metodo, Some("Caja"), "Cobra.", Some(9)));
        assert_eq!(buscar(&v, "Caja").doc, "Una caja.");
        assert!(!v.iter().any(|x| x.nombre == "ayuda"));
    }
}
