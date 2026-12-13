//! Revisar e instalar las dependencias de BrainHUD (ECC y CLI-Anything).

use brainhud_dominio::dependencias::{evaluar, pasos, Dependencia, EstadoDependencia, Paso};
use brainhud_dominio::puertos::{EjecutorPasos, InspectorDependencias};

/// Rondas como mucho: instalar un plugin deja ver sus requisitos, que se arreglan en la siguiente.
const RONDAS: usize = 3;

pub struct RevisarDependencias<'a, I: InspectorDependencias + ?Sized> {
    pub inspector: &'a I,
    pub deps: &'a [Dependencia],
}

impl<I: InspectorDependencias + ?Sized> RevisarDependencias<'_, I> {
    pub fn ejecutar(&self) -> Vec<EstadoDependencia> {
        evaluar(self.deps, &self.inspector.observar(self.deps))
    }
}

/// Lo que pasó al instalar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InformeInstalacion {
    /// Cada paso ejecutado y si salió bien (o el error).
    pub hechos: Vec<(Paso, Result<(), String>)>,
    /// Lo que la persona tiene que hacer a mano.
    pub manuales: Vec<String>,
    /// Cómo quedó todo al final.
    pub estado: Vec<EstadoDependencia>,
}

impl InformeInstalacion {
    pub fn completo(&self) -> bool {
        self.estado.iter().all(EstadoDependencia::lista)
    }
}

pub struct InstalarDependencias<'a, I: InspectorDependencias + ?Sized, E: EjecutorPasos + ?Sized> {
    pub inspector: &'a I,
    pub ejecutor: &'a E,
    pub deps: &'a [Dependencia],
}

impl<I: InspectorDependencias + ?Sized, E: EjecutorPasos + ?Sized> InstalarDependencias<'_, I, E> {
    pub fn ejecutar(&self) -> InformeInstalacion {
        let mut hechos: Vec<(Paso, Result<(), String>)> = Vec::new();
        let mut manuales = Vec::new();
        let mut estado = evaluar(self.deps, &self.inspector.observar(self.deps));
        for _ in 0..RONDAS {
            // Lo ya intentado (bien o mal) o ya pedido a mano no se repite: si falló, repetirlo no lo arregla.
            let nuevos: Vec<Paso> = pasos(self.deps, &estado)
                .into_iter()
                .filter(|p| match p {
                    Paso::Manual(t) => !manuales.contains(t),
                    Paso::Comando { .. } | Paso::Fuente(_) | Paso::Terminal(_) => !hechos.iter().any(|(h, _)| h == p),
                })
                .collect();
            if nuevos.is_empty() {
                break;
            }
            for p in nuevos {
                match p {
                    Paso::Manual(t) => manuales.push(t),
                    Paso::Comando { .. } | Paso::Fuente(_) | Paso::Terminal(_) => {
                        let r = self.ejecutor.ejecutar(&p).map(|_| ()).map_err(|e| e.to_string());
                        hechos.push((p, r));
                    }
                }
            }
            estado = evaluar(self.deps, &self.inspector.observar(self.deps));
        }
        InformeInstalacion { hechos, manuales, estado }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::dependencias::{ruta_paquete, Observacion, PluginVisto, DEPENDENCIAS};
    use brainhud_dominio::{ErrorDominio, Resultado};
    use std::cell::RefCell;

    /// Una máquina simulada: los pasos la cambian como lo haría el comando real.
    #[derive(Default)]
    struct Maquina {
        obs: RefCell<Observacion>,
        corridos: RefCell<Vec<String>>,
        falla: Option<&'static str>,
    }

    /// Una máquina con Git y Node.js (lo que una PC de desarrollo ya suele tener).
    fn con_programas(m: Maquina) -> Maquina {
        {
            let mut o = m.obs.borrow_mut();
            o.programas.insert("git".into(), (2, 56));
            o.programas.insert("node".into(), (24, 1));
        }
        m
    }

    impl InspectorDependencias for Maquina {
        fn observar(&self, _: &[Dependencia]) -> Observacion {
            self.obs.borrow().clone()
        }
    }

    impl EjecutorPasos for Maquina {
        fn ejecutar(&self, paso: &Paso) -> Resultado<String> {
            let t = paso.como_texto();
            self.corridos.borrow_mut().push(t.clone());
            if self.falla.is_some_and(|f| t.contains(f)) {
                return Err(ErrorDominio::Almacen("falló".into()));
            }
            let mut o = self.obs.borrow_mut();
            if let Paso::Comando { programa, argumentos, carpeta } = paso {
                match (*programa, argumentos.first().map(String::as_str), argumentos.get(1).map(String::as_str)) {
                    ("claude", Some("plugin"), Some("install")) => {
                        let id = argumentos[2].clone();
                        let ruta = format!("C:/cache/{id}");
                        o.plugins.insert(id, PluginVisto { habilitado: true, ruta });
                    }
                    ("npm", _, _) => {
                        o.paquetes_node.insert(ruta_paquete(carpeta.as_deref().unwrap_or(""), "ajv"));
                    }
                    ("python", _, _) => {
                        for m in &argumentos[4..] {
                            o.modulos_python.insert(m.clone());
                        }
                    }
                    _ => {}
                }
            }
            if let Paso::Fuente(f) = paso {
                o.fuentes.insert(f.id.into());
            }
            if let Paso::Terminal(_) = paso {
                o.acceso_terminal = Some(true);
            }
            Ok(String::new())
        }
    }

    #[test]
    fn desde_cero_instala_plugins_y_despues_sus_requisitos() {
        let m = con_programas(Maquina::default());
        m.obs.borrow_mut().python = Some((3, 12));
        let inf = InstalarDependencias { inspector: &m, ejecutor: &m, deps: DEPENDENCIAS }.ejecutar();
        assert!(inf.completo(), "{:?}", inf.estado);
        let c = m.corridos.borrow();
        assert_eq!(c.len(), 7, "{c:?}");
        assert!(c.iter().any(|x| x.contains("Nerd Font")), "la fuente de la consola también se instala");
        assert!(c[0].starts_with("claude plugin marketplace add affaan-m/ECC"));
        assert!(c.iter().any(|x| x.contains("npm install") && x.contains("C:/cache/ecc@ecc")), "los paquetes npm van en la carpeta real del plugin");
        assert!(c.iter().any(|x| x.ends_with("pip install --user click pytest prompt_toolkit")));
    }

    #[test]
    fn en_windows_crea_el_acceso_a_la_terminal_una_vez() {
        let m = con_programas(Maquina::default());
        {
            let mut o = m.obs.borrow_mut();
            o.python = Some((3, 12));
            o.acceso_terminal = Some(false);
        }
        let inf = InstalarDependencias { inspector: &m, ejecutor: &m, deps: DEPENDENCIAS }.ejecutar();
        assert!(inf.completo(), "{:?}", inf.estado);
        assert_eq!(m.corridos.borrow().iter().filter(|x| x.contains("Windows Terminal")).count(), 1);
    }

    #[test]
    fn sin_python_queda_manual_y_no_se_repiten_pasos() {
        let m = con_programas(Maquina::default());
        let inf = InstalarDependencias { inspector: &m, ejecutor: &m, deps: DEPENDENCIAS }.ejecutar();
        assert!(!inf.completo());
        assert_eq!(inf.manuales.len(), 1);
        let c = m.corridos.borrow();
        let unicos: std::collections::BTreeSet<_> = c.iter().collect();
        assert_eq!(unicos.len(), c.len(), "ningún paso se corrió dos veces: {c:?}");
    }

    #[test]
    fn un_paso_que_falla_se_informa_y_no_se_reintenta() {
        let m = con_programas(Maquina { falla: Some("HKUDS"), ..Default::default() });
        m.obs.borrow_mut().python = Some((3, 12));
        let inf = InstalarDependencias { inspector: &m, ejecutor: &m, deps: DEPENDENCIAS }.ejecutar();
        assert!(inf.hechos.iter().any(|(p, r)| p.como_texto().contains("HKUDS") && r.is_err()));
        assert!(inf.estado.iter().find(|e| e.id == "ecc").unwrap().lista(), "lo demás se instala igual");
        assert_eq!(m.corridos.borrow().iter().filter(|x| x.contains("HKUDS")).count(), 1);
    }

    #[test]
    fn sin_git_ni_node_los_pide_a_mano_una_sola_vez() {
        let m = Maquina::default();
        m.obs.borrow_mut().python = Some((3, 12));
        let inf = InstalarDependencias { inspector: &m, ejecutor: &m, deps: DEPENDENCIAS }.ejecutar();
        assert!(!inf.completo());
        let git = inf.manuales.iter().filter(|t| t.starts_with("Instala Git")).count();
        assert_eq!(git, 1, "Git lo piden los dos plugins, pero se pide una vez: {:?}", inf.manuales);
        assert!(inf.manuales.iter().any(|t| t.starts_with("Instala Node.js") && t.contains("winget")), "{:?}", inf.manuales);
    }
}
