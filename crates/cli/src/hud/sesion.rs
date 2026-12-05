//! La sesión de Claude que está trabajando ahora, para los paneles laterales del HUD:
//! en qué proyecto, qué archivos tocó (leídos, modificados, creados), en qué capa cae cada uno,
//! qué dice git y cuánto le entregó BrainHUD.

use brainhud_dominio::puertos::RepositorioAportes;
use std::collections::HashMap;
use std::path::Path;

use serde_json::{json, Value};

use brainhud_aplicacion::mapa::proyecto_de_ruta;
use brainhud_dominio::aprendizaje::{Accion, Toque};
use brainhud_dominio::metricas::{calcular, TipoAporte};
use brainhud_dominio::proyecto::ResumenProyecto;
use brainhud_dominio::puertos::{RepositorioAprendizaje, RepositorioCodigo};

use crate::app::App;

/// Qué tan atrás se mira para encontrar la sesión activa.
const VENTANA: i64 = 6 * 3600;

#[derive(Default)]
struct Archivo {
    lecturas: u32,
    ediciones: u32,
    creado: bool,
    primero: i64,
    ultimo: i64,
    ultima: Option<Accion>,
}

fn accion_txt(a: Accion) -> &'static str {
    match a {
        Accion::Leer => "leer",
        Accion::Editar => "editar",
        Accion::Crear => "crear",
    }
}

pub fn sesion(app: &App, proyectos: &[ResumenProyecto], pedida: Option<&str>) -> anyhow::Result<Value> {
    let ahora = app.ahora();
    let desde = ahora - VENTANA;
    let d = |e: brainhud_dominio::ErrorDominio| anyhow::anyhow!("{e}");
    let toques: Vec<Toque> = app.almacen.toques_recientes(0, desde, 20_000).map_err(d)?.into_iter().map(|(_, t)| t).collect();
    let actividad = app.almacen.actividad_reciente(0, desde, 5_000).map_err(d)?;
    let valida = |s: &str| s != "mcp" && s != "sin-sesion" && !s.is_empty();
    // La sesión: la pedida, o la que hizo algo más recientemente.
    let id = pedida.map(str::to_string).or_else(|| {
        let ultima_t = toques.iter().filter(|t| valida(&t.sesion)).max_by_key(|t| t.cuando).map(|t| (t.cuando, t.sesion.clone()));
        let ultima_a = actividad.iter().filter(|(_, a)| valida(&a.sesion)).max_by_key(|(_, a)| a.cuando).map(|(_, a)| (a.cuando, a.sesion.clone()));
        match (ultima_t, ultima_a) {
            (Some(t), Some(a)) => Some(if t.0 >= a.0 { t.1 } else { a.1 }),
            (t, a) => t.or(a).map(|x| x.1),
        }
    });
    let Some(id) = id else { return Ok(json!({"sesion": null})) };

    let mios: Vec<&Toque> = toques.iter().filter(|t| t.sesion == id).collect();
    let mut por_ruta: HashMap<&str, Archivo> = HashMap::new();
    let mut votos: HashMap<String, usize> = HashMap::new();
    for t in &mios {
        let a = por_ruta.entry(t.ruta.as_str()).or_default();
        match t.accion {
            Accion::Leer => a.lecturas += 1,
            Accion::Editar => a.ediciones += 1,
            Accion::Crear => {
                a.creado = true;
                a.ediciones += 1;
            }
        }
        if a.primero == 0 {
            a.primero = t.cuando;
        }
        if t.cuando >= a.ultimo {
            a.ultimo = t.cuando;
            a.ultima = Some(t.accion);
        }
        if let Some(p) = proyecto_de_ruta(proyectos, &t.ruta) {
            // Editar pesa más que leer para decidir en qué proyecto se trabaja.
            *votos.entry(p).or_insert(0) += if t.accion == Accion::Leer { 1 } else { 4 };
        }
    }
    let proyecto = votos.into_iter().max_by_key(|(_, n)| *n).and_then(|(p, _)| proyectos.iter().find(|r| r.proyecto.id == p));

    // Git y capas del proyecto en curso.
    let (git, sin_commit, reglas) = match proyecto {
        Some(r) => {
            let raiz = Path::new(&r.proyecto.raiz);
            let g = brainhud_infraestructura::git::estado(raiz);
            let sc: HashMap<String, bool> = g
                .as_ref()
                .map(|g| {
                    g.sin_commit
                        .iter()
                        .map(|s| match s.strip_prefix("? ") {
                            Some(x) => (format!("{}/{x}", r.proyecto.raiz), true),
                            None => (format!("{}/{s}", r.proyecto.raiz), false),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let leer = |x: &str| std::fs::read_to_string(x).ok();
            let rutas: Vec<String> = app.almacen.usos_de_proyecto(&r.proyecto.id).map(|v| v.into_iter().map(|(x, _)| x).collect()).unwrap_or_default();
            let reglas = brainhud_aplicacion::arquitectura::reglas(&r.proyecto, rutas.iter().map(String::as_str), &leer).ok().flatten();
            (g, sc, reglas)
        }
        None => (None, HashMap::new(), None),
    };
    // Cuánto cambió cada archivo desde el último commit (+agregadas −quitadas).
    let numstat = proyecto.map(|r| brainhud_infraestructura::git::cambios_por_archivo(Path::new(&r.proyecto.raiz))).unwrap_or_default();

    let raiz = proyecto.map(|r| format!("{}/", r.proyecto.raiz)).unwrap_or_default();
    let mut archivos: Vec<Value> = Vec::new();
    let mut notas: Vec<Value> = Vec::new();
    let mut externos: Vec<Value> = Vec::new();
    for (ruta, a) in &por_ruta {
        let es_nota = ruta.ends_with(".md") && (ruta.contains("/memory/") || ruta.contains("/.claude/"));
        let item = json!({
            "ruta": ruta,
            "lecturas": a.lecturas,
            "ediciones": a.ediciones,
            "creado": a.creado,
            "primero": a.primero,
            "ultimo": a.ultimo,
            "ultima": a.ultima.map(accion_txt),
        });
        if es_nota {
            notas.push(item);
        } else if !raiz.is_empty() && ruta.starts_with(&raiz) {
            let rel = &ruta[raiz.len()..];
            let mut item = item;
            item["rel"] = json!(rel);
            item["capa"] = json!(reglas.as_ref().and_then(|r| r.capa_de(rel)));
            if let Some(nuevo) = sin_commit.get(*ruta) {
                item["git"] = json!(if *nuevo { "nuevo" } else { "modificado" });
            }
            if let Some((mas, menos)) = numstat.get(rel) {
                item["mas"] = json!(mas);
                item["menos"] = json!(menos);
            }
            // Tamaño de hoy (líneas), solo de lo que se creó o editó y no es enorme.
            if a.ediciones > 0 {
                if let Some(n) = std::fs::metadata(ruta).ok().filter(|m| m.len() <= 1_000_000).and_then(|_| std::fs::read(ruta).ok()) {
                    item["lineas"] = json!(n.iter().filter(|b| **b == b'\n').count());
                }
            }
            archivos.push(item);
        } else {
            // Fuera del proyecto en curso: se muestra con su ruta completa (antes solo se contaba).
            externos.push(item);
        }
    }
    let orden = |v: &mut Vec<Value>| v.sort_by_key(|x| std::cmp::Reverse(x["ultimo"].as_i64().unwrap_or(0)));
    orden(&mut archivos);
    orden(&mut notas);
    orden(&mut externos);
    let otros = externos.len();
    externos.truncate(40);

    // Lo que BrainHUD le entregó a esta sesión.
    let aportes: Vec<_> = app.almacen.aportes_desde(desde).map_err(d)?.into_iter().filter(|a| a.sesion == id).collect();
    let toques_sesion: Vec<Toque> = mios.iter().map(|t| (*t).clone()).collect();
    let m = calcular(&aportes, &toques_sesion, desde);
    let inicio = mios.iter().map(|t| t.cuando).chain(actividad.iter().filter(|(_, a)| a.sesion == id).map(|(_, a)| a.cuando)).min();
    let guardian: Vec<&str> = aportes.iter().filter(|a| a.tipo == TipoAporte::Guardian).map(|a| a.detalle.as_str()).collect();

    Ok(json!({
        "sesion": id,
        "ahora": ahora,
        "inicio": inicio,
        "proyecto": proyecto.map(|r| json!({
            "id": r.proyecto.id,
            "nombre": r.proyecto.nombre,
            "raiz": r.proyecto.raiz,
            "lenguajes": r.proyecto.lenguajes,
            "archivos": r.archivos,
            "simbolos": r.simbolos,
        })),
        "git": git.map(|g| json!({
            "rama": g.rama,
            "ultimo": g.ultimo.map(|c| json!({"hash": c.hash, "mensaje": c.mensaje, "fecha": c.fecha})),
            "sin_commit": g.sin_commit.len(),
            "adelante": g.adelante,
            "atras": g.atras,
            "upstream": g.upstream,
        })),
        "arquitectura": reglas.map(|r| json!({"origen": r.origen, "capas": r.capas.iter().map(|c| c.nombre.clone()).collect::<Vec<_>>()})),
        "archivos": archivos,
        "notas": notas,
        "fuera": otros,
        "externos": externos,
        "cifras": {
            "leidos": por_ruta.values().filter(|a| a.lecturas > 0).count(),
            "editados": por_ruta.values().filter(|a| a.ediciones > 0 && !a.creado).count(),
            "creados": por_ruta.values().filter(|a| a.creado).count(),
            "tokens": m.tokens,
            "acierto": m.acierto,
            "pedidos": m.pedidos_con_contexto + m.pedidos_callados,
            "callados": m.pedidos_callados,
            "guardian": m.avisos_guardian,
            "guardian_detalle": guardian,
        },
    }))
}

/// Uso por editor de IA: Claude y cualquier otro (Windsurf, Devin, NodeCode…), para el panel derecho.
pub fn agentes(app: &App, proyectos: &[ResumenProyecto]) -> anyhow::Result<Value> {
    use brainhud_dominio::actividad::TipoActividad;
    let ahora = app.ahora();
    let desde = ahora - 24 * 3600;
    let d = |e: brainhud_dominio::ErrorDominio| anyhow::anyhow!("{e}");
    // Editor de una sesión: `agente:a+b` cuenta para a y para b; las demás son Claude Code.
    let quienes = |sesion: &str| -> Vec<String> {
        match sesion.strip_prefix("agente:") {
            Some(x) => x.split('+').map(str::to_string).collect(),
            None if sesion == "sin-sesion" || sesion == "mcp" => Vec::new(),
            None => vec!["claude".into()],
        }
    };
    #[derive(Default)]
    struct Uso {
        ultimo: i64,
        creados: usize,
        editados: usize,
        leidos: usize,
        consultas: usize,
        anexados: usize,
        serie: Vec<u32>,
        proyectos: HashMap<String, usize>,
        compartido: bool,
    }
    let mut por: HashMap<String, Uso> = HashMap::new();
    let minuto = |t: i64| ((ahora - t) / 60) as usize;
    for (_, t) in app.almacen.toques_recientes(0, desde, 50_000).map_err(d)? {
        let qs = quienes(&t.sesion);
        let compartido = qs.len() > 1;
        for q in qs {
            let u = por.entry(q).or_default();
            u.ultimo = u.ultimo.max(t.cuando);
            u.compartido |= compartido;
            match t.accion {
                Accion::Crear => u.creados += 1,
                Accion::Editar => u.editados += 1,
                Accion::Leer => u.leidos += 1,
            }
            if let Some(p) = proyecto_de_ruta(proyectos, &t.ruta) {
                *u.proyectos.entry(p).or_insert(0) += 1;
            }
            if u.serie.is_empty() {
                u.serie = vec![0; 30];
            }
            if minuto(t.cuando) < 30 {
                u.serie[29 - minuto(t.cuando)] += 1;
            }
        }
    }
    for (_, a) in app.almacen.actividad_reciente(0, desde, 20_000).map_err(d)? {
        for q in quienes(&a.sesion) {
            let u = por.entry(q).or_default();
            u.ultimo = u.ultimo.max(a.cuando);
            match a.tipo {
                TipoActividad::Nucleo => u.consultas += 1,
                TipoActividad::Recordar if a.detalle.starts_with("anexó") => u.anexados += 1,
                _ => {}
            }
            if u.serie.is_empty() {
                u.serie = vec![0; 30];
            }
            if minuto(a.cuando) < 30 {
                u.serie[29 - minuto(a.cuando)] += 1;
            }
        }
    }
    // Conectados ahora: los vigías que siguen latiendo (un servidor MCP abierto por ese editor).
    let vigias: HashMap<String, Value> = std::fs::read_to_string(app.datos.join("vigias.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut conectados: HashMap<String, usize> = HashMap::new();
    for v in vigias.values() {
        if v.get("latido").and_then(|x| x.as_i64()).is_some_and(|t| ahora - t < 45) {
            if let Some(c) = v.get("cliente").and_then(|c| c.as_str()) {
                *conectados.entry(c.to_string()).or_insert(0) += 1;
                por.entry(c.to_string()).or_default();
            }
        }
    }
    let mut lista: Vec<Value> = por
        .into_iter()
        .map(|(nombre, u)| {
            let principal = u.proyectos.iter().max_by_key(|(_, n)| **n).map(|(p, _)| p.clone());
            let conectado = conectados.contains_key(&nombre) || (nombre == "claude" && ahora - u.ultimo < 120);
            json!({
                "nombre": nombre,
                "ultimo": if u.ultimo > 0 { Some(u.ultimo) } else { None },
                "activo": ahora - u.ultimo < 90,
                "conectado": conectado,
                "creados": u.creados, "editados": u.editados, "leidos": u.leidos,
                "consultas": u.consultas, "anexados": u.anexados,
                "proyecto": principal,
                "compartido": u.compartido,
                "serie": if u.serie.is_empty() { vec![0; 30] } else { u.serie },
            })
        })
        .collect();
    // Claude primero (es el que está instalado de base); después, por actividad.
    lista.sort_by_key(|v| (v["nombre"] != "claude", std::cmp::Reverse(v["ultimo"].as_i64().unwrap_or(0))));
    Ok(json!({"ahora": ahora, "agentes": lista}))
}
