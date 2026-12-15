//! Casos de uso de BrainHUD. Orquestan el dominio a través de sus puertos;
//! no saben de SQLite, disco ni de cómo se muestra el resultado.

pub mod aprender;
pub mod arquitectura;
pub mod codigo;
pub mod costos;
pub mod dependencias;
pub mod grafo;
pub mod habilidades;
pub mod indexar;
pub mod lectura;
pub mod mapa;
pub mod medico;
pub mod parecidas;
pub mod patrones;
pub mod proyectos;
pub mod reglas;
pub mod remoto;
pub mod salud;
pub mod sobre;

use brainhud_dominio::proyecto::ResumenProyecto;

/// Proyecto al que pertenece una carpeta de trabajo, si alguno la contiene.
pub fn proyecto_de_carpeta(proyectos: &[ResumenProyecto], cwd: Option<&str>) -> Option<String> {
    let cwd = cwd?;
    proyectos
        .iter()
        .filter(|p| p.proyecto.contiene(cwd))
        .max_by_key(|p| p.proyecto.raiz.len())
        .map(|p| p.proyecto.id.clone())
}
