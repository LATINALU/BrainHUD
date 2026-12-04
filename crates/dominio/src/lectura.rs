//! Antes de leer o buscar: cuándo le conviene a Claude que BrainHUD intervenga.
//!
//! Dos casos, los dos para ahorrar tokens sin hacer ruido:
//! - **Archivo grande leído entero**: si el índice conoce sus símbolos, se le da el mapa (qué hay y en
//!   qué líneas) para que lea por tramos. Una sola vez por archivo y sesión.
//! - **Racha de búsquedas**: a la tercera lectura/búsqueda seguida sin editar ni ejecutar nada, el
//!   índice responde con lo que ya sabe del patrón buscado. Una sola vez por racha.
//!
//! Todo aquí es puro: el estado se carga y se guarda por un puerto ([`crate::puertos::EstadoRachas`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::simbolo::SimboloUbicado;

/// Desde este tamaño un archivo leído sin rango merece su mapa de símbolos.
pub const UMBRAL_ARCHIVO_GRANDE: u64 = 32 * 1024;
/// Lecturas/búsquedas seguidas (contando la actual) para que el índice ofrezca lo que sabe.
pub const BUSQUEDAS_SEGUIDAS: u32 = 3;
/// Una sesión sin actividad en este tiempo se olvida.
const VIDA_SESION: i64 = 24 * 3600;
/// Archivos ya mapeados que se recuerdan por sesión.
const MAX_MAPEADOS: usize = 200;
/// Símbolos que entran en un mapa.
pub const MAX_SIMBOLOS_MAPA: usize = 24;

/// Cómo cuenta una herramienta para la racha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Herramienta {
    /// Read: suma a la racha y puede pedir el mapa del archivo.
    Leer,
    /// Grep o Glob: suma a la racha y puede pedir resultados del índice.
    Buscar,
    /// Cualquier otra (editar, ejecutar, consultar a BrainHUD…): corta la racha.
    Otra,
}

impl Herramienta {
    pub fn de_nombre(nombre: &str) -> Self {
        match nombre {
            "Read" => Self::Leer,
            "Grep" | "Glob" => Self::Buscar,
            _ => Self::Otra,
        }
    }
}

/// Lo que se recuerda de una sesión.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RachaSesion {
    /// Lecturas/búsquedas seguidas.
    pub seguidas: u32,
    /// Ya se ofrecieron resultados en esta racha.
    pub ofrecida: bool,
    /// Archivos cuyo mapa ya se dio (rutas canónicas).
    pub mapeados: Vec<String>,
    /// Última vez que se tocó (segundos).
    pub cuando: i64,
}

impl RachaSesion {
    /// Registra una herramienta que va a correr (o que corrió, si es `Otra`).
    pub fn registrar(&mut self, h: Herramienta, ahora: i64) {
        self.cuando = ahora;
        match h {
            Herramienta::Leer | Herramienta::Buscar => self.seguidas = self.seguidas.saturating_add(1),
            Herramienta::Otra => {
                self.seguidas = 0;
                self.ofrecida = false;
            }
        }
    }

    /// Si toca dar el mapa de `ruta`: archivo grande, leído entero y no mapeado antes en la sesión.
    pub fn quiere_mapa(&self, ruta: &str, tamano: u64, con_rango: bool) -> bool {
        !con_rango && tamano >= UMBRAL_ARCHIVO_GRANDE && !self.mapeados.iter().any(|m| m == ruta)
    }

    pub fn marcar_mapa(&mut self, ruta: &str) {
        if self.mapeados.len() >= MAX_MAPEADOS {
            self.mapeados.remove(0);
        }
        self.mapeados.push(ruta.to_string());
    }

    /// Si toca ofrecer lo que sabe el índice: una búsqueda que completa la racha, una vez por racha.
    pub fn quiere_indice(&self, h: Herramienta) -> bool {
        h == Herramienta::Buscar && self.seguidas >= BUSQUEDAS_SEGUIDAS && !self.ofrecida
    }

    pub fn marcar_indice(&mut self) {
        self.ofrecida = true;
    }
}

/// Las rachas de todas las sesiones vivas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rachas {
    pub sesiones: BTreeMap<String, RachaSesion>,
}

impl Rachas {
    pub fn de(&mut self, sesion: &str) -> &mut RachaSesion {
        self.sesiones.entry(sesion.to_string()).or_default()
    }

    /// Olvida las sesiones sin actividad en un día.
    pub fn podar(&mut self, ahora: i64) {
        self.sesiones.retain(|_, r| ahora - r.cuando < VIDA_SESION);
    }
}

/// Ruta como la guarda el índice: `/` y la unidad en mayúscula (`c:\x` → `C:/x`).
pub fn ruta_canonica(ruta: &str) -> String {
    let r = ruta.replace('\\', "/");
    let mut cs = r.chars();
    match (cs.next(), r.as_bytes().get(1)) {
        (Some(u), Some(b':')) if u.is_ascii_alphabetic() => format!("{}{}", u.to_ascii_uppercase(), &r[1..]),
        _ => r,
    }
}

/// Extensiones que no dicen nada del tema de una búsqueda.
const EXTENSIONES: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "py", "dart", "gd", "go", "java", "kt", "cs", "cpp", "hpp", "c", "h", "md",
    "json", "toml", "yaml", "yml", "html", "css", "sql", "sh", "ps1", "txt",
];

/// Las palabras de un patrón de Grep/Glob, para buscarlas en el índice. `None` si no queda ninguna.
///
/// `fn\s+guardar_partida` → `guardar_partida`; `**/*inventario*.rs` → `inventario`; `Save(Game|Slot)` →
/// `Save Game Slot`. Se descartan las palabras de menos de 3 letras y las extensiones.
pub fn consulta_de_patron(patron: &str) -> Option<String> {
    // Las clases de regex (`\s`, `\w`, `\d`, `\b`…) son una letra pegada a la barra: se quitan enteras.
    let mut limpio = String::with_capacity(patron.len());
    let mut cs = patron.chars().peekable();
    while let Some(c) = cs.next() {
        if c == '\\' {
            cs.next();
            limpio.push(' ');
        } else if c.is_alphanumeric() || c == '_' {
            limpio.push(c);
        } else {
            limpio.push(' ');
        }
    }
    let palabras: Vec<&str> = limpio
        .split_whitespace()
        .filter(|p| p.chars().count() >= 3 && !EXTENSIONES.contains(&p.to_ascii_lowercase().as_str()))
        .filter(|p| !p.chars().all(|c| c.is_ascii_digit()))
        .take(8)
        .collect();
    (!palabras.is_empty()).then(|| palabras.join(" "))
}

/// Los símbolos que van en el mapa de un archivo: primero los de nivel superior, en orden de línea,
/// y después los miembros, hasta [`MAX_SIMBOLOS_MAPA`]. El resultado queda ordenado por línea.
pub fn simbolos_para_mapa(mut simbolos: Vec<SimboloUbicado>) -> Vec<SimboloUbicado> {
    simbolos.sort_by_key(|s| (s.simbolo.contenedor.is_some(), s.simbolo.linea));
    simbolos.truncate(MAX_SIMBOLOS_MAPA);
    simbolos.sort_by_key(|s| s.simbolo.linea);
    simbolos
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::simbolo::{Lenguaje, Simbolo, TipoSimbolo};

    #[test]
    fn la_racha_cuenta_lecturas_y_busquedas_y_la_corta_otra_herramienta() {
        let mut r = RachaSesion::default();
        r.registrar(Herramienta::Leer, 1);
        r.registrar(Herramienta::Buscar, 2);
        assert!(!r.quiere_indice(Herramienta::Buscar), "dos no alcanzan");
        r.registrar(Herramienta::Buscar, 3);
        assert!(r.quiere_indice(Herramienta::Buscar));
        assert!(!r.quiere_indice(Herramienta::Leer), "solo una búsqueda pide el índice");
        r.marcar_indice();
        r.registrar(Herramienta::Buscar, 4);
        assert!(!r.quiere_indice(Herramienta::Buscar), "una vez por racha");
        r.registrar(Herramienta::Otra, 5);
        assert_eq!(r.seguidas, 0);
        for t in 6..9 {
            r.registrar(Herramienta::Buscar, t);
        }
        assert!(r.quiere_indice(Herramienta::Buscar), "racha nueva, se ofrece de nuevo");
    }

    #[test]
    fn el_mapa_solo_para_archivos_grandes_leidos_enteros_una_vez() {
        let mut r = RachaSesion::default();
        assert!(!r.quiere_mapa("C:/a.rs", UMBRAL_ARCHIVO_GRANDE - 1, false));
        assert!(!r.quiere_mapa("C:/a.rs", UMBRAL_ARCHIVO_GRANDE, true), "con rango ya lee por tramos");
        assert!(r.quiere_mapa("C:/a.rs", UMBRAL_ARCHIVO_GRANDE, false));
        r.marcar_mapa("C:/a.rs");
        assert!(!r.quiere_mapa("C:/a.rs", UMBRAL_ARCHIVO_GRANDE * 2, false));
    }

    #[test]
    fn se_podan_las_sesiones_viejas() {
        let mut rs = Rachas::default();
        rs.de("vieja").registrar(Herramienta::Leer, 0);
        rs.de("viva").registrar(Herramienta::Leer, VIDA_SESION);
        rs.podar(VIDA_SESION + 10);
        assert_eq!(rs.sesiones.keys().collect::<Vec<_>>(), vec!["viva"]);
    }

    #[test]
    fn rutas_canonicas() {
        assert_eq!(ruta_canonica(r"c:\Users\x\a.rs"), "C:/Users/x/a.rs");
        assert_eq!(ruta_canonica("/home/x/a.rs"), "/home/x/a.rs");
    }

    #[test]
    fn palabras_de_un_patron() {
        assert_eq!(consulta_de_patron(r"fn\s+guardar_partida").as_deref(), Some("guardar_partida"));
        assert_eq!(consulta_de_patron("**/*inventario*.rs").as_deref(), Some("inventario"));
        assert_eq!(consulta_de_patron("Save(Game|Slot)").as_deref(), Some("Save Game Slot"));
        assert_eq!(consulta_de_patron(r"\bTODO\b").as_deref(), Some("TODO"));
        assert_eq!(consulta_de_patron("*.rs"), None);
        assert_eq!(consulta_de_patron("x = 1"), None);
    }

    #[test]
    fn el_mapa_prefiere_lo_de_nivel_superior_y_queda_en_orden() {
        let s = |n: &str, l: u32, cont: Option<&str>| SimboloUbicado {
            proyecto: "p".into(),
            ruta: "C:/p/a.rs".into(),
            lenguaje: Lenguaje::Rust,
            simbolo: Simbolo {
                nombre: n.into(),
                tipo: TipoSimbolo::Funcion,
                linea: l,
                linea_fin: None,
                firma: String::new(),
                doc: String::new(),
                contenedor: cont.map(Into::into),
            },
        };
        let mut v: Vec<_> = (0..30).map(|i| s(&format!("m{i}"), 100 + i, Some("T"))).collect();
        v.push(s("arriba", 50, None));
        v.push(s("abajo", 900, None));
        let m = simbolos_para_mapa(v);
        assert_eq!(m.len(), MAX_SIMBOLOS_MAPA);
        assert!(m.iter().any(|x| x.simbolo.nombre == "abajo"), "lo de nivel superior entra aunque esté al final");
        assert!(m.windows(2).all(|w| w[0].simbolo.linea <= w[1].simbolo.linea));
    }
}
