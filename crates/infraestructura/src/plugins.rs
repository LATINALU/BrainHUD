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
        let ruta = ruta_instalada(entradas).unwrap_or_default();
        // Instalado y sin `false` en enabledPlugins = habilitado.
        let puntero = format!("/enabledPlugins/{}", id.replace('~', "~0").replace('/', "~1"));
        let habilitado = ajustes.pointer(&puntero) != Some(&Value::Bool(false));
        out.insert(id.clone(), PluginInstalado { id: id.clone(), ruta, habilitado });
    }
    out
}

/// Una entrada por scope: vale la de `user` (la que rige en todas partes); si no hay, la primera.
/// Solo rutas absolutas: una relativa se resolvería contra la carpeta de trabajo.
fn ruta_instalada(entradas: &Value) -> Option<String> {
    let lista = entradas.as_array()?;
    let es_user = |e: &&Value| e.get("scope").and_then(Value::as_str) == Some("user");
    lista.iter().find(es_user).and_then(ruta_absoluta).or_else(|| lista.iter().find_map(ruta_absoluta)).map(str::to_string)
}

fn ruta_absoluta(e: &Value) -> Option<&str> {
    e.get("installPath").and_then(Value::as_str).filter(|r| Path::new(r).is_absolute())
}

/// Qué aporta un archivo de un plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clase {
    Skill,
    Comando,
    Agente,
}

/// Lo que declara el manifiesto para `clave` (carpetas o archivos sueltos), o la carpeta de siempre.
/// Solo lo que queda dentro del plugin: nada de `..`, rutas absolutas, ni la raíz entera (`.`).
fn rutas_declaradas(raiz: &Path, manifiesto: &Value, clave: &str) -> Vec<PathBuf> {
    use std::path::Component;
    let declaradas: Vec<&str> = match manifiesto.get(clave) {
        Some(Value::String(s)) => vec![s.as_str()],
        Some(Value::Array(l)) => l.iter().filter_map(Value::as_str).collect(),
        _ => vec![clave],
    };
    declaradas
        .into_iter()
        .filter(|d| {
            let comps: Vec<Component> = Path::new(d).components().collect();
            comps.iter().any(|c| matches!(c, Component::Normal(_)))
                && !comps.iter().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
        })
        // Sin los `./` (y `.\`) del manifiesto: la ruta guardada queda limpia.
        .map(|d| Path::new(d).components().filter(|c| matches!(c, Component::Normal(_))).fold(raiz.to_path_buf(), |p, c| p.join(c)))
        .filter(|p| p.exists())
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

/// Lo que aporta un plugin instalado en `raiz`. No se siguen enlaces simbólicos ni se lee nada que,
/// resuelto, quede fuera de la carpeta del plugin.
fn habilidades_de(raiz: &Path, plugin: &str) -> Vec<Habilidad> {
    let Ok(raiz_real) = raiz.canonicalize() else { return Vec::new() };
    let manifiesto = leer_json(&raiz.join(".claude-plugin").join("plugin.json"));
    let dentro = |p: &Path| p.canonicalize().is_ok_and(|r| r.starts_with(&raiz_real));
    let mut out = Vec::new();
    for (clave, clase, prof) in [
        ("skills", Clase::Skill, PROFUNDIDAD_SKILLS),
        ("commands", Clase::Comando, PROFUNDIDAD_COMANDOS),
        ("agents", Clase::Agente, PROFUNDIDAD_AGENTES),
    ] {
        for declarada in rutas_declaradas(raiz, &manifiesto, clave) {
            if !dentro(&declarada) {
                continue;
            }
            let base = if declarada.is_file() { declarada.parent().unwrap_or(raiz).to_path_buf() } else { declarada.clone() };
            let caminata = WalkBuilder::new(&declarada).max_depth(Some(prof)).standard_filters(false).build();
            for e in caminata.flatten() {
                if e.path_is_symlink() || !e.file_type().is_some_and(|t| t.is_file()) || !dentro(e.path()) {
                    continue;
                }
                if let Some(h) = leer_archivo(e.path(), &base, clase, plugin) {
                    out.push(h);
                }
            }
        }
    }
    out
}

/// Una skill (`SKILL.md`), un comando o un agente (`*.md`). `None` si el archivo no es de esa clase.
/// `base` es la carpeta declarada: un comando en una subcarpeta se llama `sub:nombre`.
fn leer_archivo(ruta: &Path, base: &Path, clase: Clase, plugin: &str) -> Option<Habilidad> {
    let nombre_archivo = ruta.file_name()?.to_string_lossy().to_string();
    let es_md = ruta.extension().is_some_and(|x| x.eq_ignore_ascii_case("md"));
    match clase {
        Clase::Skill if nombre_archivo != "SKILL.md" => return None,
        Clase::Comando | Clase::Agente if !es_md || nombre_archivo.eq_ignore_ascii_case("README.md") => return None,
        _ => {}
    }
    let texto = fs::read_to_string(ruta).ok()?;
    let (enc, cuerpo) = separar_encabezado(&texto);
    let nombre = match clase {
        Clase::Skill => enc.nombre.unwrap_or(ruta.parent()?.file_name()?.to_string_lossy().to_string()),
        // Los comandos se llaman por su archivo, con su espacio de nombres si va en una subcarpeta.
        Clase::Comando => {
            let relativa = ruta.strip_prefix(base).unwrap_or(ruta).with_extension("");
            relativa.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join(":")
        }
        Clase::Agente => enc.nombre.unwrap_or(ruta.file_stem()?.to_string_lossy().to_string()),
    };
    let descripcion = enc.descripcion.unwrap_or_else(|| primer_parrafo(cuerpo));
    let descripcion = match clase {
        Clase::Skill => descripcion,
        Clase::Comando => format!("{PREFIJO_COMANDO}{plugin}:{nombre} — {descripcion}"),
        Clase::Agente => format!("{PREFIJO_AGENTE}{plugin}:{nombre} — {descripcion}"),
    };
    Some(Habilidad {
        nombre,
        descripcion,
        ruta: normalizar(ruta),
        origen: format!("plugin:{plugin}"),
        cuerpo: brainhud_dominio::texto::recortar(cuerpo, TOPE_CUERPO),
    })
}

/// Cómo empieza la descripción de un comando y de un agente de plugin.
pub const PREFIJO_COMANDO: &str = "Comando /";
pub const PREFIJO_AGENTE: &str = "Agente ";

/// 0 skill, 1 comando, 2 agente. Solo cuenta en lo que viene de un plugin: una skill propia cuya
/// descripción empiece por «Agente …» sigue siendo una skill.
pub fn clase(h: &Habilidad) -> u8 {
    if !h.origen.starts_with("plugin:") {
        0
    } else if h.descripcion.starts_with(PREFIJO_COMANDO) {
        1
    } else if h.descripcion.starts_with(PREFIJO_AGENTE) {
        2
    } else {
        0
    }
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
    fn archivos_sueltos_espacios_de_nombres_y_nada_de_la_raiz_entera() {
        let (d, raiz) = armar("sueltos", r#"{"name":"demo","agents":["./agents/a.md"],"skills":["."],"commands":["./cmd/"]}"#, true);
        escribir(&raiz.join("agents/a.md"), "---\nname: a\ndescription: Agente suelto.\n---\n");
        escribir(&raiz.join("agents/b.md"), "---\nname: b\ndescription: no declarado\n---\n");
        escribir(&raiz.join("cmd/x.md"), "---\ndescription: X.\n---\n");
        escribir(&raiz.join("cmd/git/x.md"), "---\ndescription: X de git.\n---\n");
        escribir(&raiz.join("CHANGELOG.md"), "# cambios");
        escribir(&raiz.join("skills/s/SKILL.md"), "---\nname: s\ndescription: x\n---\n");
        let mut nombres: Vec<String> = habilidades(&d).into_iter().map(|h| format!("{}:{}", clase(&h), h.nombre)).collect();
        nombres.sort();
        assert_eq!(nombres, ["1:git:x", "1:x", "2:a"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn vale_el_scope_user_y_solo_rutas_absolutas() {
        let v = serde_json::json!([
            { "scope": "project", "installPath": "C:/otro/1.0" },
            { "scope": "user", "installPath": "relativa/2.0" },
            { "scope": "local", "installPath": "/abs/3.0" },
        ]);
        // El de user es relativo: no vale; queda la primera absoluta.
        let esperada = if cfg!(windows) { "C:/otro/1.0" } else { "/abs/3.0" };
        assert_eq!(ruta_instalada(&v).as_deref(), Some(esperada));
        let v = serde_json::json!([{ "scope": "project", "installPath": "/p" }, { "scope": "user", "installPath": "/u" }]);
        if !cfg!(windows) {
            assert_eq!(ruta_instalada(&v).as_deref(), Some("/u"));
        }
    }

    #[test]
    fn una_skill_propia_que_empieza_por_agente_sigue_siendo_skill() {
        let h = Habilidad { nombre: "x".into(), descripcion: "Agente de ventas".into(), ruta: String::new(), origen: "usuario".into(), cuerpo: String::new() };
        assert_eq!(clase(&h), 0);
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
