//! Presupuesto de inyección: cuánto contexto le entrega BrainHUD a Claude por pedido y por sesión.
//!
//! Dos reglas:
//! - **Por pedido**, el texto se recorta por *ítems enteros* (una nota con sus citas), nunca a mitad de
//!   frase, y se avisa cuántos quedaron fuera para que Claude sepa que puede pedirlos con `sobre`.
//! - **Por sesión**, lo ya entregado se descuenta: pasado el tope, solo van las reglas del usuario
//!   (lo único que no se puede callar) con un tope chico.

use serde::{Deserialize, Serialize};

/// Topes en caracteres (≈3,5 caracteres por token).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presupuesto {
    pub por_pedido: usize,
    pub por_sesion: usize,
}

impl Default for Presupuesto {
    fn default() -> Self {
        // 2 500 caracteres ≈ 700 tokens por pedido; 40 000 ≈ 11 000 tokens por sesión.
        Self { por_pedido: 2_500, por_sesion: 40_000 }
    }
}

/// Tope para las reglas cuando la sesión ya gastó su presupuesto.
pub const TOPE_SOLO_REGLAS: usize = 700;

/// Qué se puede entregar en este pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cupo {
    /// Todo el contexto, hasta este tope.
    Completo(usize),
    /// La sesión ya gastó su presupuesto: solo reglas, hasta este tope.
    SoloReglas(usize),
}

impl Presupuesto {
    /// El cupo de un pedido según lo que la sesión ya recibió.
    pub fn cupo(&self, entregado_en_sesion: usize) -> Cupo {
        let queda = self.por_sesion.saturating_sub(entregado_en_sesion);
        if queda == 0 {
            Cupo::SoloReglas(TOPE_SOLO_REGLAS.min(self.por_pedido))
        } else {
            Cupo::Completo(self.por_pedido.min(queda.max(TOPE_SOLO_REGLAS)))
        }
    }
}

/// El texto recortado y cuántos ítems quedaron fuera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ajuste {
    pub texto: String,
    pub fuera: usize,
}

/// Un bloque del texto: un título de sección o un ítem (`- …` con sus líneas sangradas).
#[derive(Debug)]
struct Bloque<'a> {
    texto: Vec<&'a str>,
    item: bool,
}

impl Bloque<'_> {
    fn largo(&self) -> usize {
        self.texto.iter().map(|l| l.len() + 1).sum()
    }
}

fn bloques(texto: &str) -> Vec<Bloque<'_>> {
    let mut out: Vec<Bloque> = Vec::new();
    for l in texto.lines() {
        let sangrada = l.starts_with(' ') || l.starts_with('\t');
        let item = l.starts_with("- ");
        match out.last_mut() {
            // Una línea sangrada (cita, ruta) va con su ítem.
            Some(b) if sangrada && b.item => b.texto.push(l),
            _ => out.push(Bloque { texto: vec![l], item }),
        }
    }
    out
}

/// Recorta `texto` a `tope` caracteres quitando ítems enteros desde el final de cada sección.
///
/// Los títulos se conservan solo si alguno de sus ítems entra. Si algo quedó fuera, se agrega una
/// línea que lo dice (su largo está reservado dentro del tope).
pub fn ajustar(texto: &str, tope: usize) -> Ajuste {
    if texto.len() <= tope {
        return Ajuste { texto: texto.to_string(), fuera: 0 };
    }
    const RESERVA: usize = 90;
    let limite = tope.saturating_sub(RESERVA);
    let bs = bloques(texto);
    let mut usado = 0;
    let mut fuera = 0;
    let mut lineas: Vec<&str> = Vec::new();
    // Los títulos de la sección en curso esperan hasta que entre un ítem suyo.
    let mut pendientes: Vec<&Bloque> = Vec::new();
    // La sección en curso ya tuvo ítems (si no entró ninguno, sus títulos se descartan al llegar otra).
    let mut con_items = false;
    for b in &bs {
        if !b.item {
            if con_items {
                pendientes.clear();
                con_items = false;
            }
            pendientes.push(b);
            continue;
        }
        con_items = true;
        let extra: usize = pendientes.iter().map(|t| t.largo()).sum();
        if usado + extra + b.largo() <= limite {
            for t in pendientes.drain(..) {
                lineas.extend(&t.texto);
            }
            lineas.extend(&b.texto);
            usado += extra + b.largo();
        } else {
            fuera += 1;
        }
    }
    // Texto suelto al final (sin ítems después) entra si cabe.
    if !con_items {
        let extra: usize = pendientes.iter().map(|t| t.largo()).sum();
        if usado + extra <= limite {
            for t in pendientes {
                lineas.extend(&t.texto);
            }
        }
    }
    let mut texto = lineas.join("\n");
    if fuera > 0 {
        texto.push_str(&format!("\n(+{fuera} más por el tope de contexto; `sobre <tema>` los da completos)"));
    }
    Ajuste { texto, fuera }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_cupo_baja_con_lo_entregado() {
        let p = Presupuesto { por_pedido: 2_500, por_sesion: 10_000 };
        assert_eq!(p.cupo(0), Cupo::Completo(2_500));
        assert_eq!(p.cupo(9_000), Cupo::Completo(1_000));
        assert_eq!(p.cupo(9_900), Cupo::Completo(TOPE_SOLO_REGLAS), "nunca menos que el mínimo mientras quede algo");
        assert_eq!(p.cupo(10_000), Cupo::SoloReglas(TOPE_SOLO_REGLAS));
        assert_eq!(p.cupo(50_000), Cupo::SoloReglas(TOPE_SOLO_REGLAS));
    }

    #[test]
    fn lo_que_cabe_no_se_toca() {
        let t = "Para leer primero:\n- a.md — algo\n";
        assert_eq!(ajustar(t, 1_000), Ajuste { texto: t.into(), fuera: 0 });
    }

    #[test]
    fn se_quitan_items_enteros_con_sus_citas_y_se_avisa() {
        let cita = "    «".to_string() + &"x".repeat(80) + "»";
        let mut t = String::from("BrainHUD:\nPara leer primero:\n");
        for i in 0..6 {
            t.push_str(&format!("- nota{i}.md — descripción\n{cita}\n"));
        }
        t.push_str("Decisiones:\n- d1 — algo\n");
        let a = ajustar(&t, 450);
        assert!(a.texto.len() <= 450, "{} > 450", a.texto.len());
        assert!(a.fuera >= 1);
        // Cada ítem que quedó trae su cita: no se partió nada.
        let items = a.texto.lines().filter(|l| l.starts_with("- nota")).count();
        let citas = a.texto.lines().filter(|l| l.starts_with("    «")).count();
        assert_eq!(items, citas);
        assert!(a.texto.contains(&format!("+{} más", a.fuera)));
        assert!(!a.texto.contains('…'));
        assert!(a.texto.starts_with("BrainHUD:\nPara leer primero:\n- nota0.md"), "títulos seguidos se conservan: {}", a.texto);
    }

    #[test]
    fn un_titulo_sin_items_que_entren_no_queda_huerfano() {
        let grande = "- ".to_string() + &"y".repeat(300);
        let t = format!("Primero:\n- corto\nSegundo:\n{grande}\n");
        let a = ajustar(&t, 200);
        assert!(a.texto.contains("Primero:\n- corto"));
        assert!(!a.texto.contains("Segundo:"), "{}", a.texto);
        assert_eq!(a.fuera, 1);
    }
}
