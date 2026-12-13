//! Punta a punta de los respaldos con el binario de verdad: crear → borrar → restaurar → consultar.

use std::path::Path;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_brainhud");
const PALABRA: &str = "zarzamoraquantica";

fn correr(datos: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(BIN).args(args).env("BRAINHUD_DATOS", datos).output().expect("no corrió brainhud");
    let texto = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), texto)
}

fn brainhud(datos: &Path, args: &[&str]) -> String {
    let (bien, texto) = correr(datos, args);
    assert!(bien, "{args:?}: {texto}");
    texto
}

fn escribir(ruta: &Path, texto: &str) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, texto).unwrap();
}

#[test]
fn crear_borrar_restaurar_y_consultar() {
    let tmp = tempfile::tempdir().unwrap();
    let datos = tmp.path().join("datos");
    let proyectos = tmp.path().join("proyectos");
    escribir(&proyectos.join("tienda/README.md"), "# Tienda\n");
    escribir(&datos.join("memory/decision_cobros.md"), &format!("---\nname: cobros\n---\nDecidimos cobrar con {PALABRA}.\n"));
    brainhud(&datos, &["iniciar", "--carpeta", proyectos.to_str().unwrap()]);
    brainhud(&datos, &["indexar"]);
    assert!(brainhud(&datos, &["sobre", PALABRA]).contains("cobros"), "la nota se encuentra antes de nada");

    let hecho = brainhud(&datos, &["respaldo", "crear"]);
    assert!(hecho.contains("Respaldo hecho"), "{hecho}");
    assert!(brainhud(&datos, &["respaldo", "verificar"]).contains("Sano"));

    // Se pierde la memoria.
    std::fs::remove_dir_all(datos.join("memory")).unwrap();
    brainhud(&datos, &["indexar"]);
    assert!(!brainhud(&datos, &["sobre", PALABRA]).contains("cobros"), "borrada, ya no aparece");

    let nombre = std::fs::read_dir(datos.join("respaldos"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.ends_with("-manual"))
        .expect("no quedó el respaldo manual");
    let restaurado = brainhud(&datos, &["respaldo", "restaurar", &nombre]);
    assert!(restaurado.contains("para deshacer"), "{restaurado}");

    brainhud(&datos, &["indexar"]);
    assert!(brainhud(&datos, &["sobre", PALABRA]).contains("cobros"), "restaurada, vuelve a aparecer");
    let lista = brainhud(&datos, &["respaldo", "lista"]);
    assert!(lista.contains("antes-de-restaurar") && lista.contains("manual"), "{lista}");
}

#[test]
fn restaurar_sin_decir_cual_o_uno_danado_no_toca_nada() {
    let tmp = tempfile::tempdir().unwrap();
    let datos = tmp.path().join("datos");
    escribir(&datos.join("memory/nota.md"), "original");
    brainhud(&datos, &["respaldo", "crear"]);
    let carpeta = std::fs::read_dir(datos.join("respaldos")).unwrap().flatten().next().unwrap().path();
    escribir(&carpeta.join("memory/nota.md"), "alterada");
    escribir(&datos.join("memory/nota.md"), "de hoy");

    let (bien, _) = correr(&datos, &["respaldo", "restaurar"]);
    assert!(!bien, "sin decir cuál no restaura");
    let (bien, texto) = correr(&datos, &["respaldo", "restaurar", carpeta.to_str().unwrap()]);
    assert!(!bien && texto.contains("no está sano"), "{texto}");
    assert_eq!(std::fs::read_to_string(datos.join("memory/nota.md")).unwrap(), "de hoy");
}
