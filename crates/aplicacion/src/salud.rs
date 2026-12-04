//! Revisar la salud de la memoria.

use brainhud_dominio::puertos::Almacen;
use brainhud_dominio::salud::{self, Problema};
use brainhud_dominio::Resultado;

pub struct RevisarSalud<'a, A: Almacen + ?Sized> {
    pub almacen: &'a A,
}

impl<'a, A: Almacen + ?Sized> RevisarSalud<'a, A> {
    pub fn ejecutar(&self) -> Resultado<Vec<Problema>> {
        let notas = self.almacen.notas()?;
        Ok(salud::revisar(&notas))
    }
}
