//! Las dependencias de BrainHUD: lo que tiene que estar instalado para que funcione al 100 %.
//!
//! BrainHUD corre solo (es un binario en Rust), pero se apoya en dos plugins de Claude Code:
//! - **ECC** (Everything Claude Code): skills, agentes, hooks de calidad, costos e instintos.
//! - **CLI-Anything**: convierte programas con interfaz gráfica en CLIs que los agentes pueden usar.
//!
//! Y esos plugins, en programas de la máquina: Git (para bajarlos de su marketplace), Node.js (los
//! paquetes npm de ECC) y Python (CLI-Anything). Esos se revisan aunque el plugin no esté todavía:
//! sin ellos no se puede ni instalar.
//!
//! La consola de BrainHUD (la línea de estado con neuronas) viene con el plugin y siempre está; para
//! su estilo con íconos y separadores necesita una Nerd Font, que no es un plugin sino una fuente.
//!
//! En Windows, además, un acceso en el escritorio que abre Windows Terminal ya preparado para esa
//! consola (la consola clásica de `cmd` no puede dibujar el estilo powerline). Si Windows Terminal
//! no está, se baja una versión fija de Microsoft, comprobada con su SHA-256.
//!
//! Aquí está el catálogo, cómo se evalúa lo que se vio en la máquina y qué pasos arreglan lo que falta.
//! Mirar la máquina y ejecutar los pasos es de la infraestructura (puertos en [`crate::puertos`]).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Un programa de la máquina, buscado en el PATH.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Programa {
    /// El ejecutable (`git`, `node`).
    pub id: &'static str,
    pub nombre: &'static str,
    pub minimo: (u32, u32),
    /// Cómo se instala, en una línea.
    pub instalar: &'static str,
}

pub const GIT: Programa = Programa {
    id: "git",
    nombre: "Git",
    minimo: (2, 0),
    instalar: "git-scm.com; en Windows: winget install Git.Git",
};

pub const NODE: Programa = Programa {
    id: "node",
    nombre: "Node.js",
    minimo: (18, 0),
    instalar: "nodejs.org (trae npm); en Windows: winget install OpenJS.NodeJS.LTS",
};

const PYTHON_INSTALAR: &str = "python.org; en Windows: winget install Python.Python.3.12";

/// Una fuente de la máquina.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Fuente {
    /// Cómo se reconoce en los nombres de archivo de las fuentes instaladas (`NerdFont`).
    pub id: &'static str,
    pub nombre: &'static str,
}

pub const NERD_FONT: Fuente = Fuente { id: "NerdFont", nombre: "JetBrainsMono Nerd Font Mono" };

/// Windows Terminal portable: una versión fija, con su SHA-256, para no ejecutar nada que no se
/// haya comprobado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Terminal {
    pub nombre: &'static str,
    pub version: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    /// Cómo se llama el perfil (y el acceso del escritorio) que abre la consola de BrainHUD.
    pub perfil: &'static str,
}

pub const WINDOWS_TERMINAL: Terminal = Terminal {
    nombre: "Windows Terminal",
    version: "1.25.3131.0",
    url: "https://github.com/microsoft/terminal/releases/download/v1.25.3131.0/Microsoft.WindowsTerminal_1.25.3131.0_x64.zip",
    sha256: "273d6f1502eca1b5bd95c43f5d4d7ec72cc503df340102f8659717e5bead3437",
    perfil: "BrainHUD",
};

/// Un plugin de Claude Code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plugin {
    /// Identificador en Claude Code (`nombre@marketplace`).
    pub id: &'static str,
    /// Repositorio del marketplace (`dueño/repo` de GitHub).
    pub marketplace: &'static str,
}

/// Algo más que el plugin necesita para funcionar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requisito {
    /// Un programa de la máquina con esta versión mínima.
    Programa(Programa),
    /// Python con esta versión mínima y estos módulos.
    Python { minimo: (u32, u32), modulos: &'static [&'static str] },
    /// Paquetes npm dentro de la carpeta del plugin (Claude Code no instala los de ECC porque su
    /// `package.json` usa `overrides`). Se comprueba por este paquete.
    PaquetesNode { muestra: &'static str },
    /// Una fuente instalada en la máquina.
    Fuente(Fuente),
    /// En Windows: el acceso del escritorio a Windows Terminal con la consola de BrainHUD.
    Terminal(Terminal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dependencia {
    pub id: &'static str,
    pub nombre: &'static str,
    /// Para qué la usa BrainHUD, en una línea.
    pub para_que: &'static str,
    /// El plugin de Claude Code, si la dependencia es uno.
    pub plugin: Option<Plugin>,
    pub requisitos: &'static [Requisito],
}

pub const DEPENDENCIAS: &[Dependencia] = &[
    Dependencia {
        id: "ecc",
        nombre: "ECC (Everything Claude Code)",
        para_que: "skills y agentes de calidad, hooks de seguridad, costo real por sesión e instintos aprendidos",
        plugin: Some(Plugin { id: "ecc@ecc", marketplace: "affaan-m/ECC" }),
        requisitos: &[Requisito::Programa(GIT), Requisito::Programa(NODE), Requisito::PaquetesNode { muestra: "ajv" }],
    },
    Dependencia {
        id: "cli-anything",
        nombre: "CLI-Anything",
        para_que: "convertir programas con interfaz gráfica en CLIs que los agentes pueden usar",
        plugin: Some(Plugin { id: "cli-anything@cli-anything", marketplace: "HKUDS/CLI-Anything" }),
        requisitos: &[
            Requisito::Programa(GIT),
            Requisito::Python { minimo: (3, 10), modulos: &["click", "pytest", "prompt_toolkit"] },
        ],
    },
    Dependencia {
        id: "consola",
        nombre: "Consola de BrainHUD",
        para_que: "la línea de estado con íconos y separadores (estilo powerline)",
        plugin: None,
        requisitos: &[Requisito::Fuente(NERD_FONT)],
    },
    Dependencia {
        id: "terminal",
        nombre: "Acceso a la consola",
        para_que: "un acceso en el escritorio que abre Windows Terminal con la consola de BrainHUD completa",
        plugin: None,
        requisitos: &[Requisito::Terminal(WINDOWS_TERMINAL)],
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
    /// Programa (`git`, `node`) → versión (mayor, menor), de los que se encontraron.
    #[serde(default)]
    pub programas: BTreeMap<String, (u32, u32)>,
    /// Fuentes (por su `id`) que se encontraron instaladas.
    #[serde(default)]
    pub fuentes: BTreeSet<String>,
    /// Si ya está el acceso del escritorio a Windows Terminal. `None` fuera de Windows (no aplica).
    #[serde(default)]
    pub acceso_terminal: Option<bool>,
}

/// Qué le falta a una dependencia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Falta {
    /// Falta un programa de la máquina, o es más viejo que el mínimo.
    Programa { programa: Programa, tiene: Option<(u32, u32)> },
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
    /// Falta una fuente.
    Fuente(Fuente),
    /// Falta el acceso del escritorio a Windows Terminal.
    AccesoTerminal(Terminal),
}

impl Falta {
    pub fn describir(&self) -> String {
        match self {
            Self::Programa { programa: p, tiene: None } => {
                format!("necesita {} {}.{}+ y no se encontró", p.nombre, p.minimo.0, p.minimo.1)
            }
            Self::Programa { programa: p, tiene: Some((x, y)) } => {
                format!("necesita {} {}.{}+ (hay {x}.{y})", p.nombre, p.minimo.0, p.minimo.1)
            }
            Self::Plugin => "no está instalado".into(),
            Self::Deshabilitado => "está instalado pero deshabilitado".into(),
            Self::Python { tiene: None, minimo: (a, b) } => format!("necesita Python {a}.{b}+ y no se encontró Python"),
            Self::Python { tiene: Some((x, y)), minimo: (a, b) } => format!("necesita Python {a}.{b}+ (hay {x}.{y})"),
            Self::ModulosPython(m) => format!("faltan módulos de Python: {}", m.join(", ")),
            Self::PaquetesNode { .. } => "faltan sus paquetes npm (Claude Code no los instala)".into(),
            Self::Fuente(f) => format!("necesita la fuente {} y no está instalada", f.nombre),
            Self::AccesoTerminal(t) => format!("falta el acceso «{}» del escritorio a {}", t.perfil, t.nombre),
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

/// Qué falta de cada dependencia según lo observado. Primero lo de la máquina (sin eso no se puede
/// instalar el plugin), después el plugin y al final lo que vive dentro de su carpeta.
pub fn evaluar(deps: &[Dependencia], obs: &Observacion) -> Vec<EstadoDependencia> {
    deps.iter()
        .map(|d| {
            let mut faltas = Vec::new();
            for r in d.requisitos {
                match *r {
                    Requisito::Programa(programa) => match obs.programas.get(programa.id) {
                        Some(v) if *v >= programa.minimo => {}
                        tiene => faltas.push(Falta::Programa { programa, tiene: tiene.copied() }),
                    },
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
                    Requisito::PaquetesNode { .. } => {}
                    Requisito::Fuente(f) => {
                        if !obs.fuentes.contains(f.id) {
                            faltas.push(Falta::Fuente(f));
                        }
                    }
                    Requisito::Terminal(t) => {
                        if obs.acceso_terminal == Some(false) {
                            faltas.push(Falta::AccesoTerminal(t));
                        }
                    }
                }
            }
            let Some(plugin) = d.plugin else {
                return EstadoDependencia { id: d.id, nombre: d.nombre, faltas };
            };
            match obs.plugins.get(plugin.id) {
                None => faltas.insert(primera_del_plugin(&faltas), Falta::Plugin),
                Some(p) => {
                    if !p.habilitado {
                        faltas.insert(primera_del_plugin(&faltas), Falta::Deshabilitado);
                    }
                    for r in d.requisitos {
                        if let Requisito::PaquetesNode { muestra } = *r {
                            if !obs.paquetes_node.contains(&ruta_paquete(&p.ruta, muestra)) {
                                faltas.push(Falta::PaquetesNode { ruta: p.ruta.clone() });
                            }
                        }
                    }
                }
            }
            EstadoDependencia { id: d.id, nombre: d.nombre, faltas }
        })
        .collect()
}

/// Dónde va lo del plugin: después de los programas, antes de Python y sus módulos.
fn primera_del_plugin(faltas: &[Falta]) -> usize {
    faltas.iter().take_while(|f| matches!(f, Falta::Programa { .. })).count()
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
    /// Instalar una fuente para el usuario (viene incluida en BrainHUD; la copia y registra quien ejecuta).
    Fuente(Fuente),
    /// Dejar Windows Terminal listo (bajarlo si falta) y crear el acceso del escritorio.
    Terminal(Terminal),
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
            Self::Fuente(f) => format!("instalar la fuente {} para tu usuario (viene incluida en BrainHUD)", f.nombre),
            Self::Terminal(t) => format!(
                "crear en el escritorio el acceso «{}» a {} (si no está, se baja la {} de Microsoft, comprobada con su SHA-256)",
                t.perfil, t.nombre, t.version
            ),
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
                Falta::Programa { programa: p, .. } => {
                    let paso = Paso::Manual(format!(
                        "Instala {} {}.{} o más nuevo ({}) y vuelve a correr `brainhud dependencias`.",
                        p.nombre, p.minimo.0, p.minimo.1, p.instalar
                    ));
                    // Git lo piden los dos plugins: se pide una vez.
                    if !out.contains(&paso) {
                        out.push(paso);
                    }
                }
                Falta::Plugin => {
                    if let Some(pl) = d.plugin {
                        out.push(Paso::comando("claude", &["plugin", "marketplace", "add", pl.marketplace]));
                        out.push(Paso::comando("claude", &["plugin", "install", pl.id, "--scope", "user"]));
                    }
                }
                Falta::Deshabilitado => {
                    if let Some(pl) = d.plugin {
                        out.push(Paso::comando("claude", &["plugin", "enable", pl.id]));
                    }
                }
                // Viene incluida en BrainHUD: se instala sin internet ni administrador.
                Falta::Fuente(f) => out.push(Paso::Fuente(*f)),
                Falta::AccesoTerminal(t) => out.push(Paso::Terminal(*t)),
                Falta::Python { minimo: (a, b), .. } => {
                    out.push(Paso::Manual(format!(
                        "Instala Python {a}.{b} o más nuevo ({PYTHON_INSTALAR}) y vuelve a correr `brainhud dependencias`."
                    )))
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

/// Lo que se dice al iniciar sesión si falta algo: al agente (para que ofrezca instalarlo) y a la
/// persona, directo en su pantalla (para que se entere aunque el agente no lo mencione).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvisoInicio {
    pub agente: String,
    pub usuario: String,
}

/// `None` si está todo.
pub fn aviso_inicio(estados: &[EstadoDependencia]) -> Option<AvisoInicio> {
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
    let agente = format!(
        "BrainHUD necesita sus dependencias para funcionar al 100 %. Falta: {}. En tu primera respuesta, en dos líneas, \
         ofrécele al usuario instalarlas; si acepta, corre `brainhud dependencias --instalar --si` (instala los plugins, \
         sus paquetes y lo que falte; los programas como Git, Node.js o Python se los indica para instalarlos a mano; al \
         terminar, que haga /reload-plugins). Si no acepta, no insistas en esta sesión.",
        lista.join(" · ")
    );
    let usuario = format!(
        "BrainHUD: faltan dependencias para funcionar al 100 %.\n{}\nPídele a Claude que las instale, o corre `brainhud dependencias --instalar`. \
         (Para no ver este aviso: \"pedir_dependencias\": false en ~/.brainhud/config.json.)",
        faltan
            .iter()
            .map(|e| {
                let que: Vec<String> = e.faltas.iter().map(Falta::describir).collect();
                format!("  • {}: {}", e.nombre, que.join("; "))
            })
            .collect::<Vec<_>>()
            .join("\n")
    );
    Some(AvisoInicio { agente, usuario })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Una máquina con los programas de base y sin plugins.
    fn obs_base() -> Observacion {
        let mut o = Observacion { python: Some((3, 12)), ..Default::default() };
        o.programas.insert("git".into(), (2, 56));
        o.programas.insert("node".into(), (24, 1));
        o.fuentes.insert(NERD_FONT.id.into());
        for m in ["click", "pytest", "prompt_toolkit"] {
            o.modulos_python.insert(m.into());
        }
        o
    }

    fn obs_completa() -> Observacion {
        let mut o = obs_base();
        o.plugins.insert("ecc@ecc".into(), PluginVisto { habilitado: true, ruta: r"C:\p\ecc".into() });
        o.plugins.insert("cli-anything@cli-anything".into(), PluginVisto { habilitado: true, ruta: "C:/p/cli".into() });
        o.paquetes_node.insert(ruta_paquete(r"C:\p\ecc", "ajv"));
        o
    }

    fn textos(e: &[EstadoDependencia]) -> Vec<String> {
        pasos(DEPENDENCIAS, e).iter().map(Paso::como_texto).collect()
    }

    #[test]
    fn en_windows_sin_acceso_pide_crearlo_y_fuera_de_windows_no_aplica() {
        let mut o = obs_completa();
        o.acceso_terminal = Some(false);
        let e = evaluar(DEPENDENCIAS, &o);
        let terminal = e.iter().find(|x| x.id == "terminal").unwrap();
        assert_eq!(terminal.faltas, vec![Falta::AccesoTerminal(WINDOWS_TERMINAL)]);
        assert!(textos(&e).iter().any(|p| p.contains("acceso «BrainHUD»") && p.contains("SHA-256")), "{:?}", textos(&e));
        assert!(aviso_inicio(&e).unwrap().usuario.contains("Acceso a la consola"));

        o.acceso_terminal = Some(true);
        assert!(evaluar(DEPENDENCIAS, &o).iter().all(EstadoDependencia::lista));
        o.acceso_terminal = None;
        assert!(evaluar(DEPENDENCIAS, &o).iter().all(EstadoDependencia::lista), "fuera de Windows no se pide");
    }

    #[test]
    fn la_terminal_se_baja_de_microsoft_con_version_y_huella_fijas() {
        let t = WINDOWS_TERMINAL;
        assert!(t.url.starts_with("https://github.com/microsoft/terminal/releases/download/"));
        assert!(t.url.contains(t.version));
        assert_eq!(t.sha256.len(), 64);
        assert!(t.sha256.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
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
        let e = evaluar(DEPENDENCIAS, &obs_base());
        let con_plugin = |id: &str| DEPENDENCIAS.iter().any(|d| d.id == id && d.plugin.is_some());
        assert!(e.iter().filter(|x| con_plugin(x.id)).all(|x| x.faltas == vec![Falta::Plugin]), "{e:?}");
        assert!(e.iter().find(|x| x.id == "terminal").unwrap().lista(), "sin dato de Windows no se pide el acceso");
        assert!(e.iter().find(|x| x.id == "consola").unwrap().lista(), "con la fuente, la consola no pide nada");
        assert_eq!(
            textos(&e),
            vec![
                "claude plugin marketplace add affaan-m/ECC",
                "claude plugin install ecc@ecc --scope user",
                "claude plugin marketplace add HKUDS/CLI-Anything",
                "claude plugin install cli-anything@cli-anything --scope user",
            ]
        );
        let a = aviso_inicio(&e).unwrap();
        assert!(a.agente.contains("ECC") && a.agente.contains("CLI-Anything") && a.agente.contains("brainhud dependencias --instalar"));
        assert!(a.usuario.starts_with("BrainHUD: faltan dependencias") && a.usuario.contains("• ECC"), "{}", a.usuario);
    }

    #[test]
    fn una_maquina_nueva_pide_primero_los_programas() {
        let e = evaluar(DEPENDENCIAS, &Observacion::default());
        assert_eq!(
            e[0].faltas,
            vec![
                Falta::Programa { programa: GIT, tiene: None },
                Falta::Programa { programa: NODE, tiene: None },
                Falta::Plugin,
            ]
        );
        assert_eq!(
            e[1].faltas,
            vec![
                Falta::Programa { programa: GIT, tiene: None },
                Falta::Plugin,
                Falta::Python { tiene: None, minimo: (3, 10) },
            ]
        );
        let p = textos(&e);
        assert_eq!(p.iter().filter(|t| t.starts_with("Instala Git")).count(), 1, "Git se pide una vez: {p:?}");
        assert!(p[0].starts_with("Instala Git") && p[1].starts_with("Instala Node.js"), "{p:?}");
        assert!(p.iter().any(|t| t.starts_with("Instala Python 3.10")), "{p:?}");
        let a = aviso_inicio(&e).unwrap();
        assert!(a.usuario.contains("necesita Node.js 18.0+ y no se encontró"), "{}", a.usuario);
    }

    #[test]
    fn un_programa_viejo_cuenta_como_falta() {
        let mut o = obs_completa();
        o.programas.insert("node".into(), (16, 20));
        let e = evaluar(DEPENDENCIAS, &o);
        assert_eq!(e[0].faltas, vec![Falta::Programa { programa: NODE, tiene: Some((16, 20)) }]);
        assert_eq!(e[0].faltas[0].describir(), "necesita Node.js 18.0+ (hay 16.20)");
        assert!(e[1].lista());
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
        assert_eq!(
            textos(&e),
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

    #[test]
    fn sin_la_nerd_font_la_consola_pide_instalarla_y_no_es_un_plugin() {
        let mut o = obs_completa();
        o.fuentes.clear();
        let e = evaluar(DEPENDENCIAS, &o);
        let consola = e.iter().find(|x| x.id == "consola").unwrap();
        assert_eq!(consola.faltas, vec![Falta::Fuente(NERD_FONT)], "nada de «plugin no instalado»");
        assert_eq!(pasos(DEPENDENCIAS, &e), vec![Paso::Fuente(NERD_FONT)]);
        assert!(aviso_inicio(&e).unwrap().usuario.contains("Nerd Font"));
    }
}
