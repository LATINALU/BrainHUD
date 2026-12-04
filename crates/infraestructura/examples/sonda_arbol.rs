//! Imprime el árbol sintáctico de fragmentos típicos (para escribir el extractor sin adivinar).
fn main() {
    let casos: Vec<(&str, tree_sitter::Language, &str)> = vec![
        ("gdscript", tree_sitter_gdscript::LANGUAGE.into(), "class_name Jugador\nextends Node\n\nsignal murio(causa)\nconst VIDA_MAX := 100\nenum Estado { QUIETO, CORRE }\n\n## Recibe daño.\nfunc recibir(d: int) -> void:\n\tpass\n\nstatic func crear() -> Jugador:\n\treturn null\n\nclass Interna:\n\tfunc hola():\n\t\tpass\n"),
        ("dart", tree_sitter_dart::LANGUAGE.into(), "/// Un socio.\nclass Socio extends Base with M {\n  final String nombre;\n  Socio(this.nombre);\n  /// Cobra.\n  Future<void> cobrar(int monto) async {}\n  int get edad => 3;\n}\nenum Plan { basico }\nmixin M {}\nextension X on String { void y() {} }\ntypedef F = void Function();\nvoid principal() {}\n"),
        ("kotlin", tree_sitter_kotlin_ng::LANGUAGE.into(), "/** Doc */\nclass Caja(val x: Int) {\n  fun cobrar(m: Int): Int { return m }\n}\ninterface Repo { fun guardar() }\nobject Unico {}\nfun suelta() {}\n"),
        ("lua", tree_sitter_lua::LANGUAGE.into(), "-- doc\nfunction M.cobrar(x) end\nlocal function ayuda() end\nfunction obj:metodo() end\n"),
        ("csharp", tree_sitter_c_sharp::LANGUAGE.into(), "/// <summary>Doc</summary>\npublic class Caja : Base {\n  public int Cobrar(int m) { return m; }\n  public Caja() {}\n}\npublic interface IRepo { void Guardar(); }\npublic record Punto(int X);\npublic enum E { A }\n"),
        ("cpp", tree_sitter_cpp::LANGUAGE.into(), "namespace n {\n/// doc\nclass Caja : public Base {\npublic:\n  int cobrar(int m) const;\n  void f() {}\n};\n}\nint Caja::cobrar(int m) const { return m; }\nstatic inline void* ayuda(char **x) { return 0; }\nstruct P { int x; };\n"),
    ];
    for (nombre, lang, codigo) in casos {
        let mut p = tree_sitter::Parser::new();
        p.set_language(&lang).unwrap();
        let t = p.parse(codigo, None).unwrap();
        println!("== {nombre} (errores: {})\n{}\n", t.root_node().has_error(), t.root_node().to_sexp());
    }
}
