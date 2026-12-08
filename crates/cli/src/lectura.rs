//! Leer un tramo de un archivo que BrainHUD conoce, con números de línea.

use std::fmt::Write;

use anyhow::{bail, Result};

use crate::app::App;

pub const MAX_LINEAS: u32 = 400;

/// Archivos que nunca se muestran aunque estén indexados.
fn delicado(ruta: &str) -> bool {
    let r = ruta.replace('\\', "/").to_lowercase();
    let base = r.rsplit('/').next().unwrap_or(&r);
    base.starts_with(".env")
        || base.contains("secret")
        || base.contains("credential")
        || base.starts_with("id_rsa")
        || base.starts_with("id_ed25519")
        || base.starts_with("id_ecdsa")
        || base.ends_with(".pem")
        || base.ends_with(".key")
        || base.ends_with(".p12")
        || base.ends_with(".pfx")
        || base == ".npmrc"
        || base == ".netrc"
        || r.contains("/.ssh/")
}

/// Un tramo leído de un archivo conocido.
pub struct Tramo {
    pub ruta: String,
    pub desde: u32,
    pub hasta: u32,
    pub total: u32,
    pub lineas: Vec<String>,
}

/// Lee las líneas `desde..=hasta` (desde 1) de una nota o archivo indexado.
pub fn leer_tramo(app: &App, ruta: &str, desde: Option<u32>, hasta: Option<u32>) -> Result<Tramo> {
    let Some(real) = app.ruta_conocida(ruta) else {
        bail!("BrainHUD solo muestra notas y archivos de código que indexó; «{ruta}» no está en el índice");
    };
    if delicado(&real) {
        bail!("«{real}» parece un archivo delicado; no lo muestro");
    }
    let texto = std::fs::read(&real).map(|b| String::from_utf8_lossy(&b).into_owned())?;
    let todas: Vec<&str> = texto.lines().collect();
    let total = todas.len() as u32;
    let desde = desde.unwrap_or(1).max(1);
    let hasta = hasta.unwrap_or(desde + 199).min(total).min(desde + MAX_LINEAS - 1);
    let lineas = todas.iter().take(hasta as usize).skip(desde as usize - 1).map(|l| l.to_string()).collect();
    Ok(Tramo { ruta: real, desde, hasta, total, lineas })
}

/// Devuelve las líneas `desde..=hasta` (desde 1) con su número delante.
pub fn leer(app: &App, ruta: &str, desde: Option<u32>, hasta: Option<u32>) -> Result<String> {
    let t = leer_tramo(app, ruta, desde, hasta)?;
    let mut out = String::new();
    let _ = writeln!(out, "{} (líneas {}-{} de {})", t.ruta, t.desde, t.hasta, t.total);
    for (i, l) in t.lineas.iter().enumerate() {
        let _ = writeln!(out, "{:>5}  {}", t.desde as usize + i, l);
    }
    if t.hasta < t.total {
        let _ = writeln!(out, "… sigue en la línea {}", t.hasta + 1);
    }
    Ok(out)
}

/// Separa `ruta:10-20` o `ruta:10` en sus partes.
pub fn partir_ruta(s: &str) -> (String, Option<u32>, Option<u32>) {
    // Ojo con `C:/…`: el primer `:` de una unidad no es de líneas.
    if let Some((r, l)) = s.rsplit_once(':') {
        if !l.is_empty() && l.chars().all(|c| c.is_ascii_digit() || c == '-') {
            let mut p = l.splitn(2, '-');
            let a = p.next().and_then(|x| x.parse().ok());
            let b = p.next().and_then(|x| x.parse().ok());
            return (r.to_string(), a, b.or(a.map(|a: u32| a + 60)));
        }
    }
    (s.to_string(), None, None)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn parte_rutas() {
        assert_eq!(partir_ruta("C:/a/b.rs:10-20"), ("C:/a/b.rs".into(), Some(10), Some(20)));
        assert_eq!(partir_ruta("C:/a/b.rs"), ("C:/a/b.rs".into(), None, None));
        assert!(delicado("C:/x/.env.local"));
        assert!(delicado("/home/u/keys/id_ed25519"));
        assert!(delicado("/home/u/.ssh/config"));
        assert!(delicado("C:\\x\\id_ecdsa"));
        assert!(delicado("/app/cert.p12"));
        assert!(delicado("/app/cert.pfx"));
        assert!(delicado("/home/u/.npmrc"));
        assert!(delicado("/home/u/.netrc"));
        assert!(!delicado("C:/app/src/main.rs"));
    }
}
