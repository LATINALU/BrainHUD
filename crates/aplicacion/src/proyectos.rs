//! Listar y describir los proyectos del usuario.

use serde::Serialize;

use brainhud_dominio::nota::Nota;
use brainhud_dominio::proyecto::ResumenProyecto;
use brainhud_dominio::puertos::Almacen;
use brainhud_dominio::simbolo::SimboloUbicado;
use brainhud_dominio::texto;
use brainhud_dominio::{ErrorDominio, Resultado};

#[derive(Debug, Clone, Serialize)]
pub struct FichaProyecto {
    pub resumen: ResumenProyecto,
    /// Notas de memoria y documentos que hablan del proyecto.
    pub notas: Vec<(String, String)>,
    /// Piezas grandes (clases, structs, traits) para ver de qué está hecho.
    pub piezas: Vec<SimboloUbicado>,
}

pub struct Proyectos<'a, A: Almacen + ?Sized> {
    pub almacen: &'a A,
}

impl<'a, A: Almacen + ?Sized> Proyectos<'a, A> {
    pub fn listar(&self) -> Resultado<Vec<ResumenProyecto>> {
        let mut l = self.almacen.proyectos()?;
        l.sort_by_key(|p| std::cmp::Reverse(p.simbolos));
        Ok(l)
    }

    /// Busca por id o por parte del nombre.
    pub fn resolver(&self, nombre: &str) -> Resultado<ResumenProyecto> {
        if let Some(p) = self.almacen.proyecto(nombre)? {
            return Ok(p);
        }
        let n = texto::palabras(nombre).concat();
        let todos = self.almacen.proyectos()?;
        todos
            .into_iter()
            .find(|p| texto::palabras(&p.proyecto.nombre).concat().contains(&n))
            .ok_or_else(|| ErrorDominio::NoEncontrado(format!("proyecto «{nombre}»")))
    }

    pub fn ficha(&self, nombre: &str) -> Resultado<FichaProyecto> {
        let resumen = self.resolver(nombre)?;
        let id = resumen.proyecto.id.clone();
        let nombre_plegado = texto::palabras(&resumen.proyecto.nombre).concat();
        let notas: Vec<(String, String)> = self
            .almacen
            .notas()?
            .into_iter()
            .filter(|n: &Nota| {
                n.proyecto.as_deref() == Some(id.as_str())
                    || (n.es_memoria() && texto::palabras(&n.nombre).concat().contains(&nombre_plegado))
            })
            .map(|n| (n.ruta, n.descripcion))
            .take(12)
            .collect();
        let piezas = self.piezas(&id)?;
        Ok(FichaProyecto { resumen, notas, piezas })
    }

    fn piezas(&self, id: &str) -> Resultado<Vec<SimboloUbicado>> {
        use brainhud_dominio::puertos::FiltroCodigo;
        use brainhud_dominio::simbolo::TipoSimbolo;
        let mut out = Vec::new();
        for tipo in [TipoSimbolo::Estructura, TipoSimbolo::Clase, TipoSimbolo::Rasgo, TipoSimbolo::Interfaz] {
            let filtro = FiltroCodigo { proyecto: Some(id.to_string()), lenguaje: None, tipo: Some(tipo) };
            out.extend(self.almacen.simbolos_de_tipo(&filtro, 15)?);
        }
        out.truncate(40);
        Ok(out)
    }
}
