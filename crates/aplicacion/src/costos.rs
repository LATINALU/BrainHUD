//! Cuánto costaron las sesiones de Claude, según lo que midió ECC.

use brainhud_dominio::ecc::{resumir_costos, ResumenCostos};
use brainhud_dominio::puertos::FuenteEcc;
use brainhud_dominio::Resultado;

pub struct ResumirCostos<'a, F: FuenteEcc + ?Sized> {
    pub fuente: &'a F,
}

impl<F: FuenteEcc + ?Sized> ResumirCostos<'_, F> {
    /// El gasto desde `desde` (segundos). `None` si ECC no midió nada en ese período.
    pub fn ejecutar(&self, desde: i64) -> Resultado<Option<ResumenCostos>> {
        let filas = self.fuente.filas_costo(desde)?;
        Ok((!filas.is_empty()).then(|| resumir_costos(&filas, desde)))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::ecc::FilaCosto;

    struct Fija(Vec<FilaCosto>);
    impl FuenteEcc for Fija {
        fn filas_costo(&self, desde: i64) -> Resultado<Vec<FilaCosto>> {
            Ok(self.0.iter().filter(|f| f.cuando >= desde).cloned().collect())
        }
    }

    #[test]
    fn sin_mediciones_no_hay_resumen() {
        assert_eq!(ResumirCostos { fuente: &Fija(vec![]) }.ejecutar(0).unwrap(), None);
    }

    #[test]
    fn resume_lo_medido() {
        let f = FilaCosto {
            sesion: "s".into(),
            cuando: 100,
            modelo: "m".into(),
            entrada: 0,
            salida: 5,
            cache_escrita: 0,
            cache_leida: 0,
            usd: 0.5,
        };
        let r = ResumirCostos { fuente: &Fija(vec![f]) }.ejecutar(0).unwrap().unwrap();
        assert_eq!((r.sesiones, r.salida), (1, 5));
    }
}
