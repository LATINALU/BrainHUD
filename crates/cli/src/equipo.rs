//! `brainhud equipo`: trabajar entre PCs por la bóveda de contexto gastando lo mínimo.
//!
//! - `brainhud equipo`: qué está haciendo cada PC, leído del clon local (sin red ni tokens).
//!   Con `--al-dia` trae antes la bóveda.
//! - `brainhud equipo conjunto [--horas N]`: sincroniza seguido y le cuenta al agente, al empezar
//!   cada sesión, qué hacen las otras PCs. Se apaga solo.
//! - `brainhud equipo solo`: lo apaga ya.
//!
//! Las reglas (cuándo sincronizar, cuándo reescribir la ficha) están en [`brainhud_dominio::equipo`].

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use anyhow::{bail, Context, Result};
use brainhud_aplicacion::proyecto_de_carpeta;
use brainhud_dominio::aprendizaje::Accion;
use brainhud_dominio::equipo::{
    nombre_de_archivo, toca_escribir_ficha, toca_sincronizar, FichaPc, CADA_SOLO_S, VENTANA_ACTIVIDAD_S,
};
use brainhud_dominio::puertos::{RepositorioAprendizaje, RepositorioProyectos};

use crate::app::App;
use crate::contexto::{al_dia, archivos, bases, escribir, validar_repo, Cerrojo};

/// Carpeta de la bóveda con una ficha por PC.
pub const CARPETA: &str = "equipo";
/// Dentro de los datos: la última sincronización buena de esta PC (segundos Unix).
const SINCRO: &str = "contexto_sincro.txt";
/// En el inicio de sesión solo se cuentan las fichas de menos de un día.
const FICHA_RECIENTE_S: i64 = 86_400;

/// El nombre de esta PC.
fn nombre_pc() -> String {
    ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|v| std::env::var(v).ok().filter(|s| !s.trim().is_empty())).unwrap_or_else(|| "pc".into())
}

fn ultima_sincro(datos: &Path) -> Option<i64> {
    fs::read_to_string(datos.join(SINCRO)).ok()?.trim().parse().ok()
}

/// Anota que esta PC acaba de quedar igual a la bóveda.
pub fn anotar_sincro(app: &App) {
    let _ = brainhud_infraestructura::disco::escribir_atomico(&app.datos.join(SINCRO), app.ahora().to_string().as_bytes());
}

/// Lo más nuevo de lo que viajaría en la bóveda (solo fechas: no lee el contenido).
fn ultimo_cambio_local(app: &App) -> i64 {
    bases(app)
        .iter()
        .flat_map(|(_, base)| archivos(base))
        .filter_map(|(_, p)| fs::metadata(p).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .max()
        .unwrap_or(0)
}

/// Para el hook de fin de respuesta: si toca sincronizar la bóveda ahora. En modo solo, dentro del
/// lapso mínimo ni siquiera mira las fechas de la memoria.
pub fn toca_sincronizar_ahora(app: &App) -> bool {
    let ahora = app.ahora();
    let ultima = ultima_sincro(&app.datos);
    let conjunto = app.config.contexto.en_conjunto(ahora);
    if !conjunto && ultima.is_some_and(|u| ahora - u < CADA_SOLO_S) {
        return false;
    }
    let cambio = if conjunto { 0 } else { ultimo_cambio_local(app) };
    toca_sincronizar(ahora, ultima, cambio, conjunto)
}

/// La ficha de esta PC: el proyecto donde más se editó en las últimas 2 h, su rama y cuántos archivos.
fn ficha_actual(app: &App) -> FichaPc {
    let ahora = app.ahora();
    let lista = app.almacen.proyectos().unwrap_or_default();
    let mut por: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (_, t) in app.almacen.toques_recientes(0, ahora - VENTANA_ACTIVIDAD_S, 4000).unwrap_or_default() {
        if !matches!(t.accion, Accion::Editar | Accion::Crear) {
            continue;
        }
        if let Some(p) = proyecto_de_carpeta(&lista, Some(&t.ruta)) {
            por.entry(p).or_default().insert(t.ruta);
        }
    }
    let top = por.into_iter().max_by(|a, b| a.1.len().cmp(&b.1.len()).then(b.0.cmp(&a.0)));
    let rama = top.as_ref().and_then(|(p, _)| {
        let r = lista.iter().find(|r| &r.proyecto.id == p)?;
        brainhud_infraestructura::git::estado(Path::new(&r.proyecto.raiz)).map(|g| g.rama).filter(|r| !r.is_empty())
    });
    FichaPc {
        pc: nombre_pc(),
        cuando: ahora,
        archivos: top.as_ref().map_or(0, |t| t.1.len()),
        proyecto: top.map(|t| t.0),
        rama,
        conjunto: app.config.contexto.en_conjunto(ahora),
    }
}

/// Deja (o renueva) la ficha de esta PC en el clon de la bóveda, solo si cambió o envejeció.
pub fn dejar_ficha(app: &App, clon: &Path) -> Result<()> {
    let nueva = ficha_actual(app);
    let rel = format!("{CARPETA}/{}.json", nombre_de_archivo(&nueva.pc));
    let vieja: Option<FichaPc> = fs::read_to_string(clon.join(&rel)).ok().and_then(|t| serde_json::from_str(&t).ok());
    if toca_escribir_ficha(&nueva, vieja.as_ref()) {
        escribir(clon, &rel, &serde_json::to_string_pretty(&nueva).context("armar la ficha de la PC")?)?;
    }
    Ok(())
}

/// Las fichas que hay en el clon local, de la más nueva a la más vieja.
fn fichas(app: &App) -> Vec<FichaPc> {
    let carpeta = app.datos.join(crate::contexto::CLON).join(CARPETA);
    let mut v: Vec<FichaPc> = archivos(&carpeta)
        .into_iter()
        .filter_map(|(_, p)| serde_json::from_str(&fs::read_to_string(p).ok()?).ok())
        .collect();
    v.sort_by_key(|f| std::cmp::Reverse(f.cuando));
    v
}

/// `brainhud equipo [--al-dia]`.
pub fn ver(app: &App, traer: bool) -> Result<String> {
    let Some(repo) = app.config.contexto.repo.clone() else {
        bail!("no hay bóveda de contexto: créala con `brainhud contexto crear <dueño/nombre>`");
    };
    if traer {
        validar_repo(&repo)?;
        let Some(_cerrojo) = Cerrojo::tomar(&app.datos)? else {
            bail!("la bóveda se está usando en otro proceso; prueba en un momento");
        };
        al_dia(app, &repo)?;
    }
    let ahora = app.ahora();
    let propia = nombre_de_archivo(&nombre_pc());
    let mut t = modo(app, ahora);
    let v = fichas(app);
    if v.is_empty() {
        t.push_str("\nNinguna PC dejó su ficha todavía: se deja al sincronizar la bóveda.");
    }
    for f in &v {
        t.push_str(&format!("\n- {}", f.linea(ahora, nombre_de_archivo(&f.pc) == propia)));
    }
    if !traer {
        t.push_str("\n(leído de la copia local; `brainhud equipo --al-dia` la trae antes)");
    }
    Ok(t)
}

fn modo(app: &App, ahora: i64) -> String {
    match app.config.contexto.conjunto_hasta.filter(|h| ahora < *h) {
        Some(h) => format!("Modo: en conjunto ({} min más; `brainhud equipo solo` lo apaga).", (h - ahora + 59) / 60),
        None => "Modo: solo (la bóveda se sincroniza únicamente cuando cambia la memoria de esta PC).".into(),
    }
}

/// `brainhud equipo conjunto|solo`. `horas` None = apagar.
pub fn poner(app: &mut App, horas: Option<i64>) -> Result<String> {
    if app.config.contexto.repo.is_none() {
        bail!("no hay bóveda de contexto: créala con `brainhud contexto crear <dueño/nombre>`");
    }
    let ahora = app.ahora();
    app.config.contexto.conjunto_hasta = horas.map(|h| ahora + h.clamp(1, 24) * 3600);
    app.config.guardar(&app.datos).context("guardar la config")?;
    if horas.is_some() {
        // Que las demás PCs vean ya que esta trabaja en conjunto.
        app.subir_contexto_en_fondo();
    }
    Ok(modo(app, ahora))
}

/// Para el inicio de sesión, solo en modo conjunto: una línea con lo que hacen las otras PCs.
pub fn para_el_agente(app: &App) -> Option<String> {
    let ahora = app.ahora();
    if !app.config.contexto.en_conjunto(ahora) {
        return None;
    }
    let propia = nombre_de_archivo(&nombre_pc());
    let otras: Vec<String> = fichas(app)
        .iter()
        .filter(|f| nombre_de_archivo(&f.pc) != propia && ahora - f.cuando < FICHA_RECIENTE_S)
        .map(|f| f.linea(ahora, false))
        .collect();
    let lista = if otras.is_empty() { "ninguna otra PC dejó ficha en el último día".to_string() } else { otras.join("; ") };
    Some(format!(
        "Trabajo en conjunto entre PCs (BrainHUD): {lista}. Si vas a tocar lo mismo, revisa antes sus cambios; `brainhud equipo --al-dia` lo trae al momento."
    ))
}
