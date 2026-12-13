//! Respaldos de lo irremplazable: qué contiene uno (manifiesto), si está sano y cuáles se podan.
//!
//! La memoria (notas propias, configuración, lo aprendido) no se puede volver a armar; el índice sí.
//! Un respaldo es una carpeta con sus archivos y un `manifiesto.json` que guarda tamaño y SHA-256 de
//! cada uno: así se comprueba antes de restaurar. Aquí solo hay reglas puras; el disco va aparte.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Versión del formato del manifiesto. Sube si cambia su forma.
pub const FORMATO: u32 = 1;
/// Nombre del manifiesto dentro de la carpeta del respaldo.
pub const MANIFIESTO: &str = "manifiesto.json";
/// Prefijo de las carpetas de respaldo.
pub const PREFIJO: &str = "respaldo-";

/// Por qué se hizo un respaldo. Solo los automáticos se podan solos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Motivo {
    /// Lo pidió la persona: nunca se borra solo.
    Manual,
    /// El diario automático.
    Automatico,
    /// Antes de migrar el esquema de la base.
    AntesDeMigrar,
    /// Antes de restaurar otro respaldo (para poder deshacerlo).
    AntesDeRestaurar,
    /// Antes de importar una migración de otra máquina.
    AntesDeImportar,
}

impl Motivo {
    pub fn etiqueta(self) -> &'static str {
        match self {
            Motivo::Manual => "manual",
            Motivo::Automatico => "automatico",
            Motivo::AntesDeMigrar => "antes-de-migrar",
            Motivo::AntesDeRestaurar => "antes-de-restaurar",
            Motivo::AntesDeImportar => "antes-de-importar",
        }
    }

    pub fn se_poda_solo(self) -> bool {
        !matches!(self, Motivo::Manual)
    }
}

/// Un archivo dentro del respaldo, con ruta relativa a la carpeta de datos (separador `/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntradaArchivo {
    pub ruta: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Lo que dice un respaldo de sí mismo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifiesto {
    pub formato: u32,
    pub version_brainhud: String,
    pub esquema: i64,
    pub creado: i64,
    pub motivo: Motivo,
    /// Si trae también el índice completo (`brainhud.db`), que normalmente se regenera.
    pub con_indice: bool,
    pub archivos: Vec<EntradaArchivo>,
    /// Cantidades para reconocerlo de un vistazo (notas, lazos aprendidos…).
    pub conteos: BTreeMap<String, u64>,
}

/// Algo que no cuadra entre el manifiesto y lo que hay en disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problema {
    /// El manifiesto es de un formato más nuevo que este BrainHUD.
    FormatoNuevo(u32),
    /// Una ruta que saldría de la carpeta de datos (absoluta o con `..`).
    RutaInsegura(String),
    Falta(String),
    TamanoDistinto { ruta: String, esperado: u64, hallado: u64 },
    HashDistinto(String),
    /// La base SQLite del respaldo no pasa `PRAGMA integrity_check`.
    BaseDanada(String),
}

impl std::fmt::Display for Problema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problema::FormatoNuevo(v) => write!(f, "el respaldo es de un formato más nuevo ({v}); actualiza BrainHUD"),
            Problema::RutaInsegura(r) => write!(f, "ruta insegura en el manifiesto: {r}"),
            Problema::Falta(r) => write!(f, "falta {r}"),
            Problema::TamanoDistinto { ruta, esperado, hallado } => write!(f, "{ruta}: mide {hallado} bytes y debía medir {esperado}"),
            Problema::HashDistinto(r) => write!(f, "{r}: el contenido cambió (SHA-256 distinto)"),
            Problema::BaseDanada(r) => write!(f, "{r}: la base SQLite está dañada"),
        }
    }
}

/// Una ruta relativa que no puede escapar de la carpeta donde se restaura.
pub fn ruta_segura(ruta: &str) -> bool {
    let r = ruta.replace('\\', "/");
    !r.is_empty()
        && !r.starts_with('/')
        && !r.contains(':')
        && r.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

/// Compara el manifiesto con lo hallado en disco (`ruta → (bytes, sha256)`). Vacío = sano.
pub fn comprobar(m: &Manifiesto, hallados: &BTreeMap<String, (u64, String)>) -> Vec<Problema> {
    let mut problemas = Vec::new();
    if m.formato > FORMATO {
        problemas.push(Problema::FormatoNuevo(m.formato));
    }
    for e in &m.archivos {
        if !ruta_segura(&e.ruta) {
            problemas.push(Problema::RutaInsegura(e.ruta.clone()));
            continue;
        }
        match hallados.get(&e.ruta) {
            None => problemas.push(Problema::Falta(e.ruta.clone())),
            Some((bytes, _)) if *bytes != e.bytes => {
                problemas.push(Problema::TamanoDistinto { ruta: e.ruta.clone(), esperado: e.bytes, hallado: *bytes })
            }
            Some((_, hash)) if !hash.eq_ignore_ascii_case(&e.sha256) => problemas.push(Problema::HashDistinto(e.ruta.clone())),
            Some(_) => {}
        }
    }
    problemas
}

/// Cuántos respaldos automáticos se conservan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rotacion {
    /// Días distintos con su último respaldo.
    pub diarios: usize,
    /// Semanas distintas (más allá de los diarios) con su último respaldo.
    pub semanales: usize,
}

impl Default for Rotacion {
    fn default() -> Self {
        Self { diarios: 7, semanales: 4 }
    }
}

/// Lo mínimo de un respaldo existente para decidir si se poda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespaldoExistente {
    pub nombre: String,
    pub creado: i64,
    pub motivo: Motivo,
}

const DIA: i64 = 86_400;
const SEMANA: i64 = 7 * DIA;

/// Cuánto se guarda un respaldo de seguridad (`antes-de-…`): es el punto para deshacer.
pub const GUARDA_SEGURIDAD: i64 = 30 * DIA;

/// Nombres de los respaldos que sobran. Los manuales nunca salen. De los diarios automáticos se queda
/// el más reciente de cada uno de los últimos `diarios` días y de las `semanales` semanas anteriores.
/// Los de seguridad (antes de migrar, restaurar o importar) no entran en la rotación: se guardan
/// `GUARDA_SEGURIDAD` y luego se podan.
pub fn a_podar(existentes: &[RespaldoExistente], rotacion: Rotacion, ahora: i64) -> Vec<String> {
    let mut automaticos: Vec<&RespaldoExistente> = existentes.iter().filter(|r| r.motivo == Motivo::Automatico).collect();
    automaticos.sort_by(|a, b| b.creado.cmp(&a.creado).then_with(|| b.nombre.cmp(&a.nombre)));
    let mut dias_vistos: Vec<i64> = Vec::new();
    let mut semanas_vistas: Vec<i64> = Vec::new();
    let mut podar = Vec::new();
    for r in automaticos {
        let dia = r.creado.div_euclid(DIA);
        let semana = r.creado.div_euclid(SEMANA);
        if dias_vistos.contains(&dia) || semanas_vistas.contains(&semana) {
            podar.push(r.nombre.clone());
        } else if dias_vistos.len() < rotacion.diarios {
            dias_vistos.push(dia);
        } else if semanas_vistas.len() < rotacion.semanales && !dias_vistos.iter().any(|d| (d * DIA).div_euclid(SEMANA) == semana) {
            semanas_vistas.push(semana);
        } else {
            podar.push(r.nombre.clone());
        }
    }
    let seguridad_vencidos = existentes
        .iter()
        .filter(|r| !matches!(r.motivo, Motivo::Manual | Motivo::Automatico) && ahora - r.creado > GUARDA_SEGURIDAD)
        .map(|r| r.nombre.clone());
    podar.extend(seguridad_vencidos);
    podar
}

/// Nombre de la carpeta de un respaldo: `respaldo-AAAAMMDD-HHMMSS-<motivo>` (UTC), ordenable.
pub fn nombre(creado: i64, motivo: Motivo) -> String {
    let (y, m, d, h, mi, s) = fecha_utc(creado);
    format!("{PREFIJO}{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}-{}", motivo.etiqueta())
}

/// Año, mes, día, hora, minuto y segundo (UTC) de un instante en segundos.
fn fecha_utc(segundos: i64) -> (i64, i64, i64, i64, i64, i64) {
    // Algoritmo civil de Howard Hinnant (días desde 1970 → fecha).
    let z = segundos.div_euclid(DIA) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    let resto = segundos.rem_euclid(DIA);
    (y, m, d, resto / 3600, resto % 3600 / 60, resto % 60)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn manifiesto(archivos: &[(&str, u64, &str)]) -> Manifiesto {
        Manifiesto {
            formato: FORMATO,
            version_brainhud: "0.7.5".into(),
            esquema: 5,
            creado: 0,
            motivo: Motivo::Manual,
            con_indice: false,
            archivos: archivos.iter().map(|(r, b, h)| EntradaArchivo { ruta: r.to_string(), bytes: *b, sha256: h.to_string() }).collect(),
            conteos: BTreeMap::new(),
        }
    }

    fn hallados(archivos: &[(&str, u64, &str)]) -> BTreeMap<String, (u64, String)> {
        archivos.iter().map(|(r, b, h)| (r.to_string(), (*b, h.to_string()))).collect()
    }

    #[test]
    fn respaldo_intacto_no_tiene_problemas() {
        let a = [("config.json", 10, "aa"), ("memory/nota.md", 5, "bb")];
        assert!(comprobar(&manifiesto(&a), &hallados(&a)).is_empty());
    }

    #[test]
    fn detecta_faltantes_tamano_y_contenido_cambiado() {
        let m = manifiesto(&[("a", 1, "aa"), ("b", 2, "bb"), ("c", 3, "cc")]);
        let h = hallados(&[("b", 9, "bb"), ("c", 3, "zz")]);
        let p = comprobar(&m, &h);
        assert_eq!(
            p,
            vec![
                Problema::Falta("a".into()),
                Problema::TamanoDistinto { ruta: "b".into(), esperado: 2, hallado: 9 },
                Problema::HashDistinto("c".into()),
            ]
        );
    }

    #[test]
    fn rechaza_rutas_que_escapan_de_la_carpeta() {
        for mala in ["../fuera", "memory/../../x", "/etc/passwd", "C:/Windows/x", "a//b", "./a", ""] {
            assert!(!ruta_segura(mala), "{mala}");
        }
        for buena in ["config.json", "memory/agentes/nota.md", "remoto/claves.json"] {
            assert!(ruta_segura(buena), "{buena}");
        }
        let m = manifiesto(&[("../fuera", 1, "aa")]);
        assert_eq!(comprobar(&m, &hallados(&[("../fuera", 1, "aa")])), vec![Problema::RutaInsegura("../fuera".into())]);
    }

    #[test]
    fn un_formato_mas_nuevo_se_avisa() {
        let mut m = manifiesto(&[]);
        m.formato = FORMATO + 1;
        assert_eq!(comprobar(&m, &BTreeMap::new()), vec![Problema::FormatoNuevo(FORMATO + 1)]);
    }

    fn r(nombre: &str, creado: i64, motivo: Motivo) -> RespaldoExistente {
        RespaldoExistente { nombre: nombre.into(), creado, motivo }
    }

    #[test]
    fn la_rotacion_conserva_uno_por_dia_y_nunca_poda_los_manuales() {
        let hoy = 100 * DIA;
        let existentes = vec![
            r("hoy-tarde", hoy + 7200, Motivo::Automatico),
            r("hoy-temprano", hoy + 60, Motivo::Automatico),
            r("ayer", hoy - DIA, Motivo::Automatico),
            r("hace-3", hoy - 3 * DIA, Motivo::Automatico),
            r("manual-viejo", hoy - 400 * DIA, Motivo::Manual),
        ];
        let podar = a_podar(&existentes, Rotacion { diarios: 2, semanales: 0 }, hoy + 7200);
        assert_eq!(podar, vec!["hoy-temprano".to_string(), "hace-3".to_string()]);
    }

    #[test]
    fn los_de_seguridad_no_rotan_y_se_guardan_treinta_dias() {
        let hoy = 100 * DIA;
        let existentes = vec![
            r("auto-hoy", hoy + 5 * 3600, Motivo::Automatico),
            r("antes-de-restaurar-hoy", hoy + 1800, Motivo::AntesDeRestaurar),
            r("antes-de-migrar-viejo", hoy - 31 * DIA, Motivo::AntesDeMigrar),
            r("antes-de-importar-reciente", hoy - 29 * DIA, Motivo::AntesDeImportar),
        ];
        let podar = a_podar(&existentes, Rotacion { diarios: 1, semanales: 0 }, hoy + 6 * 3600);
        assert_eq!(podar, vec!["antes-de-migrar-viejo".to_string()], "el punto para deshacer de hoy no lo tumba el diario");
    }

    #[test]
    fn la_rotacion_guarda_semanas_mas_alla_de_los_diarios() {
        let hoy = 1000 * DIA;
        let existentes: Vec<_> = (0..60).map(|i| r(&format!("d{i}"), hoy - i * DIA, Motivo::Automatico)).collect();
        let podar = a_podar(&existentes, Rotacion { diarios: 7, semanales: 4 }, hoy);
        assert_eq!(existentes.len() - podar.len(), 11, "7 diarios + 4 semanales");
        for i in 0..7 {
            assert!(!podar.contains(&format!("d{i}")), "los 7 días más recientes se quedan");
        }
    }

    #[test]
    fn nombre_ordenable_con_fecha_utc_y_motivo() {
        // 2026-12-13 02:50:07 UTC
        assert_eq!(nombre(1_797_130_207, Motivo::AntesDeMigrar), "respaldo-20261213-025007-antes-de-migrar");
        assert_eq!(nombre(0, Motivo::Manual), "respaldo-19700101-000000-manual");
    }

    #[test]
    fn el_manifiesto_se_lee_y_escribe_igual() {
        let m = manifiesto(&[("config.json", 10, "aa")]);
        let json = serde_json::to_string(&m).unwrap();
        assert!(json.contains("\"motivo\":\"manual\""));
        assert_eq!(serde_json::from_str::<Manifiesto>(&json).unwrap(), m);
    }
}
