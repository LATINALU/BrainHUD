//! Notas parecidas a una nota, a un texto nuevo, o todos los pares.

use serde::Serialize;

use brainhud_dominio::nota::{Nota, TipoNota};
use brainhud_dominio::parecidas::{Comparador, Par, Parecido, Parentesco};
use brainhud_dominio::puertos::{DocumentoCrudo, RepositorioNotas};
use brainhud_dominio::salud::clave_suelta;
use brainhud_dominio::Resultado;

/// Una nota parecida, con lo necesario para mostrarla.
#[derive(Debug, Clone, Serialize)]
pub struct Parecida {
    pub ruta: String,
    pub nombre: String,
    pub descripcion: String,
    pub tipo: TipoNota,
    pub proyecto: Option<String>,
    pub puntaje: f64,
    pub comparten: Vec<String>,
    pub parentesco: Parentesco,
}

pub struct Parecidas<'a, A: RepositorioNotas + ?Sized> {
    pub almacen: &'a A,
}

/// Las notas que escribe `brainhud analizar` comparten plantilla y se parecen entre sí y a
/// todo: no cuentan como «parecidas» (eran ruido en `parecidas` y en los avisos).
fn sin_generadas(notas: Vec<Nota>) -> Vec<Nota> {
    notas.into_iter().filter(|n| !n.es_generada()).collect()
}

fn armar(p: Parecido, notas: &[Nota]) -> Option<Parecida> {
    let n = notas.iter().find(|n| n.ruta == p.ruta)?;
    Some(Parecida {
        ruta: p.ruta,
        nombre: n.nombre.clone(),
        descripcion: n.descripcion.clone(),
        tipo: n.tipo,
        proyecto: n.proyecto.clone(),
        puntaje: p.puntaje,
        comparten: p.comparten,
        parentesco: p.parentesco,
    })
}

impl<'a, A: RepositorioNotas + ?Sized> Parecidas<'a, A> {
    /// Las notas más parecidas a una ya indexada. `None` si no existe.
    pub fn de_nota(&self, ruta: &str, n: usize, minimo: f64) -> Resultado<Option<Vec<Parecida>>> {
        let notas = sin_generadas(self.almacen.notas()?);
        if !notas.iter().any(|x| x.ruta == ruta) {
            return Ok(None);
        }
        let c = Comparador::nuevo(&notas);
        let v = c.vecinas(ruta, n, minimo).unwrap_or_default();
        Ok(Some(v.into_iter().filter_map(|p| armar(p, &notas)).collect()))
    }

    /// Las notas más parecidas a un documento (por ejemplo, una memoria recién escrita).
    pub fn de_documento(&self, doc: &DocumentoCrudo, n: usize, minimo: f64) -> Resultado<Vec<Parecida>> {
        let notas = sin_generadas(self.almacen.notas()?);
        let nota = Nota::desde_documento(doc);
        let c = Comparador::nuevo(&notas);
        Ok(c.contra(&nota, n, minimo).into_iter().filter_map(|p| armar(p, &notas)).collect())
    }

    /// Todos los pares desde `minimo`, sin los de la misma plantilla (dos `README.md` copiados
    /// entre proyectos se parecen a propósito); con `solo_memoria`, los de dos memorias.
    pub fn pares(&self, minimo: f64, solo_memoria: bool) -> Resultado<Vec<Par>> {
        let notas = sin_generadas(self.almacen.notas()?);
        let c = Comparador::nuevo(&notas);
        let memoria: std::collections::HashSet<&str> =
            notas.iter().filter(|n| n.es_memoria()).map(|n| n.ruta.as_str()).collect();
        Ok(c.pares(minimo)
            .into_iter()
            .filter(|p| p.parentesco != Parentesco::Serie)
            .filter(|p| !solo_memoria || (memoria.contains(p.a.as_str()) && memoria.contains(p.b.as_str())))
            .collect())
    }

    /// Busca una nota por ruta, por el final de la ruta o por su nombre.
    pub fn resolver(&self, que: &str) -> Resultado<Option<String>> {
        let que = que.replace('\\', "/");
        let notas = sin_generadas(self.almacen.notas()?);
        if notas.iter().any(|n| n.ruta == que) {
            return Ok(Some(que));
        }
        let clave = clave_suelta(que.strip_suffix(".md").unwrap_or(&que));
        let mut c: Vec<&Nota> = notas
            .iter()
            .filter(|n| {
                n.ruta.ends_with(&format!("/{que}"))
                    || clave_suelta(&n.clave()) == clave
                    || clave_suelta(&n.nombre) == clave
            })
            .collect();
        // Con varias del mismo nombre, primero las de memoria.
        c.sort_by_key(|n| (!n.es_memoria(), n.ruta.len()));
        Ok(c.first().map(|n| n.ruta.clone()))
    }
}
