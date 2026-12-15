use serde::{Deserialize, Serialize};

/// Qué clase de documento es una nota. Sigue los tipos de la memoria de Claude Code
/// y suma los documentos de proyecto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoNota {
    Usuario,
    Feedback,
    Proyecto,
    Referencia,
    /// `MEMORY.md`: el índice de la memoria.
    Indice,
    /// `CLAUDE.md` (global o de un proyecto).
    ClaudeMd,
    /// README / docs de un proyecto.
    Documento,
    Otro,
}

impl TipoNota {
    pub fn desde_texto(t: &str) -> Self {
        match t.trim().to_lowercase().as_str() {
            "user" | "usuario" => Self::Usuario,
            "feedback" => Self::Feedback,
            "project" | "proyecto" => Self::Proyecto,
            "reference" | "referencia" => Self::Referencia,
            "indice" | "index" => Self::Indice,
            "claude_md" => Self::ClaudeMd,
            "documento" | "doc" => Self::Documento,
            _ => Self::Otro,
        }
    }

    pub fn como_texto(&self) -> &'static str {
        match self {
            Self::Usuario => "usuario",
            Self::Feedback => "feedback",
            Self::Proyecto => "proyecto",
            Self::Referencia => "referencia",
            Self::Indice => "indice",
            Self::ClaudeMd => "claude_md",
            Self::Documento => "documento",
            Self::Otro => "otro",
        }
    }

    /// Peso de partida al ordenar: las reglas del usuario pesan más que un README.
    pub fn peso(&self) -> f64 {
        match self {
            Self::Feedback => 1.25,
            Self::Usuario => 1.15,
            Self::Proyecto => 1.1,
            Self::ClaudeMd => 1.1,
            Self::Referencia => 1.0,
            Self::Indice => 0.8,
            Self::Documento => 0.9,
            Self::Otro => 0.85,
        }
    }
}

/// Una nota: un archivo markdown de memoria o de documentación.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nota {
    /// Ruta absoluta normalizada (con `/`). Es la identidad de la nota.
    pub ruta: String,
    /// `name:` del encabezado, o el nombre del archivo sin extensión.
    pub nombre: String,
    pub descripcion: String,
    pub tipo: TipoNota,
    /// Proyecto al que pertenece (si salió de la carpeta de un proyecto).
    pub proyecto: Option<String>,
    pub cuerpo: String,
    /// Nombres de otras notas que esta nombra (`[[x]]` o enlaces `.md`).
    pub enlaces: Vec<String>,
    /// Segundos desde 1970 de la última modificación.
    pub modificada: i64,
    /// Si el encabezado trae `name`, `description` y `type`.
    pub encabezado_completo: bool,
}

/// La clave de copia de una nota por su ruta y descripción (ver [`Nota::clave_de_copia`]).
pub fn clave_de_copia(ruta: &str, descripcion: &str) -> (String, String) {
    let archivo = ruta.rsplit(['/', '\\']).next().unwrap_or(ruta).to_lowercase();
    (archivo, descripcion.trim().to_string())
}

/// Marca que lleva una nota escrita por `brainhud analizar` (se reescribe sola).
pub const MARCA_GENERADA: &str = "Generado por `brainhud analizar`";

impl Nota {
    /// Si la escribió BrainHUD solo (análisis de proyecto): es plantilla, no algo que decidió alguien.
    pub fn es_generada(&self) -> bool {
        self.cuerpo.contains(MARCA_GENERADA)
    }

    /// Si la nota vive en una carpeta de memoria de Claude Code.
    pub fn es_memoria(&self) -> bool {
        self.ruta.contains("/memory/")
    }

    /// Dos notas con la misma clave son copias de una sola (la misma memoria en otra carpeta, de otra
    /// PC o de otro usuario de Windows): mismo archivo y misma descripción.
    pub fn clave_de_copia(&self) -> (String, String) {
        clave_de_copia(&self.ruta, &self.descripcion)
    }

    /// Carpeta que la contiene.
    pub fn carpeta(&self) -> &str {
        self.ruta.rsplit_once('/').map(|(c, _)| c).unwrap_or("")
    }

    /// Arma la nota a partir del documento crudo: lee el encabezado, los enlaces
    /// y decide el tipo (el que impone la fuente manda sobre el del encabezado).
    pub fn desde_documento(doc: &crate::puertos::DocumentoCrudo) -> Self {
        let (enc, cuerpo) = separar_encabezado(&doc.texto);
        let clave = clave_de_ruta(&doc.ruta);
        let tipo = if clave == "memory" {
            TipoNota::Indice
        } else if let Some(t) = doc.tipo {
            t
        } else {
            enc.tipo.as_deref().map(TipoNota::desde_texto).unwrap_or(TipoNota::Otro)
        };
        let descripcion = enc.descripcion.clone().unwrap_or_else(|| primer_parrafo(cuerpo));
        Self {
            ruta: doc.ruta.clone(),
            nombre: enc.nombre.clone().unwrap_or(clave),
            descripcion,
            tipo,
            proyecto: doc.proyecto.clone(),
            enlaces: extraer_enlaces(cuerpo),
            cuerpo: cuerpo.to_string(),
            modificada: doc.modificada,
            encabezado_completo: enc.completo(),
        }
    }

    /// Cuántas líneas ocupa el encabezado (para dar números de línea reales).
    pub fn desfase(texto_completo: &str, cuerpo: &str) -> u32 {
        let antes = texto_completo.len().saturating_sub(cuerpo.len());
        texto_completo[..antes].matches('\n').count() as u32
    }

    /// Clave corta para enlazar: el nombre del archivo sin `.md`.
    pub fn clave(&self) -> String {
        clave_de_ruta(&self.ruta)
    }
}

/// Primer párrafo de texto (sin títulos ni insignias), recortado.
pub fn primer_parrafo(cuerpo: &str) -> String {
    let mut out = String::new();
    for l in cuerpo.lines() {
        let t = l.trim();
        if t.is_empty() {
            if !out.is_empty() {
                break;
            }
            continue;
        }
        if t.starts_with('#') || t.starts_with("[![") || t.starts_with("![") || t.starts_with("<") || t.starts_with("```") {
            if !out.is_empty() {
                break;
            }
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(t);
        if out.len() > 300 {
            break;
        }
    }
    crate::texto::recortar(&out, 280)
}

pub fn clave_de_ruta(ruta: &str) -> String {
    let base = ruta.rsplit(['/', '\\']).next().unwrap_or(ruta);
    base.strip_suffix(".md").unwrap_or(base).to_lowercase()
}

/// Encabezado YAML simple (`---` … `---`) de las memorias de Claude Code.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Encabezado {
    pub nombre: Option<String>,
    pub descripcion: Option<String>,
    pub tipo: Option<String>,
}

impl Encabezado {
    pub fn completo(&self) -> bool {
        self.nombre.is_some() && self.descripcion.is_some() && self.tipo.is_some()
    }
}

/// Separa el encabezado del cuerpo. Entiende `name`, `description`, `type`
/// tanto sueltos como dentro de `metadata:`.
pub fn separar_encabezado(texto: &str) -> (Encabezado, &str) {
    let t = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let Some(resto) = t.strip_prefix("---") else {
        return (Encabezado::default(), t);
    };
    let resto = resto.trim_start_matches(['\r', '\n']);
    let Some(fin) = buscar_cierre(resto) else {
        return (Encabezado::default(), t);
    };
    let bloque = &resto[..fin];
    let cuerpo = resto[fin..]
        .trim_start_matches("---")
        .trim_start_matches(['\r', '\n']);
    let mut enc = Encabezado::default();
    for linea in bloque.lines() {
        let l = linea.trim();
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
        if v.is_empty() {
            continue;
        }
        match k.trim() {
            "name" | "nombre" => enc.nombre = Some(v),
            "description" | "descripcion" => enc.descripcion = Some(v),
            "type" | "tipo" => enc.tipo = Some(v),
            _ => {}
        }
    }
    (enc, cuerpo)
}

fn buscar_cierre(resto: &str) -> Option<usize> {
    let mut pos = 0;
    for linea in resto.split_inclusive('\n') {
        if linea.trim_end() == "---" {
            return Some(pos);
        }
        pos += linea.len();
    }
    None
}

/// Saca los enlaces a otras notas: `[[nombre]]` y `(algo.md)`.
pub fn extraer_enlaces(cuerpo: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let b = cuerpo.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b'[' && b[i + 1] == b'[' {
            if let Some(f) = cuerpo[i + 2..].find("]]") {
                let n = cuerpo[i + 2..i + 2 + f].split('|').next().unwrap_or("").trim();
                if !n.is_empty() && n.len() < 120 {
                    out.push(n.to_lowercase());
                }
                i += 2 + f + 2;
                continue;
            }
        }
        if b[i] == b'(' {
            if let Some(f) = cuerpo[i + 1..].find(')') {
                let dentro = &cuerpo[i + 1..i + 1 + f];
                if dentro.ends_with(".md") && !dentro.contains("://") && !dentro.contains(' ') {
                    out.push(clave_de_ruta(dentro));
                }
            }
        }
        i += 1;
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn encabezado_con_metadata() {
        let t = "---\nname: tienda-app\ndescription: App de la tienda\nmetadata:\n  type: project\n---\n\nCuerpo [[otra-nota]] y [x](user_preferences.md)";
        let (e, cuerpo) = separar_encabezado(t);
        assert_eq!(e.nombre.as_deref(), Some("tienda-app"));
        assert_eq!(e.descripcion.as_deref(), Some("App de la tienda"));
        assert_eq!(e.tipo.as_deref(), Some("project"));
        assert!(cuerpo.starts_with("Cuerpo"));
        assert_eq!(extraer_enlaces(cuerpo), vec!["otra-nota", "user_preferences"]);
    }

    #[test]
    fn reconoce_las_notas_que_escribe_analizar() {
        let doc = |texto: &str| crate::puertos::DocumentoCrudo {
            ruta: "/m/memory/proyectos/x.md".into(),
            texto: texto.into(),
            modificada: 0,
            tipo: None,
            proyecto: None,
        };
        let generada = Nota::desde_documento(&doc(&format!("# x\n\n> {MARCA_GENERADA} el 1 dic")));
        let propia = Nota::desde_documento(&doc("# Decisión\n\nUsar SQLite."));
        assert!(generada.es_generada());
        assert!(!propia.es_generada());
    }

    #[test]
    fn sin_encabezado() {
        let (e, c) = separar_encabezado("# Hola");
        assert_eq!(e, Encabezado::default());
        assert_eq!(c, "# Hola");
    }
}
