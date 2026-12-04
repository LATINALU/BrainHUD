use serde::{Deserialize, Serialize};

/// Un proyecto del usuario: una carpeta con código propio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proyecto {
    /// Identidad corta y estable: el nombre de la carpeta en minúsculas.
    pub id: String,
    pub nombre: String,
    /// Ruta absoluta normalizada con `/`.
    pub raiz: String,
    /// Primer párrafo del README, si hay.
    pub descripcion: String,
    /// Lenguajes detectados por los marcadores de la carpeta (Cargo.toml → rust…).
    pub lenguajes: Vec<String>,
    /// Remoto git (`origin`), si se pudo leer de `.git/config`.
    pub remoto: Option<String>,
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn p(id: &str, nombre: &str) -> Proyecto {
        Proyecto { id: id.into(), nombre: nombre.into(), raiz: format!("C:/x/{nombre}"), descripcion: String::new(), lenguajes: vec![], remoto: None }
    }

    #[test]
    fn menciones() {
        let ps = [p("naves", "NAVES"), p("naves-rust", "NAVES-RUST"), p("tienda", "tienda"), p("run-and-gun", "run-and-gun"), p("godot", "godot"), p("torredefensa", "TORREDEFENSA")];
        assert_eq!(mencionados("las luces de NAVES parpadean", &ps), vec!["naves"]);
        assert_eq!(mencionados("el motor de NAVES RUST", &ps), vec!["naves", "naves-rust"]);
        assert_eq!(mencionados("feedback fuerte en TIENDA-APP", &ps), vec!["tienda"]);
        assert_eq!(mencionados("el jefe de Run and Gun", &ps), vec!["run-and-gun"]);
        assert_eq!(mencionados("la caravana de Torre Defensa", &ps), vec!["torredefensa"]);
        assert!(mencionados("un juego en godot", &ps).is_empty());
        assert!(mencionados("las navesitas", &ps).is_empty());
    }
}

impl Proyecto {
    pub fn id_desde_nombre(nombre: &str) -> String {
        nombre
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { crate::texto::plegar(c) } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string()
    }

    /// Si una ruta absoluta cae dentro de este proyecto.
    pub fn contiene(&self, ruta: &str) -> bool {
        let r = ruta.replace('\\', "/").to_lowercase();
        let raiz = self.raiz.to_lowercase();
        r == raiz || r.starts_with(&format!("{raiz}/"))
    }
}

/// Proyectos que un texto nombra: el nombre del proyecto aparece como palabra
/// (o como palabras seguidas: «Run and Gun» → run-and-gun, «TIENDA-APP» → tienda).
/// Nombres de menos de 3 letras o genéricos no cuentan.
pub fn mencionados<'a>(texto: &str, proyectos: impl IntoIterator<Item = &'a Proyecto>) -> Vec<String> {
    let palabras: Vec<String> = crate::texto::palabras_sueltas(texto);
    let junto = format!(" {} ", palabras.join(" "));
    let pegado: String = palabras.concat();
    let mut out = Vec::new();
    for p in proyectos {
        let partes = crate::texto::palabras_sueltas(&p.nombre);
        if partes.is_empty() || GENERICOS.contains(&partes.join("").as_str()) {
            continue;
        }
        let frase = format!(" {} ", partes.join(" "));
        let unido = partes.concat();
        let si = junto.contains(&frase) || (unido.len() >= 5 && pegado.contains(&unido) && palabras.iter().any(|w| unido.starts_with(w.as_str()) && w.len() >= 3));
        if si && unido.len() >= 3 && !out.contains(&p.id) {
            out.push(p.id.clone());
        }
    }
    out
}

/// Nombres de carpeta que también son palabras comunes: no se toman como mención.
const GENERICOS: &[&str] = &["config", "entorno", "plat", "pew", "godot", "rpg", "vps", "docs", "src", "app", "test"];

/// Resumen de un proyecto para listarlo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResumenProyecto {
    pub proyecto: Proyecto,
    pub archivos: usize,
    pub simbolos: usize,
    pub notas: usize,
}
