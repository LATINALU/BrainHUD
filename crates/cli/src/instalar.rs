//! `brainhud instalar`: conecta BrainHUD con los agentes de IA y editores de la persona.
//!
//! A cada uno le registra el servidor MCP (`brainhud mcp`) en su archivo de configuración y le
//! deja, en sus instrucciones globales, cómo usar la memoria. Qué cambiar lo decide el dominio
//! ([`brainhud_dominio::instalacion`]: solo lo de BrainHUD, nunca un archivo que no entiende); aquí se
//! lee, se respalda (`.brainhud-respaldo`, la primera vez) y se escribe de forma atómica.
//! Formatos verificados en la documentación oficial de cada herramienta (diciembre de 2026).

use std::fs;
use std::path::{Path, PathBuf};

use brainhud_dominio::instalacion::{entrada, equivalentes, fusionar_instrucciones, fusionar_json, fusionar_toml, Formato, Fusion, NOMBRE};
use brainhud_infraestructura::config::{carpeta_personal, normalizar};
use brainhud_infraestructura::disco::escribir_atomico;

pub struct Agente {
    pub id: &'static str,
    pub nombre: &'static str,
    /// Carpetas cuya existencia dice que está instalado (relativas a la casa; `%APPDATA%/` = carpeta de AppData).
    detectar: &'static [&'static str],
    /// Archivos de configuración MCP posibles; se usa el primero que exista o, si ninguno, el primero.
    config: &'static [&'static str],
    formato: Formato,
    /// Instrucciones globales que el agente lee siempre (vacío = no tiene archivo global).
    instrucciones: &'static [&'static str],
    nota: &'static str,
}

pub const AGENTES: &[Agente] = &[
    Agente { id: "claude", nombre: "Claude Code", detectar: &[".claude"], config: &[], formato: Formato::SoloMostrar, instrucciones: &[],
        nota: "Usa el plugin: `claude plugin marketplace add <repo de BrainHUD>` y `claude plugin install brainhud@brainhud` (trae MCP, hooks y skills)." },
    Agente { id: "codex", nombre: "OpenAI Codex", detectar: &[".codex"], config: &[".codex/config.toml"], formato: Formato::CodexToml, instrucciones: &[".codex/AGENTS.md"], nota: "" },
    Agente { id: "gemini", nombre: "Gemini CLI", detectar: &[".gemini"], config: &[".gemini/settings.json"], formato: Formato::McpServers, instrucciones: &[".gemini/GEMINI.md"], nota: "" },
    Agente { id: "antigravity", nombre: "Google Antigravity", detectar: &[".gemini/config", ".gemini/antigravity"], config: &[".gemini/config/mcp_config.json", ".gemini/antigravity/mcp_config.json"], formato: Formato::McpServers, instrucciones: &[".gemini/GEMINI.md"], nota: "" },
    Agente { id: "cursor", nombre: "Cursor (Grok Build)", detectar: &[".cursor"], config: &[".cursor/mcp.json"], formato: Formato::McpServers, instrucciones: &[],
        nota: "Cursor guarda las reglas globales en su configuración: en cada proyecto lee AGENTS.md." },
    Agente { id: "devin", nombre: "Devin Local / Desktop", detectar: &["%APPDATA%/devin", ".config/devin", ".devin"], config: &["%APPDATA%/devin/mcp_config.json", ".config/devin/mcp_config.json"], formato: Formato::McpServers, instrucciones: &[".devin/global_rules.md"],
        nota: "Devin en la nube no puede lanzar un programa de esta PC: solo Devin Local (Desktop/CLI)." },
    Agente { id: "windsurf", nombre: "Windsurf", detectar: &[".codeium/windsurf"], config: &[".codeium/windsurf/mcp_config.json"], formato: Formato::McpServers, instrucciones: &[".codeium/windsurf/memories/global_rules.md"], nota: "" },
    Agente { id: "copilot", nombre: "GitHub Copilot (VS Code)", detectar: &[".copilot"], config: &[".copilot/mcp-config.json"], formato: Formato::Copilot, instrucciones: &[], nota: "En cada proyecto lee .github/copilot-instructions.md y AGENTS.md." },
    Agente { id: "cline", nombre: "Cline", detectar: &[".cline", "%APPDATA%/Code/User/globalStorage/saoudrizwan.claude-dev"], config: &["%APPDATA%/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json", ".cline/data/settings/cline_mcp_settings.json"], formato: Formato::McpServers, instrucciones: &["Documents/Cline/Rules/brainhud.md"], nota: "" },
    Agente { id: "roo", nombre: "Roo Code", detectar: &["%APPDATA%/Code/User/globalStorage/rooveterinaryinc.roo-cline", ".roo"], config: &["%APPDATA%/Code/User/globalStorage/rooveterinaryinc.roo-cline/settings/mcp_settings.json"], formato: Formato::McpServers, instrucciones: &[".roo/rules/brainhud.md"], nota: "" },
    Agente { id: "opencode", nombre: "OpenCode", detectar: &[".config/opencode"], config: &[".config/opencode/opencode.json", ".config/opencode/opencode.jsonc"], formato: Formato::McpLocal, instrucciones: &[".config/opencode/AGENTS.md"], nota: "" },
    Agente { id: "kilo", nombre: "Kilo Code", detectar: &[".config/kilo"], config: &[".config/kilo/kilo.json", ".config/kilo/kilo.jsonc"], formato: Formato::McpLocal, instrucciones: &[".config/kilo/AGENTS.md"], nota: "" },
    Agente { id: "nodecode", nombre: "NodeCode", detectar: &[".nodecode"], config: &[".nodecode/config.jsonc"], formato: Formato::McpServidores, instrucciones: &[".nodecode/AGENTS.md"],
        nota: "NodeCode no tiene comandos en markdown: lee ~/.nodecode/AGENTS.md en cada sesión (ahí queda cómo guardar el contexto). En NodeCode: `/mcp` para ver el servidor." },
    Agente { id: "zed", nombre: "Zed", detectar: &["%APPDATA%/Zed", ".config/zed"], config: &["%APPDATA%/Zed/settings.json", ".config/zed/settings.json"], formato: Formato::Zed, instrucciones: &["%APPDATA%/Zed/AGENTS.md", ".config/zed/AGENTS.md"], nota: "" },
    Agente { id: "continue", nombre: "Continue", detectar: &[".continue"], config: &[".continue/config.yaml"], formato: Formato::SoloMostrar, instrucciones: &[],
        nota: "Agrega en ~/.continue/config.yaml:\n  mcpServers:\n    - name: brainhud\n      type: stdio\n      command: <BINARIO>\n      args: [\"mcp\"]" },
];

/// Lo que se le dice a cada agente en sus instrucciones globales.
pub const INSTRUCCIONES_AGENTE: &str = "## Memoria universal (BrainHUD)

Tienes el servidor MCP `brainhud`: la memoria del usuario compartida por todos sus agentes de IA, con el código de sus
proyectos. Úsalo así:
- Al empezar una tarea sobre un proyecto o tema: `sobre` (lo que ya se sabe y se decidió) y, para orientarte en un
  proyecto, `mapa_repo`.
- Antes de escribir una función o sistema nuevo: `buscar_codigo`, por si ya existe en otro proyecto (léelo con `ver_codigo`).
- Antes de cambiar una firma: `impacto`. Tras un cambio: `pruebas` (solo las que tocan lo cambiado).
- Al cerrar una decisión, una preferencia o regla del usuario («no hagas X»), o algo reutilizable: `recordar`
  (tipo `feedback` para reglas). Así lo sabrán los demás agentes.
- Cuando el usuario pida «guarda el contexto en BrainHUD» (o `/brainhud-memoria`), o al cerrar un trabajo grande:
  escribe el contexto del proyecto en markdown (propósito, estado, arquitectura y decisiones, reglas del usuario,
  cómo probar, pendientes, archivos clave) y guárdalo con la herramienta `anexar_contexto`, o en la terminal con
  `brainhud anexar <archivo.md> --agente <tu-nombre>`.
- Si lo anotado por el usuario choca con tu costumbre o con una skill, manda lo anotado.
- Si `permiso` dice que no se concedió, pregúntale si quiere crear su cerebro y llama a `conceder_permiso` solo con lo
  que acepte.";

fn appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

/// Resuelve una ruta del catálogo (`%APPDATA%/…` o relativa a la casa). `None` si no aplica en este sistema.
fn resolver(casa: &Path, r: &str) -> Option<PathBuf> {
    match r.strip_prefix("%APPDATA%/") {
        Some(resto) => appdata().map(|a| a.join(resto)),
        None => Some(casa.join(r)),
    }
}

impl Agente {
    pub fn detectado(&self, casa: &Path) -> bool {
        self.detectar.iter().filter_map(|d| resolver(casa, d)).any(|p| p.exists())
    }

    fn archivo_config(&self, casa: &Path) -> Option<PathBuf> {
        let todas: Vec<PathBuf> = self.config.iter().filter_map(|c| resolver(casa, c)).collect();
        todas.iter().find(|p| p.exists()).cloned().or_else(|| {
            // Si no existe ninguno, el primero cuya carpeta exista (o el primero de la lista).
            todas.iter().find(|p| p.parent().is_some_and(|d| d.exists())).cloned().or_else(|| todas.first().cloned())
        })
    }

    fn archivo_instrucciones(&self, casa: &Path) -> Option<PathBuf> {
        let todas: Vec<PathBuf> = self.instrucciones.iter().filter_map(|c| resolver(casa, c)).collect();
        todas.iter().find(|p| p.exists() || p.parent().is_some_and(|d| d.exists())).cloned().or_else(|| todas.first().cloned())
    }
}

/// Dónde vive el binario para los agentes: `<datos>/bin/brainhud(.exe)`, estable aunque se mueva el repo.
pub fn binario_estable(datos: &Path) -> anyhow::Result<PathBuf> {
    let actual = std::env::current_exe()?;
    let nombre = if cfg!(windows) { "brainhud.exe" } else { "brainhud" };
    let destino = datos.join("bin").join(nombre);
    if actual != destino {
        fs::create_dir_all(destino.parent().unwrap())?;
        let distinto = fs::metadata(&destino).map(|m| m.len()).ok() != fs::metadata(&actual).map(|m| m.len()).ok();
        if !destino.exists() || distinto {
            // Si está en uso (un agente lo tiene abierto), se aparta y se copia el nuevo.
            if destino.exists() && fs::copy(&actual, &destino).is_err() {
                let apartado = destino.with_extension("viejo");
                let _ = fs::remove_file(&apartado);
                fs::rename(&destino, &apartado)?;
                fs::copy(&actual, &destino)?;
            } else if !destino.exists() {
                fs::copy(&actual, &destino)?;
            }
        }
    }
    Ok(destino)
}

fn respaldo_de(p: &Path) -> PathBuf {
    PathBuf::from(format!("{}.brainhud-respaldo", p.display()))
}

/// Respaldo del original: solo la primera vez y solo si es de la persona (un archivo que ya tiene a
/// BrainHUD no es «el de antes»). Así el respaldo siempre es el archivo previo a BrainHUD.
fn respaldar(p: &Path) -> std::io::Result<()> {
    let r = respaldo_de(p);
    if p.exists() && !r.exists() && !fs::read_to_string(p).is_ok_and(|t| t.contains(NOMBRE)) {
        fs::copy(p, r)?;
    }
    Ok(())
}

/// El texto de un archivo; vacío si no existe. Otro error (permisos) se informa: no se pisa a ciegas.
fn leer(p: &Path) -> anyhow::Result<String> {
    match fs::read_to_string(p) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(anyhow::anyhow!("no pude leer {}: {e}", normalizar(p))),
    }
}

/// Aplica en disco lo que decidió el dominio. `hecho` = cómo se dice que se escribió.
///
/// Al quitar, si lo que queda equivale al respaldo (el archivo de antes de BrainHUD), vuelve el
/// respaldo tal cual, byte a byte: sin reformatear el JSON de la persona ni dejar copias sueltas.
pub(crate) fn aplicar(archivo: &Path, f: Fusion, hecho: &str) -> anyhow::Result<String> {
    let r = respaldo_de(archivo);
    let original = fs::read_to_string(&r).ok().filter(|o| !o.contains(NOMBRE));
    match f {
        Fusion::SinCambios => Ok("sin cambios".into()),
        Fusion::Escribir(t) => {
            if original.as_deref().is_some_and(|o| equivalentes(&t, o)) {
                fs::rename(&r, archivo)?;
                return Ok(format!("{hecho} (vuelve el archivo original)"));
            }
            respaldar(archivo)?;
            escribir_atomico(archivo, t.as_bytes())?;
            Ok(hecho.into())
        }
        Fusion::Borrar => {
            if original.is_some() {
                // La persona tenía un archivo (aunque vacío): vuelve el suyo.
                fs::rename(&r, archivo)?;
                return Ok(format!("{hecho} (vuelve el archivo original)"));
            }
            // Solo tenía lo de BrainHUD: el archivo (y un respaldo nuestro, si quedó) eran de BrainHUD.
            fs::remove_file(archivo)?;
            let _ = fs::remove_file(&r);
            Ok(format!("{hecho} (archivo borrado: solo tenía lo de BrainHUD)"))
        }
    }
}

/// Registra (o quita) el servidor en un archivo de configuración. Devuelve qué hizo.
fn registrar(ag: &Agente, archivo: &Path, bin: &str, quitar: bool) -> anyhow::Result<String> {
    let texto = leer(archivo)?;
    let f = match ag.formato {
        Formato::CodexToml => fusionar_toml(&texto, bin, quitar),
        otro => fusionar_json(&texto, otro, bin, quitar).map_err(|e| anyhow::anyhow!("{e}"))?,
    };
    aplicar(archivo, f, if quitar { "quitado" } else { "registrado" })
}

/// Pone (o quita) el bloque de BrainHUD entre marcas en un archivo de instrucciones.
fn instrucciones(archivo: &Path, quitar: bool) -> anyhow::Result<String> {
    let f = fusionar_instrucciones(&leer(archivo)?, INSTRUCCIONES_AGENTE, quitar);
    aplicar(archivo, f, if quitar { "quitadas" } else { "escritas" })
}

/// Cómo se escribe el comando `/brainhud-memoria` en cada editor.
#[derive(Clone, Copy)]
enum Comando {
    /// Markdown con `description` en el frontmatter (Windsurf/Devin workflows, OpenCode, Kilo).
    Md,
    /// Markdown sin frontmatter (Cline workflows).
    MdSolo,
    /// TOML con `description` y `prompt` (Gemini CLI).
    Toml,
    /// Skill: `<carpeta>/SKILL.md` con `name` y `description` (Codex, Cursor).
    Skill,
}

/// Dónde va el comando `/brainhud-memoria` de cada agente (verificado en sus docs, diciembre de 2026).
fn comandos_de(id: &str) -> &'static [(&'static str, Comando)] {
    match id {
        "windsurf" | "devin" => &[(".codeium/windsurf/global_workflows/brainhud-memoria.md", Comando::Md)],
        "opencode" => &[(".config/opencode/commands/brainhud-memoria.md", Comando::Md)],
        "kilo" => &[(".config/kilo/commands/brainhud-memoria.md", Comando::Md)],
        "gemini" => &[(".gemini/commands/brainhud-memoria.toml", Comando::Toml)],
        "codex" => &[(".codex/skills/brainhud-memoria/SKILL.md", Comando::Skill)],
        "cursor" => &[(".cursor/skills/brainhud-memoria/SKILL.md", Comando::Skill)],
        "cline" => &[("Documents/Cline/Workflows/brainhud-memoria.md", Comando::MdSolo)],
        _ => &[],
    }
}

const DESCRIPCION_COMANDO: &str = "Guarda en BrainHUD (la memoria de todos tus editores de IA) el contexto de este proyecto";

fn contenido_comando(c: Comando, prompt: &str) -> String {
    match c {
        Comando::Md => format!("---
description: {DESCRIPCION_COMANDO}
---

{prompt}
"),
        Comando::MdSolo => format!("# brainhud-memoria

{DESCRIPCION_COMANDO}.

{prompt}
"),
        Comando::Toml => format!("description = \"{DESCRIPCION_COMANDO}\"
prompt = '''
{prompt}
'''
"),
        Comando::Skill => format!(
            "---
name: brainhud-memoria
description: {DESCRIPCION_COMANDO}. Úsala cuando el usuario pida guardar el contexto en BrainHUD.
disable-model-invocation: true
---

{prompt}
"
        ),
    }
}

/// Escribe (o quita) el comando `/brainhud-memoria` de un agente. Solo borra lo que es de BrainHUD.
fn comandos(id: &str, casa: &Path, bin: &str, quitar: bool) -> Vec<String> {
    let mut out = Vec::new();
    for (rel, c) in comandos_de(id) {
        let Some(f) = resolver(casa, rel) else { continue };
        if quitar {
            if fs::read_to_string(&f).is_ok_and(|t| t.contains("anexar")) {
                let _ = fs::remove_file(&f);
                // Las carpetas que quedan vacías (`skills/brainhud-memoria`, `skills/`, `commands/`) se van;
                // `remove_dir` no borra una carpeta con algo adentro.
                let mut carpeta = f.parent();
                for _ in 0..if matches!(c, Comando::Skill) { 2 } else { 1 } {
                    if let Some(d) = carpeta {
                        if fs::remove_dir(d).is_err() {
                            break;
                        }
                        carpeta = d.parent();
                    }
                }
                out.push(format!("  Comando /brainhud-memoria quitado: {}", normalizar(&f)));
            }
            continue;
        }
        // Windsurf y Devin Desktop leen la misma carpeta de workflows: que la IA use su propio nombre.
        let quien = if matches!(id, "windsurf" | "devin") { "<windsurf o devin: el editor que seas, en minúsculas>" } else { id };
        let texto = contenido_comando(*c, &crate::anexar::prompt_con(bin, quien));
        let r = escribir_atomico(&f, texto.as_bytes());
        out.push(match r {
            Ok(_) => format!("  Comando /brainhud-memoria: {}", normalizar(&f)),
            Err(e) => format!("  ✗ Comando /brainhud-memoria: {e}"),
        });
    }
    out
}

/// Lista de agentes: cuáles están en esta máquina.
pub fn lista(casa: &Path) -> String {
    let mut out = String::from("Agentes de IA y editores que BrainHUD sabe conectar:\n");
    for a in AGENTES {
        let hooks = if crate::ganchos::CON_HOOKS.contains(&a.id) { "  (+ hooks)" } else { "" };
        out.push_str(&format!("  {} {:12} {}{hooks}\n", if a.detectado(casa) { "●" } else { "○" }, a.id, a.nombre));
    }
    out.push_str("\n● = encontrado en esta máquina. Conectar: `brainhud instalar <id>` (o `--todos` los encontrados). Quitar: `--quitar`.\n");
    out
}

/// Instala (o quita) BrainHUD en un agente. Devuelve el informe.
pub fn instalar(datos: &Path, casa: &Path, id: &str, quitar: bool) -> anyhow::Result<String> {
    let ag = AGENTES.iter().find(|a| a.id == id).ok_or_else(|| anyhow::anyhow!("no conozco el agente «{id}» (ver `brainhud instalar`)"))?;
    let bin = if quitar { String::new() } else { normalizar(&binario_estable(datos)?) };
    let mut out = format!("{}:\n", ag.nombre);
    if ag.formato == Formato::SoloMostrar {
        out.push_str(&format!("  {}\n", ag.nota.replace("<BINARIO>", &bin)));
        return Ok(out);
    }
    match ag.archivo_config(casa) {
        Some(f) => match registrar(ag, &f, &bin, quitar) {
            Ok(r) => out.push_str(&format!("  MCP {r}: {}\n", normalizar(&f))),
            Err(e) => {
                let e2 = entrada(ag.formato, &bin);
                out.push_str(&format!("  ✗ No toqué {} ({e}). Agrégalo a mano:\n    \"brainhud\": {}\n", normalizar(&f), e2));
            }
        },
        None => out.push_str("  (este agente no tiene archivo de configuración en este sistema)\n"),
    }
    if let Some(f) = ag.archivo_instrucciones(casa) {
        match instrucciones(&f, quitar) {
            Ok(r) => out.push_str(&format!("  Instrucciones {r}: {}\n", normalizar(&f))),
            Err(e) => out.push_str(&format!("  ✗ Instrucciones: {e}\n")),
        }
    }
    for l in comandos(ag.id, casa, &bin, quitar) {
        out.push_str(&l);
        out.push(char::from(10u8));
    }
    // Hooks propios del agente: contexto automático en cada pedido y registro de lo que edita.
    if let Some(l) = crate::ganchos::instalar(ag.id, casa, &bin, quitar) {
        out.push_str(&l);
        out.push(char::from(10u8));
    }
    if !ag.nota.is_empty() {
        out.push_str(&format!("  Nota: {}\n", ag.nota));
    }
    if !quitar {
        out.push_str("  Reinicia el agente para que cargue el servidor.\n");
    }
    Ok(out)
}

/// Quita BrainHUD de todos los agentes donde esté (MCP, instrucciones, comandos y hooks), con los
/// mismos cuidados que al instalar. No borra los datos: la memoria propia y el índice son de la persona.
pub fn desinstalar(datos: &Path, casa: &Path) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "Desinstalar BrainHUD de los agentes de esta máquina:");
    let mut algo = false;
    for ag in AGENTES.iter().filter(|a| a.formato != Formato::SoloMostrar) {
        match instalar(datos, casa, ag.id, true) {
            // Solo se informa el agente si se le quitó algo o si algo falló.
            Ok(r) if r.lines().any(|l| l.contains("quitad") || l.contains('✗')) => {
                algo = true;
                for l in r.lines().filter(|l| !l.contains("sin cambios") && !l.trim_start().starts_with("Nota:")) {
                    let _ = writeln!(out, "{l}");
                }
            }
            Ok(_) => {}
            Err(e) => {
                algo = true;
                let _ = writeln!(out, "{}: ✗ {e}", ag.nombre);
            }
        }
    }
    if !algo {
        let _ = writeln!(out, "  Ningún agente tenía a BrainHUD registrado.");
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "Claude Code: el plugin se quita con `claude plugin uninstall brainhud@brainhud`.");
    let _ = writeln!(
        out,
        "Tus datos (memoria propia, índice, configuración y el binario de los agentes) siguen en {}: bórralos a mano solo si ya no los quieres.",
        normalizar(datos)
    );
    out
}

pub fn casa() -> PathBuf {
    carpeta_personal()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::Value;

    fn carpeta(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("brainhud-inst-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn registra_respalda_una_vez_y_quita() {
        let d = carpeta("json");
        let f = d.join("mcp.json");
        fs::write(&f, r#"{"mcpServers": {"otro": {"command": "x"}}}"#).unwrap();
        let ag = AGENTES.iter().find(|a| a.id == "cursor").unwrap();
        assert_eq!(registrar(ag, &f, "/b/brainhud", false).unwrap(), "registrado");
        let original = fs::read_to_string(respaldo_de(&f)).unwrap();
        assert!(!original.contains("brainhud"), "el respaldo es el archivo de antes");
        assert_eq!(registrar(ag, &f, "/b/brainhud", false).unwrap(), "sin cambios");
        assert_eq!(registrar(ag, &f, "/b/otro", false).unwrap(), "registrado");
        assert_eq!(fs::read_to_string(respaldo_de(&f)).unwrap(), original, "el respaldo no se pisa");
        // Al quitar vuelve el original byte a byte (sin el reformateo) y el respaldo se consume.
        assert_eq!(registrar(ag, &f, "", true).unwrap(), "quitado (vuelve el archivo original)");
        assert_eq!(fs::read_to_string(&f).unwrap(), original);
        assert!(!respaldo_de(&f).exists());
        // Si la persona cambió algo suyo mientras tanto, no se pisa: se quita solo lo de BrainHUD.
        registrar(ag, &f, "/b/brainhud", false).unwrap();
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        v["mcpServers"]["nuevo"] = serde_json::json!({"command": "n"});
        fs::write(&f, v.to_string()).unwrap();
        assert_eq!(registrar(ag, &f, "", true).unwrap(), "quitado");
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert!(v["mcpServers"].get("brainhud").is_none());
        assert!(v["mcpServers"].get("otro").is_some() && v["mcpServers"].get("nuevo").is_some());
        // Lo que no se entiende no se toca.
        fs::write(&f, "{ // comentario\n}").unwrap();
        assert!(registrar(ag, &f, "/b", false).is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), "{ // comentario\n}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn instrucciones_propias_se_borran_al_quitar() {
        let d = carpeta("md");
        let f = d.join("AGENTS.md");
        assert_eq!(instrucciones(&f, false).unwrap(), "escritas");
        assert!(fs::read_to_string(&f).unwrap().contains("brainhud:inicio"));
        assert!(instrucciones(&f, true).unwrap().starts_with("quitadas (archivo borrado"));
        assert!(!f.exists() && !respaldo_de(&f).exists());
        let _ = fs::remove_dir_all(&d);
    }
}
