//! Trabajo entre PCs por la bóveda de contexto, con el menor consumo posible.
//!
//! Dos modos:
//! - **solo** (por defecto): la bóveda se sincroniza únicamente si cambió la memoria de esta PC, y
//!   como mucho cada [`CADA_SOLO_S`]. Sin cambios no se toca la red.
//! - **conjunto** (pedido a propósito, se apaga solo): se sincroniza cada [`CADA_CONJUNTO_S`] y al
//!   empezar una sesión se le da al agente una línea por PC con lo que está haciendo.
//!
//! Cada PC deja en la bóveda una [`FichaPc`] chica (proyecto, rama, cuántos archivos, cuándo):
//! leerla no cuesta red ni tokens, y se reescribe solo si cambió la actividad o envejeció.

use serde::{Deserialize, Serialize};

/// En modo conjunto, cada cuánto como mucho se sincroniza (segundos).
pub const CADA_CONJUNTO_S: i64 = 120;
/// En modo solo, cada cuánto como mucho se sincroniza, y solo con cambios (segundos).
pub const CADA_SOLO_S: i64 = 30 * 60;
/// Cuánto dura el modo conjunto si no se dice otra cosa (horas).
pub const HORAS_CONJUNTO: i64 = 4;
/// Una ficha sin cambios de actividad se renueva tras este lapso (segundos).
pub const FICHA_VIGENTE_S: i64 = 15 * 60;
/// La ventana de actividad que resume la ficha (segundos).
pub const VENTANA_ACTIVIDAD_S: i64 = 2 * 3600;

/// Si toca sincronizar la bóveda ahora.
/// `ultima`: la última sincronización buena de esta PC; `ultimo_cambio_local`: lo más nuevo de su memoria.
pub fn toca_sincronizar(ahora: i64, ultima: Option<i64>, ultimo_cambio_local: i64, conjunto: bool) -> bool {
    let Some(ultima) = ultima else { return true };
    let pasado = ahora - ultima;
    if conjunto {
        return pasado >= CADA_CONJUNTO_S;
    }
    ultimo_cambio_local > ultima && pasado >= CADA_SOLO_S
}

/// Lo que una PC cuenta de sí en la bóveda.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichaPc {
    pub pc: String,
    /// Segundos Unix de la ficha.
    pub cuando: i64,
    /// El proyecto donde más se editó en la ventana de actividad.
    pub proyecto: Option<String>,
    pub rama: Option<String>,
    /// Archivos distintos editados en la ventana de actividad.
    pub archivos: usize,
    pub conjunto: bool,
}

impl FichaPc {
    /// Misma actividad (todo igual salvo la hora).
    pub fn misma_actividad(&self, otra: &FichaPc) -> bool {
        FichaPc { cuando: 0, ..self.clone() } == FichaPc { cuando: 0, ..otra.clone() }
    }

    /// Una línea legible: «PC-OFICINA · hace 3 min · BrainHUD (rama x) · 4 archivo(s) en 2 h · en conjunto».
    pub fn linea(&self, ahora: i64, propia: bool) -> String {
        let quien = if propia { format!("{} (esta PC)", self.pc) } else { self.pc.clone() };
        let que = match (&self.proyecto, &self.rama) {
            (Some(p), Some(r)) => format!("{p} (rama {r}) · {} archivo(s) en 2 h", self.archivos),
            (Some(p), None) => format!("{p} · {} archivo(s) en 2 h", self.archivos),
            _ => "sin ediciones en las últimas 2 h".to_string(),
        };
        let modo = if self.conjunto { " · en conjunto" } else { "" };
        format!("{quien} · {} · {que}{modo}", crate::git::hace(ahora - self.cuando))
    }
}

/// Si hay que reescribir la ficha de esta PC en la bóveda (evita un commit por cada sincronización).
pub fn toca_escribir_ficha(nueva: &FichaPc, vieja: Option<&FichaPc>) -> bool {
    vieja.is_none_or(|v| !v.misma_actividad(nueva) || nueva.cuando - v.cuando >= FICHA_VIGENTE_S)
}

/// El nombre de la PC apto para un archivo (letras, números, `-` y `_`).
pub fn nombre_de_archivo(pc: &str) -> String {
    let limpio: String = pc.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    if limpio.trim_matches('_').is_empty() {
        "pc".to_string()
    } else {
        limpio
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ficha(cuando: i64, proyecto: Option<&str>, archivos: usize) -> FichaPc {
        FichaPc { pc: "PC-OFICINA".into(), cuando, proyecto: proyecto.map(Into::into), rama: Some("main".into()), archivos, conjunto: false }
    }

    #[test]
    fn solo_sin_cambios_no_toca_la_red() {
        let ultima = 1_000;
        assert!(!toca_sincronizar(ultima + 10 * 3600, Some(ultima), ultima - 5, false), "sin cambios, nunca");
        assert!(!toca_sincronizar(ultima + 60, Some(ultima), ultima + 30, false), "con cambios pero muy pronto");
        assert!(toca_sincronizar(ultima + CADA_SOLO_S, Some(ultima), ultima + 30, false), "con cambios y pasado el lapso");
        assert!(toca_sincronizar(5, None, 0, false), "la primera vez siempre");
    }

    #[test]
    fn en_conjunto_sincroniza_seguido_aunque_no_haya_cambios() {
        let ultima = 1_000;
        assert!(!toca_sincronizar(ultima + 30, Some(ultima), 0, true));
        assert!(toca_sincronizar(ultima + CADA_CONJUNTO_S, Some(ultima), 0, true));
    }

    #[test]
    fn la_ficha_se_reescribe_solo_si_cambia_o_envejece() {
        let vieja = ficha(1_000, Some("BrainHUD"), 3);
        assert!(!toca_escribir_ficha(&ficha(1_100, Some("BrainHUD"), 3), Some(&vieja)));
        assert!(toca_escribir_ficha(&ficha(1_100, Some("BrainHUD"), 4), Some(&vieja)));
        assert!(toca_escribir_ficha(&ficha(1_000 + FICHA_VIGENTE_S, Some("BrainHUD"), 3), Some(&vieja)));
        assert!(toca_escribir_ficha(&vieja, None));
    }

    #[test]
    fn la_linea_dice_quien_cuando_y_en_que() {
        let f = FichaPc { conjunto: true, ..ficha(1_000, Some("BrainHUD"), 4) };
        let l = f.linea(1_000 + 180, true);
        assert_eq!(l, "PC-OFICINA (esta PC) · hace 3 min · BrainHUD (rama main) · 4 archivo(s) en 2 h · en conjunto");
        assert!(ficha(1_000, None, 0).linea(1_000, false).contains("sin ediciones"));
    }

    #[test]
    fn el_nombre_de_la_pc_no_escapa_de_la_carpeta() {
        assert_eq!(nombre_de_archivo("DESKTOP-PC-OFICINA"), "DESKTOP-PC-OFICINA");
        assert_eq!(nombre_de_archivo("../x"), "___x");
        assert_eq!(nombre_de_archivo(""), "pc");
        assert_eq!(nombre_de_archivo("/"), "pc");
    }
}
