//! Mapa del repo, impacto y pruebas como texto, para la consola y el MCP.

use std::fmt::Write as _;
use std::path::Path;

use brainhud_aplicacion::grafo;
use brainhud_dominio::texto::recortar;

use crate::app::App;

/// Tope del mapa: ~1 500 tokens.
const MAPA_MAX_CARACTERES: usize = 5200;

fn leer(ruta: &str) -> Option<String> {
    std::fs::read_to_string(ruta).ok()
}

fn relativa<'a>(raiz: &str, ruta: &'a str) -> &'a str {
    ruta.strip_prefix(raiz).map(|r| r.trim_start_matches('/')).unwrap_or(ruta)
}

pub fn mapa(app: &App, proyecto: &str, max_archivos: usize) -> anyhow::Result<String> {
    let m = grafo::mapa(&app.almacen, proyecto, max_archivos).map_err(|e| anyhow::anyhow!("{e}"))?;
    let raiz = &m.proyecto.raiz;
    let mut out = format!(
        "Mapa de {} ({raiz}): los archivos más centrales primero (de {} con código). «usado por N» = cuántos archivos dependen de él; «←N» = cuántos archivos usan ese símbolo.\n",
        m.proyecto.nombre, m.total_archivos
    );
    let mut mostrados = 0;
    for e in &m.entradas {
        let mut bloque = format!("\n{}  (usado por {})\n", relativa(raiz, &e.ruta), e.usado_por);
        for (s, n) in &e.simbolos {
            let flecha = if *n > 0 { format!("  ←{n}") } else { String::new() };
            let _ = writeln!(bloque, "  {}:{}  {}{flecha}", s.simbolo.tipo.como_texto(), s.simbolo.linea, recortar(&s.simbolo.firma, 110));
        }
        if out.len() + bloque.len() > MAPA_MAX_CARACTERES {
            break;
        }
        out.push_str(&bloque);
        mostrados += 1;
    }
    if mostrados < m.total_archivos {
        let _ = writeln!(out, "\n(+{} archivos menos centrales; `impacto <símbolo>` dice quién usa algo)", m.total_archivos - mostrados);
    }
    Ok(out)
}

/// Líneas de un archivo donde aparece un nombre como palabra entera (hasta `max`).
fn lineas_con(ruta: &str, nombre: &str, max: usize) -> Vec<usize> {
    let Some(t) = leer(ruta) else { return Vec::new() };
    let es_id = |c: char| c.is_alphanumeric() || c == '_';
    t.lines()
        .enumerate()
        .filter(|(_, l)| {
            l.match_indices(nombre).any(|(i, _)| {
                let antes = l[..i].chars().next_back().is_none_or(|c| !es_id(c));
                let despues = l[i + nombre.len()..].chars().next().is_none_or(|c| !es_id(c));
                antes && despues
            })
        })
        .map(|(i, _)| i + 1)
        .take(max)
        .collect()
}

pub fn impacto(app: &App, nombre: &str, proyecto: Option<&str>) -> anyhow::Result<String> {
    let r = grafo::impacto(&app.almacen, nombre, proyecto).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut out = String::new();
    for i in r {
        let d = &i.definicion;
        let raiz = app.almacen_raiz(&d.proyecto);
        let _ = writeln!(
            out,
            "{} ({}) en {}:{} [{}]",
            d.simbolo.nombre,
            d.simbolo.tipo.como_texto(),
            d.ruta,
            d.simbolo.linea,
            d.proyecto
        );
        if i.generico {
            let _ = writeln!(out, "  ⚠ el nombre se define en varios archivos del proyecto: la lista puede incluir usos de otro igual.");
        }
        if i.usan.is_empty() && i.pruebas.is_empty() {
            let _ = writeln!(out, "  Nadie más lo usa en el proyecto (se puede cambiar sin tocar otros archivos).\n");
            continue;
        }
        let _ = writeln!(out, "  Lo usan {} archivos:", i.usan.len());
        for u in i.usan.iter().take(15) {
            let ls = lineas_con(u, &d.simbolo.nombre, 4);
            let ls: Vec<String> = ls.iter().map(|n| n.to_string()).collect();
            let _ = writeln!(out, "  - {}:{}", relativa(&raiz, u), ls.join(","));
        }
        if i.usan.len() > 15 {
            let _ = writeln!(out, "  … y {} más", i.usan.len() - 15);
        }
        if !i.pruebas.is_empty() {
            let p: Vec<&str> = i.pruebas.iter().map(|u| relativa(&raiz, u)).collect();
            let _ = writeln!(out, "  Pruebas que lo usan: {}", p.join(", "));
        }
        out.push('\n');
    }
    Ok(out)
}

/// Archivos cambiados según git (sin commit), con ruta absoluta.
pub fn cambiados_git(raiz: &str) -> Vec<String> {
    brainhud_infraestructura::git::estado(Path::new(raiz))
        .map(|e| e.sin_commit.into_iter().map(|r| format!("{raiz}/{}", r.trim_start_matches("? "))).collect())
        .unwrap_or_default()
}

pub fn pruebas(app: &App, proyecto: &str, archivos: &[String]) -> anyhow::Result<String> {
    let p = brainhud_aplicacion::proyectos::Proyectos { almacen: &app.almacen }
        .resolver(proyecto)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .proyecto;
    let cambiados: Vec<String> = if archivos.is_empty() {
        cambiados_git(&p.raiz)
    } else {
        archivos
            .iter()
            .map(|a| {
                let a = a.replace('\\', "/");
                if Path::new(&a).is_absolute() { a } else { format!("{}/{a}", p.raiz) }
            })
            .collect()
    };
    if cambiados.is_empty() {
        return Ok(format!("{}: no hay cambios sin commit; pasa los archivos que cambiaste.\n", p.nombre));
    }
    let plan = grafo::pruebas_para(&app.almacen, &p.id, &cambiados, &leer).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut out = format!("Pruebas para {} archivos cambiados de {}:\n", cambiados.len(), p.nombre);
    if plan.pruebas.is_empty() {
        out.push_str("Ninguna prueba usa lo que cambió.\n");
    }
    for (r, motivos) in plan.pruebas.iter().take(12) {
        let _ = writeln!(out, "- {} — usa {}", relativa(&p.raiz, r), recortar(&motivos.join(", "), 120));
    }
    if !plan.comandos.is_empty() {
        let _ = writeln!(out, "\nCorrer solo eso (desde {}):", p.raiz);
        for c in &plan.comandos {
            let _ = writeln!(out, "  {c}");
        }
    }
    if !plan.de_lejos.is_empty() {
        let s: Vec<&str> = plan.de_lejos.iter().map(|c| relativa(&p.raiz, c)).take(8).collect();
        let _ = writeln!(out, "
También lo tocan, de lejos (solo si las de arriba pasan y quieres más): {}", s.join(", "));
    }
    if !plan.diagnosticos.is_empty() {
        let s: Vec<&str> = plan.diagnosticos.iter().map(|c| relativa(&p.raiz, c)).take(8).collect();
        let _ = writeln!(out, "Diagnósticos/barridos que lo tocan (largos, no se sugieren): {}", s.join(", "));
    }
    if !plan.sin_cubrir.is_empty() {
        let s: Vec<&str> = plan.sin_cubrir.iter().map(|c| relativa(&p.raiz, c)).take(10).collect();
        let _ = writeln!(out, "\nSin pruebas que los cubran: {}", s.join(", "));
    }
    Ok(out)
}

/// Auditoría de arquitectura de un proyecto; con `proponer`, el JSON de reglas para guardarlo.
pub fn arquitectura(app: &App, proyecto: &str, proponer: bool) -> anyhow::Result<String> {
    use brainhud_aplicacion::arquitectura as arq;
    let inf = arq::auditar(&app.almacen, proyecto, &leer).map_err(|e| anyhow::anyhow!("{e}"))?;
    let p = &inf.proyecto;
    let Some(r) = &inf.reglas else {
        return Ok(format!(
            "{}: sin reglas de arquitectura (no hay {} ni carpetas de capas DDD reconocibles).\n",
            p.nombre,
            arq::ruta_reglas(p)
        ));
    };
    if proponer {
        // Lo que parece composition root va propuesto; la persona decide si lo deja.
        let mut r = r.clone();
        for f in &inf.parecen_raiz {
            if !r.raiz_composicion.contains(f) {
                r.raiz_composicion.push(f.clone());
            }
        }
        let nota = if inf.parecen_raiz.is_empty() {
            ""
        } else {
            "\nraiz_composicion trae los archivos que parecen registrar dependencias de todas las capas (DI): si mezclar capas \
             ahí NO es a propósito, sácalos de la lista y mueve ese registro a la capa que corresponde.\n"
        };
        return Ok(format!(
            "Guarda esto en {} y ajústalo (capas, prohibido, textos, ignorar, raiz_composicion):\n{}\n{nota}",
            arq::ruta_reglas(p),
            serde_json::to_string_pretty(&r)?
        ));
    }
    let mut out = format!("Arquitectura de {} (reglas: {})\n", p.nombre, r.origen);
    let capas: Vec<String> = inf.capas.iter().map(|(c, n)| format!("{c} {n}")).collect();
    let _ = writeln!(out, "Capas: {}", if capas.is_empty() { "ningún archivo en capas".into() } else { capas.join(" · ") });
    for x in &r.prohibido {
        let _ = writeln!(out, "Regla: {} ↛ {}{}", x.desde, x.hacia.join(", "), if x.por.is_empty() { String::new() } else { format!(" ({})", x.por) });
    }
    for t in &r.textos {
        let _ = writeln!(out, "Regla: «{}» no va en {}", t.texto, t.en);
    }
    if inf.violaciones.is_empty() {
        out.push_str("\nSin violaciones.\n");
        return Ok(out);
    }
    let _ = writeln!(out, "\n{} violaciones:", inf.violaciones.len());
    for v in inf.violaciones.iter().take(40) {
        let _ = writeln!(out, "- {}\n    {}", v.resumen(), recortar(&v.codigo, 120));
    }
    if inf.violaciones.len() > 40 {
        let _ = writeln!(out, "… y {} más", inf.violaciones.len() - 40);
    }
    if !inf.parecen_raiz.is_empty() {
        let _ = writeln!(
            out,
            "\nParece composition root (registra dependencias de todas las capas): {}.\n\
             Decide tú: si es a propósito, decláralo en raiz_composicion de {} (`brainhud arquitectura {} --proponer` lo incluye);\n\
             si no, mueve ese registro a la capa que corresponde.",
            inf.parecen_raiz.join(", "),
            arq::ruta_reglas(p),
            p.id
        );
    }
    Ok(out)
}
