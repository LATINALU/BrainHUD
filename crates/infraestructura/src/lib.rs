//! Adaptadores de BrainHUD: configuración, disco, extractores de código y SQLite.

pub mod arbol;
pub mod config;
pub mod dependencias;
pub mod disco;
pub mod ecc;
pub mod extractores;
pub mod fuente;
pub mod terminal;
pub mod tipografia;
pub mod git;
pub mod patrones;
pub mod permiso;
pub mod plugins;
pub mod rachas;
pub mod remoto;
pub mod respaldo;
pub mod sqlite;

use brainhud_dominio::puertos::Reloj;

/// Reloj del sistema.
pub struct RelojSistema;

impl Reloj for RelojSistema {
    fn ahora(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}
