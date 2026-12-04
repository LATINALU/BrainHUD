//! Las dependencias de BrainHUD: lo que tiene que estar instalado para que funcione al 100 %.
//!
//! BrainHUD corre solo (es un binario en Rust), pero se apoya en dos plugins de Claude Code:
//! - **ECC** (Everything Claude Code): skills, agentes, hooks de calidad, costos e instintos.
//! - **CLI-Anything**: convierte programas con interfaz gráfica en CLIs que los agentes pueden usar.
//!
//! Aquí está el catálogo, cómo se evalúa lo que se vio en la máquina y qué pasos arreglan lo que falta.
//! Mirar la máquina y ejecutar los pasos es de la infraestructura (puertos en [`crate::puertos`]).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Algo más que el plugin necesita para funcionar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requisito {
    /// Python con esta versión mínima y estos módulos.
    Python { minimo: (u32, u32), modulos: &'static [&'static str] },
    /// Paquetes npm dentro de la carpeta del plugin (Claude Code no instala los de ECC porque su
    /// `package.json` usa `overrides`). Se comprueba por este paquete.
    PaquetesNode { muestra: &'static str },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dependencia {
    pub id: &'static str,
    pub nombre: &'static str,
    /// Para qué la usa BrainHUD, en una línea.
    pub para_que: &'static str,
    /// Identificador del plugin en Claude Code (`nombre@marketplace`).
    pub plugin: &'static str,
    /// Repositorio del marketplace (`dueño/repo` de GitHub).
    pub marketplace: &'static str,
    pub requisitos: &'static [Requisito],
}

pub const DEPENDENCIAS: &[Dependencia] = &[
    Dependencia {
        id: "ecc",
        nombre: "ECC (Everything Claude Code)",
        para_que: "skills y agentes de calidad, hooks de seguridad, costo real por sesión e instintos aprendidos",
        plugin: "ecc@ecc",
        marketplace: "affaan-m/ECC",
        requisitos: &[Requisito::PaquetesNode { muestra: "ajv" }],
    },
    Dependencia {
        id: "cli-anything",
        nombre: "CLI-Anything",
        para_que: "convertir programas con interfaz gráfica en CLIs que los agentes pueden usar",
        plugin: "cli-anything@cli-anything",
        marketplace: "HKUDS/CLI-Anything",
        requisitos: &[Requisito::Python { minimo: (3, 10), modulos: &["click", "pytest", "prompt_toolkit"] }],
    },
];

/// Un plugin tal como lo registra Claude Code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginVisto {
    pub habilitado: bool,
    /// Carpeta donde quedó instalado.
    pub ruta: String,
}

/// Lo que se vio en la máquina.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observacion {
    /// Plugin (`nombre@marketplace`) → cómo está.
    pub plugins: BTreeMap<String, PluginVisto>,
    /// Versión de Python (mayor, menor), si hay.
    pub python: Option<(u32, u32)>,
    /// Módulos de Python que se pueden importar (de los que se preguntaron).
    pub modulos_python: BTreeSet<String>,
    /// Carpetas `node_modules/<paquete>` que existen (rutas de plugin con el paquete que se buscó).
    pub paquetes_node: BTreeSet<String>,
}

/// Qué le falta a una dependencia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Falta {
    /// El plugin no está instalado.
    Plugin,
    /// Está instalado pero apagado.
    Deshabilitado,
    /// No hay Python o es más viejo que el mínimo.
    Python { tiene: Option<(u32, u32)>, minimo: (u32, u32) },
    /// Faltan estos módulos de Python.
    ModulosPython(Vec<String>),
    /// Faltan los paquetes npm en la carpeta del plugin.
    PaquetesNode { ruta: String },
}

impl Falta {
    pub fn describir(&self) -> String {
        match self {
            Self::Plugin => "no está instalado".into(),
            Self::Deshabilitado => "está instalado pero deshabilitado".into(),
            Self::Python { tiene: None, minimo: (a, b) } => format!("necesita Python {a}.{b}+ y no se encontró Python"),
            Self::Python { tiene: Some((x, y)), minimo: (a, b) } => format!("necesita Python {a}.{b}+ (hay {x}.{y})"),
            Self::ModulosPython(m) => format!("faltan módulos de Python: {}", m.join(", ")),
            Self::PaquetesNode { .. } => "faltan sus paquetes npm (Claude Code no los instala)".into(),
        }
    }
}

/// Cómo quedó una dependencia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstadoDependencia {
    pub id: &'static str,
    pub nombre: &'static str,
    pub faltas: Vec<Falta>,
}

impl EstadoDependencia {
    pub fn lista(&self) -> bool {
        self.faltas.is_empty()
    }
}

/// Qué falta de cada dependencia según lo observado.
pub fn evaluar(deps: &[Dependencia], obs: &Observacion) -> Vec<EstadoDependencia> {
    deps.iter()
        .map(|d| {
            let mut faltas = Vec::new();
            match obs.plugins.get(d.plugin) {
                None => faltas.push(Falta::Plugin),
                Some(p) => {
                    if !p.habilitado {
                        faltas.push(Falta::Deshabilitado);
                    }
                    for r in d.requisitos {
                        match *r {
                            Requisito::Python { minimo, modulos } => match obs.python {
                                Some(v) if v >= minimo => {
                                    let sin: Vec<String> = modulos
                                        .iter()
                                        .filter(|m| !obs.modulos_python.contains(**m))
                                        .map(|m| m.to_string())
                                        .collect();
                                    if !sin.is_empty() {
                                        faltas.push(Falta::ModulosPython(sin));
                                    }
                                }
                                tiene => faltas.push(Falta::Python { tiene, minimo }),
                            },
                            Requisito::PaquetesNode { muestra } => {
                                if !obs.paquetes_node.contains(&ruta_paquete(&p.ruta, muestra)) {
                                    faltas.push(Falta::PaquetesNode { ruta: p.ruta.clone() });
                                }
                            }
                        }
                    }
                }
            }
            EstadoDependencia { id: d.id, nombre: d.nombre, faltas }
        })
        .collect()
}

/// Ruta (con `/`) de un paquete npm dentro de la carpeta de un plugin.
pub fn ruta_paquete(carpeta_plugin: &str, paquete: &str) -> String {
    format!("{}/node_modules/{paquete}", carpeta_plugin.replace('\\', "/").trim_end_matches('/'))
}

/// Un paso para arreglar lo que falta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Paso {
    /// Un comando que se puede ejecutar (en `carpeta`, si se indica).
    Comando { programa: &'static str, argumentos: Vec<String>, carpeta: Option<String> },
    /// Algo que la persona tiene que hacer a mano (instalar Python, por ejemplo).
    Manual(String),
}

impl Paso {
    fn comando(programa: &'static str, argumentos: &[&str]) -> Self {
        Self::Comando { programa, argumentos: argumentos.iter().map(|a| a.to_string()).collect(), carpeta: None }
    }

    /// Cómo se escribe en una terminal.
    pub fn como_texto(&self) -> String {
        match self {
            Self::Comando { programa, argumentos, carpeta } => {
                let cmd = format!("{programa} {}", argumentos.join(" "));
                match carpeta {
                    Some(c) => format!("(en {c}) {cmd}"),
                    None => cmd,
                }
            }
            Self::Manual(t) => t.clone(),
        }
    }
}

/// Los pasos que arreglan lo que falta, en orden. Los paquetes npm de un plugin recién instalado
/// no se pueden saber hasta instalarlo: por eso quien ejecuta vuelve a evaluar después.
pub fn pasos(deps: &[Dependencia], estados: &[EstadoDependencia]) -> Vec<Paso> {
    let mut out = Vec::new();
    for e in estados {
        let Some(d) = deps.iter().find(|d| d.id == e.id) else { continue };
        for f in &e.faltas {
            match f {
                Falta::Plugin => {
                    out.push(Paso::comando("claude", &["plugin", "marketplace", "add", d.marketplace]));
                    out.push(Paso::comando("claude", &["plugin", "install", d.plugin, "--scope", "user"]));
                }
                Falta::Deshabilitado => out.push(Paso::comando("claude", &["plugin", "enable", d.plugin])),
                Falta::Python { minimo: (a, b), .. } => {
                    out.push(Paso::Manual(format!("Instala Python {a}.{b} o más nuevo (python.org) y vuelve a correr `brainhud dependencias`.")))
                }
                Falta::ModulosPython(m) => {
                    let mut args = vec!["-m", "pip", "install", "--user"];
                    args.extend(m.iter().map(String::as_str));
                    out.push(Paso::comando("python", &args));
                }
                Falta::PaquetesNode { ruta } => out.push(Paso::Comando {
                    programa: "npm",
                    argumentos: ["install", "--ignore-scripts", "--no-audit", "--no-fund"].iter().map(|a| a.to_string()).collect(),
                    carpeta: Some(ruta.clone()),
                }),
            }
        }
    }
    out
}

/// Lo que se le dice al agente al iniciar sesión si falta algo (`None` si está todo).
pub fn aviso_inicio(estados: &[EstadoDependencia]) -> Option<String> {
    let faltan: Vec<&EstadoDependencia> = estados.iter().filter(|e| !e.lista()).collect();
    if faltan.is_empty() {
        return None;
    }
    let lista: Vec<String> = faltan
        .iter()
        .map(|e| {
            let para = DEPENDENCIAS.iter().find(|d| d.id == e.id).map(|d| d.para_que).unwrap_or("");
            let que: Vec<String> = e.faltas.iter().map(Falta::describir).collect();
            format!("{} ({para}): {}", e.nombre, que.join("; "))
        })
        .collect();
    Some(format!(
        "BrainHUD necesita sus dependencias para funcionar al 100 %. Falta: {}. En tu primera respuesta, en dos líneas, \
         ofrécele al usuario instalarlas; si acepta, corre `brainhud dependencias --instalar --si` (instala los plugins, \
         sus paquetes y lo que falte; al terminar, que haga /reload-plugins). Si no acepta, no insistas en esta sesión.",
        lista.join(" · ")
    ))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn obs_completa() -> Observacion {
        let mut o = Observacion { python: Some((3, 12)), ..Default::default() };
        o.plugins.insert("ecc@ecc".into(), PluginVisto { habilitado: true, ruta: r"C:\p\ecc".into() });
        o.plugins.insert("cli-anything@cli-anything".into(), PluginVisto { habilitado: true, ruta: "C:/p/cli".into() });
        o.paquetes_node.insert(ruta_paquete(r"C:\p\ecc", "ajv"));
        for m in ["click", "pytest", "prompt_toolkit"] {
            o.modulos_python.insert(m.into());
        }
        o
    }

    #[test]
    fn todo_instalado_no_pide_nada() {
        let e = evaluar(DEPENDENCIAS, &obs_completa());
        assert!(e.iter().all(EstadoDependencia::lista), "{e:?}");
        assert_eq!(aviso_inicio(&e), None);
        assert!(pasos(DEPENDENCIAS, &e).is_empty());
    }

    #[test]
    fn sin_plugins_pide_instalar_los_dos_por_su_marketplace() {
        let e = evaluar(DEPENDENCIAS, &Observacion::default());
        assert!(e.iter().all(|x| x.faltas == vec![Falta::Plugin]));
        let p: Vec<String> = pasos(DEPENDENCIAS, &e).iter().map(Paso::como_texto).collect();
        assert_eq!(
            p,
            vec![
                "claude plugin marketplace add affaan-m/ECC",
                "claude plugin install ecc@ecc --scope user",
                "claude plugin marketplace add HKUDS/CLI-Anything",
                "claude plugin install cli-anything@cli-anything --scope user",
            ]
        );
        let a = aviso_inicio(&e).unwrap();
        assert!(a.contains("ECC") && a.contains("CLI-Anything") && a.contains("brainhud dependencias --instalar"));
    }

    #[test]
    fn requisitos_de_cada_plugin() {
        let mut o = obs_completa();
        o.paquetes_node.clear();
        o.modulos_python.remove("pytest");
        o.plugins.get_mut("cli-anything@cli-anything").unwrap().habilitado = false;
        let e = evaluar(DEPENDENCIAS, &o);
        assert_eq!(e[0].faltas, vec![Falta::PaquetesNode { ruta: r"C:\p\ecc".into() }]);
        assert_eq!(e[1].faltas, vec![Falta::Deshabilitado, Falta::ModulosPython(vec!["pytest".into()])]);
        let p: Vec<String> = pasos(DEPENDENCIAS, &e).iter().map(Paso::como_texto).collect();
        assert_eq!(
            p,
            vec![
                r"(en C:\p\ecc) npm install --ignore-scripts --no-audit --no-fund",
                "claude plugin enable cli-anything@cli-anything",
                "python -m pip install --user pytest",
            ]
        );
    }

    #[test]
    fn python_viejo_o_ausente_es_manual() {
        let mut o = obs_completa();
        o.python = Some((3, 9));
        let e = evaluar(DEPENDENCIAS, &o);
        assert_eq!(e[1].faltas, vec![Falta::Python { tiene: Some((3, 9)), minimo: (3, 10) }]);
        assert!(matches!(pasos(DEPENDENCIAS, &e)[0], Paso::Manual(_)));
        o.python = None;
        assert!(evaluar(DEPENDENCIAS, &o)[1].faltas[0].describir().contains("no se encontró Python"));
    }
}
