//! Reglas de búsqueda: cómo se puntúa un candidato, qué tramo de una nota leer,
//! qué líneas son decisiones y qué código cita una nota.

use serde::{Deserialize, Serialize};

use crate::habilidad::Habilidad;
use crate::nota::TipoNota;
use crate::simbolo::SimboloUbicado;
use crate::texto::{self, ConsultaExpandida};

/// Por qué se eligió un resultado.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "detalle", rename_all = "snake_case")]
pub enum Motivo {
    /// Coinciden las palabras de la consulta (con la parte cubierta, 0..1).
    Palabras(f64),
    /// Un índice (MEMORY.md) la nombra en una línea que coincide.
    Indice(String),
    /// Se suele usar junto con esta otra ruta.
    Aprendido(String),
    /// Es del proyecto donde se está trabajando.
    ProyectoActual,
}

impl Motivo {
    pub fn letra(&self) -> char {
        match self {
            Self::Palabras(_) => 'p',
            Self::Indice(_) => 'i',
            Self::Aprendido(_) => 'a',
            Self::ProyectoActual => 'x',
        }
    }
}

/// Lo que devuelve el almacén: un candidato con su BM25 (más alto = mejor)
/// y su texto indexado, para medir la cobertura.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidato<T> {
    pub item: T,
    pub bm25: f64,
    pub indexado: String,
}

/// Puntaje final de un candidato.
///
/// `bm25 · (0,1 + 0,9·cobertura²) · peso · (1 + aprendido) · proyecto`:
/// el texto manda, la cobertura (al cuadrado) castiga fuerte lo que deja palabras afuera,
/// el tipo pondera y lo aprendido empuja.
pub fn puntaje(bm25: f64, cobertura: f64, peso: f64, aprendido: f64, mismo_proyecto: Option<bool>) -> f64 {
    let proyecto = match mismo_proyecto {
        Some(true) => 1.3,
        Some(false) => 0.75,
        None => 1.0,
    };
    bm25.max(0.0) * (0.1 + 0.9 * cobertura * cobertura) * peso * (1.0 + aprendido.min(2.0) * 0.5) * proyecto
}

/// Una nota encontrada, lista para mostrar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotaEncontrada {
    pub ruta: String,
    pub nombre: String,
    pub descripcion: String,
    pub tipo: TipoNota,
    pub proyecto: Option<String>,
    pub puntaje: f64,
    pub cobertura: f64,
    pub motivos: Vec<Motivo>,
    /// Líneas (desde 1) que conviene leer.
    pub tramo: Option<(u32, u32)>,
    /// La línea que mejor coincide.
    pub cita: Option<String>,
}

/// Un símbolo de código encontrado.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimboloEncontrado {
    #[serde(flatten)]
    pub ubicado: SimboloUbicado,
    pub puntaje: f64,
    pub cobertura: f64,
    pub motivos: Vec<Motivo>,
}

/// Una línea anotada como decisión o regla que toca el tema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub ruta: String,
    pub linea: u32,
    pub texto: String,
}

/// Todo lo que BrainHUD sabe de un tema.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InformeSobre {
    pub tema: String,
    pub leer_primero: Vec<NotaEncontrada>,
    pub decisiones: Vec<Decision>,
    /// Archivos de código que nombran las notas elegidas.
    pub codigo_citado: Vec<String>,
    /// Código ya escrito que se podría reutilizar.
    pub codigo_reusable: Vec<SimboloEncontrado>,
    pub habilidades: Vec<HabilidadEncontrada>,
    /// 0..1: qué tan seguro está de que el tema se conoce.
    pub relevancia: f64,
    /// Lo que dice la consulta (suma de pesos IDF de sus palabras).
    #[serde(default)]
    pub masa: f64,
    /// Peso de cada palabra escrita, para depurar: `(raíz, peso)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pesos: Vec<(String, f64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HabilidadEncontrada {
    pub nombre: String,
    pub descripcion: String,
    pub ruta: String,
    pub origen: String,
    pub puntaje: f64,
}

impl HabilidadEncontrada {
    pub fn desde(h: &Habilidad, puntaje: f64) -> Self {
        Self {
            nombre: h.nombre.clone(),
            descripcion: h.descripcion.clone(),
            ruta: h.ruta.clone(),
            origen: h.origen.clone(),
            puntaje,
        }
    }
}

const TRAMO_MAX: usize = 40;

/// Cuánto de la consulta cubre la mejor SECCIÓN de una nota (por encabezados markdown). Un documento
/// largo contiene cada palabra suelta en algún lado; que estén juntas en una parte dice que trata el tema.
pub fn cobertura_seccion(cuerpo: &str, consulta: &ConsultaExpandida) -> f64 {
    // Ventanas de 6 líneas con texto (paso 3), sin cruzar encabezados: una sección puede ser una
    // tabla larguísima que contiene cada palabra en alguna fila.
    // Rápido: cada línea se pasa a raíces UNA vez y se guarda qué términos de la consulta cubre (bits);
    // una ventana es el OR de sus líneas. Antes cada línea se procesaba dos veces (ventanas solapadas) y
    // con textos armados por ventana: ~4 ms por nota, la mayor parte del hook de cada pedido.
    const VENTANA: usize = 6;
    let n = consulta.terminos.len();
    if n == 0 || consulta.grupos == 0 {
        return 0.0;
    }
    if n > 128 {
        return cobertura_seccion_lenta(cuerpo, consulta);
    }
    let masa = consulta.masa();
    if masa <= 0.0 {
        return 0.0;
    }
    let mut memo: std::collections::HashMap<String, u128> = std::collections::HashMap::new();
    let mut mascara_de = |linea: &str| -> u128 {
        let mut m = 0u128;
        for w in texto::terminos(linea) {
            m |= *memo.entry(w).or_insert_with_key(|w| {
                let mut b = 0u128;
                for (k, t) in consulta.terminos.iter().enumerate() {
                    if *w == t.raiz || (t.raiz.len() >= 4 && w.starts_with(t.raiz.as_str())) {
                        b |= 1 << k;
                    }
                }
                b
            });
        }
        m
    };
    let valor = |m: u128| -> f64 {
        let mut cubiertos = vec![0.0f64; consulta.grupos];
        for (k, t) in consulta.terminos.iter().enumerate() {
            if m & (1 << k) != 0 {
                cubiertos[t.grupo] = cubiertos[t.grupo].max(t.peso);
            }
        }
        cubiertos.iter().enumerate().map(|(g, c)| c * consulta.peso(g)).sum::<f64>() / masa
    };
    let mut mejor: f64 = 0.0;
    let mut bloque: Vec<u128> = Vec::new();
    let medir = |b: &[u128], mejor: &mut f64| {
        if b.is_empty() {
            return;
        }
        let mut i = 0;
        loop {
            let fin = (i + VENTANA).min(b.len());
            let m = b[i..fin].iter().fold(0u128, |a, x| a | x);
            if m != 0 {
                *mejor = mejor.max(valor(m));
            }
            if fin == b.len() {
                break;
            }
            i += VENTANA / 2;
        }
    };
    for l in cuerpo.lines() {
        if l.trim_start().starts_with('#') {
            medir(&bloque, &mut mejor);
            bloque.clear();
            if mejor >= 1.0 - 1e-9 {
                return mejor;
            }
        }
        if !l.trim().is_empty() {
            bloque.push(mascara_de(l));
        }
    }
    medir(&bloque, &mut mejor);
    mejor
}

/// La versión directa (para consultas con más de 128 términos y para comprobar la rápida).
fn cobertura_seccion_lenta(cuerpo: &str, consulta: &ConsultaExpandida) -> f64 {
    // Ventanas de 6 líneas con texto (paso 3), sin cruzar encabezados: una sección puede ser una
    // tabla larguísima que contiene cada palabra en alguna fila.
    const VENTANA: usize = 6;
    let mut mejor: f64 = 0.0;
    let mut bloque: Vec<&str> = Vec::new();
    let mut medir = |b: &[&str]| {
        if b.is_empty() {
            return;
        }
        let mut i = 0;
        loop {
            let fin = (i + VENTANA).min(b.len());
            mejor = mejor.max(texto::cobertura(consulta, &texto::indexable(&b[i..fin].join(" "))));
            if fin == b.len() {
                break;
            }
            i += VENTANA / 2;
        }
    };
    for l in cuerpo.lines() {
        if l.trim_start().starts_with('#') {
            medir(&bloque);
            bloque.clear();
        }
        if !l.trim().is_empty() {
            bloque.push(l);
        }
    }
    medir(&bloque);
    mejor
}

/// Elige la sección de la nota que más cubre la consulta y su mejor línea.
/// Devuelve `(desde, hasta, cita)` con líneas desde 1.
pub fn mejor_tramo(cuerpo: &str, consulta: &ConsultaExpandida, desfase: u32) -> Option<(u32, u32, String)> {
    let lineas: Vec<&str> = cuerpo.lines().collect();
    if lineas.is_empty() || consulta.vacia() {
        return None;
    }
    // Secciones por encabezados markdown.
    let mut cortes = vec![0usize];
    for (i, l) in lineas.iter().enumerate().skip(1) {
        if l.trim_start().starts_with('#') {
            cortes.push(i);
        }
    }
    cortes.push(lineas.len());
    let mut mejor: Option<(f64, usize, usize)> = None;
    for w in cortes.windows(2) {
        let (ini, fin) = (w[0], w[1]);
        let texto = texto::indexable(&lineas[ini..fin].join("\n"));
        let cob = texto::cobertura(consulta, &texto);
        if cob > 0.0 && mejor.is_none_or(|(c, _, _)| cob > c) {
            mejor = Some((cob, ini, fin));
        }
    }
    let (_, ini, fin) = mejor?;
    // La mejor línea dentro de la sección.
    let mut cita = (0.0, ini);
    for (i, l) in lineas.iter().enumerate().take(fin).skip(ini) {
        let c = texto::cobertura(consulta, &texto::indexable(l));
        if c > cita.0 {
            cita = (c, i);
        }
    }
    let fin = fin.min(ini + TRAMO_MAX).max(cita.1 + 1);
    let ini = if cita.1 >= ini + TRAMO_MAX { cita.1.saturating_sub(TRAMO_MAX / 2) } else { ini };
    Some((
        ini as u32 + 1 + desfase,
        fin as u32 + desfase,
        texto::recortar(lineas[cita.1].trim_start_matches(['-', '*', ' ', '#']), 200),
    ))
}

const MARCAS_DECISION: &[&str] = &[
    "decid", "decisi", "regla", "no tocar", "nunca", "siempre", "no usar", "prefiere", "no quiere", "quiere que",
    "**why:**", "**how to apply:**", "por qué:", "como aplicar", "importante", "ojo:", "⚠", "never", "always",
    "do not", "don't", "on purpose", "a propósito", "no hacer", "evitar",
];

/// Líneas de decisiones o reglas que mencionan el tema.
pub fn decisiones(ruta: &str, cuerpo: &str, consulta: &ConsultaExpandida, desfase: u32) -> Vec<Decision> {
    let lineas: Vec<&str> = cuerpo.lines().collect();
    let mut out = Vec::new();
    for (i, l) in lineas.iter().enumerate() {
        let baja = l.to_lowercase();
        if !MARCAS_DECISION.iter().any(|m| baja.contains(m)) {
            continue;
        }
        // La línea tiene que tocar el tema; un «Why:» vale si la regla de arriba lo toca.
        let es_porque = baja.contains("**why:**") || baja.contains("**how to apply:**");
        let propia = texto::cobertura(consulta, &texto::indexable(l));
        let arriba = if es_porque && i > 0 {
            texto::cobertura(consulta, &texto::indexable(lineas[i - 1]))
        } else {
            0.0
        };
        if propia <= 0.0 && arriba <= 0.0 {
            continue;
        }
        let limpio = l.trim().trim_start_matches(['-', '*', ' ']);
        if limpio.len() < 12 {
            continue;
        }
        out.push(Decision { ruta: ruta.to_string(), linea: i as u32 + 1 + desfase, texto: texto::recortar(limpio, 240) });
    }
    out
}

const EXT_CODIGO: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "dart", "gd", "py", "cs", "go", "java", "kt", "c", "h", "cpp", "hpp",
    "lua", "sql", "toml", "yaml", "yml", "json", "tscn", "gdshader", "shader", "html", "css",
];

/// Rutas de código que nombra un texto (`src/a.rs`, `lib/x.dart:120`).
pub fn codigo_citado(cuerpo: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for trozo in cuerpo.split(|c: char| c.is_whitespace() || matches!(c, '`' | '(' | ')' | '[' | ']' | ',' | ';' | '"' | '\'' | '«' | '»')) {
        let t = trozo.trim_end_matches(['.', ':', '!', '?']);
        if t.len() < 4 || t.contains("://") {
            continue;
        }
        let sin_linea = match t.rsplit_once(':') {
            Some((r, n)) if n.chars().all(|c| c.is_ascii_digit() || c == '-') && !n.is_empty() => r,
            _ => t,
        };
        let Some((base, ext)) = sin_linea.rsplit_once('.') else { continue };
        if base.is_empty() || !EXT_CODIGO.contains(&ext.to_ascii_lowercase().as_str()) {
            continue;
        }
        if !(sin_linea.contains('/') || sin_linea.contains('\\') || base.contains('_') || ext != "json") {
            continue;
        }
        let r = t.replace('\\', "/");
        if !out.contains(&r) {
            out.push(r);
        }
    }
    out
}

/// Qué tan seguro está el informe de conocer el tema (0..1).
/// `masa` = lo que dice la consulta (suma de pesos IDF de sus palabras; sin ponderar, cuántas son).
pub fn relevancia(mejor_cobertura: f64, masa: f64, hay_resultados: bool) -> f64 {
    if !hay_resultados || masa <= 0.0 {
        return 0.0;
    }
    // Con poco dicho (una palabra, o palabras comunes) no se puede estar muy seguro:
    // la confianza sube con la masa y se satura en 1,5 (dos palabras raras ya bastan).
    let confianza = (masa / 1.5).min(1.0);
    mejor_cobertura * confianza
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::texto::expandir;

    #[test]
    fn tramo_y_cita() {
        let cuerpo = "# Intro\nnada\n\n## Guardado\nEl guardado de partida usa JSON en %APPDATA%.\nOtra línea";
        let (d, h, cita) = mejor_tramo(cuerpo, &expandir("guardar partida"), 0).unwrap();
        assert_eq!(d, 4);
        assert!(h >= 5);
        assert!(cita.contains("guardado de partida"));
    }

    #[test]
    fn decisiones_del_tema() {
        let cuerpo = "El usuario NO quiere halos en las luces.\nOtra cosa: nunca tocar la BD.\n**Why:** porque sí";
        let d = decisiones("/n.md", cuerpo, &expandir("luces halos"), 0);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].linea, 1);
    }

    #[test]
    fn cita_codigo() {
        let c = codigo_citado("ver `src/motor/arte.gd:120` y crates/cli/src/main.rs, no https://x.com/a.js");
        assert_eq!(c, vec!["src/motor/arte.gd:120", "crates/cli/src/main.rs"]);
    }

    #[test]
    fn la_seccion_manda_no_el_documento() {
        let doc = "# Pagos
El cobro usa tarjeta.
## Kiosko
Pantalla de bienvenida.
## Permisos
Roles del staff.";
        let c = expandir("cobro kiosko permisos");
        assert!(texto::cobertura(&c, &texto::indexable(doc)) > 0.95, "el documento entero lo cubre todo");
        assert!(cobertura_seccion(doc, &c) < 0.4, "ninguna sección trata las tres cosas");
    }

    #[test]
    fn puntaje_premia_cobertura() {
        assert!(puntaje(5.0, 1.0, 1.0, 0.0, None) > puntaje(5.0, 0.5, 1.0, 0.0, None));
        assert!(puntaje(5.0, 1.0, 1.0, 1.0, None) > puntaje(5.0, 1.0, 1.0, 0.0, None));
    }

    #[test]
    fn cobertura_seccion_rapida_igual_a_la_directa() {
        let cuerpo = "# Gym
El login usa Supabase auth.
Pantallas de rutinas.

## Otra
superseries y rutinas
guardar partida
linea
linea
linea
linea
login al final
# Fin
supabase";
        for q in ["login supabase", "guardar rutinas", "superseries login", "nada que ver", "save game", "supa"] {
            let c = texto::expandir(q);
            let a = cobertura_seccion(cuerpo, &c);
            let b = cobertura_seccion_lenta(cuerpo, &c);
            assert!((a - b).abs() < 1e-12, "{q}: {a} vs {b}");
        }
    }
}
