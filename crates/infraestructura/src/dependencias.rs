//! Adaptadores de las dependencias: mirar la máquina y ejecutar los pasos de instalación.
//!
//! - Plugins: `~/.claude/plugins/installed_plugins.json` (dónde quedó cada uno) y `enabledPlugins` de
//!   `~/.claude/settings.json` (si está apagado). Leer dos JSON: nada de lanzar procesos.
//! - Python: un solo proceso que dice versión y qué módulos importa.
//! - Programas (`git`, `node`): `<programa> --version`, un proceso cada uno.
//! - Python y los programas se guardan 24 h en `<datos>/dependencias.json` para que el inicio de
//!   sesión no lo pague cada vez.
//! - Paquetes npm: si existe `node_modules/<paquete>` dentro de la carpeta del plugin.
//! - Fuentes: nombres de archivo en las carpetas de fuentes ([`crate::tipografia`]).
//! - Acceso a Windows Terminal (solo Windows): si sigue el `.lnk` anotado ([`crate::terminal`]).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use brainhud_dominio::dependencias::{ruta_paquete, Dependencia, Observacion, Paso, PluginVisto, Requisito};
use brainhud_dominio::puertos::{EjecutorPasos, InspectorDependencias};
use brainhud_dominio::{ErrorDominio, Resultado};

use crate::config::carpeta_claude;

/// Cuánto vale lo que se averiguó de Python.
const VIDA_SONDEO: i64 = 24 * 3600;

/// Sin ventana de consola en Windows (los hooks corren sin terminal).
fn oculto(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Sondeo {
    cuando: i64,
    python: Option<(u32, u32)>,
    /// Módulos por los que se preguntó (la caché solo vale para esos).
    #[serde(default)]
    preguntados: Vec<String>,
    /// Los que se pudieron importar.
    modulos: Vec<String>,
    /// Programa → versión, `None` si no está (la caché solo vale para los que aparecen).
    #[serde(default)]
    programas: std::collections::BTreeMap<String, Option<(u32, u32)>>,
}

/// Los dos primeros números de un texto de versión: `v22.3.0` → (22, 3); `git version 2.56.1` → (2, 56).
fn version_en(texto: &str) -> Option<(u32, u32)> {
    let inicio = texto.find(|c: char| c.is_ascii_digit())?;
    let mut partes = texto[inicio..].split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty());
    Some((partes.next()?.parse().ok()?, partes.next()?.parse().ok()?))
}

/// `<programa> --version` (`git` y `node` son ejecutables de verdad también en Windows, no `.cmd`).
fn version_de(programa: &str) -> Option<(u32, u32)> {
    let s = oculto(Command::new(programa).arg("--version")).output().ok()?;
    if !s.status.success() {
        return None;
    }
    version_en(&String::from_utf8_lossy(&s.stdout))
}

pub struct InspectorDisco {
    claude: PathBuf,
    cache: PathBuf,
    ahora: i64,
    /// Ignorar lo guardado (después de instalar algo).
    fresco: bool,
}

impl InspectorDisco {
    pub fn new(datos: &Path, ahora: i64, fresco: bool) -> Self {
        Self { claude: carpeta_claude(), cache: datos.join("dependencias.json"), ahora, fresco }
    }

    /// Para pruebas: otra carpeta de Claude.
    pub fn con_claude(mut self, claude: PathBuf) -> Self {
        self.claude = claude;
        self
    }

    fn plugins(&self) -> std::collections::BTreeMap<String, PluginVisto> {
        let leer = |p: PathBuf| -> serde_json::Value {
            fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
        };
        let instalados = leer(self.claude.join("plugins").join("installed_plugins.json"));
        let ajustes = leer(self.claude.join("settings.json"));
        let mut out = std::collections::BTreeMap::new();
        if let Some(m) = instalados.get("plugins").and_then(|v| v.as_object()) {
            for (id, lista) in m {
                // Una entrada por scope; vale la primera con carpeta.
                let ruta = lista
                    .as_array()
                    .and_then(|l| l.iter().find_map(|e| e.get("installPath").and_then(|r| r.as_str())))
                    .unwrap_or_default();
                // Instalado y sin `false` en enabledPlugins = habilitado.
                let habilitado = ajustes.pointer(&format!("/enabledPlugins/{}", id.replace('~', "~0").replace('/', "~1"))) != Some(&serde_json::Value::Bool(false));
                out.insert(id.clone(), PluginVisto { habilitado, ruta: ruta.to_string() });
            }
        }
        out
    }

    /// Versión de Python y módulos importables, con un solo proceso (el primer intérprete que responda).
    fn sondear_python(modulos: &[&str]) -> Sondeo {
        const GUION: &str = "import sys,importlib.util as u;print(sys.version_info[0],sys.version_info[1]);print(' '.join(m for m in sys.argv[1:] if u.find_spec(m)))";
        for interprete in ["python", "python3", "py"] {
            let Ok(s) = oculto(Command::new(interprete).args(["-c", GUION]).args(modulos)).output() else { continue };
            if !s.status.success() {
                continue;
            }
            let texto = String::from_utf8_lossy(&s.stdout);
            let mut lineas = texto.lines();
            let version = lineas.next().and_then(|l| {
                let mut p = l.split_whitespace().filter_map(|x| x.parse::<u32>().ok());
                Some((p.next()?, p.next()?))
            });
            if version.is_some() {
                let modulos = lineas.next().unwrap_or("").split_whitespace().map(str::to_string).collect();
                return Sondeo { python: version, modulos, ..Default::default() };
            }
        }
        Sondeo::default()
    }

    /// Python (si `con_python`) y los programas, de la caché si es de hoy y preguntó por lo mismo.
    fn sondeo(&self, con_python: bool, modulos: &[&str], programas: &[&str]) -> Sondeo {
        if !self.fresco {
            let guardado: Option<Sondeo> = fs::read(&self.cache).ok().and_then(|b| serde_json::from_slice(&b).ok());
            let vale = |g: &Sondeo| {
                self.ahora - g.cuando < VIDA_SONDEO
                    && modulos.iter().all(|m| g.preguntados.iter().any(|x| x == m))
                    && programas.iter().all(|p| g.programas.contains_key(*p))
            };
            if let Some(g) = guardado.filter(vale) {
                return g;
            }
        }
        let mut s = if con_python { Self::sondear_python(modulos) } else { Sondeo::default() };
        s.cuando = self.ahora;
        s.preguntados = modulos.iter().map(|m| m.to_string()).collect();
        s.programas = programas.iter().map(|p| (p.to_string(), version_de(p))).collect();
        if let Ok(json) = serde_json::to_vec(&s) {
            let _ = crate::disco::escribir_atomico(&self.cache, &json);
        }
        s
    }
}

impl InspectorDependencias for InspectorDisco {
    fn observar(&self, deps: &[Dependencia]) -> Observacion {
        let mut obs = Observacion { plugins: self.plugins(), ..Default::default() };
        // Python y los programas se miran aunque falte el plugin: hacen falta para instalarlo.
        let mut con_python = false;
        let mut modulos: Vec<&str> = Vec::new();
        let mut programas: Vec<&str> = Vec::new();
        for d in deps {
            for r in d.requisitos {
                match *r {
                    Requisito::Programa(p) => {
                        if !programas.contains(&p.id) {
                            programas.push(p.id);
                        }
                    }
                    Requisito::Python { modulos: m, .. } => {
                        con_python = true;
                        modulos.extend(m);
                    }
                    Requisito::PaquetesNode { muestra } => {
                        let Some(p) = d.plugin.and_then(|pl| obs.plugins.get(pl.id)) else { continue };
                        let ruta = ruta_paquete(&p.ruta, muestra);
                        if Path::new(&ruta).is_dir() {
                            obs.paquetes_node.insert(ruta);
                        }
                    }
                    Requisito::Fuente(f) => {
                        if crate::tipografia::instalada(&f) {
                            obs.fuentes.insert(f.id.to_string());
                        }
                    }
                    // Solo en Windows: fuera de Windows queda `None` y no se pide.
                    Requisito::Terminal(_) => {
                        if cfg!(windows) {
                            let datos = self.cache.parent().unwrap_or(Path::new("."));
                            obs.acceso_terminal = Some(crate::terminal::acceso_hecho(datos));
                        }
                    }
                }
            }
        }
        if con_python || !programas.is_empty() {
            let s = self.sondeo(con_python, &modulos, &programas);
            obs.python = s.python;
            obs.modulos_python = s.modulos.into_iter().collect();
            obs.programas = s.programas.into_iter().filter_map(|(p, v)| Some((p, v?))).collect();
        }
        obs
    }
}

/// Ejecuta los pasos de verdad. En Windows, `claude` y `npm` son scripts `.cmd`: van por `cmd /C`.
pub struct EjecutorSistema;

impl EjecutorPasos for EjecutorSistema {
    fn ejecutar(&self, paso: &Paso) -> Resultado<String> {
        let (programa, argumentos, carpeta) = match paso {
            Paso::Comando { programa, argumentos, carpeta } => (programa, argumentos, carpeta),
            Paso::Fuente(f) => return crate::tipografia::instalar(f),
            Paso::Terminal(t) => return crate::terminal::preparar(t, &crate::config::carpeta_datos()),
            Paso::Manual(_) => return Err(ErrorDominio::Invalido(paso.como_texto())),
        };
        let mut c = if cfg!(windows) && matches!(*programa, "claude" | "npm") {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(programa);
            c
        } else {
            Command::new(programa)
        };
        c.args(argumentos);
        if let Some(d) = carpeta {
            c.current_dir(d);
        }
        let s = oculto(&mut c).output().map_err(|e| ErrorDominio::Lectura(format!("{}: {e}", paso.como_texto())))?;
        let salida = format!("{}{}", String::from_utf8_lossy(&s.stdout), String::from_utf8_lossy(&s.stderr));
        if s.status.success() {
            Ok(salida)
        } else {
            Err(ErrorDominio::Almacen(format!("`{}` terminó con {}: {}", paso.como_texto(), s.status, salida.trim())))
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::dependencias::DEPENDENCIAS;

    #[test]
    fn lee_plugins_instalados_y_apagados() {
        let d = std::env::temp_dir().join(format!("brainhud-deps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let claude = d.join("claude");
        fs::create_dir_all(claude.join("plugins")).unwrap();
        let ecc = d.join("cache").join("ecc");
        fs::create_dir_all(ecc.join("node_modules").join("ajv")).unwrap();
        let instalados = serde_json::json!({"version": 2, "plugins": {
            "ecc@ecc": [{"scope": "user", "installPath": ecc.to_string_lossy()}],
            "otro@x": [{"scope": "user", "installPath": "C:/no"}]
        }});
        fs::write(claude.join("plugins/installed_plugins.json"), instalados.to_string()).unwrap();
        fs::write(claude.join("settings.json"), r#"{"enabledPlugins": {"ecc@ecc": true, "otro@x": false}}"#).unwrap();
        let i = InspectorDisco::new(&d, 0, true).con_claude(claude);
        let o = i.observar(&DEPENDENCIAS[..1]);
        assert!(o.plugins["ecc@ecc"].habilitado);
        assert!(!o.plugins["otro@x"].habilitado);
        assert_eq!(o.paquetes_node.len(), 1, "{o:?}");
        assert_eq!(o.python, None, "sin dependencia que pida Python no se lanza Python");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lee_la_version_de_cualquier_formato() {
        assert_eq!(version_en("v22.3.0\n"), Some((22, 3)));
        assert_eq!(version_en("git version 2.56.1.windows.2"), Some((2, 56)));
        assert_eq!(version_en("node"), None);
        assert_eq!(version_en("v22"), None);
    }

    #[test]
    fn la_cache_guarda_los_programas_y_se_reusa() {
        let d = std::env::temp_dir().join(format!("brainhud-deps-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let guardado = Sondeo {
            cuando: 1_000,
            programas: [("git".to_string(), Some((2, 50))), ("node".to_string(), None)].into_iter().collect(),
            ..Default::default()
        };
        fs::write(d.join("dependencias.json"), serde_json::to_vec(&guardado).unwrap()).unwrap();
        let i = InspectorDisco::new(&d, 1_000 + 60, false).con_claude(d.join("sin-claude"));
        let o = i.observar(&DEPENDENCIAS[..1]);
        assert_eq!(o.programas.get("git"), Some(&(2, 50)), "viene de la caché, sin lanzar git");
        assert_eq!(o.programas.get("node"), None, "node no estaba");
        let _ = fs::remove_dir_all(&d);
    }
}
