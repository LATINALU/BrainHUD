//! Lo que BrainHUD aprovecha de ECC (Everything Claude Code), sin depender de él:
//!
//! - **Instintos** (`continuous-learning-v2`): conductas aprendidas con una confianza. Los que pasan
//!   [`CONFIANZA_MINIMA`] se vuelven notas de memoria (tipo referencia, nunca regla: no las escribió
//!   la persona).
//! - **Costos** (`cost-tracker`, `~/.claude/metrics/costs.jsonl`): una fila *acumulada* por respuesta;
//!   el costo de una sesión es su última fila.
//!
//! Solo reglas puras: leer los archivos es cosa de la infraestructura.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

/// Desde esta confianza un instinto se vuelve nota (ECC los crea desde 0,3).
pub const CONFIANZA_MINIMA: f64 = 0.5;

/// Un instinto de ECC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Instinto {
    pub id: String,
    /// Cuándo aplica («when writing new functions»).
    pub disparador: String,
    pub confianza: f64,
    /// Área («code-style», «testing»…).
    pub area: String,
    /// Nombre del proyecto si es de un proyecto; `None` si es global.
    pub proyecto: Option<String>,
    /// El texto después del encabezado (acción y evidencia).
    pub cuerpo: String,
}

/// Valor de una línea `clave: valor` del encabezado, sin comillas.
fn valor(linea: &str, clave: &str) -> Option<String> {
    let resto = linea.strip_prefix(clave)?.strip_prefix(':')?;
    let v = resto.trim().trim_matches(|c| c == '"' || c == '\'');
    Some(v.to_string())
}

impl Instinto {
    /// Los instintos de un archivo (uno o varios bloques `---` con `id:`).
    pub fn de_texto(texto: &str) -> Vec<Self> {
        let lineas: Vec<&str> = texto.lines().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < lineas.len() {
            if lineas[i].trim() != "---" {
                i += 1;
                continue;
            }
            // Encabezado: hasta el siguiente `---`.
            let Some(fin) = (i + 1..lineas.len()).find(|&j| lineas[j].trim() == "---") else { break };
            let enc = &lineas[i + 1..fin];
            let campo = |k: &str| enc.iter().find_map(|l| valor(l.trim(), k));
            let Some(id) = campo("id").filter(|v| !v.is_empty()) else {
                i = fin;
                continue;
            };
            // Cuerpo: hasta el próximo encabezado con `id:` (o el final).
            let siguiente = (fin + 1..lineas.len())
                .find(|&j| lineas[j].trim() == "---" && lineas.get(j + 1).is_some_and(|l| l.trim_start().starts_with("id:")))
                .unwrap_or(lineas.len());
            let alcance = campo("scope").unwrap_or_default();
            out.push(Self {
                id,
                disparador: campo("trigger").unwrap_or_default(),
                confianza: campo("confidence").and_then(|c| c.parse().ok()).unwrap_or(0.0),
                area: campo("domain").unwrap_or_default(),
                proyecto: (alcance == "project").then(|| campo("project_name")).flatten().filter(|p| !p.is_empty()),
                cuerpo: lineas[fin + 1..siguiente].join("\n").trim().to_string(),
            });
            i = siguiente;
        }
        out
    }

    pub fn vale(&self) -> bool {
        self.confianza >= CONFIANZA_MINIMA
    }

    /// La nota de memoria que lo representa (con el encabezado que entiende [`crate::nota::Nota`]).
    pub fn como_nota(&self) -> String {
        let donde = self.proyecto.as_deref().map(|p| format!(", proyecto {p}")).unwrap_or_default();
        let disparador = if self.disparador.is_empty() { String::new() } else { format!(" — {}", self.disparador) };
        let descripcion = format!(
            "Instinto aprendido por ECC (confianza {:.2}{donde}){disparador}",
            self.confianza
        )
        .replace('"', "'");
        format!(
            "---\nname: ecc-{}\ndescription: \"{descripcion}\"\nmetadata:\n  type: reference\n---\n\n{}\n",
            self.id, self.cuerpo
        )
    }
}

/// Una fila de `costs.jsonl` (acumulada para su sesión hasta ese momento).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilaCosto {
    pub sesion: String,
    pub cuando: i64,
    pub modelo: String,
    pub entrada: u64,
    pub salida: u64,
    pub cache_escrita: u64,
    pub cache_leida: u64,
    pub usd: f64,
}

/// Lo que se sabe del gasto en un período.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ResumenCostos {
    pub sesiones: usize,
    pub usd: f64,
    pub salida: u64,
    /// Tokens de entrada leídos de la caché sobre todos los de entrada (0..1).
    pub tasa_cache: f64,
    /// Día UTC (`AAAA-MM-DD`) → dólares.
    pub por_dia: BTreeMap<String, f64>,
    /// Modelo → dólares.
    pub por_modelo: BTreeMap<String, f64>,
}

/// Resume las filas desde `desde`: la última fila de cada sesión es su total.
pub fn resumir_costos(filas: &[FilaCosto], desde: i64) -> ResumenCostos {
    let mut ultima: HashMap<&str, &FilaCosto> = HashMap::new();
    for f in filas.iter().filter(|f| f.cuando >= desde) {
        let e = ultima.entry(f.sesion.as_str()).or_insert(f);
        if f.cuando >= e.cuando {
            *e = f;
        }
    }
    let mut r = ResumenCostos { sesiones: ultima.len(), ..Default::default() };
    let (mut leida, mut total_entrada) = (0u64, 0u64);
    for f in ultima.values() {
        r.usd += f.usd;
        r.salida += f.salida;
        leida += f.cache_leida;
        total_entrada += f.entrada + f.cache_escrita + f.cache_leida;
        *r.por_dia.entry(dia_utc(f.cuando)).or_insert(0.0) += f.usd;
        *r.por_modelo.entry(f.modelo.clone()).or_insert(0.0) += f.usd;
    }
    r.tasa_cache = if total_entrada == 0 { 0.0 } else { leida as f64 / total_entrada as f64 };
    r
}

/// Segundos desde 1970 de una fecha ISO-8601 en UTC (`2026-12-04T21:31:07.642Z`). Ignora fracciones.
pub fn segundos_iso(iso: &str) -> Option<i64> {
    let b = iso.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |a: usize, z: usize| iso.get(a..z)?.parse::<i64>().ok();
    let (a, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, s) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    Some(dias_desde_civil(a, m, d) * 86_400 + h * 3_600 + mi * 60 + s)
}

/// Días desde 1970-01-01 (algoritmo de Howard Hinnant, calendario gregoriano proléptico).
fn dias_desde_civil(a: i64, m: i64, d: i64) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let era = a.div_euclid(400);
    let ae = a - era * 400;
    let mp = (m + 9) % 12;
    let dia_del_ano = (153 * mp + 2) / 5 + d - 1;
    let dia_de_era = ae * 365 + ae / 4 - ae / 100 + dia_del_ano;
    era * 146_097 + dia_de_era - 719_468
}

/// `AAAA-MM-DD` (UTC) de unos segundos desde 1970.
pub fn dia_utc(segundos: i64) -> String {
    let z = segundos.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let de = z - era * 146_097;
    let ae = (de - de / 1_460 + de / 36_524 - de / 146_096) / 365;
    let dda = de - (365 * ae + ae / 4 - ae / 100);
    let mp = (5 * dda + 2) / 153;
    let d = dda - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let a = ae + era * 400 + i64::from(m <= 2);
    format!("{a:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const UNO: &str = "---\nid: prefer-functional-style\ntrigger: \"when writing new functions\"\nconfidence: 0.7\ndomain: \"code-style\"\nsource: \"session-observation\"\nscope: project\nproject_id: \"a1b2\"\nproject_name: \"my-react-app\"\n---\n\n# Prefer Functional Style\n\n## Action\nUse functional patterns.\n";

    #[test]
    fn se_lee_un_instinto() {
        let v = Instinto::de_texto(UNO);
        assert_eq!(v.len(), 1);
        let i = &v[0];
        assert_eq!(i.id, "prefer-functional-style");
        assert_eq!(i.disparador, "when writing new functions");
        assert!((i.confianza - 0.7).abs() < 1e-9);
        assert_eq!(i.area, "code-style");
        assert_eq!(i.proyecto.as_deref(), Some("my-react-app"));
        assert!(i.cuerpo.starts_with("# Prefer Functional Style") && i.cuerpo.contains("Use functional patterns."));
        assert!(i.vale());
    }

    #[test]
    fn varios_instintos_en_un_archivo_y_los_globales_sin_proyecto() {
        let t = format!("{UNO}\n---\nid: test-first\ntrigger: when fixing bugs\nconfidence: 0.3\nscope: global\n---\nWrite the test first.\n");
        let v = Instinto::de_texto(&t);
        assert_eq!(v.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["prefer-functional-style", "test-first"]);
        assert_eq!(v[1].proyecto, None);
        assert_eq!(v[1].cuerpo, "Write the test first.");
        assert!(!v[1].vale(), "0,3 es una sospecha, no un instinto confirmado");
        assert!(!v[0].cuerpo.contains("test-first"), "el cuerpo no se come el instinto siguiente");
    }

    #[test]
    fn un_markdown_cualquiera_no_es_instinto() {
        assert!(Instinto::de_texto("---\nname: x\n---\nhola").is_empty());
        assert!(Instinto::de_texto("sin encabezado").is_empty());
    }

    #[test]
    fn la_nota_del_instinto_es_referencia_y_se_entiende() {
        let i = &Instinto::de_texto(UNO)[0];
        let doc = crate::puertos::DocumentoCrudo {
            ruta: "/h/ecc/prefer.md".into(),
            texto: i.como_nota(),
            modificada: 0,
            tipo: None,
            proyecto: None,
        };
        let n = crate::nota::Nota::desde_documento(&doc);
        assert_eq!(n.nombre, "ecc-prefer-functional-style");
        assert_eq!(n.tipo, crate::nota::TipoNota::Referencia);
        assert!(n.descripcion.contains("confianza 0.70, proyecto my-react-app"), "{}", n.descripcion);
        assert!(n.cuerpo.contains("Use functional patterns."));
    }

    #[test]
    fn fechas_iso() {
        assert_eq!(segundos_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(segundos_iso("2026-12-04T21:31:07.642Z"), Some(1_796_419_867));
        assert_eq!(segundos_iso("2024-02-29T12:00:00Z").map(dia_utc).as_deref(), Some("2024-02-29"));
        assert_eq!(segundos_iso("ayer"), None);
        assert_eq!(segundos_iso("2026-13-04T00:00:00Z"), None);
        assert_eq!(dia_utc(1_796_419_867), "2026-12-04");
    }

    #[test]
    fn el_costo_de_una_sesion_es_su_ultima_fila() {
        let f = |s: &str, c: i64, m: &str, usd: f64, leida: u64| FilaCosto {
            sesion: s.into(),
            cuando: c,
            modelo: m.into(),
            entrada: 10,
            salida: 100,
            cache_escrita: 40,
            cache_leida: leida,
            usd,
        };
        let filas = vec![
            f("a", 100, "opus", 0.5, 50),
            f("a", 200, "opus", 1.25, 950),
            f("b", 300, "sonnet", 0.25, 0),
            f("vieja", 10, "opus", 9.0, 0),
        ];
        let r = resumir_costos(&filas, 50);
        assert_eq!(r.sesiones, 2);
        assert!((r.usd - 1.5).abs() < 1e-9, "{}", r.usd);
        assert_eq!(r.salida, 200);
        assert!((r.por_modelo["opus"] - 1.25).abs() < 1e-9);
        // a: 950 leídos de 1000; b: 0 de 50 → 950/1050.
        assert!((r.tasa_cache - 950.0 / 1050.0).abs() < 1e-9);
        assert_eq!(r.por_dia.len(), 1);
    }
}
