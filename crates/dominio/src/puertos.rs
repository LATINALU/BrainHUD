//! Puertos: lo que el dominio necesita del mundo. La infraestructura los implementa
//! (SQLite, disco, extractores) y la aplicación los usa sin saber cómo están hechos.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::aprendizaje::{Lazo, Toque};
use crate::busqueda::Candidato;
use crate::habilidad::Habilidad;
use crate::nota::{Nota, TipoNota};
use crate::proyecto::{Proyecto, ResumenProyecto};
use crate::simbolo::{ArchivoCodigo, Lenguaje, Simbolo, SimboloUbicado, TipoSimbolo};
use crate::texto::ConsultaExpandida;
use crate::Resultado;

/// Un documento tal como sale del disco, antes de volverse nota.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentoCrudo {
    pub ruta: String,
    pub texto: String,
    pub modificada: i64,
    /// Tipo que impone la fuente (CLAUDE.md, README…); si es `None` manda el encabezado.
    pub tipo: Option<TipoNota>,
    pub proyecto: Option<String>,
}

/// Un archivo de código visto en disco (sin leer todavía).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoFuente {
    pub ruta: String,
    pub lenguaje: Lenguaje,
    pub modificado: i64,
    pub tamano: u64,
}

/// Filtros para buscar código.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FiltroCodigo {
    pub proyecto: Option<String>,
    pub lenguaje: Option<Lenguaje>,
    pub tipo: Option<TipoSimbolo>,
}

pub trait RepositorioNotas {
    fn guardar_nota(&self, nota: &Nota) -> Resultado<()>;
    /// Fecha de modificación de cada nota guardada (para indexar solo lo cambiado).
    fn notas_guardadas(&self) -> Resultado<HashMap<String, i64>>;
    fn borrar_nota(&self, ruta: &str) -> Resultado<()>;
    fn nota(&self, ruta: &str) -> Resultado<Option<Nota>>;
    fn notas(&self) -> Resultado<Vec<Nota>>;
    fn buscar_notas(&self, consulta: &ConsultaExpandida, limite: usize) -> Resultado<Vec<Candidato<Nota>>>;
    /// En cuántas notas está cada raíz (por prefijo si tiene 4 letras o más) y cuántas notas hay.
    fn frecuencias(&self, raices: &[&str]) -> Resultado<(Vec<usize>, usize)>;
    /// Las notas de un tipo (p. ej. las reglas: `feedback`).
    fn notas_de_tipo(&self, tipo: crate::nota::TipoNota) -> Resultado<Vec<Nota>>;
}

pub trait RepositorioCodigo {
    /// `(modificado, tamaño)` de cada archivo guardado de un proyecto.
    fn archivos_guardados(&self, proyecto: &str) -> Resultado<HashMap<String, (i64, u64)>>;
    fn guardar_archivo(&self, archivo: &ArchivoCodigo) -> Resultado<()>;
    fn borrar_archivo(&self, ruta: &str) -> Resultado<()>;
    fn buscar_simbolos(
        &self,
        consulta: &ConsultaExpandida,
        filtro: &FiltroCodigo,
        limite: usize,
    ) -> Resultado<Vec<Candidato<SimboloUbicado>>>;
    fn simbolos_de_archivo(&self, ruta: &str) -> Resultado<Vec<SimboloUbicado>>;
    /// Busca por nombre exacto (sin importar mayúsculas; primero los que coinciden también en
    /// mayúsculas). Con `proyecto`, solo los de ese proyecto: el filtro va antes del límite.
    fn simbolos_por_nombre(&self, nombre: &str, proyecto: Option<&str>, limite: usize) -> Resultado<Vec<SimboloUbicado>>;
    /// Símbolos que cumplen el filtro, sin consulta de texto (los de doc primero).
    fn simbolos_de_tipo(&self, filtro: &FiltroCodigo, limite: usize) -> Resultado<Vec<SimboloUbicado>>;
    /// Todos los símbolos de un proyecto.
    fn simbolos_de_proyecto(&self, proyecto: &str) -> Resultado<Vec<SimboloUbicado>>;
    /// Cada archivo de un proyecto con los identificadores que usa.
    fn usos_de_proyecto(&self, proyecto: &str) -> Resultado<Vec<(String, Vec<String>)>>;
}

pub trait RepositorioProyectos {
    fn guardar_proyecto(&self, proyecto: &Proyecto) -> Resultado<()>;
    /// Borra los proyectos (y su código) que ya no están en la lista.
    fn podar_proyectos(&self, vivos: &HashSet<String>) -> Resultado<usize>;
    fn proyectos(&self) -> Resultado<Vec<ResumenProyecto>>;
    fn proyecto(&self, id: &str) -> Resultado<Option<ResumenProyecto>>;
}

pub trait RepositorioHabilidades {
    fn reemplazar_habilidades(&self, habilidades: &[Habilidad]) -> Resultado<()>;
    fn habilidades(&self) -> Resultado<Vec<Habilidad>>;
    fn buscar_habilidades(&self, consulta: &ConsultaExpandida, limite: usize) -> Resultado<Vec<Candidato<Habilidad>>>;
}

pub trait RepositorioAprendizaje {
    fn registrar_toque(&self, toque: &Toque) -> Resultado<()>;
    /// Los últimos `n` toques de una sesión, del más viejo al más nuevo.
    fn ultimos_toques(&self, sesion: &str, n: usize) -> Resultado<Vec<Toque>>;
    /// Toques de todas las sesiones con número mayor que `despues_de` y hechos desde
    /// `desde`: los `n` más nuevos, del más viejo al más nuevo, con su número.
    fn toques_recientes(&self, despues_de: i64, desde: i64, n: usize) -> Resultado<Vec<(i64, Toque)>>;
    /// Suma `peso` a la unión entre `a` y `b` (ya envejecida hasta `cuando`).
    fn reforzar(&self, a: &str, b: &str, peso: f64, cuando: i64) -> Resultado<()>;
    /// Con qué rutas se usa `ruta`, con el peso al día de `ahora`, de más a menos.
    fn vecinos(&self, ruta: &str, ahora: i64, n: usize) -> Resultado<Vec<(String, f64)>>;
    fn lazos_mas_fuertes(&self, ahora: i64, n: usize) -> Resultado<Vec<Lazo>>;
    /// Olvida todo lo de una ruta, o solo su unión con `con`.
    fn olvidar(&self, ruta: &str, con: Option<&str>) -> Resultado<usize>;
    /// Borra uniones que el olvido dejó por debajo del mínimo.
    fn podar_lazos(&self, ahora: i64) -> Resultado<usize>;
}

/// El almacén completo de BrainHUD.
pub trait Almacen:
    RepositorioNotas + RepositorioCodigo + RepositorioProyectos + RepositorioHabilidades + RepositorioAprendizaje
{
}

impl<T> Almacen for T where
    T: RepositorioNotas + RepositorioCodigo + RepositorioProyectos + RepositorioHabilidades + RepositorioAprendizaje
{
}

/// De dónde sale el conocimiento: memoria, CLAUDE.md, proyectos y skills.
pub trait FuenteConocimiento {
    fn documentos(&self) -> Resultado<Vec<DocumentoCrudo>>;
    fn proyectos(&self) -> Resultado<Vec<Proyecto>>;
    fn archivos_de_codigo(&self, proyecto: &Proyecto) -> Resultado<Vec<ArchivoFuente>>;
    fn leer(&self, ruta: &str) -> Resultado<String>;
    fn habilidades(&self) -> Resultado<Vec<Habilidad>>;
}

/// Saca los símbolos de un archivo de código.
pub trait ExtractorSimbolos {
    fn extraer(&self, lenguaje: Lenguaje, texto: &str) -> Vec<Simbolo>;

    /// Rangos de bytes que no son código (comentarios y textos). Vacío si el extractor no entiende la
    /// sintaxis: entonces todo cuenta, como siempre.
    fn sin_codigo(&self, _lenguaje: Lenguaje, _texto: &str) -> Vec<(usize, usize)> {
        Vec::new()
    }

    /// Símbolos y usos (identificadores que el archivo usa) en una sola pasada. Por defecto los usos
    /// son léxicos sobre el texto entero; un extractor que entiende la sintaxis salta comentarios y textos.
    fn analizar(&self, lenguaje: Lenguaje, texto: &str) -> (Vec<Simbolo>, Vec<String>) {
        (self.extraer(lenguaje, texto), crate::referencias::identificadores_sin(texto, &self.sin_codigo(lenguaje, texto)))
    }
}

/// Lo que el médico necesita saber de los repositorios y archivos reales.
pub trait LectorRepositorio {
    /// Si la carpeta es un repositorio git.
    fn es_repositorio(&self, raiz: &str) -> bool;
    /// De estos hashes, los que existen como commit en el repositorio.
    fn commits_existentes(&self, raiz: &str, hashes: &[String]) -> HashSet<String>;
    /// Cuántas líneas tiene un archivo (`None` si no existe).
    fn lineas(&self, ruta: &str) -> Option<usize>;
    /// Busca en disco, dentro de `raiz`, un archivo que calce con `rel` (también fuera del índice).
    fn buscar(&self, raiz: &str, rel: &str) -> Option<String>;
}

/// Lo que BrainHUD le entregó a cada agente: base de las métricas y del presupuesto de inyección.
pub trait RepositorioAportes {
    fn registrar_aporte(&self, a: &crate::metricas::Aporte) -> Resultado<()>;
    /// Aportes desde `desde` (segundos), del más viejo al más nuevo.
    fn aportes_desde(&self, desde: i64) -> Resultado<Vec<crate::metricas::Aporte>>;
    /// Caracteres entregados a una sesión desde `desde`.
    fn entregado_en_sesion(&self, sesion: &str, desde: i64) -> Resultado<usize>;
}

/// Estado chico por sesión que los hooks comparten entre llamadas sin abrir la base
/// (cada hook es un proceso nuevo y abrir SQLite cuesta más que todo lo demás).
pub trait EstadoRachas {
    /// Las rachas guardadas (vacías si no hay o no se pudieron leer: nunca frena un hook).
    fn cargar(&self) -> crate::lectura::Rachas;
    fn guardar(&self, rachas: &crate::lectura::Rachas) -> Resultado<()>;
}

/// Lo que deja ECC (Everything Claude Code) en disco, si está instalado.
pub trait FuenteEcc {
    /// Filas de costo desde `desde` (segundos). Vacío si ECC no está o no midió nada.
    fn filas_costo(&self, desde: i64) -> Resultado<Vec<crate::ecc::FilaCosto>>;
}

/// Mira en la máquina lo que piden las dependencias (plugins de Claude Code, Python, paquetes npm).
pub trait InspectorDependencias {
    fn observar(&self, deps: &[crate::dependencias::Dependencia]) -> crate::dependencias::Observacion;
}

/// Ejecuta un paso de instalación. Devuelve lo que mostró el comando (para el informe).
pub trait EjecutorPasos {
    fn ejecutar(&self, paso: &crate::dependencias::Paso) -> Resultado<String>;
}

pub trait Reloj {
    fn ahora(&self) -> i64;
}
