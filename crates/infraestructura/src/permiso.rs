//! Permiso y fuentes de memoria de los agentes.
//!
//! BrainHUD no lee nada de la persona hasta que ella lo permite: qué carpetas de proyectos y qué
//! memorias de agentes (Claude Code, Codex, Gemini CLI/Antigravity, OpenCode, Windsurf, Cline…).
//! Su propia memoria (`<datos>/memory`) y sus skills no necesitan permiso: son de BrainHUD.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{carpeta_claude, carpeta_personal, normalizar, raices_de_fabrica};

/// Lo que la persona permitió.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Permiso {
    pub concedido: bool,
    /// Cuándo se decidió (segundos desde 1970; 0 = instalación anterior al permiso).
    #[serde(default)]
    pub cuando: i64,
    /// Ids de las fuentes de memoria que se pueden leer (ver [`FUENTES`]).
    #[serde(default)]
    pub memorias: Vec<String>,
}

impl Permiso {
    pub fn todo() -> Self {
        Self { concedido: true, cuando: 0, memorias: FUENTES.iter().map(|f| f.id.to_string()).collect() }
    }
    pub fn memoria(&self, id: &str) -> bool {
        self.concedido && self.memorias.iter().any(|m| m == id)
    }
}

/// Una fuente de memoria de un agente: archivos sueltos o carpetas de markdown, relativos a la casa.
pub struct Fuente {
    pub id: &'static str,
    pub nombre: &'static str,
    /// Rutas relativas a la carpeta personal; una que termina en `/` es carpeta (se leen sus `.md`).
    pub rutas: &'static [&'static str],
}

/// Memorias e instrucciones globales que cada agente lee o escribe por su cuenta.
pub const FUENTES: &[Fuente] = &[
    Fuente { id: "claude", nombre: "Claude Code", rutas: &[".claude/CLAUDE.md"] }, // + projects/*/memory (aparte)
    Fuente { id: "codex", nombre: "OpenAI Codex", rutas: &[".codex/AGENTS.md", ".codex/AGENTS.override.md"] },
    Fuente { id: "gemini", nombre: "Gemini CLI / Antigravity", rutas: &[".gemini/GEMINI.md"] },
    Fuente { id: "opencode", nombre: "OpenCode", rutas: &[".config/opencode/AGENTS.md"] },
    Fuente { id: "windsurf", nombre: "Windsurf", rutas: &[".codeium/windsurf/memories/"] },
    Fuente { id: "cline", nombre: "Cline", rutas: &["Documents/Cline/Rules/"] },
    // Instintos aprendidos por ECC (Everything Claude Code); los lee `crate::ecc::EccDisco`.
    Fuente { id: "ecc", nombre: "ECC (instintos aprendidos)", rutas: &[] },
];

/// Archivos de instrucciones que los agentes leen dentro de cada proyecto (relativos a su raíz).
pub const INSTRUCCIONES_PROYECTO: &[&str] = &[
    "CLAUDE.md", "AGENTS.md", "GEMINI.md", ".cursorrules", ".windsurfrules", ".clinerules", ".github/copilot-instructions.md",
    ".cursor/rules/", ".windsurf/rules/", ".clinerules/", ".roo/rules/", ".kilocode/rules/", ".agent/rules/",
];

/// Los `.md`/`.mdc` de una ruta de fuente (archivo o carpeta), si existen.
pub fn archivos_de(base: &Path, rel: &str) -> Vec<PathBuf> {
    let p = base.join(rel.trim_end_matches('/'));
    if rel.ends_with('/') {
        let Ok(rd) = fs::read_dir(&p) else { return Vec::new() };
        let mut v: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|f| f.is_file() && f.extension().is_some_and(|x| x.eq_ignore_ascii_case("md") || x.eq_ignore_ascii_case("mdc")))
            .collect();
        v.sort();
        v
    } else if p.is_file() {
        vec![p]
    } else {
        Vec::new()
    }
}

/// Carpetas de memoria de Claude Code: `~/.claude/projects/*/memory`.
pub fn memorias_claude(claude: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(claude.join("projects")) else { return Vec::new() };
    rd.flatten().map(|e| e.path().join("memory")).filter(|m| m.is_dir()).collect()
}

/// Lo que se le muestra a la persona para que decida.
#[derive(Debug, Clone, Serialize)]
pub struct Candidatos {
    /// Carpetas donde suele haber proyectos (las que existen) y cuántas subcarpetas tienen.
    pub carpetas: Vec<(String, usize)>,
    /// Fuentes de memoria detectadas: id, nombre, cuántos archivos.
    pub memorias: Vec<(String, String, usize)>,
    pub permiso: Option<Permiso>,
}

pub fn candidatos(permiso: Option<Permiso>) -> Candidatos {
    let casa = carpeta_personal();
    let carpetas = raices_de_fabrica(&casa)
        .into_iter()
        .map(|r| {
            let n = fs::read_dir(&r).map(|rd| rd.flatten().filter(|e| e.path().is_dir()).count()).unwrap_or(0);
            (r, n)
        })
        .collect();
    let mut memorias = Vec::new();
    for f in FUENTES {
        let mut n: usize = f.rutas.iter().map(|r| archivos_de(&casa, r).len()).sum();
        if f.id == "claude" {
            n += memorias_claude(&carpeta_claude())
                .iter()
                .map(|m| fs::read_dir(m).map(|rd| rd.flatten().count()).unwrap_or(0))
                .sum::<usize>();
        }
        if f.id == "ecc" {
            let ecc = crate::ecc::EccDisco::del_sistema();
            n += ecc.documentos_instintos().len();
            // Con ECC instalado se ofrece aunque todavía no haya aprendido nada.
            if n == 0 && ecc.instalado() {
                memorias.push((f.id.to_string(), f.nombre.to_string(), 0));
            }
        }
        if n > 0 {
            memorias.push((f.id.to_string(), f.nombre.to_string(), n));
        }
    }
    Candidatos { carpetas, memorias, permiso }
}

/// La memoria propia de BrainHUD (cualquier agente escribe aquí con `recordar`).
pub fn carpeta_memoria(datos: &Path) -> PathBuf {
    datos.join("memory")
}

/// Ruta normalizada de una carpeta (para guardar en la configuración).
pub fn ruta(p: &Path) -> String {
    normalizar(p)
}
