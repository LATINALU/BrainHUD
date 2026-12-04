//! Hooks de los demás agentes (Codex, Gemini CLI, Antigravity, Cursor, Devin, Copilot).
//!
//! Cada agente manda su evento con otros nombres de campo y espera la respuesta en otra forma. Aquí se traduce
//! su entrada a la de Claude Code (lo que entienden los hooks de `hooks.rs`) y la salida de vuelta a su formato,
//! y se instalan/quitan sus archivos de hooks. Formatos verificados en la documentación oficial (diciembre de 2026):
//! - Codex: `~/.codex/hooks.json`, `{"hooks":{Evento:[{"hooks":[{type,command,timeout s}]}]}}`; salida
//!   `hookSpecificOutput.additionalContext`. Hay que confiar los hooks nuevos con `/hooks`.
//! - Gemini CLI: `hooks` dentro de `~/.gemini/settings.json`; `BeforeAgent`/`AfterTool`/`AfterAgent`; timeout en ms.
//! - Antigravity: `~/.gemini/config/hooks.json`, mapa nombre → eventos; sin evento de pedido (`PreInvocation` con
//!   `lastUserInput`); salida `injectSteps` (queda en la historia: se inyecta una vez por pedido).
//! - Cursor (Grok Build): `~/.cursor/hooks.json`, `{"version":1,"hooks":{evento:[{command,timeout}]}}`; el pedido
//!   no admite contexto; `afterFileEdit` trae `file_path`; en Windows corre los comandos con PowerShell.
//! - Devin Local: `hooks` dentro de `%APPDATA%/devin/config.json` (unix `~/.config/devin/config.json`), como Claude.
//! - Copilot CLI: `~/.copilot/hooks/brainhud.json`, `{"version":1,"hooks":{evento:[{type,bash,powershell,timeoutSec}]}}`,
//!   campos camelCase; `additionalContext` en sessionStart/postToolUse, el pedido no admite contexto.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use brainhud_infraestructura::config::normalizar;

/// Agentes con hooks propios que BrainHUD sabe conectar.
pub const CON_HOOKS: &[&str] = &["codex", "gemini", "antigravity", "cursor", "devin", "copilot"];

/// (evento de BrainHUD, evento nativo, tiempo en la unidad del agente) para cada agente.
fn eventos(id: &str) -> &'static [(&'static str, &'static str, u64)] {
    match id {
        "codex" => &[("inicio", "SessionStart", 10), ("pedido", "UserPromptSubmit", 10), ("herramienta", "PostToolUse", 5), ("fin", "Stop", 5)],
        "gemini" => &[("inicio", "SessionStart", 10_000), ("pedido", "BeforeAgent", 10_000), ("herramienta", "AfterTool", 5_000), ("fin", "AfterAgent", 5_000)],
        "antigravity" => &[("inicio", "SessionStart", 10), ("pedido", "PreInvocation", 10), ("herramienta", "PostToolUse", 5), ("fin", "Stop", 5)],
        "cursor" => &[("inicio", "sessionStart", 10), ("pedido", "beforeSubmitPrompt", 10), ("herramienta", "afterFileEdit", 5), ("fin", "stop", 5)],
        "devin" => &[("inicio", "SessionStart", 10), ("pedido", "UserPromptSubmit", 10), ("herramienta", "PostToolUse", 5), ("fin", "Stop", 5)],
        "copilot" => &[("inicio", "sessionStart", 10), ("pedido", "userPromptSubmitted", 10), ("herramienta", "postToolUse", 5), ("fin", "agentStop", 5)],
        _ => &[],
    }
}

/// Si el agente le pasa al modelo lo que el hook devuelve en ese evento.
pub fn puede_inyectar(id: &str, evento: &str) -> bool {
    match (id, evento) {
        (_, "fin") => false,
        ("cursor", "pedido") | ("copilot", "pedido") => false,
        // afterFileEdit de Cursor no tiene salida; postToolUse de Antigravity tampoco.
        ("cursor", "herramienta") | ("antigravity", "herramienta") => false,
        _ => true,
    }
}

// ───────────────────────── entrada: del agente al formato de Claude ─────────────────────────

fn texto<'a>(v: &'a Value, claves: &[&str]) -> Option<&'a str> {
    claves.iter().find_map(|k| v.get(*k).and_then(Value::as_str)).filter(|s| !s.is_empty())
}

fn primera_de_lista(v: &Value, claves: &[&str]) -> Option<String> {
    claves.iter().find_map(|k| v.get(*k).and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str).map(str::to_string))
}

/// Carpeta de trabajo del evento (o de las variables que deja el agente).
fn carpeta(e: &Value) -> Option<String> {
    texto(e, &["cwd"])
        .map(str::to_string)
        .or_else(|| primera_de_lista(e, &["workspace_roots", "workspacePaths"]))
        .or_else(|| {
            ["GEMINI_CWD", "GEMINI_PROJECT_DIR", "DEVIN_PROJECT_DIR", "CURSOR_PROJECT_DIR"]
                .iter()
                .find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()))
        })
}

/// Qué hizo la herramienta con el archivo, por su nombre (cada agente nombra distinto las suyas).
fn clase_herramienta(nombre: &str) -> Option<&'static str> {
    let n = nombre.rsplit(['.', ':', '/']).next().unwrap_or(nombre).to_lowercase();
    if ["write", "create", "new_file", "add_file"].iter().any(|k| n.contains(k)) {
        Some("Write")
    } else if ["edit", "replace", "patch", "str_replace", "multi"].iter().any(|k| n.contains(k)) {
        Some("Edit")
    } else if ["read", "view", "open"].iter().any(|k| n.contains(k)) && !n.contains("thread") {
        Some("Read")
    } else {
        None
    }
}

/// Archivos que nombra un parche `apply_patch` (`*** Update File: x`, `*** Add File: y`).
fn archivos_de_parche(p: &str) -> Vec<(String, &'static str)> {
    p.lines()
        .filter_map(|l| {
            let l = l.trim();
            l.strip_prefix("*** Update File:")
                .map(|r| (r.trim().to_string(), "Edit"))
                .or_else(|| l.strip_prefix("*** Add File:").map(|r| (r.trim().to_string(), "Write")))
        })
        .filter(|(r, _)| !r.is_empty())
        .collect()
}

fn absoluta(ruta: &str, cwd: Option<&str>) -> String {
    let p = Path::new(ruta);
    match cwd {
        Some(c) if p.is_relative() => normalizar(&Path::new(c).join(p)),
        _ => ruta.replace('\\', "/"),
    }
}

/// Traduce el evento de un agente a uno o más eventos con forma de Claude Code (`session_id`, `cwd`, `prompt`,
/// `tool_name`, `tool_input.file_path`). La sesión es `agente:<id>`, como la del vigía: así el relevo, el HUD y las
/// métricas saben de qué editor vino. Vacío = el evento no le interesa a BrainHUD.
pub fn traducir(id: &str, evento: &str, e: &Value) -> Vec<Value> {
    let cwd = carpeta(e);
    let base = |extra: Value| {
        let mut m = Map::new();
        m.insert("session_id".into(), json!(format!("agente:{id}")));
        if let Some(c) = &cwd {
            m.insert("cwd".into(), json!(c));
        }
        if let Value::Object(x) = extra {
            m.extend(x);
        }
        Value::Object(m)
    };
    match evento {
        "inicio" | "fin" => vec![base(json!({}))],
        "pedido" => match texto(e, &["prompt", "lastUserInput", "initialPrompt"]) {
            Some(p) => vec![base(json!({ "prompt": p }))],
            None => Vec::new(),
        },
        "herramienta" => {
            // Cursor afterFileEdit: la ruta viene arriba.
            if let Some(f) = texto(e, &["file_path"]) {
                return vec![base(json!({"tool_name": "Edit", "tool_input": {"file_path": absoluta(f, cwd.as_deref())}}))];
            }
            let nombre = texto(e, &["tool_name", "toolName"]).or_else(|| e.pointer("/toolCall/name").and_then(Value::as_str)).unwrap_or("");
            let mut args = e.get("tool_input").or_else(|| e.get("toolArgs")).or_else(|| e.pointer("/toolCall/args")).cloned().unwrap_or(Value::Null);
            // Copilot manda los argumentos como texto JSON.
            if let Some(s) = args.as_str() {
                args = serde_json::from_str(s).unwrap_or_else(|_| json!({ "command": s }));
            }
            // apply_patch (Codex y otros): las rutas van dentro del parche.
            let parche = texto(&args, &["command", "patch", "input"]).filter(|t| t.contains("*** ")).map(str::to_string)
                .or_else(|| args.get("command").and_then(Value::as_array).and_then(|a| a.iter().filter_map(Value::as_str).find(|t| t.contains("*** "))).map(str::to_string));
            if let Some(p) = parche {
                return archivos_de_parche(&p)
                    .into_iter()
                    .map(|(r, clase)| base(json!({"tool_name": clase, "tool_input": {"file_path": absoluta(&r, cwd.as_deref())}})))
                    .collect();
            }
            let Some(clase) = clase_herramienta(nombre) else {
                // Otra herramienta: solo se anota para el HUD con su nombre.
                return if nombre.is_empty() { Vec::new() } else { vec![base(json!({"tool_name": nombre, "tool_input": args}))] };
            };
            let ruta = texto(&args, &["file_path", "filePath", "path", "Path", "absolute_path", "target_file", "TargetFile", "notebook_path", "file"]);
            match ruta {
                Some(r) => {
                    let mut entrada = args.clone();
                    if let Value::Object(m) = &mut entrada {
                        m.insert("file_path".into(), json!(absoluta(r, cwd.as_deref())));
                    }
                    vec![base(json!({"tool_name": clase, "tool_input": entrada}))]
                }
                None => vec![base(json!({"tool_name": nombre}))],
            }
        }
        _ => Vec::new(),
    }
}

// ───────────────────────── salida: del contexto de BrainHUD al formato del agente ─────────────────────────

/// La respuesta en la forma del agente. `nativo` es el nombre del evento en ese agente.
pub fn salida(id: &str, evento: &str, textos: &[String]) -> Option<Value> {
    if textos.is_empty() || !puede_inyectar(id, evento) {
        return None;
    }
    let t = textos.join("\n\n");
    let nativo = eventos(id).iter().find(|x| x.0 == evento).map(|x| x.1).unwrap_or(evento);
    Some(match id {
        "copilot" => json!({ "additionalContext": t }),
        "cursor" => json!({ "additional_context": t }),
        "antigravity" => json!({ "injectSteps": [{ "systemMessage": { "systemMessage": t } }] }),
        _ => json!({ "hookSpecificOutput": { "hookEventName": nativo, "additionalContext": t } }),
    })
}

/// Antigravity llama `PreInvocation` en cada vuelta del agente y lo inyectado queda en la historia:
/// solo el primer `PreInvocation` de cada pedido nuevo cuenta como pedido.
pub fn pedido_nuevo(datos: &Path, id: &str, e: &Value) -> bool {
    if id != "antigravity" {
        return true;
    }
    let Some(p) = texto(e, &["lastUserInput"]) else { return false };
    let conv = texto(e, &["conversationId"]).unwrap_or("");
    let f = datos.join("ganchos_ultimo.json");
    let mut v: Value = fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    let clave = format!("{id}:{conv}");
    if v.get(&clave).and_then(Value::as_str) == Some(p) {
        return false;
    }
    if let Value::Object(m) = &mut v {
        // Se guarda solo la última conversación de cada agente.
        m.retain(|k, _| !k.starts_with(&format!("{id}:")));
        m.insert(clave, json!(p));
    }
    let _ = fs::write(&f, v.to_string());
    true
}

// ───────────────────────── instalación ─────────────────────────

fn appdata() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

/// Archivo de hooks del agente en esta máquina.
pub fn archivo(id: &str, casa: &Path) -> Option<PathBuf> {
    Some(match id {
        "codex" => casa.join(".codex/hooks.json"),
        "gemini" => casa.join(".gemini/settings.json"),
        "antigravity" => casa.join(".gemini/config/hooks.json"),
        "cursor" => casa.join(".cursor/hooks.json"),
        "copilot" => std::env::var_os("COPILOT_HOME").map(PathBuf::from).unwrap_or_else(|| casa.join(".copilot")).join("hooks/brainhud.json"),
        "devin" => match (cfg!(windows), appdata()) {
            (true, Some(a)) => a.join("devin/config.json"),
            _ => casa.join(".config/devin/config.json"),
        },
        _ => return None,
    })
}

/// La línea de comando para un shell (PowerShell necesita `&` delante de una ruta con comillas).
fn linea(bin: &str, evento: &str, id: &str, powershell: bool) -> String {
    let b = if bin.contains(' ') {
        if powershell { format!("& \"{bin}\"") } else { format!("\"{bin}\"") }
    } else {
        bin.to_string()
    };
    format!("{b} hook {evento} --agente {id}")
}

/// Una entrada de hook que escribió BrainHUD (para reemplazarla o quitarla sin tocar las del usuario).
fn es_nuestra(v: &Value) -> bool {
    let t = v.to_string();
    t.contains("brainhud") && t.contains(" hook ") && t.contains("--agente")
}

/// La entrada de un evento en el formato del agente.
fn entrada_evento(id: &str, bin: &str, evento: &str, tiempo: u64) -> Value {
    match id {
        "cursor" => json!({ "command": linea(bin, evento, id, cfg!(windows)), "timeout": tiempo }),
        "copilot" => json!({ "type": "command", "bash": linea(bin, evento, id, false), "powershell": linea(bin, evento, id, true), "timeoutSec": tiempo }),
        "codex" => {
            let mut h = json!({ "type": "command", "command": linea(bin, evento, id, false), "timeout": tiempo });
            if evento == "herramienta" || evento == "fin" {
                h["async"] = json!(true);
            }
            json!({ "hooks": [h] })
        }
        _ => json!({ "hooks": [{ "type": "command", "command": linea(bin, evento, id, false), "timeout": tiempo }] }),
    }
}

fn leer(p: &Path) -> anyhow::Result<Value> {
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

/// Pone (o quita) los hooks de BrainHUD en el documento de configuración del agente. Devuelve si cambió.
pub fn aplicar(id: &str, doc: &mut Value, bin: &str, quitar: bool) -> anyhow::Result<bool> {
    let antes = doc.clone();
    let raiz = doc.as_object_mut().ok_or_else(|| anyhow::anyhow!("la raíz no es un objeto"))?;
    if id == "antigravity" {
        // Mapa nombre → eventos: BrainHUD tiene su propia entrada.
        if quitar {
            raiz.remove("brainhud");
        } else {
            let mut m = Map::new();
            for (ev, nativo, t) in eventos(id) {
                m.insert((*nativo).into(), json!([entrada_evento(id, bin, ev, *t)]));
            }
            raiz.insert("brainhud".into(), Value::Object(m));
        }
        return Ok(*doc != antes);
    }
    if matches!(id, "cursor" | "copilot") && !quitar {
        raiz.entry("version").or_insert(json!(1));
    }
    let hooks = raiz.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or_else(|| anyhow::anyhow!("`hooks` no es un objeto"))?;
    for (ev, nativo, t) in eventos(id) {
        let lista = hooks.entry(*nativo).or_insert_with(|| json!([]));
        let lista = lista.as_array_mut().ok_or_else(|| anyhow::anyhow!("`hooks.{nativo}` no es una lista"))?;
        lista.retain(|x| !es_nuestra(x));
        if !quitar {
            lista.push(entrada_evento(id, bin, ev, *t));
        }
    }
    hooks.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    // Si BrainHUD creó la sección y ya no queda nada, se va también.
    if quitar && hooks.is_empty() {
        raiz.remove("hooks");
    }
    Ok(*doc != antes)
}

/// Instala (o quita) los hooks de un agente. `None` si el agente no tiene hooks.
pub fn instalar(id: &str, casa: &Path, bin: &str, quitar: bool) -> Option<String> {
    let f = archivo(id, casa)?;
    let r = (|| -> anyhow::Result<&'static str> {
        if quitar && !f.exists() {
            return Ok("sin cambios");
        }
        let mut doc = leer(&f)?;
        if !aplicar(id, &mut doc, bin, quitar)? {
            return Ok("sin cambios");
        }
        let r = PathBuf::from(format!("{}.brainhud-respaldo", f.display()));
        // El archivo de Copilot es solo de BrainHUD: no necesita respaldo.
        if id != "copilot" && f.exists() && !r.exists() {
            let _ = fs::copy(&f, r);
        }
        // El archivo propio de Copilot se borra entero al quitar.
        if quitar && id == "copilot" && doc.get("hooks").is_none() {
            fs::remove_file(&f)?;
            return Ok("quitados");
        }
        fs::create_dir_all(f.parent().unwrap())?;
        fs::write(&f, serde_json::to_string_pretty(&doc)? + "\n")?;
        Ok(if quitar { "quitados" } else { "registrados" })
    })();
    let nota = if id == "codex" && !quitar { " (en Codex, confía los hooks nuevos con /hooks)" } else { "" };
    Some(match r {
        Ok(r) => format!("  Hooks {r}: {}{nota}", normalizar(&f)),
        Err(e) => format!("  ✗ Hooks: no toqué {} ({e})", normalizar(&f)),
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn traduce_cada_agente() {
        // Codex: parche con dos archivos.
        let e = json!({"session_id": "x", "cwd": "C:/p/tienda", "tool_name": "apply_patch",
            "tool_input": {"command": "*** Begin Patch\n*** Update File: src/caja.rs\n@@\n*** Add File: src/nuevo.rs\n+x\n*** End Patch"}});
        let v = traducir("codex", "herramienta", &e);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0]["tool_name"], "Edit");
        assert_eq!(v[0]["tool_input"]["file_path"], "C:/p/tienda/src/caja.rs");
        assert_eq!(v[1]["tool_name"], "Write");
        assert_eq!(v[0]["session_id"], "agente:codex");
        // Copilot: camelCase y argumentos como texto.
        let e = json!({"sessionId": "s", "cwd": "/p", "toolName": "edit", "toolArgs": "{\"path\": \"/p/a.rs\"}"});
        let v = traducir("copilot", "herramienta", &e);
        assert_eq!(v[0]["tool_input"]["file_path"], "/p/a.rs");
        assert_eq!(v[0]["tool_name"], "Edit");
        // Antigravity: toolCall.args.Path y workspacePaths.
        let e = json!({"conversationId": "c", "workspacePaths": ["/w"], "toolCall": {"name": "write_file", "args": {"Path": "/w/b.ts"}}});
        let v = traducir("antigravity", "herramienta", &e);
        assert_eq!((v[0]["tool_name"].as_str(), v[0]["cwd"].as_str()), (Some("Write"), Some("/w")));
        // Cursor afterFileEdit y pedido.
        let e = json!({"conversation_id": "c", "workspace_roots": ["/r"], "file_path": "/r/x.py"});
        assert_eq!(traducir("cursor", "herramienta", &e)[0]["tool_input"]["file_path"], "/r/x.py");
        let e = json!({"lastUserInput": "arregla la caja"});
        assert_eq!(traducir("antigravity", "pedido", &e)[0]["prompt"], "arregla la caja");
        // Gemini: read_file con ruta absoluta; otra herramienta solo se nombra.
        let e = json!({"tool_name": "read_file", "tool_input": {"absolute_path": "/g/a.md"}});
        assert_eq!(traducir("gemini", "herramienta", &e)[0]["tool_name"], "Read");
        let e = json!({"tool_name": "run_shell_command", "tool_input": {"command": "ls"}});
        assert_eq!(traducir("gemini", "herramienta", &e)[0]["tool_name"], "run_shell_command");
    }

    #[test]
    fn salida_en_la_forma_de_cada_uno() {
        let t = vec!["hola".to_string()];
        assert_eq!(salida("codex", "pedido", &t).unwrap()["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
        assert_eq!(salida("gemini", "pedido", &t).unwrap()["hookSpecificOutput"]["hookEventName"], "BeforeAgent");
        assert_eq!(salida("copilot", "inicio", &t).unwrap()["additionalContext"], "hola");
        assert_eq!(salida("cursor", "inicio", &t).unwrap()["additional_context"], "hola");
        assert!(salida("cursor", "pedido", &t).is_none() && salida("copilot", "pedido", &t).is_none());
        assert_eq!(salida("antigravity", "pedido", &t).unwrap()["injectSteps"][0]["systemMessage"]["systemMessage"], "hola");
        assert!(salida("codex", "pedido", &[]).is_none());
    }

    #[test]
    fn instala_sin_tocar_lo_ajeno() {
        // Gemini: settings.json compartido con otros hooks del usuario.
        let mut doc = json!({"theme": "x", "hooks": {"AfterTool": [{"matcher": "*", "hooks": [{"type": "command", "command": "mi-linter"}]}]}});
        assert!(aplicar("gemini", &mut doc, "/b/brainhud", false).unwrap());
        assert!(!aplicar("gemini", &mut doc, "/b/brainhud", false).unwrap(), "dos veces = sin cambios");
        assert_eq!(doc["hooks"]["AfterTool"].as_array().unwrap().len(), 2);
        assert_eq!(doc["hooks"]["BeforeAgent"][0]["hooks"][0]["command"], "/b/brainhud hook pedido --agente gemini");
        assert_eq!(doc["hooks"]["BeforeAgent"][0]["hooks"][0]["timeout"], 10_000);
        assert!(aplicar("gemini", &mut doc, "", true).unwrap());
        assert_eq!(doc, json!({"theme": "x", "hooks": {"AfterTool": [{"matcher": "*", "hooks": [{"type": "command", "command": "mi-linter"}]}]}}));
        let mut d = json!({"hooks": {}});
        aplicar("devin", &mut d, "/b/brainhud", false).unwrap();
        aplicar("devin", &mut d, "", true).unwrap();
        assert_eq!(d, json!({}));
        // Cursor y Copilot: version 1 y forma plana.
        let mut c = json!({});
        aplicar("cursor", &mut c, "/b/brainhud", false).unwrap();
        assert_eq!(c["version"], 1);
        assert!(c["hooks"]["afterFileEdit"][0]["command"].as_str().unwrap().ends_with("hook herramienta --agente cursor"));
        let mut c = json!({});
        aplicar("copilot", &mut c, "/con espacio/brainhud", false).unwrap();
        assert_eq!(c["hooks"]["userPromptSubmitted"][0]["powershell"], "& \"/con espacio/brainhud\" hook pedido --agente copilot");
        assert_eq!(c["hooks"]["agentStop"][0]["timeoutSec"], 5);
        // Antigravity: entrada propia en el mapa.
        let mut a = json!({"otro": {"Stop": []}});
        aplicar("antigravity", &mut a, "/b/brainhud", false).unwrap();
        assert!(a["brainhud"]["PreInvocation"][0]["hooks"][0]["command"].is_string() && a["otro"].is_object());
        aplicar("antigravity", &mut a, "", true).unwrap();
        assert_eq!(a, json!({"otro": {"Stop": []}}));
    }

    #[test]
    fn antigravity_pedido_una_vez() {
        let tmp = std::env::temp_dir().join(format!("brainhud-ganchos-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let e = json!({"conversationId": "c1", "lastUserInput": "hola"});
        assert!(pedido_nuevo(&tmp, "antigravity", &e));
        assert!(!pedido_nuevo(&tmp, "antigravity", &e));
        assert!(pedido_nuevo(&tmp, "antigravity", &json!({"conversationId": "c1", "lastUserInput": "otra cosa"})));
        assert!(pedido_nuevo(&tmp, "codex", &e));
        let _ = fs::remove_dir_all(&tmp);
    }
}
