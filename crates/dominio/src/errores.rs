use thiserror::Error;

#[derive(Debug, Error)]
pub enum ErrorDominio {
    #[error("dato inválido: {0}")]
    Invalido(String),
    #[error("no encontrado: {0}")]
    NoEncontrado(String),
    #[error("almacén: {0}")]
    Almacen(String),
    #[error("lectura: {0}")]
    Lectura(String),
}

pub type Resultado<T> = std::result::Result<T, ErrorDominio>;
