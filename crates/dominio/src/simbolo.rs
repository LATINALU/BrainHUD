use serde::{Deserialize, Serialize};

/// Lenguajes de programación que BrainHUD sabe leer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lenguaje {
    Rust,
    TypeScript,
    JavaScript,
    Dart,
    GdScript,
    Python,
    CSharp,
    Go,
    Java,
    Kotlin,
    C,
    Cpp,
    Lua,
}

impl Lenguaje {
    pub fn por_extension(ext: &str) -> Option<Self> {
        Some(match ext.to_ascii_lowercase().as_str() {
            "rs" => Self::Rust,
            "ts" | "tsx" | "mts" | "cts" => Self::TypeScript,
            "js" | "jsx" | "mjs" | "cjs" => Self::JavaScript,
            "dart" => Self::Dart,
            "gd" => Self::GdScript,
            "py" => Self::Python,
            "cs" => Self::CSharp,
            "go" => Self::Go,
            "java" => Self::Java,
            "kt" | "kts" => Self::Kotlin,
            "c" | "h" => Self::C,
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Self::Cpp,
            "lua" => Self::Lua,
            _ => return None,
        })
    }

    pub fn como_texto(&self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::TypeScript => "typescript",
            Self::JavaScript => "javascript",
            Self::Dart => "dart",
            Self::GdScript => "gdscript",
            Self::Python => "python",
            Self::CSharp => "csharp",
            Self::Go => "go",
            Self::Java => "java",
            Self::Kotlin => "kotlin",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Lua => "lua",
        }
    }

    pub fn desde_texto(t: &str) -> Option<Self> {
        Some(match t.to_ascii_lowercase().as_str() {
            "rust" | "rs" => Self::Rust,
            "typescript" | "ts" => Self::TypeScript,
            "javascript" | "js" => Self::JavaScript,
            "dart" | "flutter" => Self::Dart,
            "gdscript" | "gd" | "godot" => Self::GdScript,
            "python" | "py" => Self::Python,
            "csharp" | "cs" | "c#" => Self::CSharp,
            "go" => Self::Go,
            "java" => Self::Java,
            "kotlin" | "kt" => Self::Kotlin,
            "c" => Self::C,
            "cpp" | "c++" => Self::Cpp,
            "lua" => Self::Lua,
            _ => return None,
        })
    }
}

/// Qué es un símbolo de código.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoSimbolo {
    Funcion,
    Metodo,
    Clase,
    Estructura,
    Enumeracion,
    Rasgo,
    Interfaz,
    Tipo,
    Modulo,
    Constante,
    Senal,
    Componente,
}

impl TipoSimbolo {
    pub fn como_texto(&self) -> &'static str {
        match self {
            Self::Funcion => "función",
            Self::Metodo => "método",
            Self::Clase => "clase",
            Self::Estructura => "struct",
            Self::Enumeracion => "enum",
            Self::Rasgo => "trait",
            Self::Interfaz => "interfaz",
            Self::Tipo => "tipo",
            Self::Modulo => "módulo",
            Self::Constante => "constante",
            Self::Senal => "señal",
            Self::Componente => "componente",
        }
    }

    pub fn desde_texto(t: &str) -> Option<Self> {
        Some(match t {
            "función" | "funcion" => Self::Funcion,
            "método" | "metodo" => Self::Metodo,
            "clase" => Self::Clase,
            "struct" => Self::Estructura,
            "enum" => Self::Enumeracion,
            "trait" => Self::Rasgo,
            "interfaz" => Self::Interfaz,
            "tipo" => Self::Tipo,
            "módulo" | "modulo" => Self::Modulo,
            "constante" => Self::Constante,
            "señal" | "senal" => Self::Senal,
            "componente" => Self::Componente,
            _ => return None,
        })
    }

    /// Las piezas grandes (clases, structs) suelen ser lo que se reutiliza entero.
    pub fn peso(&self) -> f64 {
        match self {
            Self::Clase | Self::Estructura | Self::Rasgo | Self::Interfaz | Self::Componente => 1.15,
            Self::Funcion | Self::Metodo => 1.0,
            Self::Enumeracion | Self::Tipo | Self::Modulo => 0.9,
            Self::Constante | Self::Senal => 0.7,
        }
    }
}

/// Un símbolo que un extractor encontró en un archivo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Simbolo {
    pub nombre: String,
    pub tipo: TipoSimbolo,
    /// Línea (desde 1) donde empieza.
    pub linea: u32,
    /// Línea donde termina, si el extractor la pudo estimar.
    pub linea_fin: Option<u32>,
    /// La línea de la declaración, recortada.
    pub firma: String,
    /// Comentario de documentación que lo precede.
    pub doc: String,
    /// Clase/struct/impl que lo contiene, si aplica.
    pub contenedor: Option<String>,
}

/// Un archivo de código y lo que tiene adentro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchivoCodigo {
    pub ruta: String,
    pub proyecto: String,
    pub lenguaje: Lenguaje,
    pub modificado: i64,
    pub tamano: u64,
    pub simbolos: Vec<Simbolo>,
    /// Identificadores que usa (para el grafo de referencias).
    pub usos: Vec<String>,
}

/// Un símbolo ya ubicado, como lo devuelve una búsqueda.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimboloUbicado {
    pub proyecto: String,
    pub ruta: String,
    pub lenguaje: Lenguaje,
    pub simbolo: Simbolo,
}
