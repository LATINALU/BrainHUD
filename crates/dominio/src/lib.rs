//! Dominio de BrainHUD: la memoria de contexto de Claude.
//!
//! Aquí viven las entidades (notas, proyectos, símbolos de código, habilidades),
//! los objetos de valor, las reglas puras (tokenizar, puntuar, olvidar) y los
//! puertos que la infraestructura implementa. No depende de disco, SQLite ni red.

pub mod actividad;
pub mod anatomia;
pub mod aprendizaje;
pub mod arquitectura;
pub mod busqueda;
pub mod citas;
pub mod contexto;
pub mod dependencias;
pub mod equipo;
pub mod disposicion;
pub mod ecc;
pub mod errores;
pub mod git;
pub mod metricas;
pub mod habilidad;
pub mod instalacion;
pub mod lectura;
pub mod nota;
pub mod parecidas;
pub mod patrones;
pub mod presupuesto;
pub mod proyecto;
pub mod puertos;
pub mod referencias;
pub mod remoto;
pub mod respaldo;
pub mod salud;
pub mod simbolo;
pub mod sincronia;
pub mod texto;

pub use errores::{ErrorDominio, Resultado};
