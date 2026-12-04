//! Métricas de lo que BrainHUD le cuesta y le aporta a Claude. Cada vez que le entrega algo
//! (contexto de un pedido, reglas, el aviso al editar, una consulta MCP) se anota un **aporte**
//! con su tamaño y las notas o archivos que nombró; un pedido de charla que se calla también se
//! anota. Con los toques (qué leyó o editó Claude después) se sabe si lo entregado se usó.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::aprendizaje::{Accion, Toque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoAporte {
    /// Contexto automático de un pedido.
    Pedido,
    /// Pedido de charla o sin tema: no se entregó nada (ahorro).
    Silencio,
    /// Al iniciar sesión.
    Inicio,
    /// Antes de una skill (regla del núcleo).
    Skill,
    /// Al editar: quién depende del archivo y qué pruebas correr.
    Edicion,
    /// El guardián avisó que la edición rompe una regla.
    Guardian,
    /// Lo que devolvió una herramienta MCP (detalle = cuál).
    Consulta,
    /// Antes de leer o buscar: mapa del archivo grande o resultados del índice (detalle = herramienta).
    Lectura,
}

impl TipoAporte {
    pub fn como_texto(&self) -> &'static str {
        match self {
            Self::Pedido => "pedido",
            Self::Silencio => "silencio",
            Self::Inicio => "inicio",
            Self::Skill => "skill",
            Self::Edicion => "edicion",
            Self::Guardian => "guardian",
            Self::Consulta => "consulta",
            Self::Lectura => "lectura",
        }
    }

    pub fn desde_texto(t: &str) -> Option<Self> {
        Some(match t {
            "pedido" => Self::Pedido,
            "silencio" => Self::Silencio,
            "inicio" => Self::Inicio,
            "skill" => Self::Skill,
            "edicion" => Self::Edicion,
            "guardian" => Self::Guardian,
            "consulta" => Self::Consulta,
            "lectura" => Self::Lectura,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aporte {
    pub sesion: String,
    pub cuando: i64,
    pub tipo: TipoAporte,
    /// Para consultas: la herramienta; para el resto, libre.
    pub detalle: String,
    pub caracteres: usize,
    /// Notas o archivos que se nombraron (para medir si se usaron).
    pub rutas: Vec<String>,
}

/// Tokens aproximados de un texto (~3,5 caracteres por token).
pub fn tokens(caracteres: usize) -> usize {
    (caracteres * 2).div_ceil(7)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Metricas {
    pub desde: i64,
    pub sesiones: usize,
    /// Tokens entregados en total y por tipo.
    pub tokens: usize,
    pub tokens_por_tipo: BTreeMap<String, usize>,
    /// Pedidos que recibieron contexto / que se callaron.
    pub pedidos_con_contexto: usize,
    pub pedidos_callados: usize,
    /// Notas/archivos entregados y cuántos de esos Claude leyó o editó después en la sesión.
    pub rutas_entregadas: usize,
    pub rutas_usadas: usize,
    /// rutas_usadas / rutas_entregadas (0..1), o None si no se entregó nada.
    pub acierto: Option<f64>,
    pub avisos_guardian: usize,
    pub avisos_edicion: usize,
    /// Consultas MCP: herramienta → (llamadas, tokens).
    pub consultas: BTreeMap<String, (usize, usize)>,
    /// Las rutas entregadas más veces sin usarse (candidatas a ruido).
    pub ignoradas: Vec<(String, usize)>,
    /// Por día (AAAA-MM-DD en UTC): tokens entregados y acierto del día.
    pub por_dia: Vec<(String, usize, Option<f64>)>,
}

/// Calcula las métricas desde `desde` (segundos). `toques`: lo que Claude leyó o editó.
pub fn calcular(aportes: &[Aporte], toques: &[Toque], desde: i64) -> Metricas {
    let mut m = Metricas { desde, ..Default::default() };
    // Toques por sesión y ruta: cuándo se usó cada ruta (lecturas y ediciones).
    let mut usos: HashMap<(&str, &str), Vec<i64>> = HashMap::new();
    for t in toques.iter().filter(|t| t.cuando >= desde && matches!(t.accion, Accion::Leer | Accion::Editar | Accion::Crear)) {
        usos.entry((t.sesion.as_str(), t.ruta.as_str())).or_default().push(t.cuando);
    }
    let mut sesiones = std::collections::HashSet::new();
    let mut ignoradas: HashMap<&str, usize> = HashMap::new();
    let mut dias: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for a in aportes.iter().filter(|a| a.cuando >= desde) {
        sesiones.insert(a.sesion.as_str());
        let tk = tokens(a.caracteres);
        m.tokens += tk;
        *m.tokens_por_tipo.entry(a.tipo.como_texto().to_string()).or_insert(0) += tk;
        let dia = dia_utc(a.cuando);
        let d = dias.entry(dia).or_insert((0, 0, 0));
        d.0 += tk;
        match a.tipo {
            TipoAporte::Pedido => m.pedidos_con_contexto += 1,
            TipoAporte::Silencio => m.pedidos_callados += 1,
            TipoAporte::Guardian => m.avisos_guardian += 1,
            TipoAporte::Edicion => m.avisos_edicion += 1,
            TipoAporte::Consulta => {
                let c = m.consultas.entry(a.detalle.clone()).or_insert((0, 0));
                c.0 += 1;
                c.1 += tk;
            }
            _ => {}
        }
        // En un Pedido, `detalle` lleva la carpeta del proyecto de cada ruta, alineadas y separadas por `|`.
        let raices: Vec<&str> = if a.tipo == TipoAporte::Pedido { a.detalle.split('|').collect() } else { Vec::new() };
        for (i, r) in a.rutas.iter().enumerate() {
            m.rutas_entregadas += 1;
            d.1 += 1;
            // Acierto: después, en esa sesión, se abrió la nota o se trabajó en su proyecto (el contexto se
            // entrega resumido justamente para no tener que abrirlo).
            let abierta = usos.get(&(a.sesion.as_str(), r.as_str())).is_some_and(|v| v.iter().any(|&c| c >= a.cuando));
            let trabajo = raices.get(i).filter(|x| !x.is_empty()).is_some_and(|raiz| {
                let pre = format!("{}/", raiz.to_lowercase());
                usos.iter().any(|((s, ruta), v)| *s == a.sesion && ruta.to_lowercase().starts_with(&pre) && v.iter().any(|&c| c >= a.cuando))
            });
            let usada = abierta || trabajo;
            if usada {
                m.rutas_usadas += 1;
                d.2 += 1;
            } else {
                *ignoradas.entry(r.as_str()).or_insert(0) += 1;
            }
        }
    }
    m.sesiones = sesiones.len();
    m.acierto = (m.rutas_entregadas > 0).then(|| m.rutas_usadas as f64 / m.rutas_entregadas as f64);
    let mut ig: Vec<(String, usize)> = ignoradas.into_iter().filter(|(_, n)| *n >= 2).map(|(r, n)| (r.to_string(), n)).collect();
    ig.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    ig.truncate(8);
    m.ignoradas = ig;
    m.por_dia = dias.into_iter().map(|(d, (tk, e, u))| (d, tk, (e > 0).then(|| u as f64 / e as f64))).collect();
    m
}

/// Fecha AAAA-MM-DD (UTC) de un instante en segundos.
pub fn dia_utc(segundos: i64) -> String {
    // Algoritmo civil de Howard Hinnant (días desde 1970 → fecha).
    let z = segundos.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ap(sesion: &str, cuando: i64, tipo: TipoAporte, chars: usize, rutas: &[&str]) -> Aporte {
        Aporte { sesion: sesion.into(), cuando, tipo, detalle: String::new(), caracteres: chars, rutas: rutas.iter().map(|r| r.to_string()).collect() }
    }

    fn toque(sesion: &str, ruta: &str, cuando: i64) -> Toque {
        Toque { sesion: sesion.into(), ruta: ruta.into(), accion: Accion::Leer, cuando }
    }

    #[test]
    fn acierto_y_ahorro() {
        let aportes = vec![
            ap("s1", 100, TipoAporte::Pedido, 700, &["a.md", "b.md"]),
            ap("s1", 110, TipoAporte::Silencio, 0, &[]),
            ap("s2", 200, TipoAporte::Pedido, 350, &["a.md"]),
            ap("s2", 210, TipoAporte::Guardian, 70, &[]),
            Aporte { detalle: "mapa_repo".into(), ..ap("s2", 220, TipoAporte::Consulta, 3500, &[]) },
        ];
        // a.md se leyó en s1 después de entregarse; b.md nunca; en s2 a.md se leyó ANTES (no cuenta).
        let toques = vec![toque("s1", "a.md", 150), toque("s2", "a.md", 150)];
        let m = calcular(&aportes, &toques, 0);
        assert_eq!((m.rutas_entregadas, m.rutas_usadas), (3, 1));
        assert!((m.acierto.unwrap() - 1.0 / 3.0).abs() < 1e-9);
        assert_eq!((m.pedidos_con_contexto, m.pedidos_callados, m.avisos_guardian), (2, 1, 1));
        assert_eq!(m.consultas["mapa_repo"], (1, 1000));
        assert_eq!(m.tokens, 200 + 100 + 20 + 1000);
        assert_eq!(m.sesiones, 2);
        assert_eq!(m.ignoradas, vec![]); // b.md se ignoró 1 vez: no llega a 2
    }

    #[test]
    fn acierto_por_trabajar_en_el_proyecto() {
        let mut a = ap("s", 100, TipoAporte::Pedido, 350, &["/m/notas/tienda.md", "/m/notas/otra.md"]);
        a.detalle = "C:/p/tienda|".into();
        let t = vec![Toque { sesion: "s".into(), ruta: "C:/p/tienda/src/caja.rs".into(), accion: Accion::Editar, cuando: 150 }];
        let m = calcular(&[a], &t, 0);
        assert_eq!((m.rutas_entregadas, m.rutas_usadas), (2, 1), "la de la tienda acertó: se trabajó en ese proyecto");
    }

    #[test]
    fn fechas() {
        assert_eq!(dia_utc(0), "1970-01-01");
        assert_eq!(dia_utc(1_796_256_000), "2026-12-03");
    }
}
