//! Aprender del uso: lo que se usa junto se une y lo que no se
//! repite se olvida a la mitad cada 14 días.

use serde::{Deserialize, Serialize};

pub const VIDA_MEDIA_SEG: f64 = 14.0 * 86_400.0;
/// Uniones más débiles que esto se podan.
pub const PESO_MINIMO: f64 = 0.1;
/// Cuántos archivos anteriores del mismo pedido se unen con uno nuevo.
pub const VENTANA: usize = 8;
/// Silencio que cierra la ventana de un pedido.
pub const CIERRE_VENTANA_SEG: i64 = 30 * 60;

/// Factor de olvido después de `edad` segundos.
pub fn olvido(edad_seg: i64) -> f64 {
    if edad_seg <= 0 {
        return 1.0;
    }
    0.5f64.powf(edad_seg as f64 / VIDA_MEDIA_SEG)
}

/// Peso de una unión guardada con `peso` en el momento `cuando`, visto en `ahora`.
pub fn peso_actual(peso: f64, cuando: i64, ahora: i64) -> f64 {
    peso * olvido(ahora - cuando)
}

/// Qué pasó con un archivo durante una charla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accion {
    Leer,
    Editar,
    Crear,
}

impl Accion {
    pub fn como_texto(&self) -> &'static str {
        match self {
            Self::Leer => "leer",
            Self::Editar => "editar",
            Self::Crear => "crear",
        }
    }

    pub fn desde_texto(t: &str) -> Option<Self> {
        Some(match t {
            "leer" => Self::Leer,
            "editar" => Self::Editar,
            "crear" => Self::Crear,
            _ => return None,
        })
    }
}

/// Un archivo tocado en una sesión.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Toque {
    pub sesion: String,
    pub ruta: String,
    pub accion: Accion,
    pub cuando: i64,
}

/// Una unión aprendida entre dos rutas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lazo {
    pub a: String,
    pub b: String,
    pub peso: f64,
}

/// Dado lo último tocado en la sesión (más reciente al final), con qué rutas
/// se une el toque nuevo y con cuánto peso inicial.
pub fn uniones(previos: &[Toque], nuevo: &Toque) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    let mut vistos = std::collections::HashSet::new();
    for t in previos.iter().rev() {
        if t.sesion != nuevo.sesion {
            continue;
        }
        if nuevo.cuando - t.cuando > CIERRE_VENTANA_SEG {
            break;
        }
        if t.ruta == nuevo.ruta || !vistos.insert(t.ruta.clone()) {
            continue;
        }
        // Editar juntos une más que leer juntos.
        let peso = match (t.accion, nuevo.accion) {
            (Accion::Leer, Accion::Leer) => 0.6,
            _ => 1.0,
        };
        out.push((t.ruta.clone(), peso));
        if out.len() >= VENTANA {
            break;
        }
    }
    out
}

/// Ordena el par para guardarlo una sola vez.
pub fn par(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn t(s: &str, r: &str, a: Accion, c: i64) -> Toque {
        Toque { sesion: s.into(), ruta: r.into(), accion: a, cuando: c }
    }

    #[test]
    fn olvida_a_la_mitad() {
        assert!((olvido(14 * 86_400) - 0.5).abs() < 1e-9);
        assert!((peso_actual(2.0, 0, 28 * 86_400) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn une_dentro_de_la_ventana() {
        let previos = vec![
            t("x", "/a", Accion::Leer, 0),
            t("y", "/otra-sesion", Accion::Leer, 10),
            t("x", "/b", Accion::Editar, 20),
        ];
        let u = uniones(&previos, &t("x", "/c", Accion::Leer, 30));
        assert_eq!(u.len(), 2, "la otra sesión no cuenta: {u:?}");
        assert_eq!(u[0], ("/b".to_string(), 1.0));
        assert_eq!(u[1], ("/a".to_string(), 0.6));
        let lejos = uniones(&previos, &t("x", "/c", Accion::Leer, 30 + CIERRE_VENTANA_SEG + 100));
        assert!(lejos.is_empty());
    }
}
