//! Nodo que cubre una línea de un archivo (para ver por qué el árbol pierde un símbolo).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (ruta, fila): (&str, usize) = (&a[1], a[2].parse().unwrap());
    let t = std::fs::read_to_string(ruta).unwrap();
    let mut p = tree_sitter::Parser::new();
    p.set_language(&tree_sitter_c_sharp::LANGUAGE.into()).unwrap();
    let arbol = p.parse(&t, None).unwrap();
    let mut n = arbol.root_node().descendant_for_point_range(tree_sitter::Point { row: fila - 1, column: 12 }, tree_sitter::Point { row: fila - 1, column: 14 }).unwrap();
    println!("errores en el archivo: {}", arbol.root_node().has_error());
    loop {
        println!("  {} [{}-{}] error={}", n.kind(), n.start_position().row + 1, n.end_position().row + 1, n.is_error());
        match n.parent() { Some(p) => n = p, None => break }
    }
}
