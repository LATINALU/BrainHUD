//! Buscar código ya escrito para reutilizarlo.

use std::collections::HashMap;

use brainhud_dominio::busqueda::{puntaje, Motivo, SimboloEncontrado};
use brainhud_dominio::puertos::{Almacen, FiltroCodigo};
use brainhud_dominio::texto::{self, ConsultaExpandida};
use brainhud_dominio::Resultado;

pub struct BuscarCodigo<'a, A: Almacen + ?Sized> {
    pub almacen: &'a A,
}

impl<'a, A: Almacen + ?Sized> BuscarCodigo<'a, A> {
    pub fn ejecutar(
        &self,
        consulta: &str,
        filtro: &FiltroCodigo,
        proyecto_actual: Option<&str>,
        cuantos: usize,
    ) -> Resultado<Vec<SimboloEncontrado>> {
        let c = texto::expandir(consulta);
        self.con_consulta(&c, filtro, proyecto_actual, cuantos)
    }

    pub fn con_consulta(
        &self,
        c: &ConsultaExpandida,
        filtro: &FiltroCodigo,
        proyecto_actual: Option<&str>,
        cuantos: usize,
    ) -> Resultado<Vec<SimboloEncontrado>> {
        if c.vacia() || cuantos == 0 {
            return Ok(Vec::new());
        }
        let candidatos = self.almacen.buscar_simbolos(c, filtro, (cuantos * 8).max(40))?;
        let mut out: Vec<SimboloEncontrado> = candidatos
            .into_iter()
            .map(|cand| {
                let s = &cand.item.simbolo;
                let cob = texto::cobertura(c, &cand.indexado);
                // Que el propio nombre cubra la consulta vale más que una mención en la doc.
                let del_nombre = texto::cobertura(c, &texto::indexable(&s.nombre));
                let peso = s.tipo.peso() * (1.0 + del_nombre * 0.6) * if s.doc.is_empty() { 1.0 } else { 1.1 };
                let mismo = proyecto_actual.map(|p| p == cand.item.proyecto);
                let mut motivos = vec![Motivo::Palabras(cob)];
                if mismo == Some(true) {
                    motivos.push(Motivo::ProyectoActual);
                }
                SimboloEncontrado {
                    puntaje: puntaje(cand.bm25, cob, peso, 0.0, mismo),
                    cobertura: cob,
                    motivos,
                    ubicado: cand.item,
                }
            })
            .collect();
        out.sort_by(|a, b| b.puntaje.total_cmp(&a.puntaje));
        // No más de 2 por archivo ni 4 por proyecto, para que se vean alternativas.
        let mut por_archivo: HashMap<String, usize> = HashMap::new();
        let mut por_proyecto: HashMap<String, usize> = HashMap::new();
        out.retain(|s| {
            let a = por_archivo.entry(s.ubicado.ruta.clone()).or_default();
            let p = por_proyecto.entry(s.ubicado.proyecto.clone()).or_default();
            let limite_proyecto = if filtro.proyecto.is_some() { usize::MAX } else { 4 };
            if *a >= 2 || *p >= limite_proyecto {
                return false;
            }
            *a += 1;
            *p += 1;
            true
        });
        out.truncate(cuantos);
        Ok(out)
    }
}
