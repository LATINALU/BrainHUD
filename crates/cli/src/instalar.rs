//! `brainhud instalar`: conecta BrainHUD con los agentes de IA y editores de la persona.
//!
//! A cada uno le registra el servidor MCP (`brainhud mcp`) en su archivo de configuración y le
//! deja, en sus instrucciones globales, cómo usar la memoria. Nunca reemplaza un archivo: lee lo
//! que hay, agrega solo la entrada `brainhud`, guarda un respaldo `.brainhud-respaldo` la primera
//! vez, y lo que escribe en las instrucciones va entre marcas para poder quitarlo.
//! Formatos verificados en la documentación oficial de cada herramienta (diciembre de 2026).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use brainhud_infraestructura::config::{carpeta_personal, normalizar};

/// Cómo se registra el servidor en el archivo de un agente.
#[derive(Clone, Copy, PartialEq)]
enum Formato {
    /// `{"mcpServers": {"brainhud": {"command", "args"}}}` (Gemini, Antigravity, Cursor, Devin, Cline, Roo).
    McpServers,
    /// Igual, con `"type": "stdio"` y `"tools": ["*"]` (GitHub Copilot).
    Copilot,
    /// TOML `[mcp_servers.brainhud]` (Codex).
    CodexToml,
    /// `{"mcp": {"brainhud": {"type": "local", "command": [..]}}}` (OpenCode, Kilo Code).
    McpLocal,
    /// `{"context_servers": {"brainhud": {...}}}` (Zed).
    Zed,
    /// `{"mcp": {"servers": {"brainhud": {"command", "args"}}}}` (NodeCode).
    McpServidores,
    /// YAML: solo se muestra el bloque (Continue).
    SoloMostrar,
}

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

const MARCA_INICIO: &str = "<!-- brainhud:inicio (lo escribe `brainhud instalar`; `brainhud instalar --quitar` lo saca) -->";
const MARCA_FIN: &str = "<!-- brainhud:fin -->";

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
- Si el usuario pide que le expliques algo en 3D: hazlo con la skill anatomy (un modelo isométrico interactivo en HTML)
  y guárdalo en su proyecto o en ~/.brainhud/figuras/; el HUD de BrainHUD lo abre solo.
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

fn respaldar(p: &Path) {
    let r = PathBuf::from(format!("{}.brainhud-respaldo", p.display()));
    if p.exists() && !r.exists() {
        let _ = fs::copy(p, r);
    }
}

fn leer_json(p: &Path) -> anyhow::Result<Value> {
    if !p.exists() {
        return Ok(json!({}));
    }
    let t = fs::read_to_string(p)?;
    let t = t.trim_start_matches('\u{feff}').trim();
    if t.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(t).map_err(|e| anyhow::anyhow!("no es JSON puro ({e}); quizá tiene comentarios"))
}

/// La entrada del servidor en el formato del agente.
fn entrada(f: Formato, bin: &str) -> Value {
    match f {
        Formato::McpServers | Formato::Zed | Formato::McpServidores => json!({"command": bin, "args": ["mcp"]}),
        Formato::Copilot => json!({"type": "stdio", "command": bin, "args": ["mcp"], "tools": ["*"]}),
        Formato::McpLocal => json!({"type": "local", "command": [bin, "mcp"], "enabled": true}),
        Formato::CodexToml | Formato::SoloMostrar => Value::Null,
    }
}

/// Registra (o quita) el servidor en un archivo de configuración. Devuelve qué hizo.
fn registrar(ag: &Agente, archivo: &Path, bin: &str, quitar: bool) -> anyhow::Result<String> {
    if ag.formato == Formato::CodexToml {
        let t = fs::read_to_string(archivo).unwrap_or_default();
        let (antes, despues) = partir_toml(&t);
        let nuevo = if quitar {
            format!("{}{}", antes, despues)
        } else {
            let bloque = format!("[mcp_servers.brainhud]\ncommand = {}\nargs = [\"mcp\"]\n", toml_texto(bin));
            format!("{}{}{}{}", antes, if antes.is_empty() || antes.ends_with("\n\n") { "" } else { "\n" }, bloque, despues)
        };
        if nuevo == t {
            return Ok("sin cambios".into());
        }
        respaldar(archivo);
        fs::create_dir_all(archivo.parent().unwrap())?;
        fs::write(archivo, nuevo)?;
        return Ok(if quitar { "quitado".into() } else { "registrado".into() });
    }
    let mut v = leer_json(archivo)?;
    let obj = v.as_object_mut().ok_or_else(|| anyhow::anyhow!("la raíz no es un objeto"))?;
    let clave = match ag.formato {
        Formato::McpLocal | Formato::McpServidores => "mcp",
        Formato::Zed => "context_servers",
        _ => "mcpServers",
    };
    // OpenCode V2 anida los servidores en mcp.servers: se respeta lo que ya tenga el archivo.
    let anidado = (ag.formato == Formato::McpLocal && obj.get("mcp").and_then(|m| m.get("servers")).is_some()) || ag.formato == Formato::McpServidores;
    let contenedor = obj.entry(clave).or_insert_with(|| json!({}));
    let contenedor = if anidado {
        contenedor.as_object_mut().ok_or_else(|| anyhow::anyhow!("`{clave}` no es un objeto"))?.entry("servers").or_insert_with(|| json!({}))
    } else {
        contenedor
    };
    let mapa = contenedor.as_object_mut().ok_or_else(|| anyhow::anyhow!("`{clave}` no es un objeto"))?;
    let e = entrada(ag.formato, bin);
    let cambio = if quitar { mapa.remove("brainhud").is_some() } else if mapa.get("brainhud") != Some(&e) {
        mapa.insert("brainhud".into(), e);
        true
    } else {
        false
    };
    if !cambio {
        return Ok("sin cambios".into());
    }
    respaldar(archivo);
    fs::create_dir_all(archivo.parent().unwrap())?;
    fs::write(archivo, serde_json::to_string_pretty(&v)? + "\n")?;
    Ok(if quitar { "quitado".into() } else { "registrado".into() })
}

fn toml_texto(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Separa la tabla `[mcp_servers.brainhud]` (si está) del resto del TOML: (lo de antes, lo de después).
fn partir_toml(t: &str) -> (String, String) {
    let Some(ini) = t.find("[mcp_servers.brainhud]") else { return (t.to_string(), String::new()) };
    let resto = &t[ini + 1..];
    let fin = resto.find("\n[").map(|i| ini + 1 + i + 1).unwrap_or(t.len());
    (t[..ini].to_string(), t[fin..].to_string())
}

/// Pone (o quita) el bloque de BrainHUD entre marcas en un archivo de instrucciones.
fn instrucciones(archivo: &Path, quitar: bool) -> anyhow::Result<String> {
    let t = fs::read_to_string(archivo).unwrap_or_default();
    let limpio = match (t.find(MARCA_INICIO), t.find(MARCA_FIN)) {
        (Some(a), Some(b)) if b > a => format!("{}{}", &t[..a], t[b + MARCA_FIN.len()..].trim_start_matches(['\r', '\n'])),
        _ => t.clone(),
    };
    let nuevo = if quitar {
        limpio.trim_end().to_string() + if limpio.trim().is_empty() { "" } else { "\n" }
    } else {
        let sep = if limpio.trim().is_empty() { "" } else { "\n\n" };
        format!("{}{sep}{MARCA_INICIO}\n{INSTRUCCIONES_AGENTE}\n{MARCA_FIN}\n", limpio.trim_end())
    };
    if nuevo == t {
        return Ok("sin cambios".into());
    }
    if quitar && nuevo.trim().is_empty() && !t.replace(MARCA_INICIO, "").replace(MARCA_FIN, "").replace(INSTRUCCIONES_AGENTE, "").trim().is_empty() {
        return Ok("sin cambios".into());
    }
    respaldar(archivo);
    if quitar && nuevo.trim().is_empty() {
        // Solo tenía lo de BrainHUD: el archivo era nuestro.
        fs::remove_file(archivo)?;
        let _ = fs::remove_file(format!("{}.brainhud-respaldo", archivo.display()));
        return Ok("quitadas (archivo borrado: solo tenía lo de BrainHUD)".into());
    }
    fs::create_dir_all(archivo.parent().unwrap())?;
    fs::write(archivo, nuevo)?;
    Ok(if quitar { "quitadas".into() } else { "escritas".into() })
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
                if matches!(c, Comando::Skill) {
                    let _ = f.parent().map(fs::remove_dir);
                }
                out.push(format!("  Comando /brainhud-memoria quitado: {}", normalizar(&f)));
            }
            continue;
        }
        // Windsurf y Devin Desktop leen la misma carpeta de workflows: que la IA use su propio nombre.
        let quien = if matches!(id, "windsurf" | "devin") { "<windsurf o devin: el editor que seas, en minúsculas>" } else { id };
        let texto = contenido_comando(*c, &crate::anexar::prompt_con(bin, quien));
        let r = f.parent().map(fs::create_dir_all).transpose().and_then(|_| fs::write(&f, texto));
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

pub fn casa() -> PathBuf {
    carpeta_personal()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn json_sin_romper_lo_que_hay() {
        let tmp = std::env::temp_dir().join(format!("brainhud-inst-{}", std::process::id()));
        let f = tmp.join("mcp.json");
        fs::create_dir_all(&tmp).unwrap();
        fs::write(&f, r#"{"zeta": 1, "mcpServers": {"otro": {"command": "x"}}, "alfa": true}"#).unwrap();
        let ag = AGENTES.iter().find(|a| a.id == "cursor").unwrap();
        assert_eq!(registrar(ag, &f, "/b/brainhud", false).unwrap(), "registrado");
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["otro"]["command"], "x");
        assert_eq!(v["mcpServers"]["brainhud"]["args"][0], "mcp");
        // El orden de las claves se respeta.
        let t = fs::read_to_string(&f).unwrap();
        assert!(t.find("zeta").unwrap() < t.find("alfa").unwrap());
        assert!(PathBuf::from(format!("{}.brainhud-respaldo", f.display())).exists());
        assert_eq!(registrar(ag, &f, "/b/brainhud", false).unwrap(), "sin cambios");
        assert_eq!(registrar(ag, &f, "", true).unwrap(), "quitado");
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert!(v["mcpServers"].get("brainhud").is_none() && v["mcpServers"].get("otro").is_some());
        // JSON con comentarios: no se toca.
        fs::write(&f, "{ // comentario\n}").unwrap();
        assert!(registrar(ag, &f, "/b", false).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn codex_toml_y_opencode() {
        let tmp = std::env::temp_dir().join(format!("brainhud-inst2-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let toml = tmp.join("config.toml");
        fs::write(&toml, "model = \"x\"\n\n[mcp_servers.otro]\ncommand = \"y\"\n").unwrap();
        let codex = AGENTES.iter().find(|a| a.id == "codex").unwrap();
        registrar(codex, &toml, "C:\\b\\brainhud.exe", false).unwrap();
        let t = fs::read_to_string(&toml).unwrap();
        assert!(t.contains("[mcp_servers.otro]") && t.contains("command = \"C:\\\\b\\\\brainhud.exe\""), "{t}");
        registrar(codex, &toml, "", true).unwrap();
        let t = fs::read_to_string(&toml).unwrap();
        assert!(!t.contains("brainhud") && t.contains("[mcp_servers.otro]"), "{t}");
        // OpenCode V2 (mcp.servers) se respeta.
        let oc = tmp.join("opencode.json");
        fs::write(&oc, r#"{"mcp":{"servers":{}}}"#).unwrap();
        let ag = AGENTES.iter().find(|a| a.id == "opencode").unwrap();
        registrar(ag, &oc, "/b", false).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&oc).unwrap()).unwrap();
        assert_eq!(v["mcp"]["servers"]["brainhud"]["command"][1], "mcp");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn nodecode_mcp_servers() {
        let tmp = std::env::temp_dir().join(format!("brainhud-inst4-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let f = tmp.join("config.jsonc");
        fs::write(&f, r#"{"general":{"default_model":"x"},"mcp":{"servers":{"godot":{"command":"node","args":["a.js"],"enabled":false}}}}"#).unwrap();
        let ag = AGENTES.iter().find(|a| a.id == "nodecode").unwrap();
        assert_eq!(registrar(ag, &f, "/b/brainhud", false).unwrap(), "registrado");
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["mcp"]["servers"]["brainhud"]["args"][0], "mcp");
        assert_eq!(v["mcp"]["servers"]["godot"]["command"], "node");
        assert_eq!(v["general"]["default_model"], "x");
        // Sin sección mcp todavía: se crea.
        fs::write(&f, "{}").unwrap();
        registrar(ag, &f, "/b", false).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["mcp"]["servers"]["brainhud"]["command"], "/b");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn instrucciones_entre_marcas() {
        let tmp = std::env::temp_dir().join(format!("brainhud-inst3-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let f = tmp.join("AGENTS.md");
        fs::write(&f, "# Mis reglas\nNo borrar nada.\n").unwrap();
        instrucciones(&f, false).unwrap();
        instrucciones(&f, false).unwrap(); // dos veces: un solo bloque
        let t = fs::read_to_string(&f).unwrap();
        assert_eq!(t.matches(MARCA_INICIO).count(), 1);
        assert!(t.starts_with("# Mis reglas"));
        instrucciones(&f, true).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "# Mis reglas\nNo borrar nada.\n");
        let _ = fs::remove_dir_all(&tmp);
    }
}
