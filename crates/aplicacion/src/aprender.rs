//! Registrar lo que Claude toca y unir lo que se usa junto.

use brainhud_dominio::aprendizaje::{self, Accion, Toque};
use brainhud_dominio::puertos::Almacen;
use brainhud_dominio::Resultado;

pub struct RegistrarToque<'a, A: Almacen + ?Sized> {
    pub almacen: &'a A,
}

impl<'a, A: Almacen + ?Sized> RegistrarToque<'a, A> {
    /// Guarda el toque y refuerza sus uniones con lo anterior de la misma sesión.
    /// Devuelve cuántas uniones reforzó.
    pub fn ejecutar(&self, sesion: &str, ruta: &str, accion: Accion, cuando: i64) -> Resultado<usize> {
        let ruta = ruta.replace('\\', "/");
        let nuevo = Toque { sesion: sesion.to_string(), ruta, accion, cuando };
        let previos = self.almacen.ultimos_toques(sesion, aprendizaje::VENTANA * 2)?;
        // Releer el mismo archivo seguido no enseña nada.
        if previos.last().is_some_and(|t| t.ruta == nuevo.ruta && t.accion == nuevo.accion) {
            return Ok(0);
        }
        let uniones = aprendizaje::uniones(&previos, &nuevo);
        for (otra, peso) in &uniones {
            self.almacen.reforzar(&nuevo.ruta, otra, *peso, cuando)?;
        }
        self.almacen.registrar_toque(&nuevo)?;
        Ok(uniones.len())
    }
}
