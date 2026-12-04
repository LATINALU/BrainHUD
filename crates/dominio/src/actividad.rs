//! Lo que hace Claude en una charla, momento a momento, para que el HUD lo anime:
//! pensar (llegó un pedido), recordar (la memoria le pasó notas), usar una herramienta
//! o una skill, consultar el núcleo (MCP de BrainHUD) y terminar. No se usa para aprender:
//! eso son los toques de archivos.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoActividad {
    /// Llegó un pedido del usuario: Claude empieza a pensar.
    Pensar,
    /// El contexto automático le pasó notas de la memoria (rutas = esas notas).
    Recordar,
    /// Consultó el núcleo: herramientas MCP de BrainHUD (`sobre`, `buscar_codigo`…).
    Nucleo,
    /// Va a usar una skill (pasa antes por el núcleo).
    Skill,
    /// Cualquier otra herramienta (Bash, Grep, WebSearch…).
    Herramienta,
    /// Terminó de responder.
    Fin,
}

impl TipoActividad {
    pub fn como_texto(&self) -> &'static str {
        match self {
            Self::Pensar => "pensar",
            Self::Recordar => "recordar",
            Self::Nucleo => "nucleo",
            Self::Skill => "skill",
            Self::Herramienta => "herramienta",
            Self::Fin => "fin",
        }
    }

    pub fn desde_texto(t: &str) -> Option<Self> {
        Some(match t {
            "pensar" => Self::Pensar,
            "recordar" => Self::Recordar,
            "nucleo" => Self::Nucleo,
            "skill" => Self::Skill,
            "herramienta" => Self::Herramienta,
            "fin" => Self::Fin,
            _ => return None,
        })
    }

    /// De un nombre de herramienta de Claude Code, qué clase de actividad es.
    pub fn de_herramienta(nombre: &str) -> Self {
        let n = nombre.to_lowercase();
        if n == "skill" {
            Self::Skill
        } else if n.starts_with("mcp__") && n.contains("brainhud") {
            Self::Nucleo
        } else {
            Self::Herramienta
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Actividad {
    pub sesion: String,
    pub tipo: TipoActividad,
    /// Texto corto: nombre de la herramienta o skill, o el comienzo del pedido.
    pub detalle: String,
    /// Rutas involucradas (notas recordadas, resultados del núcleo).
    pub rutas: Vec<String>,
    pub cuando: i64,
}

/// Recorta a `n` caracteres sin partir letras, con «…» si sobró.
pub fn resumir(t: &str, n: usize) -> String {
    let limpio: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if limpio.chars().count() <= n {
        return limpio;
    }
    let mut s: String = limpio.chars().take(n.saturating_sub(1)).collect();
    s.push('…');
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn clasifica_herramientas() {
        assert_eq!(TipoActividad::de_herramienta("Skill"), TipoActividad::Skill);
        assert_eq!(TipoActividad::de_herramienta("mcp__plugin_brainhud_brainhud__sobre"), TipoActividad::Nucleo);
        assert_eq!(TipoActividad::de_herramienta("Bash"), TipoActividad::Herramienta);
        for t in ["pensar", "recordar", "nucleo", "skill", "herramienta", "fin"] {
            assert_eq!(TipoActividad::desde_texto(t).unwrap().como_texto(), t);
        }
    }

    #[test]
    fn resume_sin_partir_letras() {
        assert_eq!(resumir("hola   mundo", 20), "hola mundo");
        assert_eq!(resumir("añañañañañ", 5), "añañ…");
    }
}
