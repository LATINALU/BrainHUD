//! Las rachas de los hooks en un JSON chico (`<datos>/rachas.json`): se lee y escribe en
//! microsegundos, sin abrir SQLite. Un archivo roto o ausente cuenta como vacío.

use std::path::PathBuf;

use brainhud_dominio::lectura::Rachas;
use brainhud_dominio::puertos::EstadoRachas;
use brainhud_dominio::{ErrorDominio, Resultado};

pub struct RachasArchivo {
    ruta: PathBuf,
}

impl RachasArchivo {
    pub fn en(datos: &std::path::Path) -> Self {
        Self { ruta: datos.join("rachas.json") }
    }
}

impl EstadoRachas for RachasArchivo {
    fn cargar(&self) -> Rachas {
        std::fs::read(&self.ruta).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn guardar(&self, rachas: &Rachas) -> Resultado<()> {
        let json = serde_json::to_vec(rachas).map_err(|e| ErrorDominio::Invalido(e.to_string()))?;
        crate::disco::escribir_atomico(&self.ruta, &json)
            .map_err(|e| ErrorDominio::Almacen(format!("{}: {e}", self.ruta.display())))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::lectura::Herramienta;

    #[test]
    fn ida_y_vuelta_y_archivo_roto_es_vacio() {
        let d = std::env::temp_dir().join(format!("brainhud-rachas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let e = RachasArchivo::en(&d);
        assert_eq!(e.cargar(), Rachas::default());
        let mut r = Rachas::default();
        r.de("s").registrar(Herramienta::Buscar, 5);
        e.guardar(&r).unwrap();
        assert_eq!(e.cargar(), r);
        std::fs::write(d.join("rachas.json"), b"{roto").unwrap();
        assert_eq!(e.cargar(), Rachas::default());
        let _ = std::fs::remove_dir_all(&d);
    }
}
