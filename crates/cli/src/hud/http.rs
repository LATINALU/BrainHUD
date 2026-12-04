//! Un HTTP/1.1 mínimo, suficiente para el HUD local: GET y POST pequeños,
//! una respuesta por conexión y flujos de eventos (SSE).

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const MAX_CABECERA: usize = 16 * 1024;
const MAX_CUERPO: usize = 64 * 1024;

pub struct Pedido {
    pub metodo: String,
    pub ruta: String,
    pub consulta: HashMap<String, String>,
    /// Nombres en minúsculas.
    pub cabeceras: HashMap<String, String>,
    pub cuerpo: Vec<u8>,
}

impl Pedido {
    pub fn cabecera(&self, k: &str) -> Option<&str> {
        self.cabeceras.get(k).map(|s| s.as_str())
    }

    pub fn param(&self, k: &str) -> Option<&str> {
        self.consulta.get(k).map(|s| s.as_str()).filter(|s| !s.is_empty())
    }

    pub fn galleta(&self, nombre: &str) -> Option<&str> {
        self.cabecera("cookie")?.split(';').find_map(|p| {
            let (k, v) = p.trim().split_once('=')?;
            (k == nombre).then_some(v)
        })
    }
}

pub fn leer_pedido(s: &TcpStream) -> io::Result<Pedido> {
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut r = BufReader::new(s);
    let mut primera = String::new();
    r.read_line(&mut primera)?;
    let mut partes = primera.split_whitespace();
    let metodo = partes.next().unwrap_or("").to_string();
    let destino = partes.next().unwrap_or("/").to_string();
    let mut cabeceras = HashMap::new();
    let mut leidos = primera.len();
    loop {
        let mut l = String::new();
        let n = r.read_line(&mut l)?;
        leidos += n;
        if n == 0 || leidos > MAX_CABECERA {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "cabecera"));
        }
        let l = l.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            cabeceras.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let largo: usize = cabeceras.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if largo > MAX_CUERPO {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "cuerpo"));
    }
    // Solo el permiso manda cuerpo (JSON chico); los demás se leen para no cortar la conexión.
    let mut cuerpo = vec![0; largo];
    r.read_exact(&mut cuerpo)?;
    let (ruta, q) = destino.split_once('?').unwrap_or((&destino, ""));
    Ok(Pedido { metodo, ruta: decodificar(ruta), consulta: consulta(q), cabeceras, cuerpo })
}

pub fn consulta(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decodificar(k), decodificar(v))
        })
        .collect()
}

/// `%xx` y `+` de una URL.
pub fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Cabeceras de seguridad comunes a todo.
const SEGURIDAD: &str = "X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; font-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n";

pub fn responder(s: &mut TcpStream, codigo: u16, tipo: &str, cuerpo: &[u8], extra: &[(&str, String)]) -> io::Result<()> {
    let razon = match codigo {
        200 => "OK",
        204 => "No Content",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Internal Server Error",
    };
    let mut c = format!(
        "HTTP/1.1 {codigo} {razon}\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n{SEGURIDAD}",
        cuerpo.len()
    );
    for (k, v) in extra {
        c.push_str(&format!("{k}: {v}\r\n"));
    }
    c.push_str("\r\n");
    s.write_all(c.as_bytes())?;
    s.write_all(cuerpo)?;
    s.flush()
}

/// Una figura de anatomy, para un iframe del HUD: corre en un origen opaco (sandbox), sin red ni acceso al
/// HUD, con sus scripts y estilos en línea (así las arma el kit). Solo el HUD puede enmarcarla.
pub fn figura(s: &mut TcpStream, cuerpo: &[u8]) -> io::Result<()> {
    let c = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline' blob:; \
         style-src 'unsafe-inline'; img-src data: blob:; font-src data:; worker-src blob:; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'self'\r\n\r\n",
        cuerpo.len()
    );
    s.write_all(c.as_bytes())?;
    s.write_all(cuerpo)?;
    s.flush()
}

pub fn json(s: &mut TcpStream, codigo: u16, v: &impl serde::Serialize) -> io::Result<()> {
    let cuerpo = serde_json::to_vec(v).unwrap_or_else(|_| b"null".to_vec());
    responder(s, codigo, "application/json; charset=utf-8", &cuerpo, &[])
}

pub fn error(s: &mut TcpStream, codigo: u16, mensaje: &str) -> io::Result<()> {
    json(s, codigo, &serde_json::json!({ "error": mensaje }))
}

/// Abre un flujo de eventos (Server-Sent Events).
pub fn abrir_eventos(s: &mut TcpStream) -> io::Result<()> {
    let c = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-store\r\nConnection: keep-alive\r\n{SEGURIDAD}\r\nretry: 3000\n\n"
    );
    s.write_all(c.as_bytes())?;
    s.flush()
}

pub fn evento(s: &mut TcpStream, nombre: &str, datos: &impl serde::Serialize) -> io::Result<()> {
    let d = serde_json::to_string(datos).unwrap_or_else(|_| "null".into());
    s.write_all(format!("event: {nombre}\ndata: {d}\n\n").as_bytes())?;
    s.flush()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn decodifica_url() {
        assert_eq!(decodificar("guardar+partida%20en%20json"), "guardar partida en json");
        assert_eq!(decodificar("C%3A%2FUsers%2Fa.md"), "C:/Users/a.md");
        assert_eq!(decodificar("caf%C3%A9"), "café");
        assert_eq!(decodificar("100%"), "100%");
        assert_eq!(decodificar("%zz"), "%zz");
        let q = consulta("tema=inventario+gym&n=5&vacio=");
        assert_eq!(q["tema"], "inventario gym");
        assert_eq!(q["n"], "5");
    }
}
