//! Plugins de Claude Code instalados y lo que aportan: skills, comandos y agentes.
//!
//! - Dónde quedó cada plugin y si está prendido: `~/.claude/plugins/installed_plugins.json` y
//!   `enabledPlugins` de `~/.claude/settings.json`.
//! - Qué carpetas usa: `.claude-plugin/plugin.json` (`skills`, `commands`, `agents`, texto o lista);
//!   si no las declara, `skills/`, `commands/` y `agents/`, como hace Claude Code.
//!
//! Solo se lee la versión instalada y solo esas carpetas: la caché guarda versiones viejas y algunos
//! plugins (ECC) traen copias espejo (`.agents/`, `.kiro/`, `docs/zh-CN/`…) que no son lo que Claude
//! usa; leerlas metía la copia equivocada, a veces traducida, y la de verdad no se encontraba.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use serde_json::Value;

use brainhud_dominio::habilidad::Habilidad;
use brainhud_dominio::nota::{primer_parrafo, separar_encabezado};

use crate::config::normalizar;

/// Hasta dónde se baja dentro de una carpeta de skills (`x/SKILL.md`, o `grupo/x/SKILL.md`).
const PROFUNDIDAD_SKILLS: usize = 3;
/// Los comandos pueden ir en subcarpetas (espacios de nombres); los agentes, no.
const PROFUNDIDAD_COMANDOS: usize = 2;
const PROFUNDIDAD_AGENTES: usize = 1;
/// Cuánto del cuerpo se guarda para buscar.
const TOPE_CUERPO: usize = 6000;

/// Un plugin tal como lo dejó Claude Code.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginInstalado {
    /// `ecc@ecc`.
    pub id: String,
    /// La carpeta de la versión instalada.
    pub ruta: String,
    pub habilitado: bool,
}

impl PluginInstalado {
    /// `ecc@ecc` → `ecc`.
    pub fn nombre(&self) -> &str {
        self.id.split('@').next().unwrap_or(&self.id)
    }
}

fn leer_json(p: &Path) -> Value {
    fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

/// Los plugins instalados (id → plugin). Vacío si Claude Code no dejó la lista.
pub fn instalados(claude: &Path) -> BTreeMap<String, PluginInstalado> {
    let lista = leer_json(&claude.join("plugins").join("installed_plugins.json"));
    let ajustes = leer_json(&claude.join("settings.json"));
    let mut out = BTreeMap::new();
    let Some(m) = lista.get("plugins").and_then(Value::as_object) else { return out };
    for (id, entradas) in m {
        // Una entrada por scope; vale la primera con carpeta.
        let ruta = entradas
            .as_array()
            .and_then(|l| l.iter().find_map(|e| e.get("installPath").and_then(Value::as_str)))
            .unwrap_or_default();
        // Instalado y sin `false` en enabledPlugins = habilitado.
        let puntero = format!("/enabledPlugins/{}", id.replace('~', "~0").replace('/', "~1"));
        let habilitado = ajustes.pointer(&puntero) != Some(&Value::Bool(false));
        out.insert(id.clone(), PluginInstalado { id: id.clone(), ruta: ruta.to_string(), habilitado });
    }
    out
}

/// Qué aporta un archivo de un plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clase {
    Skill,
    Comando,
    Agente,
}

/// Las carpetas que declara el manifiesto para `clave`, o la de siempre. Solo las que quedan dentro
/// del plugin (un `../` en un manifiesto ajeno no saca la lectura de su carpeta).
fn carpetas_declaradas(raiz: &Path, manifiesto: &Value, clave: &str) -> Vec<PathBuf> {
    use std::path::Component;
    let declaradas: Vec<&str> = match manifiesto.get(clave) {
        Some(Value::String(s)) => vec![s.as_str()],
        Some(Value::Array(l)) => l.iter().filter_map(Value::as_str).collect(),
        _ => vec![clave],
    };
    declaradas
        .into_iter()
        .filter(|d| {
            !Path::new(d)
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
        })
        .map(|d| raiz.join(d.trim_start_matches("./")))
        .filter(|p| p.is_dir())
        .collect()
}

/// Las skills, comandos y agentes de los plugins habilitados.
pub fn habilidades(claude: &Path) -> Vec<Habilidad> {
    let mut out = Vec::new();
    for p in instalados(claude).values().filter(|p| p.habilitado && !p.ruta.is_empty()) {
        out.extend(habilidades_de(Path::new(&p.ruta), p.nombre()));
    }
    out
}

/// Lo que aporta un plugin instalado en `raiz`.
fn habilidades_de(raiz: &Path, plugin: &str) -> Vec<Habilidad> {
    let manifiesto = leer_json(&raiz.join(".claude-plugin").join("plugin.json"));
    let mut out = Vec::new();
    for (clave, clase, prof) in [
        ("skills", Clase::Skill, PROFUNDIDAD_SKILLS),
        ("commands", Clase::Comando, PROFUNDIDAD_COMANDOS),
        ("agents", Clase::Agente, PROFUNDIDAD_AGENTES),
    ] {
        for carpeta in carpetas_declaradas(raiz, &manifiesto, clave) {
            for e in WalkBuilder::new(&carpeta).max_depth(Some(prof)).hidden(false).build().flatten() {
                if let Some(h) = leer_archivo(e.path(), clase, plugin) {
                    out.push(h);
                }
            }
        }
    }
    out
}

/// Una skill (`SKILL.md`), un comando o un agente (`*.md`). `None` si el archivo no es de esa clase.
fn leer_archivo(ruta: &Path, clase: Clase, plugin: &str) -> Option<Habilidad> {
    let nombre_archivo = ruta.file_name()?.to_string_lossy().to_string();
    let es_md = ruta.extension().is_some_and(|x| x.eq_ignore_ascii_case("md"));
    match clase {
        Clase::Skill if nombre_archivo != "SKILL.md" => return None,
        Clase::Comando | Clase::Agente if !es_md || nombre_archivo.eq_ignore_ascii_case("README.md") => return None,
        _ => {}
    }
    let texto = fs::read_to_string(ruta).ok()?;
    let (enc, cuerpo) = separar_encabezado(&texto);
    let de_ruta = match clase {
        Clase::Skill => ruta.parent()?.file_name()?.to_string_lossy().to_string(),
        _ => ruta.file_stem()?.to_string_lossy().to_string(),
    };
    // Los comandos se llaman por su archivo; las skills y los agentes, por su `name`.
    let nombre = match clase {
        Clase::Comando => de_ruta,
        _ => enc.nombre.unwrap_or(de_ruta),
    };
    let descripcion = enc.descripcion.unwrap_or_else(|| primer_parrafo(cuerpo));
    let descripcion = match clase {
        Clase::Skill => descripcion,
        Clase::Comando => format!("Comando /{plugin}:{nombre} — {descripcion}"),
        Clase::Agente => format!("Agente {plugin}:{nombre} — {descripcion}"),
    };
    Some(Habilidad {
        nombre,
        descripcion,
        ruta: normalizar(ruta),
        origen: format!("plugin:{plugin}"),
        cuerpo: brainhud_dominio::texto::recortar(cuerpo, TOPE_CUERPO),
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn escribir(p: &Path, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    /// Una carpeta de Claude con un plugin `demo@m` instalado en `cache/m/demo/2.0`.
    fn armar(n: &str, manifiesto: &str, habilitado: bool) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("brainhud-plugins-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let raiz = d.join("plugins/cache/m/demo/2.0");
        let lista = serde_json::json!({ "version": 2, "plugins": { "demo@m": [{ "scope": "user", "installPath": raiz.to_string_lossy() }] } });
        escribir(&d.join("plugins/installed_plugins.json"), &lista.to_string());
        escribir(&d.join("settings.json"), &serde_json::json!({ "enabledPlugins": { "demo@m": habilitado } }).to_string());
        escribir(&raiz.join(".claude-plugin/plugin.json"), manifiesto);
        (d, raiz)
    }

    #[test]
    fn lee_skills_comandos_y_agentes_y_no_las_copias_espejo() {
        let (d, raiz) = armar("espejo", r#"{"name":"demo","skills":["./skills/"],"commands":["./commands/"]}"#, true);
        escribir(&raiz.join("skills/security-review/SKILL.md"), "---\nname: security-review\ndescription: Security review checklist.\n---\n# x");
        escribir(&raiz.join("docs/zh-CN/skills/security-review/SKILL.md"), "---\nname: security-review\ndescription: 安全审查\n---\n");
        escribir(&raiz.join(".kiro/skills/otra/SKILL.md"), "---\nname: otra\ndescription: copia\n---\n");
        escribir(&raiz.join("commands/rust-review.md"), "---\ndescription: Rust code review.\n---\n# x");
        escribir(&raiz.join("agents/rust-reviewer.md"), "---\nname: rust-reviewer\ndescription: Expert Rust reviewer.\n---\n");
        // Una versión vieja en la caché no cuenta.
        escribir(&d.join("plugins/cache/m/demo/1.0/skills/vieja/SKILL.md"), "---\nname: vieja\ndescription: x\n---\n");

        let hs = habilidades(&d);
        let nombres: Vec<&str> = hs.iter().map(|h| h.nombre.as_str()).collect();
        assert_eq!(hs.len(), 3, "{nombres:?}");
        let seg = hs.iter().find(|h| h.nombre == "security-review").unwrap();
        assert_eq!(seg.descripcion, "Security review checklist.");
        assert!(seg.ruta.ends_with("2.0/skills/security-review/SKILL.md"), "{}", seg.ruta);
        assert_eq!(seg.origen, "plugin:demo");
        let cmd = hs.iter().find(|h| h.nombre == "rust-review").unwrap();
        assert!(cmd.descripcion.starts_with("Comando /demo:rust-review — Rust code review."), "{}", cmd.descripcion);
        let ag = hs.iter().find(|h| h.nombre == "rust-reviewer").unwrap();
        assert!(ag.descripcion.starts_with("Agente demo:rust-reviewer — "), "{}", ag.descripcion);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn respeta_la_carpeta_declarada_y_no_sale_del_plugin() {
        let (d, raiz) = armar("declarada", r#"{"name":"demo","skills":"./.claude/skills/","commands":["../../afuera"]}"#, true);
        escribir(&raiz.join(".claude/skills/materials/SKILL.md"), "---\nname: materials\ndescription: PBR.\n---\n");
        escribir(&raiz.join("skills/no/SKILL.md"), "---\nname: no\ndescription: x\n---\n");
        escribir(&d.join("plugins/cache/m/afuera/x.md"), "---\ndescription: x\n---\n");
        let hs = habilidades(&d);
        assert_eq!(hs.iter().map(|h| h.nombre.as_str()).collect::<Vec<_>>(), ["materials"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn apagado_no_aporta_nada() {
        let (d, raiz) = armar("apagado", r#"{"name":"demo"}"#, false);
        escribir(&raiz.join("skills/a/SKILL.md"), "---\nname: a\ndescription: x\n---\n");
        assert!(habilidades(&d).is_empty());
        assert_eq!(instalados(&d).len(), 1);
        let _ = fs::remove_dir_all(&d);
    }
}
