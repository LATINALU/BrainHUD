//! Buscar skills (y comandos y agentes de plugins) que aplican a una consulta.
//!
//! El índice de texto ordena por BM25, que premia la palabra más común de la consulta («código»
//! aparece en cientos de skills). Por eso se piden bastantes candidatos y se reordenan por cuánto de la
//! consulta cubren su nombre y su descripción: «revisión de código rust» llega a `rust-review` aunque
//! haya decenas de skills que solo dicen «code».

use brainhud_dominio::busqueda::{puntaje, HabilidadEncontrada};
use brainhud_dominio::puertos::RepositorioHabilidades;
use brainhud_dominio::texto::{self, ConsultaExpandida};
use brainhud_dominio::Resultado;

/// Cuántos candidatos se piden al índice antes de reordenar.
const CANDIDATOS: usize = 80;

pub struct BuscarHabilidades<'a, R: RepositorioHabilidades + ?Sized> {
    pub almacen: &'a R,
}

impl<R: RepositorioHabilidades + ?Sized> BuscarHabilidades<'_, R> {
    /// Las `limite` que mejor cubren la consulta, con al menos `cobertura_minima` (0..1) de ella.
    pub fn ejecutar(&self, c: &ConsultaExpandida, limite: usize, cobertura_minima: f64) -> Resultado<Vec<HabilidadEncontrada>> {
        let mut out: Vec<HabilidadEncontrada> = self
            .almacen
            .buscar_habilidades(c, CANDIDATOS.max(limite))?
            .into_iter()
            .filter_map(|h| {
                let cob = texto::cobertura(c, &h.indexado);
                (cob >= cobertura_minima).then(|| HabilidadEncontrada::desde(&h.item, puntaje(h.bm25, cob, 1.0, 0.0, None)))
            })
            .collect();
        out.sort_by(|a, b| b.puntaje.total_cmp(&a.puntaje));
        out.truncate(limite);
        Ok(out)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::busqueda::Candidato;
    use brainhud_dominio::habilidad::Habilidad;

    /// Un índice falso que devuelve lo que se le dio, en ese orden y con ese BM25.
    struct Fijo(Vec<(&'static str, &'static str, f64)>);

    impl RepositorioHabilidades for Fijo {
        fn reemplazar_habilidades(&self, _: &[Habilidad]) -> Resultado<()> {
            Ok(())
        }
        fn habilidades(&self) -> Resultado<Vec<Habilidad>> {
            Ok(Vec::new())
        }
        fn buscar_habilidades(&self, _: &ConsultaExpandida, limite: usize) -> Resultado<Vec<Candidato<Habilidad>>> {
            Ok(self
                .0
                .iter()
                .take(limite)
                .map(|(n, d, bm25)| Candidato {
                    item: Habilidad { nombre: n.to_string(), descripcion: d.to_string(), ruta: String::new(), origen: "plugin:ecc".into(), cuerpo: String::new() },
                    bm25: *bm25,
                    indexado: texto::indexable(&format!("{n} {d}")),
                })
                .collect())
        }
    }

    #[test]
    fn lo_que_cubre_la_consulta_gana_a_lo_que_solo_repite_una_palabra() {
        // Muchas que solo dicen «code», con más BM25, antes de la que cubre todo.
        let mut filas: Vec<(&str, &str, f64)> = (0..30).map(|_| ("otra", "Code code code helper", 9.0)).collect();
        filas.push(("rust-review", "Comprehensive Rust code review", 5.0));
        let r = BuscarHabilidades { almacen: &Fijo(filas) }.ejecutar(&texto::expandir("revisión de código rust"), 3, 0.5).unwrap();
        assert_eq!(r.first().map(|h| h.nombre.as_str()), Some("rust-review"));
    }

    #[test]
    fn deja_afuera_lo_que_cubre_poco() {
        let filas = vec![("ux-review", "Validate a UX spec", 9.0)];
        let r = BuscarHabilidades { almacen: &Fijo(filas) }.ejecutar(&texto::expandir("revisión de seguridad rust"), 3, 0.5).unwrap();
        assert!(r.is_empty());
    }
}
