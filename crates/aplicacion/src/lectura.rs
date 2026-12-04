//! Antes de que Claude lea o busque: decidir si BrainHUD aporta algo y armarlo.
//!
//! Va en dos fases a propósito. [`AntesDeLeer::decidir`] solo toca el estado chico de las rachas
//! (microsegundos); la base de datos, que es lo caro de abrir, se usa en la segunda fase y solo
//! cuando la primera dijo que hace falta.

use brainhud_dominio::busqueda::SimboloEncontrado;
use brainhud_dominio::lectura::{consulta_de_patron, ruta_canonica, simbolos_para_mapa, Herramienta};
use brainhud_dominio::puertos::{Almacen, EstadoRachas, FiltroCodigo};
use brainhud_dominio::simbolo::SimboloUbicado;
use brainhud_dominio::Resultado;

use crate::codigo::BuscarCodigo;

/// Resultados del índice que se ofrecen en una racha de búsquedas.
const RESULTADOS_INDICE: usize = 3;
/// Cobertura mínima de un resultado para ofrecerlo (menos es ruido).
const COBERTURA_MINIMA: f64 = 0.5;

/// Lo que se sabe de la llamada antes de que corra.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Llamada {
    pub sesion: String,
    /// Nombre de la herramienta (`Read`, `Grep`, `Glob`…).
    pub herramienta: String,
    /// Read: archivo a leer.
    pub ruta: Option<String>,
    /// Read: tamaño del archivo en bytes, si existe.
    pub tamano: Option<u64>,
    /// Read: pidió un tramo (`offset`/`limit`).
    pub con_rango: bool,
    /// Grep/Glob: el patrón.
    pub patron: Option<String>,
}

/// Lo que hace falta buscar en la base para esta llamada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Necesita {
    Nada,
    /// El mapa de símbolos de este archivo (ruta canónica).
    Mapa(String),
    /// Lo que el índice sabe de esta consulta.
    Indice(String),
}

pub struct AntesDeLeer<'a, E: EstadoRachas + ?Sized> {
    pub estado: &'a E,
}

impl<E: EstadoRachas + ?Sized> AntesDeLeer<'_, E> {
    /// Fase 1, sin base: anota la llamada en la racha de su sesión y decide si hace falta algo.
    /// Lo que decide queda marcado (no se repite aunque la fase 2 no encuentre nada).
    pub fn decidir(&self, ll: &Llamada, ahora: i64) -> Resultado<Necesita> {
        let h = Herramienta::de_nombre(&ll.herramienta);
        if h == Herramienta::Otra {
            return Ok(Necesita::Nada);
        }
        let mut rachas = self.estado.cargar();
        rachas.podar(ahora);
        let r = rachas.de(&ll.sesion);
        r.registrar(h, ahora);
        let necesita = match (h, &ll.ruta, ll.tamano, &ll.patron) {
            (Herramienta::Leer, Some(ruta), Some(tamano), _) => {
                let ruta = ruta_canonica(ruta);
                if r.quiere_mapa(&ruta, tamano, ll.con_rango) {
                    r.marcar_mapa(&ruta);
                    Necesita::Mapa(ruta)
                } else {
                    Necesita::Nada
                }
            }
            (Herramienta::Buscar, _, _, Some(patron)) if r.quiere_indice(h) => match consulta_de_patron(patron) {
                Some(c) => {
                    r.marcar_indice();
                    Necesita::Indice(c)
                }
                None => Necesita::Nada,
            },
            _ => Necesita::Nada,
        };
        self.estado.guardar(&rachas)?;
        Ok(necesita)
    }

    /// Una herramienta que no es leer ni buscar ya corrió: la racha de su sesión se corta.
    /// No escribe nada si no había racha (el caso común: no cuesta nada).
    pub fn cortar(&self, sesion: &str, herramienta: &str, ahora: i64) -> Resultado<()> {
        if Herramienta::de_nombre(herramienta) != Herramienta::Otra {
            return Ok(());
        }
        let mut rachas = self.estado.cargar();
        match rachas.sesiones.get_mut(sesion) {
            Some(r) if r.seguidas > 0 || r.ofrecida => {
                r.registrar(Herramienta::Otra, ahora);
                self.estado.guardar(&rachas)
            }
            _ => Ok(()),
        }
    }
}

/// Fase 2: el mapa de símbolos de un archivo indexado (vacío si el índice no lo conoce).
pub fn mapa_de<A: Almacen + ?Sized>(almacen: &A, ruta: &str) -> Resultado<Vec<SimboloUbicado>> {
    Ok(simbolos_para_mapa(almacen.simbolos_de_archivo(ruta)?))
}

/// Fase 2: lo que el índice sabe de una consulta, solo resultados que la cubren bien.
pub fn del_indice<A: Almacen + ?Sized>(
    almacen: &A,
    consulta: &str,
    proyecto_actual: Option<&str>,
) -> Resultado<Vec<SimboloEncontrado>> {
    let mut v = BuscarCodigo { almacen }.ejecutar(consulta, &FiltroCodigo::default(), proyecto_actual, RESULTADOS_INDICE * 3)?;
    v.retain(|s| s.cobertura >= COBERTURA_MINIMA);
    v.truncate(RESULTADOS_INDICE);
    Ok(v)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::lectura::{Rachas, UMBRAL_ARCHIVO_GRANDE};
    use std::cell::RefCell;

    #[derive(Default)]
    struct EnMemoria {
        r: RefCell<Rachas>,
        escrituras: RefCell<usize>,
    }

    impl EstadoRachas for EnMemoria {
        fn cargar(&self) -> Rachas {
            self.r.borrow().clone()
        }
        fn guardar(&self, rachas: &Rachas) -> Resultado<()> {
            *self.r.borrow_mut() = rachas.clone();
            *self.escrituras.borrow_mut() += 1;
            Ok(())
        }
    }

    fn leer(ruta: &str, tamano: u64) -> Llamada {
        Llamada { sesion: "s".into(), herramienta: "Read".into(), ruta: Some(ruta.into()), tamano: Some(tamano), ..Default::default() }
    }

    fn buscar(patron: &str) -> Llamada {
        Llamada { sesion: "s".into(), herramienta: "Grep".into(), patron: Some(patron.into()), ..Default::default() }
    }

    #[test]
    fn archivo_grande_una_vez_y_con_ruta_canonica() {
        let e = EnMemoria::default();
        let c = AntesDeLeer { estado: &e };
        assert_eq!(c.decidir(&leer(r"c:\p\a.rs", UMBRAL_ARCHIVO_GRANDE), 1).unwrap(), Necesita::Mapa("C:/p/a.rs".into()));
        assert_eq!(c.decidir(&leer("C:/p/a.rs", UMBRAL_ARCHIVO_GRANDE), 2).unwrap(), Necesita::Nada);
        assert_eq!(c.decidir(&leer("C:/p/chico.rs", 100), 3).unwrap(), Necesita::Nada);
    }

    #[test]
    fn la_tercera_busqueda_seguida_consulta_el_indice_y_editar_corta() {
        let e = EnMemoria::default();
        let c = AntesDeLeer { estado: &e };
        assert_eq!(c.decidir(&buscar("guardar_partida"), 1).unwrap(), Necesita::Nada);
        assert_eq!(c.decidir(&leer("C:/p/x.rs", 10), 2).unwrap(), Necesita::Nada);
        assert_eq!(c.decidir(&buscar(r"fn\s+cargar_partida"), 3).unwrap(), Necesita::Indice("cargar_partida".into()));
        assert_eq!(c.decidir(&buscar("otra_cosa"), 4).unwrap(), Necesita::Nada, "una vez por racha");
        c.cortar("s", "Edit", 5).unwrap();
        for t in 6..8 {
            c.decidir(&buscar("inventario"), t).unwrap();
        }
        assert_eq!(c.decidir(&buscar("inventario"), 8).unwrap(), Necesita::Indice("inventario".into()));
    }

    #[test]
    fn cortar_sin_racha_no_escribe() {
        let e = EnMemoria::default();
        let c = AntesDeLeer { estado: &e };
        c.cortar("s", "Bash", 1).unwrap();
        c.cortar("s", "Read", 1).unwrap();
        assert_eq!(*e.escrituras.borrow(), 0);
    }

    #[test]
    fn otras_herramientas_no_tocan_el_estado() {
        let e = EnMemoria::default();
        let c = AntesDeLeer { estado: &e };
        let ll = Llamada { herramienta: "Bash".into(), ..buscar("x") };
        assert_eq!(c.decidir(&ll, 1).unwrap(), Necesita::Nada);
        assert_eq!(*e.escrituras.borrow(), 0);
    }
}
