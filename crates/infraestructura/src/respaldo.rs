//! Respaldos en disco de lo irremplazable de `<datos>` (las reglas puras están en el dominio).
//!
//! Un respaldo es la carpeta `respaldo-AAAAMMDD-HHMMSS-<motivo>` con:
//! - las notas propias (`memory/`), la configuración, las claves remotas (solo huellas), la auditoría
//!   y la bandeja de propuestas;
//! - `aprendido.db`: las tablas de lo aprendido (lazos, toques, actividad, aportes) sacadas de la base;
//! - el índice completo (`brainhud.db`) solo si se pide: se regenera indexando.
//!
//! Se arma en una carpeta temporal y se renombra al final: uno a medias nunca cuenta como respaldo.
//! Restaurar usa solo lo que lista el manifiesto (con su SHA-256 comprobado otra vez al copiar), ensaya
//! la importación antes de tocar nada, respalda lo actual y, si un paso falla, deshace los anteriores.
//! Los enlaces simbólicos nunca se siguen: ni al respaldar ni al restaurar.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context};
use brainhud_dominio::respaldo::{self as regla, EntradaArchivo, Manifiesto, Motivo, Problema, RespaldoExistente, Rotacion};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

use crate::disco::escribir_atomico;

/// Archivos sueltos de `<datos>` que no se pueden volver a armar.
const SUELTOS: &[&str] = &["config.json", "rachas.json", "vigias.json", "figuras.json", "remoto/claves.json", "remoto/auditoria.jsonl"];
/// Carpetas de `<datos>` que no se pueden volver a armar.
const CARPETAS: &[&str] = &["memory", "remoto/bandeja", "figuras"];
/// Tablas de la base con lo aprendido (el resto es índice y se regenera). Nombres fijos: van a SQL.
const TABLAS_APRENDIDAS: &[&str] = &["lazos", "toques", "actividad", "aportes"];
/// La base de lo aprendido dentro del respaldo.
pub const APRENDIDO: &str = "aprendido.db";
const BASE: &str = "brainhud.db";
const ARMANDO: &str = ".armando-";
/// Cada cuánto toca el respaldo automático.
const CADA_AUTOMATICO: i64 = 20 * 3600;
const ESPERA_BASE: std::time::Duration = std::time::Duration::from_secs(8);

/// Dónde se guardan los respaldos si no se dice otra carpeta.
pub fn carpeta_por_defecto(datos: &Path) -> PathBuf {
    datos.join("respaldos")
}

/// Un respaldo ya hecho.
#[derive(Debug)]
pub struct Respaldo {
    pub carpeta: PathBuf,
    pub manifiesto: Manifiesto,
}

/// Arma un respaldo de `datos` dentro de `raiz`. `con_indice` suma la base completa.
pub fn crear(datos: &Path, raiz: &Path, motivo: Motivo, con_indice: bool, ahora: i64) -> anyhow::Result<Respaldo> {
    fs::create_dir_all(raiz).with_context(|| format!("no pude crear {}", raiz.display()))?;
    solo_para_mi(raiz);
    let nombre = nombre_libre(raiz, &regla::nombre(ahora, motivo));
    let temporal = raiz.join(format!("{ARMANDO}{nombre}"));
    if temporal.exists() {
        fs::remove_dir_all(&temporal).with_context(|| format!("no pude limpiar {}", temporal.display()))?;
    }
    match armar(datos, &temporal, motivo, con_indice, ahora) {
        Ok(manifiesto) => {
            let carpeta = raiz.join(&nombre);
            fs::rename(&temporal, &carpeta).with_context(|| format!("no pude cerrar el respaldo {}", carpeta.display()))?;
            Ok(Respaldo { carpeta, manifiesto })
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&temporal); // ya hay un error que contar; el temporal lo limpia `podar`
            Err(e)
        }
    }
}

/// En Unix, la carpeta de respaldos solo la lee su dueño (lleva notas y lo aprendido).
fn solo_para_mi(_carpeta: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(_carpeta, fs::Permissions::from_mode(0o700));
    }
}

fn nombre_libre(raiz: &Path, base: &str) -> String {
    (1..)
        .map(|i| if i == 1 { base.to_string() } else { format!("{base}-{i}") })
        .find(|n| !raiz.join(n).exists())
        .unwrap_or_else(|| base.to_string())
}

fn armar(datos: &Path, temporal: &Path, motivo: Motivo, con_indice: bool, ahora: i64) -> anyhow::Result<Manifiesto> {
    fs::create_dir_all(temporal)?;
    for rel in SUELTOS {
        let origen = datos.join(rel);
        if es_archivo_real(&origen) {
            copiar_archivo(&origen, &temporal.join(rel))?;
        }
    }
    for rel in CARPETAS {
        let origen = datos.join(rel);
        if es_carpeta_real(&origen) {
            copiar_carpeta(&origen, &temporal.join(rel))?;
        }
    }
    let mut conteos = BTreeMap::new();
    let base = datos.join(BASE);
    let esquema = if es_archivo_real(&base) { leer_esquema(&base)? } else { 0 };
    if es_archivo_real(&base) {
        conteos.extend(exportar_aprendido(&base, &temporal.join(APRENDIDO))?);
        if con_indice {
            let con = Connection::open(&base)?;
            con.busy_timeout(ESPERA_BASE)?;
            con.execute("VACUUM INTO ?1", params![temporal.join(BASE).to_string_lossy()])
                .context("no pude copiar el índice (VACUUM INTO)")?;
        }
    }
    conteos.insert("notas_memoria".into(), contar_notas(&temporal.join("memory")));
    let manifiesto = Manifiesto {
        formato: regla::FORMATO,
        version_brainhud: env!("CARGO_PKG_VERSION").into(),
        esquema,
        creado: ahora,
        motivo,
        con_indice,
        archivos: listar_archivos(temporal)?,
        conteos,
    };
    escribir_atomico(&temporal.join(regla::MANIFIESTO), serde_json::to_string_pretty(&manifiesto)?.as_bytes())?;
    Ok(manifiesto)
}

/// Archivo de verdad (no un enlace simbólico ni una unión).
fn es_archivo_real(ruta: &Path) -> bool {
    fs::symlink_metadata(ruta).is_ok_and(|m| m.file_type().is_file())
}

/// Carpeta de verdad (no un enlace simbólico ni una unión).
fn es_carpeta_real(ruta: &Path) -> bool {
    fs::symlink_metadata(ruta).is_ok_and(|m| m.file_type().is_dir())
}

fn copiar_archivo(origen: &Path, destino: &Path) -> io::Result<()> {
    if let Some(p) = destino.parent() {
        fs::create_dir_all(p)?;
    }
    fs::copy(origen, destino).map(|_| ())
}

/// Copia una carpeta sin seguir enlaces (así no entra nada de fuera ni hay bucles).
fn copiar_carpeta(origen: &Path, destino: &Path) -> io::Result<()> {
    fs::create_dir_all(destino)?;
    for e in fs::read_dir(origen)? {
        let e = e?;
        let tipo = e.file_type()?;
        let nombre = e.file_name();
        // Temporales de una escritura atómica a medias (`.x.123.tmp`): no son datos.
        if nombre.to_string_lossy().ends_with(".tmp") {
            continue;
        }
        if tipo.is_dir() {
            copiar_carpeta(&e.path(), &destino.join(&nombre))?;
        } else if tipo.is_file() {
            fs::copy(e.path(), destino.join(&nombre))?;
        }
    }
    Ok(())
}

fn contar_notas(memoria: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(memoria) else { return 0 };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => contar_notas(&e.path()),
            Ok(t) if t.is_file() => {
                let n = e.file_name().to_string_lossy().to_lowercase();
                u64::from(n.ends_with(".md") && n != "memory.md")
            }
            _ => 0,
        })
        .sum()
}

fn leer_esquema(base: &Path) -> anyhow::Result<i64> {
    let con = Connection::open(base)?;
    con.busy_timeout(ESPERA_BASE)?;
    let hay_meta = con
        .query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name='meta'", [], |_| Ok(()))
        .optional()?
        .is_some();
    if !hay_meta {
        return Ok(0);
    }
    let valor: Option<String> = con.query_row("SELECT valor FROM meta WHERE clave='esquema'", [], |r| r.get(0)).optional()?;
    Ok(valor.and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// Copia las tablas de lo aprendido de `base` a una base nueva en `destino`, en una sola lectura
/// coherente. Devuelve filas por tabla.
fn exportar_aprendido(base: &Path, destino: &Path) -> anyhow::Result<Vec<(String, u64)>> {
    let con = Connection::open(destino)?;
    con.busy_timeout(ESPERA_BASE)?;
    con.execute("ATTACH DATABASE ?1 AS o", params![base.to_string_lossy()])?;
    con.execute_batch("BEGIN")?;
    let mut filas = Vec::new();
    for tabla in TABLAS_APRENDIDAS {
        let sql: Option<String> = con
            .query_row("SELECT sql FROM o.sqlite_master WHERE type='table' AND name=?1", params![tabla], |r| r.get(0))
            .optional()?;
        let Some(sql) = sql else { continue };
        con.execute_batch(&sql)?;
        let n = con.execute(&format!("INSERT INTO main.{tabla} SELECT * FROM o.{tabla}"), [])?;
        filas.push((tabla.to_string(), n as u64));
    }
    con.execute_batch("COMMIT")?;
    con.execute("DETACH DATABASE o", [])?;
    Ok(filas)
}

fn listar_archivos(raiz: &Path) -> io::Result<Vec<EntradaArchivo>> {
    let mut out = Vec::new();
    recorrer(raiz, raiz, &mut out)?;
    out.retain(|e| e.ruta != regla::MANIFIESTO);
    out.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    Ok(out)
}

fn recorrer(raiz: &Path, dir: &Path, out: &mut Vec<EntradaArchivo>) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let tipo = e.file_type()?;
        let p = e.path();
        if tipo.is_dir() {
            recorrer(raiz, &p, out)?;
        } else if tipo.is_file() {
            let ruta = p.strip_prefix(raiz).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            let (bytes, sha256) = huella_archivo(&p)?;
            out.push(EntradaArchivo { ruta, bytes, sha256 });
        }
    }
    Ok(())
}

fn huella_archivo(ruta: &Path) -> io::Result<(u64, String)> {
    let mut f = fs::File::open(ruta)?;
    let mut h = Sha256::new();
    let bytes = io::copy(&mut f, &mut h)?;
    Ok((bytes, hex(&h.finalize())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn leer_manifiesto(carpeta: &Path) -> anyhow::Result<Manifiesto> {
    let ruta = carpeta.join(regla::MANIFIESTO);
    let texto = fs::read_to_string(&ruta).with_context(|| format!("no hay {} en {}", regla::MANIFIESTO, carpeta.display()))?;
    serde_json::from_str(&texto).with_context(|| format!("{} ilegible", ruta.display()))
}

/// Resultado de comprobar un respaldo.
#[derive(Debug)]
pub struct Informe {
    pub manifiesto: Manifiesto,
    pub problemas: Vec<Problema>,
}

/// Comprueba tamaño y SHA-256 de cada archivo y la integridad de las bases SQLite del respaldo.
/// Un archivo que llegue por un enlace simbólico cuenta como que falta.
pub fn verificar(carpeta: &Path) -> anyhow::Result<Informe> {
    let manifiesto = leer_manifiesto(carpeta)?;
    let mut hallados = BTreeMap::new();
    for e in manifiesto.archivos.iter().filter(|e| regla::ruta_segura(&e.ruta)) {
        if sin_enlaces(carpeta, &e.ruta) {
            hallados.insert(e.ruta.clone(), huella_archivo(&carpeta.join(&e.ruta))?);
        }
    }
    let mut problemas = regla::comprobar(&manifiesto, &hallados);
    if problemas.is_empty() {
        for e in manifiesto.archivos.iter().filter(|e| e.ruta.ends_with(".db")) {
            if !base_sana(&carpeta.join(&e.ruta)) {
                problemas.push(Problema::BaseDanada(e.ruta.clone()));
            }
        }
    }
    Ok(Informe { manifiesto, problemas })
}

/// La ruta relativa existe como archivo y ningún tramo es un enlace simbólico o una unión.
fn sin_enlaces(carpeta: &Path, ruta: &str) -> bool {
    let partes: Vec<&str> = ruta.split('/').collect();
    let mut actual = carpeta.to_path_buf();
    for (i, parte) in partes.iter().enumerate() {
        actual.push(parte);
        let Ok(m) = fs::symlink_metadata(&actual) else { return false };
        let ultimo = i + 1 == partes.len();
        if (ultimo && !m.file_type().is_file()) || (!ultimo && !m.file_type().is_dir()) {
            return false;
        }
    }
    true
}

fn base_sana(ruta: &Path) -> bool {
    Connection::open_with_flags(ruta, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|c| c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)))
        .is_ok_and(|r| r == "ok")
}

/// Lo que hizo una restauración.
#[derive(Debug)]
pub struct Restaurado {
    /// El respaldo de cómo estaba todo justo antes (para deshacer).
    pub previo: Respaldo,
    pub archivos: usize,
    pub filas: Vec<(String, u64)>,
}

/// Una carpeta armada al lado de su destino, lista para cambiarse por renombre.
struct Cambio {
    destino: PathBuf,
    nueva: PathBuf,
    vieja: PathBuf,
}

/// Restaura un respaldo sano sobre `datos`. Si el respaldo no está sano o lo aprendido no encaja en la
/// base actual, no toca nada. Antes de cambiar algo respalda lo actual. El índice no se restaura:
/// se regenera con `brainhud indexar`.
pub fn restaurar(carpeta: &Path, datos: &Path, ahora: i64) -> anyhow::Result<Restaurado> {
    let informe = verificar(carpeta)?;
    if !informe.problemas.is_empty() {
        let lista: Vec<String> = informe.problemas.iter().map(|p| format!("  - {p}")).collect();
        bail!("el respaldo no está sano; no se tocó nada:\n{}", lista.join("\n"));
    }
    let m = &informe.manifiesto;
    let base = datos.join(BASE);
    let aprendido = m.archivos.iter().any(|e| e.ruta == APRENDIDO).then(|| carpeta.join(APRENDIDO));
    // Ensayo: la importación se hace y se deshace, para saber que encaja antes de tocar archivos.
    if let Some(a) = &aprendido {
        importar_aprendido(a, &base, false).context("lo aprendido del respaldo no encaja en la base actual; no se tocó nada")?;
    }
    let marca = format!("{ahora}-{}", std::process::id());
    let sueltos = leer_sueltos(carpeta, m)?;
    let cambios = armar_cambios(carpeta, datos, m, &marca)?;

    let previo = crear(datos, &carpeta_por_defecto(datos), Motivo::AntesDeRestaurar, false, ahora)?;
    let deshacer = format!(
        "lo de antes quedó en {}; para volver: `brainhud respaldo restaurar {}`",
        previo.carpeta.display(),
        previo.carpeta.display()
    );
    let hechos = aplicar_cambios(&cambios).with_context(|| deshacer.clone())?;
    let mut archivos: usize = hechos.iter().map(|c| contar_archivos(&c.destino)).sum();
    for (rel, bytes) in &sueltos {
        escribir_atomico(&datos.join(rel), bytes).with_context(|| format!("no pude escribir {rel}; {deshacer}"))?;
        archivos += 1;
    }
    let filas = match &aprendido {
        Some(a) => importar_aprendido(a, &base, true).with_context(|| format!("no pude poner lo aprendido; {deshacer}"))?,
        None => Vec::new(),
    };
    for c in hechos {
        if c.vieja.exists() {
            let _ = fs::remove_dir_all(&c.vieja); // lo de antes ya está en `previo`; si queda, solo ocupa sitio
        }
    }
    Ok(Restaurado { previo, archivos, filas })
}

/// Lee los archivos sueltos del respaldo comprobando otra vez su SHA-256 (lo que se escribe es lo verificado).
fn leer_sueltos(carpeta: &Path, m: &Manifiesto) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    m.archivos
        .iter()
        .filter(|e| SUELTOS.contains(&e.ruta.as_str()))
        .map(|e| Ok((e.ruta.clone(), leer_comprobado(carpeta, e)?)))
        .collect()
}

fn leer_comprobado(carpeta: &Path, e: &EntradaArchivo) -> anyhow::Result<Vec<u8>> {
    if !sin_enlaces(carpeta, &e.ruta) {
        bail!("{} llega por un enlace simbólico; no se restaura", e.ruta);
    }
    let bytes = fs::read(carpeta.join(&e.ruta))?;
    if !hex(&Sha256::digest(&bytes)).eq_ignore_ascii_case(&e.sha256) {
        bail!("{} cambió después de verificarlo; no se tocó nada", e.ruta);
    }
    Ok(bytes)
}

/// Arma al lado de cada carpeta de datos su versión restaurada, solo con lo que lista el manifiesto.
fn armar_cambios(carpeta: &Path, datos: &Path, m: &Manifiesto, marca: &str) -> anyhow::Result<Vec<Cambio>> {
    let mut cambios: Vec<Cambio> = Vec::new();
    for rel in CARPETAS {
        let prefijo = format!("{rel}/");
        let entradas: Vec<&EntradaArchivo> = m.archivos.iter().filter(|e| e.ruta.starts_with(&prefijo)).collect();
        if entradas.is_empty() {
            continue;
        }
        let destino = datos.join(rel);
        let nombre = destino.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let cambio = Cambio {
            nueva: destino.with_file_name(format!(".{nombre}.restaurando-{marca}")),
            vieja: destino.with_file_name(format!(".{nombre}.anterior-{marca}")),
            destino,
        };
        let armado = entradas.iter().try_for_each(|e| -> anyhow::Result<()> {
            let bytes = leer_comprobado(carpeta, e)?;
            let dentro = cambio.nueva.join(&e.ruta[prefijo.len()..]);
            if let Some(p) = dentro.parent() {
                fs::create_dir_all(p)?;
            }
            fs::write(&dentro, bytes)?;
            Ok(())
        });
        if let Err(e) = armado {
            let _ = fs::remove_dir_all(&cambio.nueva);
            for c in &cambios {
                let _ = fs::remove_dir_all(&c.nueva);
            }
            return Err(e);
        }
        cambios.push(cambio);
    }
    Ok(cambios)
}

/// Cambia cada carpeta por su versión armada. Si una falla, deshace las anteriores.
fn aplicar_cambios(cambios: &[Cambio]) -> anyhow::Result<&[Cambio]> {
    for (i, c) in cambios.iter().enumerate() {
        if let Err(e) = cambiar(c) {
            let avisos: Vec<String> = cambios[..i].iter().rev().filter_map(|hecho| revertir(hecho).err()).map(|e| format!("{e:#}")).collect();
            for pendiente in &cambios[i..] {
                let _ = fs::remove_dir_all(&pendiente.nueva);
            }
            if avisos.is_empty() {
                return Err(e.context("se deshicieron los cambios de carpetas"));
            }
            return Err(e.context(format!("y no pude deshacer todo: {}", avisos.join("; "))));
        }
    }
    Ok(cambios)
}

fn cambiar(c: &Cambio) -> anyhow::Result<()> {
    let habia = c.destino.exists();
    if habia {
        fs::rename(&c.destino, &c.vieja).with_context(|| format!("no pude apartar {} (¿abierta en otro programa?)", c.destino.display()))?;
    }
    if let Err(e) = fs::rename(&c.nueva, &c.destino) {
        if habia {
            if let Err(e2) = fs::rename(&c.vieja, &c.destino) {
                bail!("no pude poner la copia en {} ({e}) ni devolver la original, que quedó en {} ({e2})", c.destino.display(), c.vieja.display());
            }
        }
        return Err(e).with_context(|| format!("no pude poner la copia en {}", c.destino.display()));
    }
    Ok(())
}

fn revertir(c: &Cambio) -> anyhow::Result<()> {
    fs::remove_dir_all(&c.destino).with_context(|| format!("no pude quitar la copia de {}", c.destino.display()))?;
    if c.vieja.exists() {
        fs::rename(&c.vieja, &c.destino)
            .with_context(|| format!("la original de {} quedó en {}", c.destino.display(), c.vieja.display()))?;
    }
    Ok(())
}

fn contar_archivos(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| match e.file_type() {
                    Ok(t) if t.is_dir() => contar_archivos(&e.path()),
                    Ok(t) if t.is_file() => 1,
                    _ => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

/// Columnas de una tabla en un esquema (`main` o el adjunto), en orden.
fn columnas(con: &Connection, esquema: &str, tabla: &str) -> anyhow::Result<Vec<String>> {
    let mut st = con.prepare(&format!("PRAGMA {esquema}.table_info({tabla})"))?;
    let filas = st.query_map([], |r| r.get::<_, String>(1))?;
    Ok(filas.collect::<Result<_, _>>()?)
}

/// Pone en la base viva las tablas de lo aprendido del respaldo, en una sola transacción, nombrando
/// las columnas que ambos lados tienen (un respaldo de antes de una migración sigue sirviendo).
/// Con `aplicar = false` lo hace y lo deshace: un ensayo.
fn importar_aprendido(aprendido: &Path, base: &Path, aplicar: bool) -> anyhow::Result<Vec<(String, u64)>> {
    // Abrir con el almacén deja el esquema al día (crea las tablas si la base es nueva).
    drop(crate::sqlite::AlmacenSqlite::abrir(base).map_err(|e| anyhow::anyhow!("{e}"))?);
    let mut con = Connection::open(base)?;
    con.busy_timeout(ESPERA_BASE)?;
    con.execute("ATTACH DATABASE ?1 AS r", params![aprendido.to_string_lossy()])?;
    let tx = con.transaction()?;
    let mut filas = Vec::new();
    for tabla in TABLAS_APRENDIDAS {
        let del_respaldo = columnas(&tx, "r", tabla)?;
        if del_respaldo.is_empty() {
            continue;
        }
        let comunes: Vec<String> = columnas(&tx, "main", tabla)?.into_iter().filter(|c| del_respaldo.contains(c)).collect();
        if comunes.is_empty() {
            bail!("la tabla {tabla} del respaldo no comparte columnas con la actual");
        }
        let lista = comunes.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", ");
        tx.execute(&format!("DELETE FROM main.{tabla}"), [])?;
        let n = tx.execute(&format!("INSERT INTO main.{tabla} ({lista}) SELECT {lista} FROM r.{tabla}"), [])?;
        filas.push((tabla.to_string(), n as u64));
    }
    if aplicar {
        tx.commit()?;
    } else {
        tx.rollback()?;
    }
    con.execute("DETACH DATABASE r", [])?;
    Ok(filas)
}

/// Respaldos sanos de leer en `raiz`, del más nuevo al más viejo.
pub fn listar(raiz: &Path) -> Vec<Respaldo> {
    let Ok(rd) = fs::read_dir(raiz) else { return Vec::new() };
    let mut out: Vec<Respaldo> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name().to_string_lossy().starts_with(regla::PREFIJO))
        .filter_map(|e| leer_manifiesto(&e.path()).ok().map(|manifiesto| Respaldo { carpeta: e.path(), manifiesto }))
        .collect();
    out.sort_by(|a, b| b.manifiesto.creado.cmp(&a.manifiesto.creado).then_with(|| b.carpeta.cmp(&a.carpeta)));
    out
}

/// Borra los respaldos que sobran según la rotación (y temporales de uno a medias). Devuelve los borrados.
pub fn podar(raiz: &Path, rotacion: Rotacion, ahora: i64) -> anyhow::Result<Vec<String>> {
    if let Ok(rd) = fs::read_dir(raiz) {
        for e in rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(ARMANDO)) {
            fs::remove_dir_all(e.path()).with_context(|| format!("no pude limpiar {}", e.path().display()))?;
        }
    }
    let existentes: Vec<RespaldoExistente> = listar(raiz)
        .into_iter()
        .filter_map(|r| {
            let nombre = r.carpeta.file_name()?.to_string_lossy().into_owned();
            Some(RespaldoExistente { nombre, creado: r.manifiesto.creado, motivo: r.manifiesto.motivo })
        })
        .collect();
    let podar = regla::a_podar(&existentes, rotacion, ahora);
    for n in &podar {
        fs::remove_dir_all(raiz.join(n)).with_context(|| format!("no pude borrar {n}"))?;
    }
    Ok(podar)
}

/// El respaldo automático: si el último automático tiene más de ~un día, hace otro y poda.
pub fn automatico_si_toca(datos: &Path, ahora: i64) -> anyhow::Result<Option<Respaldo>> {
    let raiz = carpeta_por_defecto(datos);
    let reciente = listar(&raiz)
        .iter()
        .any(|r| r.manifiesto.motivo == Motivo::Automatico && ahora - r.manifiesto.creado < CADA_AUTOMATICO);
    if reciente {
        return Ok(None);
    }
    let hecho = crear(datos, &raiz, Motivo::Automatico, false, ahora)?;
    podar(&raiz, Rotacion::default(), ahora)?;
    Ok(Some(hecho))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Una carpeta de datos con notas, configuración, claves y una base con lo aprendido y algo de índice.
    fn datos_de_prueba(dir: &Path) {
        fs::create_dir_all(dir.join("memory/proyectos")).unwrap();
        fs::write(dir.join("memory/MEMORY.md"), "# índice\n").unwrap();
        fs::write(dir.join("memory/decision.md"), "usar Rust").unwrap();
        fs::write(dir.join("memory/proyectos/gym.md"), "nota del gym").unwrap();
        fs::write(dir.join("config.json"), r#"{"raices_proyectos":["/codigo"]}"#).unwrap();
        fs::create_dir_all(dir.join("remoto")).unwrap();
        fs::write(dir.join("remoto/claves.json"), r#"[{"nombre":"muse","huella":"ab"}]"#).unwrap();
        drop(crate::sqlite::AlmacenSqlite::abrir(&dir.join(BASE)).unwrap());
        let con = Connection::open(dir.join(BASE)).unwrap();
        con.execute("INSERT INTO lazos(a, b, peso, cuando) VALUES ('x.md', 'y.md', 2.5, 10)", []).unwrap();
        con.execute("INSERT INTO toques(sesion, ruta, accion, cuando) VALUES ('s', 'x.md', 'leer', 10)", []).unwrap();
    }

    fn filas(base: &Path, tabla: &str) -> i64 {
        Connection::open(base).unwrap().query_row(&format!("SELECT COUNT(*) FROM {tabla}"), [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn crea_un_respaldo_sano_sin_el_indice() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);

        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, false, 1_797_130_207).unwrap();

        assert!(r.carpeta.ends_with("respaldo-20261213-025007-manual"));
        let rutas: Vec<&str> = r.manifiesto.archivos.iter().map(|e| e.ruta.as_str()).collect();
        assert!(rutas.contains(&"memory/proyectos/gym.md") && rutas.contains(&"remoto/claves.json") && rutas.contains(&APRENDIDO));
        assert!(!rutas.contains(&BASE), "el índice no va salvo que se pida");
        assert_eq!(r.manifiesto.esquema, 5);
        assert_eq!(r.manifiesto.conteos.get("notas_memoria"), Some(&2));
        assert_eq!(r.manifiesto.conteos.get("lazos"), Some(&1));
        assert!(verificar(&r.carpeta).unwrap().problemas.is_empty());
        assert!(fs::read_dir(tmp.path().join("resp")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(ARMANDO)));
    }

    #[test]
    fn verificar_detecta_un_archivo_tocado_y_restaurar_se_niega() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, false, 100).unwrap();
        fs::write(r.carpeta.join("memory/decision.md"), "usar Go").unwrap();

        let informe = verificar(&r.carpeta).unwrap();
        assert!(matches!(informe.problemas.as_slice(), [Problema::TamanoDistinto { .. }] | [Problema::HashDistinto(_)]), "{:?}", informe.problemas);

        fs::write(datos.join("memory/decision.md"), "lo de hoy").unwrap();
        assert!(restaurar(&r.carpeta, &datos, 200).is_err());
        assert_eq!(fs::read_to_string(datos.join("memory/decision.md")).unwrap(), "lo de hoy", "no se tocó nada");
    }

    #[test]
    fn crear_borrar_restaurar_y_consultar() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, false, 100).unwrap();

        // Se pierde la memoria y lo aprendido.
        fs::remove_dir_all(datos.join("memory")).unwrap();
        fs::write(datos.join("config.json"), "{}").unwrap();
        Connection::open(datos.join(BASE)).unwrap().execute_batch("DELETE FROM lazos; DELETE FROM toques;").unwrap();

        let hecho = restaurar(&r.carpeta, &datos, 200).unwrap();

        assert_eq!(fs::read_to_string(datos.join("memory/proyectos/gym.md")).unwrap(), "nota del gym");
        assert!(fs::read_to_string(datos.join("config.json")).unwrap().contains("/codigo"));
        assert_eq!(filas(&datos.join(BASE), "lazos"), 1);
        assert_eq!(filas(&datos.join(BASE), "toques"), 1);
        assert!(hecho.filas.contains(&("lazos".to_string(), 1)));
        // Lo de antes de restaurar quedó respaldado (para deshacer).
        assert_eq!(hecho.previo.manifiesto.motivo, Motivo::AntesDeRestaurar);
        assert!(verificar(&hecho.previo.carpeta).unwrap().problemas.is_empty());
        // Sin restos de carpetas a medio cambiar.
        assert!(fs::read_dir(&datos).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains(".anterior-")));
        // Y la base restaurada se puede consultar con el almacén.
        let a = crate::sqlite::AlmacenSqlite::abrir(&datos.join(BASE)).unwrap();
        assert!(a.estadisticas().is_ok());
    }

    #[test]
    fn un_manifiesto_con_ruta_que_escapa_no_se_restaura() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, false, 100).unwrap();
        let mut m = r.manifiesto.clone();
        m.archivos.push(EntradaArchivo { ruta: "../fuera.txt".into(), bytes: 1, sha256: "00".into() });
        fs::write(r.carpeta.join(regla::MANIFIESTO), serde_json::to_string(&m).unwrap()).unwrap();

        let err = restaurar(&r.carpeta, &datos, 200).unwrap_err().to_string();

        assert!(err.contains("ruta insegura"), "{err}");
        assert!(!tmp.path().join("fuera.txt").exists());
    }

    #[test]
    fn lo_que_no_esta_en_el_manifiesto_no_se_restaura() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, false, 100).unwrap();
        fs::write(r.carpeta.join("memory/colada.md"), "metida después").unwrap();

        restaurar(&r.carpeta, &datos, 200).unwrap();

        assert!(datos.join("memory/decision.md").exists());
        assert!(!datos.join("memory/colada.md").exists(), "solo entra lo verificado");
    }

    #[test]
    fn un_respaldo_de_antes_de_una_columna_nueva_se_sigue_restaurando() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, false, 100).unwrap();
        // Una migración posterior suma una columna con valor por defecto.
        Connection::open(datos.join(BASE)).unwrap().execute_batch("ALTER TABLE lazos ADD COLUMN nueva TEXT DEFAULT 'x'; DELETE FROM lazos;").unwrap();

        restaurar(&r.carpeta, &datos, 200).unwrap();

        assert_eq!(filas(&datos.join(BASE), "lazos"), 1);
    }

    #[test]
    fn si_lo_aprendido_no_encaja_no_se_toca_nada() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, false, 100).unwrap();
        // Una tabla rehecha con una columna obligatoria que el respaldo no trae: no puede encajar.
        Connection::open(datos.join(BASE)).unwrap().execute_batch("DROP TABLE lazos; CREATE TABLE lazos(a TEXT, obligatoria TEXT NOT NULL);").unwrap();
        fs::write(datos.join("memory/decision.md"), "lo de hoy").unwrap();

        let err = restaurar(&r.carpeta, &datos, 200).unwrap_err();

        assert!(format!("{err:#}").contains("no se tocó nada"), "{err:#}");
        assert_eq!(fs::read_to_string(datos.join("memory/decision.md")).unwrap(), "lo de hoy");
        assert!(!carpeta_por_defecto(&datos).exists(), "ni siquiera hizo el respaldo previo");
    }

    #[cfg(unix)]
    #[test]
    fn los_enlaces_simbolicos_no_se_siguen() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        fs::create_dir_all(tmp.path().join("fuera")).unwrap();
        fs::write(tmp.path().join("fuera/secreto.txt"), "no debe entrar").unwrap();
        std::os::unix::fs::symlink(tmp.path().join("fuera"), datos.join("memory/enlace")).unwrap();

        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, false, 100).unwrap();

        assert!(r.manifiesto.archivos.iter().all(|e| !e.ruta.contains("secreto")));
    }

    #[test]
    fn con_indice_suma_la_base_completa_y_sana() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        let r = crear(&datos, &tmp.path().join("resp"), Motivo::Manual, true, 100).unwrap();
        assert!(r.manifiesto.archivos.iter().any(|e| e.ruta == BASE));
        assert!(verificar(&r.carpeta).unwrap().problemas.is_empty());
    }

    #[test]
    fn el_automatico_es_uno_por_dia_y_poda() {
        let tmp = tempfile::tempdir().unwrap();
        let datos = tmp.path().join("datos");
        datos_de_prueba(&datos);
        let dia = 86_400;
        assert!(automatico_si_toca(&datos, 1000 * dia).unwrap().is_some());
        assert!(automatico_si_toca(&datos, 1000 * dia + 3600).unwrap().is_none(), "una hora después no toca");
        for i in 1..=20 {
            automatico_si_toca(&datos, (1000 + i) * dia).unwrap();
        }
        let quedan = listar(&carpeta_por_defecto(&datos)).len();
        assert!(quedan <= 11, "rotación 7 diarios + 4 semanales, quedan {quedan}");
    }
}
