//! Punta a punta del acceso remoto (`brainhud serve`), con el binario de verdad:
//! - sin clave o con clave revocada → 401;
//! - una clave de lectura solo ve herramientas que no escriben;
//! - `sobre` y `buscar_codigo` responden con lo compartido;
//! - un proyecto fuera de la lista no aparece en ninguna respuesta;
//! - el contenido de un `.env` falso nunca sale.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const BIN: &str = env!("CARGO_BIN_EXE_brainhud");
const SECRETO_ENV: &str = "valor-super-secreto-del-env-123";

fn brainhud(datos: &Path, args: &[&str]) -> String {
    let out = Command::new(BIN)
        .args(args)
        .env("BRAINHUD_DATOS", datos)
        .output()
        .expect("no corrió brainhud");
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn escribir(ruta: &Path, texto: &str) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, texto).unwrap();
}

fn puerto_libre() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// POST /mcp y devuelve (código HTTP, cuerpo).
fn pedir(puerto: u16, clave: Option<&str>, cuerpo: &Value) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", puerto)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let cuerpo = cuerpo.to_string();
    let auth = clave.map(|c| format!("Authorization: Bearer {c}\r\n")).unwrap_or_default();
    write!(
        s,
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{puerto}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{auth}Content-Length: {}\r\n\r\n{cuerpo}",
        cuerpo.len()
    )
    .unwrap();
    let mut r = String::new();
    s.read_to_string(&mut r).unwrap();
    let codigo = r.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let cuerpo = r.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    (codigo, cuerpo)
}

fn llamar(puerto: u16, clave: &str, herramienta: &str, args: Value) -> String {
    let (c, b) = pedir(
        puerto,
        Some(clave),
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": herramienta, "arguments": args}}),
    );
    assert_eq!(c, 200, "{b}");
    let v: Value = serde_json::from_str(&b).unwrap();
    v.pointer("/result/content/0/text").and_then(|t| t.as_str()).unwrap_or_default().to_string()
}

struct Servidor(Child);

impl Drop for Servidor {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

fn esperar(puerto: u16) {
    let fin = Instant::now() + Duration::from_secs(120);
    while Instant::now() < fin {
        if TcpStream::connect(("127.0.0.1", puerto)).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!("brainhud serve no levantó");
}

#[test]
fn el_servidor_remoto_cumple_sus_garantias() {
    let raiz = tempfile::tempdir().unwrap();
    let datos = raiz.path().join("datos");
    let proyectos = raiz.path().join("proyectos");
    // Proyecto compartido, con un .env que nunca debe salir.
    escribir(&proyectos.join("tienda/pyproject.toml"), "[project]\nname = \"tienda\"\n");
    escribir(
        &proyectos.join("tienda/src/cobros.py"),
        "def procesar_cobro(monto):\n    \"\"\"Cobra al cliente con la pasarela.\"\"\"\n    return monto\n",
    );
    escribir(&proyectos.join("tienda/README.md"), "# Tienda\n\nDecidí cobrar con una pasarela propia.\n");
    escribir(&proyectos.join("tienda/.env"), &format!("PASARELA_TOKEN={SECRETO_ENV}\n"));
    // Proyecto oculto.
    escribir(&proyectos.join("bovedasecreta/pyproject.toml"), "[project]\nname = \"bovedasecreta\"\n");
    escribir(
        &proyectos.join("bovedasecreta/src/boveda.py"),
        "def abrir_boveda_privada():\n    \"\"\"Abre la bóveda.\"\"\"\n    return 1\n",
    );
    for p in ["tienda", "bovedasecreta"] {
        Command::new("git").args(["init", "-q"]).current_dir(proyectos.join(p)).status().ok();
    }

    brainhud(&datos, &["iniciar", "--carpeta", proyectos.to_str().unwrap()]);
    brainhud(&datos, &["indexar"]);
    let salida = brainhud(&datos, &["clave", "crear", "--nombre", "agente"]);
    let clave = salida.split_whitespace().find(|w| w.starts_with("bh_")).expect("no mostró la clave").to_string();

    let puerto = puerto_libre();
    let hijo = Command::new(BIN)
        .args(["serve", "--puerto", &puerto.to_string(), "--proyectos", "tienda"])
        .env("BRAINHUD_DATOS", &datos)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _servidor = Servidor(hijo);
    esperar(puerto);

    // Sin clave y con clave inventada: 401.
    let lista = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    assert_eq!(pedir(puerto, None, &lista).0, 401);
    assert_eq!(pedir(puerto, Some("bh_inventada"), &lista).0, 401);

    // Initialize y herramientas: solo lectura.
    let (c, b) = pedir(
        puerto,
        Some(&clave),
        &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "prueba"}}}),
    );
    assert_eq!(c, 200, "{b}");
    assert!(b.contains("\"protocolVersion\":\"2025-06-18\""));
    let (_, b) = pedir(puerto, Some(&clave), &lista);
    assert!(b.contains("\"sobre\"") && b.contains("\"buscar_codigo\""), "{b}");
    assert!(!b.contains("\"recordar\"") && !b.contains("\"conceder_permiso\""), "{b}");
    assert!(llamar(puerto, &clave, "recordar", json!({"nombre": "x", "descripcion": "x", "cuerpo": "x", "tipo": "user"}))
        .contains("no está permitida"));

    // Lo compartido responde.
    let codigo = llamar(puerto, &clave, "buscar_codigo", json!({"consulta": "procesar cobro"}));
    assert!(codigo.contains("procesar_cobro"), "{codigo}");
    let sobre = llamar(puerto, &clave, "sobre", json!({"tema": "cobrar pasarela"}));
    assert!(sobre.to_lowercase().contains("tienda"), "{sobre}");

    // Lo oculto no existe.
    let del_indice = [
        llamar(puerto, &clave, "proyectos", json!({})),
        llamar(puerto, &clave, "buscar_codigo", json!({"consulta": "abrir boveda privada"})),
        llamar(puerto, &clave, "sobre", json!({"tema": "bóveda"})),
    ]
    .join("\n");
    assert!(!del_indice.to_lowercase().contains("bovedasecreta"), "{del_indice}");
    // Pedir archivos a mano tampoco sirve (el mensaje repite la ruta pedida, nada más).
    let a_mano = [
        llamar(puerto, &clave, "ver_codigo", json!({"ruta": proyectos.join("tienda/.env").to_str().unwrap()})),
        llamar(puerto, &clave, "ver_codigo", json!({"ruta": proyectos.join("bovedasecreta/src/boveda.py").to_str().unwrap()})),
    ]
    .join("\n");
    let todo = format!("{del_indice}\n{a_mano}");
    assert!(!todo.contains("abrir_boveda_privada"), "{todo}");
    assert!(!todo.contains(SECRETO_ENV), "{todo}");
    assert!(a_mano.contains("no está en el índice"), "{a_mano}");

    // Una clave con `recordar` no escribe la memoria: deja una propuesta en revisión.
    let salida = brainhud(&datos, &["clave", "crear", "--nombre", "escritora", "--recordar"]);
    let escritora = salida.split_whitespace().find(|w| w.starts_with("bh_")).unwrap().to_string();
    let r = llamar(
        puerto,
        &escritora,
        "recordar",
        json!({"nombre": "cobros en tienda", "descripcion": "cómo se cobra", "cuerpo": "Con pasarela propia. API_KEY=\"abcdef123456\"", "tipo": "project", "proyecto": "tienda"}),
    );
    assert!(r.contains("revisión"), "{r}");
    let fuera = llamar(
        puerto,
        &escritora,
        "recordar",
        json!({"nombre": "x", "descripcion": "x", "cuerpo": "x", "tipo": "project", "proyecto": "bovedasecreta"}),
    );
    assert!(fuera.contains("no está compartido"), "{fuera}");
    let bandeja = brainhud(&datos, &["bandeja"]);
    assert!(bandeja.contains("de escritora") && bandeja.contains("cobros en tienda"), "{bandeja}");
    let id = bandeja.split_whitespace().next().unwrap().to_string();
    assert!(!brainhud(&datos, &["bandeja", "ver", &id]).contains("abcdef123456"), "el secreto se tapa también al proponer");
    assert!(brainhud(&datos, &["bandeja", "aprobar", &id]).contains("Aprobada"));
    assert!(brainhud(&datos, &["bandeja"]).contains("vacía"));

    // Revocar corta el acceso en el siguiente pedido.
    brainhud(&datos, &["clave", "revocar", "agente"]);
    assert_eq!(pedir(puerto, Some(&clave), &lista).0, 401);

    // La auditoría anotó sin guardar el contenido de las consultas.
    let auditoria = brainhud(&datos, &["clave", "auditoria"]);
    assert!(auditoria.contains("tools/call") && auditoria.contains("ClaveInvalida"), "{auditoria}");
    assert!(!auditoria.contains("procesar cobro"));
}
