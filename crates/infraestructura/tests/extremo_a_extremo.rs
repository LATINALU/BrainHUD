//! De punta a punta: una memoria y dos proyectos inventados → indexar → buscar.

use std::fs;
use std::path::Path;

use brainhud_aplicacion::aprender::RegistrarToque;
use brainhud_aplicacion::codigo::BuscarCodigo;
use brainhud_aplicacion::indexar::Indexar;
use brainhud_aplicacion::salud::RevisarSalud;
use brainhud_aplicacion::sobre::{OpcionesSobre, Sobre};
use brainhud_dominio::aprendizaje::Accion;
use brainhud_dominio::busqueda::Motivo;
use brainhud_dominio::puertos::{FiltroCodigo, RepositorioProyectos};
use brainhud_dominio::simbolo::{Lenguaje, TipoSimbolo};
use brainhud_infraestructura::config::{normalizar, Config};
use brainhud_infraestructura::arbol::ExtractorArbol;
use brainhud_infraestructura::fuente::FuenteDisco;
use brainhud_infraestructura::permiso::Permiso;
use brainhud_infraestructura::sqlite::AlmacenSqlite;

fn escribir(p: &Path, t: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, t).unwrap();
}

fn mundo(raiz: &Path) -> (Config, std::path::PathBuf) {
    let claude = raiz.join("claude");
    let mem = claude.join("projects").join("C--yo").join("memory");
    escribir(
        &mem.join("MEMORY.md"),
        "# Índice\n- [Juego de naves](naves_project.md) — guardado de partida en JSON y cámara que sigue\n",
    );
    escribir(
        &mem.join("naves_project.md"),
        "---\nname: naves-project\ndescription: Juego de naves en Godot con guardado de partida\nmetadata:\n  type: project\n---\n\n# Naves\n\nEl guardado de partida está en `scripts/guardado.gd`.\nEl usuario NO quiere guardar en la nube la partida.\n",
    );
    escribir(&mem.join("huerfana.md"), "---\nname: huerfana\ndescription: x\nmetadata:\n  type: user\n---\nsin índice [[fantasma]]\n");
    escribir(
        &claude.join("skills").join("exportar-excel").join("SKILL.md"),
        "---\nname: exportar-excel\ndescription: Exporta tablas a Excel xlsx con formato\n---\nPasos…\n",
    );

    let proyectos = raiz.join("escritorio");
    let naves = proyectos.join("Naves");
    escribir(&naves.join("project.godot"), "[application]\n");
    escribir(&naves.join("README.md"), "# Naves\n\nShooter de naves en Godot 4.\n");
    escribir(
        &naves.join("scripts").join("guardado.gd"),
        "class_name Guardado\n\n## Guarda la partida en user://partida.json.\nfunc guardar_partida(datos: Dictionary) -> void:\n\tvar f := FileAccess.open(\"user://partida.json\", FileAccess.WRITE)\n\tf.store_string(JSON.stringify(datos))\n\nfunc cargar_partida() -> Dictionary:\n\treturn {}\n",
    );
    escribir(&naves.join("addons").join("ajeno").join("plugin.gd"), "func guardar_partida():\n\tpass\n");
    let caja = proyectos.join("Caja");
    escribir(&caja.join("Cargo.toml"), "[package]\nname = \"caja\"\n");
    escribir(
        &caja.join("src").join("lib.rs"),
        "/// Repositorio de ventas en SQLite.\npub struct VentasSqlite {\n    con: u8,\n}\n\nimpl VentasSqlite {\n    /// Guarda una venta con su ticket.\n    pub fn save_sale(&self) {}\n}\n",
    );
    escribir(&caja.join("node_modules").join("x").join("index.js"), "function saveGame() {}\n");
    // Una carpeta sin código no es proyecto.
    escribir(&proyectos.join("Fotos").join("a.txt"), "x");

    let config = Config { raices_proyectos: vec![normalizar(&proyectos)], permiso: Some(Permiso::todo()), ..Config::default() };
    (config, claude)
}

#[test]
fn indexa_y_encuentra() {
    let tmp = tempfile::tempdir().unwrap();
    let (config, claude) = mundo(tmp.path());
    let fuente = FuenteDisco::new(config, None).con_carpeta_claude(claude).con_casa(tmp.path().join("casa"));
    let almacen = AlmacenSqlite::abrir(&tmp.path().join("datos").join("b.db")).unwrap();
    let extractor = ExtractorArbol::new();
    let indexar = Indexar { almacen: &almacen, fuente: &fuente, extractor: &extractor, solo_proyecto: None, hilos: 2 };

    let inf = indexar.ejecutar(&mut |_| {}).unwrap();
    assert_eq!(inf.proyectos, 2, "Fotos no es proyecto");
    assert_eq!(inf.archivos_total, 2, "addons/ y node_modules/ no cuentan: {inf:?}");
    assert_eq!(inf.habilidades, 1);
    assert_eq!(inf.notas_total, 4, "3 de memoria + README de Naves: {inf:?}");

    // Segunda pasada: nada cambió.
    let inf2 = indexar.ejecutar(&mut |_| {}).unwrap();
    assert_eq!((inf2.notas_cambiadas, inf2.archivos_cambiados), (0, 0));

    // Código: en español encuentra el guardado; en inglés-español cruza idioma.
    let buscar = BuscarCodigo { almacen: &almacen };
    let r = buscar.ejecutar("guardar partida", &FiltroCodigo::default(), None, 5).unwrap();
    assert_eq!(r[0].ubicado.simbolo.nombre, "guardar_partida");
    assert_eq!(r[0].ubicado.simbolo.contenedor.as_deref(), Some("Guardado"));
    assert_eq!(r[0].ubicado.simbolo.doc, "Guarda la partida en user://partida.json.");
    let r = buscar.ejecutar("guardar venta", &FiltroCodigo::default(), None, 5).unwrap();
    assert_eq!(r[0].ubicado.simbolo.nombre, "save_sale", "sinónimos: {r:?}");
    let solo_rust = FiltroCodigo { lenguaje: Some(Lenguaje::Rust), tipo: Some(TipoSimbolo::Estructura), ..Default::default() };
    let r = buscar.ejecutar("ventas", &solo_rust, None, 5).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].ubicado.simbolo.nombre, "VentasSqlite");

    // Sobre: la nota llega por el índice, con su decisión y el código citado.
    let sobre = Sobre { almacen: &almacen, ahora: 1_000 };
    let inf = sobre.ejecutar("guardado de partida en la nube", &OpcionesSobre::default()).unwrap();
    let primera = &inf.leer_primero[0];
    assert!(primera.ruta.ends_with("naves_project.md"), "{inf:#?}");
    assert!(primera.motivos.iter().any(|m| matches!(m, Motivo::Indice(_))));
    assert!(inf.decisiones.iter().any(|d| d.texto.contains("NO quiere")));
    assert!(inf.codigo_citado.contains(&"scripts/guardado.gd".to_string()));
    assert!(inf.codigo_reusable.iter().any(|s| s.ubicado.simbolo.nombre == "guardar_partida"));
    assert!(inf.relevancia > 0.6);

    let habs = sobre.ejecutar("exportar a excel", &OpcionesSobre::default()).unwrap();
    assert_eq!(habs.habilidades[0].nombre, "exportar-excel");

    // Salud: la nota huérfana y su enlace roto.
    let p = RevisarSalud { almacen: &almacen }.ejecutar().unwrap();
    assert!(p.iter().any(|x| x.regla == "sin_indice" && x.ruta.ends_with("huerfana.md")));
    assert!(p.iter().any(|x| x.regla == "enlace_roto" && x.ruta.ends_with("huerfana.md")));

    // Aprendizaje: leer dos notas juntas las une y la segunda aparece como «aprendida».
    let nota = normalizar(&tmp.path().join("claude/projects/C--yo/memory/naves_project.md"));
    let otra = normalizar(&tmp.path().join("claude/projects/C--yo/memory/huerfana.md"));
    let reg = RegistrarToque { almacen: &almacen };
    for i in 0..3 {
        reg.ejecutar("s", &nota, Accion::Leer, 900 + i * 2).unwrap();
        reg.ejecutar("s", &otra, Accion::Leer, 901 + i * 2).unwrap();
    }
    let inf = sobre.ejecutar("guardado de partida", &OpcionesSobre::default()).unwrap();
    assert!(
        inf.leer_primero.iter().any(|n| n.ruta == otra && n.motivos.iter().any(|m| matches!(m, Motivo::Aprendido(_)))),
        "{:#?}",
        inf.leer_primero
    );

    // Borrar un archivo lo saca del índice.
    fs::remove_file(tmp.path().join("escritorio/Caja/src/lib.rs")).unwrap();
    let inf3 = indexar.ejecutar(&mut |_| {}).unwrap();
    assert_eq!(inf3.archivos_borrados, 1);
    let caja = almacen.proyecto("caja").unwrap().unwrap();
    assert_eq!(caja.simbolos, 0);
}

#[test]
fn encuentra_proyectos_sin_configurar() {
    let tmp = tempfile::tempdir().unwrap();
    let casa = tmp.path();
    escribir(&casa.join("code").join("uno").join("Cargo.toml"), "[package]\nname = \"uno\"\n");
    escribir(&casa.join("Escritorio").join("x.txt"), "x");
    escribir(&casa.join("source").join("repos").join("dos").join("go.mod"), "module dos\n");
    let raices = brainhud_infraestructura::config::raices_de_fabrica(casa);
    let tiene = |n: &str| raices.iter().any(|r| r.to_lowercase().ends_with(n));
    assert!(tiene("/code") && tiene("/escritorio") && tiene("/source/repos"), "{raices:?}");
    assert!(!tiene("/desktop") && !tiene("/projects"), "solo las que existen: {raices:?}");

    // Las charlas guardadas de Claude dicen dónde se trabajó.
    let claude = casa.join(".claude");
    let app = casa.join("otros").join("app");
    escribir(&app.join(".git").join("HEAD"), "ref: refs/heads/main\n");
    escribir(&app.join("src").join("caja.py"), "def cobrar(monto):\n    return monto\n");
    let cwd = app.join("src").to_string_lossy().replace('\\', "\\\\");
    escribir(&claude.join("projects").join("p").join("s.jsonl"), &format!("{{\"type\":\"user\",\"cwd\":\"{cwd}\"}}\n"));
    let cwds = brainhud_infraestructura::fuente::carpetas_de_charlas(&claude);
    assert_eq!(cwds.len(), 1, "{cwds:?}");
    let config = Config { raices_proyectos: vec![], permiso: Some(Permiso::todo()), ..Config::default() };
    let fuente = FuenteDisco::new(config, None).con_carpeta_claude(claude).con_casa(tmp.path().join("casa"));
    use brainhud_dominio::puertos::FuenteConocimiento;
    let ps = fuente.proyectos().unwrap();
    assert_eq!(ps.len(), 1, "{ps:?}");
    assert_eq!(ps[0].nombre, "app", "sube de src/ a la carpeta con .git");
}

#[test]
fn grafo_mapa_impacto_y_pruebas() {
    let tmp = tempfile::tempdir().unwrap();
    let raiz = tmp.path().join("escritorio");
    let juego = raiz.join("Juego");
    escribir(&juego.join("project.godot"), "[application]\n");
    escribir(&juego.join("dominio").join("partida.gd"), "class_name Partida\n\nfunc calcular_dano(base: int) -> int:\n\treturn base * 2\n");
    escribir(&juego.join("juego").join("combate.gd"), "func golpear():\n\tvar d := Partida.calcular_dano(3)\n");
    escribir(&juego.join("ui").join("hud.gd"), "class_name HudVida\n\nfunc pintar():\n\tvar p := Partida.new()\n");
    escribir(&juego.join("dominio").join("efectos.gd"), "func brillar():\n\tvar h := HudVida.new()\n");
    escribir(&juego.join("test").join("pruebas_partida.gd"), "func probar():\n\tassert(Partida.calcular_dano(1) == 2)\n");
    escribir(&juego.join("test").join("diag_balance.gd"), "func barrer():\n\tPartida.calcular_dano(9)\n");
    let config = Config { raices_proyectos: vec![normalizar(&raiz)], permiso: Some(Permiso::todo()), ..Config::default() };
    let fuente = FuenteDisco::new(config, None).con_carpeta_claude(tmp.path().join("sin-claude")).con_casa(tmp.path().join("casa"));
    let almacen = AlmacenSqlite::abrir(&tmp.path().join("b.db")).unwrap();
    let extractor = ExtractorArbol::new();
    Indexar { almacen: &almacen, fuente: &fuente, extractor: &extractor, solo_proyecto: None, hilos: 1 }
        .ejecutar(&mut |_| {})
        .unwrap();

    use brainhud_aplicacion::grafo;
    // El mapa empieza por lo que todos usan, y no muestra pruebas.
    let m = grafo::mapa(&almacen, "juego", 10).unwrap();
    assert!(m.entradas[0].ruta.ends_with("dominio/partida.gd"), "{:?}", m.entradas.iter().map(|e| &e.ruta).collect::<Vec<_>>());
    assert!(m.entradas.iter().all(|e| !e.ruta.contains("/test/")));

    // Impacto: quién usa calcular_dano, separando las pruebas.
    let i = grafo::impacto(&almacen, "calcular_dano", Some("juego")).unwrap();
    assert_eq!(i.len(), 1);
    assert_eq!(i[0].usan.len(), 1);
    assert!(i[0].usan[0].ends_with("juego/combate.gd"));
    assert_eq!(i[0].pruebas.len(), 2);

    // Pruebas para un cambio en partida.gd: la prueba sí, el diagnóstico aparte, con comando de Godot.
    let cambiado = normalizar(&juego.join("dominio").join("partida.gd"));
    let leer = |r: &str| fs::read_to_string(r).ok();
    let plan = grafo::pruebas_para(&almacen, "juego", &[cambiado], &leer).unwrap();
    assert_eq!(plan.pruebas.len(), 1, "{plan:?}");
    assert!(plan.pruebas[0].0.ends_with("test/pruebas_partida.gd"));
    assert!(plan.diagnosticos.iter().any(|d| d.ends_with("diag_balance.gd")));
    assert_eq!(plan.comandos, vec!["godot --headless --path . -s res://test/pruebas_partida.gd"]);
    assert!(plan.sin_cubrir.is_empty());

    // Guardián: el dominio usa una clase de la UI; la UI usando el dominio está bien.
    use brainhud_aplicacion::arquitectura;
    let inf = arquitectura::auditar(&almacen, "juego", &leer).unwrap();
    assert_eq!(inf.reglas.as_ref().unwrap().origen, "detectadas (DDD)");
    assert_eq!(inf.violaciones.len(), 1, "{:?}", inf.violaciones);
    assert!(inf.violaciones[0].archivo.ends_with("dominio/efectos.gd") && inf.violaciones[0].usa == "HudVida");
    // Una edición que no toca esa línea no avisa; una que la agrega, sí.
    let efectos = normalizar(&juego.join("dominio").join("efectos.gd"));
    assert!(arquitectura::revisar_edicion(&almacen, "juego", &efectos, Some("func otra():"), &leer).unwrap().is_empty());
    assert_eq!(arquitectura::revisar_edicion(&almacen, "juego", &efectos, Some("\tvar h := HudVida.new()"), &leer).unwrap().len(), 1);
}

#[test]
fn sin_permiso_no_lee_nada_de_la_persona() {
    let tmp = tempfile::tempdir().unwrap();
    let (config, claude) = mundo(tmp.path());
    let datos = tmp.path().join("datos");
    // La memoria propia de BrainHUD sí se lee: la escriben los agentes con `recordar`.
    escribir(&datos.join("memory").join("decision.md"), "---
name: decision
description: usar SQLite
metadata:
  type: project
---
Usamos SQLite.
");
    // Un agente cualquiera con su memoria global.
    escribir(&tmp.path().join(".gemini").join("GEMINI.md"), "# Reglas
Nunca borrar datos.
");
    let sin = Config { permiso: None, ..config.clone() };
    let fuente = FuenteDisco::new(sin, None).con_carpeta_claude(claude.clone()).con_datos(datos.clone()).con_casa(tmp.path().to_path_buf());
    use brainhud_dominio::puertos::FuenteConocimiento;
    assert!(fuente.proyectos().unwrap().is_empty(), "sin permiso no hay proyectos");
    let docs = fuente.documentos().unwrap();
    assert_eq!(docs.len(), 1, "solo la memoria propia: {:?}", docs.iter().map(|d| &d.ruta).collect::<Vec<_>>());
    assert!(docs[0].ruta.ends_with("memory/decision.md"));
    assert!(fuente.habilidades().unwrap().is_empty(), "sin permiso, ni las skills de la persona");

    // Con permiso solo para Gemini: su GEMINI.md entra, la memoria de Claude no.
    let solo_gemini = Config { permiso: Some(Permiso { concedido: true, cuando: 1, memorias: vec!["gemini".into()] }), ..config };
    let fuente = FuenteDisco::new(solo_gemini, None).con_carpeta_claude(claude).con_datos(datos).con_casa(tmp.path().to_path_buf());
    let docs = fuente.documentos().unwrap();
    assert!(docs.iter().any(|d| d.ruta.ends_with(".gemini/GEMINI.md")));
    assert!(!docs.iter().any(|d| d.ruta.contains("/claude/projects/")), "la memoria de Claude no se permitió");
    assert_eq!(fuente.proyectos().unwrap().len(), 2);
}

#[test]
fn medico_compara_con_git_y_el_codigo() {
    let tmp = tempfile::tempdir().unwrap();
    let raiz = tmp.path().join("escritorio");
    let app = raiz.join("Tienda");
    escribir(&app.join("Cargo.toml"), "[package]\nname = \"tienda\"\n");
    // `cobrar` está en la línea 5; la nota dirá línea 1.
    escribir(&app.join("src").join("caja.rs"), "// caja\n\n/// cobro\n\npub fn cobrar() {}\n");
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git").arg("-C").arg(&app).args(args).output().map(|o| o.status.success()).unwrap_or(false);
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["-c", "user.name=t", "-c", "user.email=t@t", "add", "."]);
    git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "uno"]);
    let hash = String::from_utf8(std::process::Command::new("git").arg("-C").arg(&app).args(["rev-parse", "--short", "HEAD"]).output().unwrap().stdout).unwrap();
    let hash = hash.trim();
    let mem = tmp.path().join("claude").join("projects").join("p").join("memory");
    escribir(
        &mem.join("tienda_project.md"),
        &format!(
            "---\nname: tienda\ndescription: la Tienda\nmetadata:\n  type: project\n---\n\nCommit {hash} y el commit 1234abcd.\n`cobrar` en src/caja.rs:1\nVer src/caja.rs:99\nY src/borrado.rs que ya no está.\n"
        ),
    );
    let config = Config { raices_proyectos: vec![normalizar(&raiz)], permiso: Some(Permiso::todo()), ..Config::default() };
    let fuente = FuenteDisco::new(config, None).con_carpeta_claude(tmp.path().join("claude")).con_casa(tmp.path().join("casa"));
    let almacen = AlmacenSqlite::abrir(&tmp.path().join("b.db")).unwrap();
    Indexar { almacen: &almacen, fuente: &fuente, extractor: &ExtractorArbol::new(), solo_proyecto: None, hilos: 1 }
        .ejecutar(&mut |_| {})
        .unwrap();
    let repos = brainhud_infraestructura::git::LectorGit::default();
    let p = brainhud_aplicacion::medico::RevisarCitas { almacen: &almacen, repos: &repos }.ejecutar().unwrap();
    let regla = |r: &str| p.iter().filter(|x| x.regla == r).map(|x| x.mensaje.clone()).collect::<Vec<_>>();
    let commits = regla("commit_inexistente");
    assert_eq!(commits.len(), 1, "{p:#?}");
    assert!(commits[0].contains("1234abcd") && !commits[0].contains(hash), "el real no se acusa: {commits:?}");
    assert!(regla("linea_fuera").iter().any(|m| m.contains("caja.rs:99")), "{p:#?}");
    assert!(regla("ancla_corrida").iter().any(|m| m.contains("`cobrar`") && m.contains("línea 5")), "{p:#?}");
    assert!(regla("archivo_inexistente").iter().any(|m| m.contains("src/borrado.rs")), "{p:#?}");
}
