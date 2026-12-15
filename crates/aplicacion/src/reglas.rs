//! Reglas del usuario: sus notas de tipo `feedback` («no hagas X», «en mi-app prueba solo lo
//! que tocaste»). Valen más que cualquier otra nota y caben en una línea, así que se dan aunque
//! el resto del contexto no alcance el umbral: cuando el pedido (o la carpeta de trabajo) es de
//! su proyecto, o cuando toca su tema.

use brainhud_dominio::nota::{clave_de_copia, TipoNota};
use brainhud_dominio::proyecto::{mencionados, Proyecto};
use brainhud_dominio::puertos::Almacen;
use brainhud_dominio::texto::{self, ConsultaExpandida};
use brainhud_dominio::Resultado;

/// Desde aquí una regla «toca el tema» del pedido.
pub const COBERTURA_TEMA: f64 = 0.3;
/// Lo mínimo que debe decir el pedido (masa IDF) para que una regla entre por tema.
pub const MASA_TEMA: f64 = 0.8;

#[derive(Debug, Clone, PartialEq)]
pub struct Regla {
    pub ruta: String,
    pub nombre: String,
    pub descripcion: String,
    /// Proyecto por el que aplica, o `None` si aplica por tema.
    pub por_proyecto: Option<String>,
    pub cobertura: f64,
}

pub struct Reglas<'a, A: Almacen + ?Sized> {
    pub almacen: &'a A,
}

impl<A: Almacen + ?Sized> Reglas<'_, A> {
    /// `consulta` ya ponderada (puede venir vacía: solo por proyecto); `activos` = proyectos del
    /// pedido o de la carpeta de trabajo.
    pub fn aplicables(
        &self,
        consulta: &ConsultaExpandida,
        activos: &[String],
        proyectos: &[Proyecto],
        max: usize,
    ) -> Resultado<Vec<Regla>> {
        let mut out = Vec::new();
        for n in self.almacen.notas_de_tipo(TipoNota::Feedback)? {
            let mut suyos = mencionados(&format!("{} {} {}", n.nombre, n.clave(), n.descripcion), proyectos);
            if let Some(p) = &n.proyecto {
                suyos.push(p.clone());
            }
            let por_proyecto = suyos.into_iter().find(|p| activos.contains(p));
            let cobertura = if consulta.vacia() || consulta.masa() < MASA_TEMA {
                0.0
            } else {
                texto::cobertura(consulta, &texto::indexable(&format!("{} {} {}", n.nombre, n.descripcion, n.cuerpo)))
            };
            if por_proyecto.is_some() || cobertura >= COBERTURA_TEMA {
                out.push(Regla { ruta: n.ruta.clone(), nombre: n.nombre.clone(), descripcion: n.descripcion.clone(), por_proyecto, cobertura });
            }
        }
        // Primero las del proyecto, luego las que más tocan el tema.
        out.sort_by(|a, b| b.por_proyecto.is_some().cmp(&a.por_proyecto.is_some()).then(b.cobertura.total_cmp(&a.cobertura)));
        // La misma regla copiada en dos carpetas de memoria va una vez.
        let mut vistas = std::collections::HashSet::new();
        out.retain(|r| vistas.insert(clave_de_copia(&r.ruta, &r.descripcion)));
        out.truncate(max);
        Ok(out)
    }
}

/// La consulta de un tema con cada palabra pesada por lo rara que es en las notas (IDF).
pub fn consulta_ponderada<A: Almacen + ?Sized>(almacen: &A, tema: &str) -> ConsultaExpandida {
    let mut c = texto::expandir(tema);
    let originales: Vec<&str> = c.originales();
    if let Ok((df, total)) = almacen.frecuencias(&originales) {
        if total >= 20 {
            c.ponderar(&df, total);
        }
    }
    c
}
