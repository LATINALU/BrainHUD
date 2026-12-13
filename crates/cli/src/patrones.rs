//! `brainhud arquitecturas`: el catálogo de arquitecturas para proyectos nuevos (listar, ver,
//! recomendar, aplicar, registrar). Los textos se comparten con la herramienta MCP `arquitecturas`.

use std::path::Path;

use anyhow::Result;
use brainhud_aplicacion::patrones::{aplicar, catalogo, registrar, Aplicacion};
use brainhud_dominio::patrones::{guia, recomendar, Catalogo, Patron, Perfil, TIPOS};
use brainhud_infraestructura::patrones::{ObraDisco, RepertorioDisco};
use clap::Subcommand;

/// Cuántas recomendaciones se muestran.
const RECOMENDADAS: usize = 3;

#[derive(Subcommand, Debug)]
pub enum Accion {
    /// La guía completa de una arquitectura (por id, nombre o alias).
    Ver { arquitectura: String },
    /// Las que mejor encajan con el proyecto que vas a crear.
    Recomendar {
        /// backend, web, movil, escritorio, juego, cli, biblioteca, datos, ia o embebido.
        #[arg(long)]
        tipo: Option<String>,
        /// Personas que lo van a mantener.
        #[arg(long, default_value_t = 1)]
        equipo: u32,
        /// Cuánto se espera que crezca: 1 prototipo … 5 escala masiva.
        #[arg(long, default_value_t = 3)]
        crecimiento: u8,
        /// Reglas de negocio ricas.
        #[arg(long)]
        dominio_complejo: bool,
        /// Asíncrono, tiempo real o integración entre sistemas.
        #[arg(long)]
        eventos: bool,
        /// Terceros o módulos que se agregan (plugins).
        #[arg(long)]
        extensible: bool,
    },
    /// Aplica una arquitectura a un proyecto: carpetas de capas, reglas del guardián y ARQUITECTURA.md (no pisa nada).
    Aplicar {
        arquitectura: String,
        /// Carpeta del proyecto.
        carpeta: String,
        /// Dónde van las capas dentro del proyecto (p. ej. src o lib).
        #[arg(long, default_value = "src")]
        base: String,
    },
    /// Registra una arquitectura propia desde un JSON con el mismo formato que las de fábrica.
    Registrar { archivo: String },
}

/// Corre la orden; sin acción, lista el catálogo.
pub fn correr(datos: &Path, accion: Option<Accion>) -> Result<String> {
    let repertorio = RepertorioDisco::en(datos);
    let (cat, avisos) = catalogo(&repertorio);
    let mut s = match accion {
        None => listar(&cat),
        Some(Accion::Ver { arquitectura }) => ver(&cat, &arquitectura)?,
        Some(Accion::Recomendar { tipo, equipo, crecimiento, dominio_complejo, eventos, extensible }) => {
            let perfil = Perfil { tipo, equipo, crecimiento, dominio_complejo, eventos, extensible };
            recomendadas(&cat, &perfil)?
        }
        Some(Accion::Aplicar { arquitectura, carpeta, base }) => aplicar_en(&cat, &arquitectura, &carpeta, &base)?,
        Some(Accion::Registrar { archivo }) => {
            let json = std::fs::read_to_string(&archivo).map_err(|e| anyhow::anyhow!("{archivo}: {e}"))?;
            let (p, donde) = registrar(&repertorio, &json).map_err(|e| anyhow::anyhow!("{e}"))?;
            format!("Registrada «{}» ({}) en {donde}.\n", p.nombre, p.id)
        }
    };
    for a in avisos {
        s += &format!("⚠ arquitectura propia ignorada: {a}\n");
    }
    Ok(s)
}

pub fn listar(cat: &Catalogo) -> String {
    let mut s = format!("{} arquitecturas (complejidad · escalabilidad, de 1 a 5):\n\n", cat.patrones.len());
    for p in &cat.patrones {
        s += &format!("  {:<17} {} · {}  {} — {}\n", p.id, p.complejidad, p.escalabilidad, p.nombre, p.resumen);
    }
    s += "\nVer una: brainhud arquitecturas ver <id> · recomendar: brainhud arquitecturas recomendar --tipo <tipo> \
          · aplicar: brainhud arquitecturas aplicar <id> <carpeta>\n";
    s
}

fn buscar<'a>(cat: &'a Catalogo, arquitectura: &str) -> Result<&'a Patron> {
    cat.buscar(arquitectura).ok_or_else(|| {
        let ids: Vec<&str> = cat.patrones.iter().map(|p| p.id.as_str()).collect();
        anyhow::anyhow!("no conozco la arquitectura «{arquitectura}». Hay: {}", ids.join(", "))
    })
}

pub fn ver(cat: &Catalogo, arquitectura: &str) -> Result<String> {
    let p = buscar(cat, arquitectura)?;
    let mut s = guia(p);
    if !p.alias.is_empty() {
        s += &format!("\nTambién se llama: {}\n", p.alias.join(", "));
    }
    if !p.combina_con.is_empty() {
        s += &format!("Combina bien con: {}\n", p.combina_con.join(", "));
    }
    Ok(s)
}

pub fn recomendadas(cat: &Catalogo, perfil: &Perfil) -> Result<String> {
    if let Some(t) = &perfil.tipo {
        if !TIPOS.contains(&t.as_str()) {
            anyhow::bail!("tipo «{t}» desconocido (válidos: {})", TIPOS.join(", "));
        }
    }
    let mut s = String::from("Recomendadas para este proyecto:\n\n");
    for (i, r) in recomendar(cat, perfil).iter().take(RECOMENDADAS).enumerate() {
        let p = r.patron;
        s += &format!("{}. {} ({}) — {}\n   por qué: {}\n", i + 1, p.nombre, p.id, p.resumen, r.razones.join("; "));
        if !p.evoluciona_a.is_empty() {
            s += &format!("   si crece: {}\n", p.evoluciona_a.join(", "));
        }
    }
    s += "\nAplicar: brainhud arquitecturas aplicar <id> <carpeta> (crea capas, reglas del guardián y ARQUITECTURA.md).\n";
    Ok(s)
}

pub fn aplicar_en(cat: &Catalogo, arquitectura: &str, carpeta: &str, base: &str) -> Result<String> {
    // Solo en una carpeta que ya existe: una ruta mal escrita no debe crear árboles en cualquier lado.
    if !Path::new(carpeta).is_dir() {
        anyhow::bail!("«{carpeta}» no es una carpeta que exista: créala primero (o revisa la ruta)");
    }
    let obra = ObraDisco::en(carpeta);
    let (p, hecho) = aplicar(cat, arquitectura, base, &obra).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(informe(&p, carpeta, &hecho))
}

fn informe(p: &Patron, carpeta: &str, h: &Aplicacion) -> String {
    let mut s = format!("Arquitectura «{}» aplicada en {carpeta}:\n", p.nombre);
    for c in &h.creadas {
        s += &format!("  + {c}/\n");
    }
    for a in &h.escritos {
        s += &format!("  + {a}\n");
    }
    for r in &h.respetados {
        s += &format!("  = {r} (ya existía; no se tocó)\n");
    }
    s += "El guardián ya conoce sus reglas: `brainhud arquitectura <proyecto>` revisa que se cumplan.\n";
    s
}

/// La herramienta MCP `arquitecturas`. El listado es compacto (una línea por arquitectura): la guía
/// completa solo sale cuando se pide con `ver`.
pub fn mcp(datos: &Path, a: &serde_json::Value) -> Result<String> {
    let texto = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_string);
    let entero = |k: &str| a.get(k).and_then(|v| v.as_u64());
    let si = |k: &str| a.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let falta = |k: &str| anyhow::anyhow!("falta `{k}`");
    let (cat, avisos) = catalogo(&RepertorioDisco::en(datos));
    let mut s = match texto("accion").as_deref().unwrap_or("listar") {
        "listar" => listar_breve(&cat),
        "ver" => ver(&cat, &texto("arquitectura").ok_or_else(|| falta("arquitectura"))?)?,
        "recomendar" => {
            let perfil = Perfil {
                tipo: texto("tipo"),
                equipo: entero("equipo").map_or(1, |n| u32::try_from(n).unwrap_or(u32::MAX)),
                crecimiento: entero("crecimiento").map_or(0, |n| n.min(5) as u8),
                dominio_complejo: si("dominio_complejo"),
                eventos: si("eventos"),
                extensible: si("extensible"),
            };
            recomendadas(&cat, &perfil)?
        }
        "aplicar" => aplicar_en(
            &cat,
            &texto("arquitectura").ok_or_else(|| falta("arquitectura"))?,
            &texto("carpeta").ok_or_else(|| falta("carpeta"))?,
            texto("base").as_deref().unwrap_or("src"),
        )?,
        otra => anyhow::bail!("acción «{otra}» desconocida: listar, ver, recomendar o aplicar"),
    };
    for a in avisos {
        s += &format!("⚠ ignorada: {a}\n");
    }
    Ok(s)
}

fn listar_breve(cat: &Catalogo) -> String {
    let mut s = String::from("id · complejidad/escalabilidad · tipos\n");
    for p in &cat.patrones {
        s += &format!("{} · {}/{} · {}\n", p.id, p.complejidad, p.escalabilidad, p.tipos.join(","));
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_mcp_lista_breve_recomienda_y_rechaza_lo_desconocido() {
        let datos = std::env::temp_dir().join(format!("brainhud-mcp-arq-{}", std::process::id()));
        let lista = mcp(&datos, &serde_json::json!({})).unwrap();
        assert!(lista.lines().count() >= 16 && lista.contains("hexagonal · 3/4"));
        let r = mcp(&datos, &serde_json::json!({"accion": "recomendar", "tipo": "juego", "equipo": 3, "crecimiento": 4})).unwrap();
        assert!(r.contains("1. Entidad-Componente-Sistema"), "{r}");
        assert!(mcp(&datos, &serde_json::json!({"accion": "ver"})).is_err());
        assert!(mcp(&datos, &serde_json::json!({"accion": "borrar"})).is_err());
        assert!(mcp(&datos, &serde_json::json!({"accion": "recomendar", "tipo": "marciano"})).is_err());
    }
}
