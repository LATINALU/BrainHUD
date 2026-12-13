//! Almacén en SQLite con FTS5. El texto se guarda ya normalizado por el dominio
//! (raíces separadas por espacio), así que FTS5 solo parte por espacios y
//! calcula BM25.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use brainhud_aplicacion::indexar::Lotes;
use brainhud_dominio::actividad::{Actividad, TipoActividad};
use brainhud_dominio::aprendizaje::{self, Accion, Lazo, Toque};
use brainhud_dominio::busqueda::Candidato;
use brainhud_dominio::habilidad::Habilidad;
use brainhud_dominio::nota::{Nota, TipoNota};
use brainhud_dominio::proyecto::{Proyecto, ResumenProyecto};
use brainhud_dominio::puertos::{
    FiltroCodigo, RepositorioAprendizaje, RepositorioCodigo, RepositorioHabilidades, RepositorioNotas,
    RepositorioProyectos,
};
use brainhud_dominio::simbolo::{ArchivoCodigo, Lenguaje, Simbolo, SimboloUbicado, TipoSimbolo};
use brainhud_dominio::texto::{indexable, ConsultaExpandida};
use brainhud_dominio::{ErrorDominio, Resultado};

/// 5: los usos se extraen del árbol, sin comentarios ni textos (hay que volver a leer los archivos).
const VERSION_ESQUEMA: i64 = 5;

/// Huella (FNV-1a) del texto del esquema: si cambia, la próxima apertura lo vuelve a aplicar.
fn huella_esquema() -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in ESQUEMA.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

const ESQUEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta(clave TEXT PRIMARY KEY, valor TEXT);

CREATE TABLE IF NOT EXISTS notas(
    id INTEGER PRIMARY KEY,
    ruta TEXT NOT NULL UNIQUE,
    nombre TEXT NOT NULL,
    descripcion TEXT NOT NULL,
    tipo TEXT NOT NULL,
    proyecto TEXT,
    cuerpo TEXT NOT NULL,
    enlaces TEXT NOT NULL,
    modificada INTEGER NOT NULL,
    encabezado INTEGER NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS notas_fts USING fts5(nombre, descripcion, cuerpo, tokenize='unicode61');

CREATE TABLE IF NOT EXISTS proyectos(
    id TEXT PRIMARY KEY,
    nombre TEXT NOT NULL,
    raiz TEXT NOT NULL,
    descripcion TEXT NOT NULL,
    lenguajes TEXT NOT NULL,
    remoto TEXT
);

CREATE TABLE IF NOT EXISTS archivos(
    id INTEGER PRIMARY KEY,
    ruta TEXT NOT NULL UNIQUE,
    proyecto TEXT NOT NULL,
    lenguaje TEXT NOT NULL,
    modificado INTEGER NOT NULL,
    tamano INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS archivos_proyecto ON archivos(proyecto);

CREATE TABLE IF NOT EXISTS simbolos(
    id INTEGER PRIMARY KEY,
    archivo INTEGER NOT NULL REFERENCES archivos(id) ON DELETE CASCADE,
    nombre TEXT NOT NULL,
    tipo TEXT NOT NULL,
    linea INTEGER NOT NULL,
    linea_fin INTEGER,
    firma TEXT NOT NULL,
    doc TEXT NOT NULL,
    contenedor TEXT
);
CREATE INDEX IF NOT EXISTS simbolos_archivo ON simbolos(archivo);
CREATE INDEX IF NOT EXISTS simbolos_nombre ON simbolos(nombre COLLATE NOCASE);
CREATE VIRTUAL TABLE IF NOT EXISTS simbolos_fts USING fts5(nombre, firma, doc, ubicacion, tokenize='unicode61');
-- Identificadores que usa cada archivo (rowid = archivos.id): el grafo de referencias.
CREATE VIRTUAL TABLE IF NOT EXISTS usos_fts USING fts5(usos, tokenize="unicode61 remove_diacritics 0 tokenchars '_'");

CREATE TABLE IF NOT EXISTS habilidades(
    id INTEGER PRIMARY KEY,
    nombre TEXT NOT NULL,
    descripcion TEXT NOT NULL,
    ruta TEXT NOT NULL,
    origen TEXT NOT NULL,
    cuerpo TEXT NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS habilidades_fts USING fts5(nombre, descripcion, cuerpo, tokenize='unicode61');

CREATE TABLE IF NOT EXISTS toques(
    id INTEGER PRIMARY KEY,
    sesion TEXT NOT NULL,
    ruta TEXT NOT NULL,
    accion TEXT NOT NULL,
    cuando INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS toques_sesion ON toques(sesion, id);

CREATE TABLE IF NOT EXISTS actividad(
    id INTEGER PRIMARY KEY,
    sesion TEXT NOT NULL,
    tipo TEXT NOT NULL,
    detalle TEXT NOT NULL,
    rutas TEXT NOT NULL,
    cuando INTEGER NOT NULL
);

-- Lo que BrainHUD le entregó a Claude (para medir costo y acierto); se poda a 30 días.
CREATE TABLE IF NOT EXISTS aportes(
    id INTEGER PRIMARY KEY,
    sesion TEXT NOT NULL,
    cuando INTEGER NOT NULL,
    tipo TEXT NOT NULL,
    detalle TEXT NOT NULL,
    caracteres INTEGER NOT NULL,
    rutas TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS aportes_cuando ON aportes(cuando);
CREATE INDEX IF NOT EXISTS aportes_sesion ON aportes(sesion, cuando);

CREATE TABLE IF NOT EXISTS lazos(
    a TEXT NOT NULL,
    b TEXT NOT NULL,
    peso REAL NOT NULL,
    cuando INTEGER NOT NULL,
    PRIMARY KEY(a, b)
);
CREATE INDEX IF NOT EXISTS lazos_b ON lazos(b);
"#;

pub struct AlmacenSqlite {
    con: Connection,
}

fn err(e: rusqlite::Error) -> ErrorDominio {
    ErrorDominio::Almacen(e.to_string())
}

fn version_esquema(con: &Connection) -> i64 {
    con.query_row("SELECT valor FROM meta WHERE clave='esquema'", [], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Antes de rearmar una base de esquema viejo, respalda lo irremplazable de su carpeta de datos.
/// Si el respaldo falla se avisa y se sigue: migrar solo rehace el índice, lo aprendido queda.
fn respaldar_antes_de_migrar(base: &Path) {
    let Some(datos) = base.parent() else { return };
    let ahora = <crate::RelojSistema as brainhud_dominio::puertos::Reloj>::ahora(&crate::RelojSistema);
    let raiz = crate::respaldo::carpeta_por_defecto(datos);
    if let Err(e) = crate::respaldo::crear(datos, &raiz, brainhud_dominio::respaldo::Motivo::AntesDeMigrar, false, ahora) {
        eprintln!("brainhud: no pude respaldar antes de migrar el esquema ({e}); sigo, lo aprendido no se toca");
    }
}

impl AlmacenSqlite {
    pub fn abrir(ruta: &Path) -> Resultado<Self> {
        if let Some(p) = ruta.parent() {
            std::fs::create_dir_all(p).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
        }
        let con = Connection::open(ruta).map_err(err)?;
        let version = version_esquema(&con);
        if version != 0 && version < VERSION_ESQUEMA {
            respaldar_antes_de_migrar(ruta);
        }
        Self::preparar(con)
    }

    pub fn en_memoria() -> Resultado<Self> {
        Self::preparar(Connection::open_in_memory().map_err(err)?)
    }

    fn preparar(con: Connection) -> Resultado<Self> {
        con.busy_timeout(std::time::Duration::from_secs(8)).map_err(err)?;
        con.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")
            .map_err(err)?;
        let version = version_esquema(&con);
        // Una base de un BrainHUD MÁS NUEVO no se toca: un binario viejo (un hook o un MCP que quedó
        // corriendo de antes de actualizar) la usa tal cual en vez de rearmarla y borrar el índice.
        if version > VERSION_ESQUEMA {
            con.execute_batch(ESQUEMA).map_err(err)?;
            return Ok(Self { con });
        }
        // Lo de siempre (cada hook abre la base): esquema al día, nada que crear ni escribir. La huella del
        // texto del esquema cubre una tabla nueva agregada sin subir la versión.
        let huella = huella_esquema();
        let guardada: Option<String> = con.query_row("SELECT valor FROM meta WHERE clave='huella'", [], |r| r.get(0)).ok();
        if version == VERSION_ESQUEMA && guardada.as_deref() == Some(huella.as_str()) {
            return Ok(Self { con });
        }
        if version != 0 && version < VERSION_ESQUEMA {
            // Esquema viejo: se rearma el índice (se reconstruye solo); lo aprendido (toques, lazos) queda.
            con.execute_batch(
                "DROP TABLE IF EXISTS notas; DROP TABLE IF EXISTS notas_fts; DROP TABLE IF EXISTS proyectos;
                 DROP TABLE IF EXISTS simbolos; DROP TABLE IF EXISTS simbolos_fts; DROP TABLE IF EXISTS archivos;
                 DROP TABLE IF EXISTS usos_fts;
                 DROP TABLE IF EXISTS habilidades; DROP TABLE IF EXISTS habilidades_fts;",
            )
            .map_err(err)?;
            // Sin la marca del último indexado, la próxima sesión reindexa ya (no espera a que «envejezca»).
            con.execute("DELETE FROM meta WHERE clave = 'indexado'", []).map_err(err)?;
        }
        con.execute_batch(ESQUEMA).map_err(err)?;
        con.execute(
            "INSERT OR REPLACE INTO meta(clave, valor) VALUES('esquema', ?1), ('huella', ?2)",
            params![VERSION_ESQUEMA.to_string(), huella],
        )
        .map_err(err)?;
        Ok(Self { con })
    }

    /// Cantidades para el informe de estado.
    pub fn estadisticas(&self) -> Resultado<HashMap<&'static str, i64>> {
        let mut m = HashMap::new();
        for (k, sql) in [
            ("notas", "SELECT COUNT(*) FROM notas"),
            ("proyectos", "SELECT COUNT(*) FROM proyectos"),
            ("archivos", "SELECT COUNT(*) FROM archivos"),
            ("simbolos", "SELECT COUNT(*) FROM simbolos"),
            ("habilidades", "SELECT COUNT(*) FROM habilidades"),
            ("toques", "SELECT COUNT(*) FROM toques"),
            ("lazos", "SELECT COUNT(*) FROM lazos"),
        ] {
            m.insert(k, self.con.query_row(sql, [], |r| r.get(0)).map_err(err)?);
        }
        Ok(m)
    }

    pub fn meta(&self, clave: &str) -> Option<String> {
        self.con.query_row("SELECT valor FROM meta WHERE clave=?1", params![clave], |r| r.get(0)).ok()
    }

    pub fn poner_meta(&self, clave: &str, valor: &str) -> Resultado<()> {
        self.con
            .execute("INSERT OR REPLACE INTO meta(clave, valor) VALUES(?1, ?2)", params![clave, valor])
            .map(|_| ())
            .map_err(err)
    }

    /// Borra los toques viejos (más de `dias`) para que la tabla no crezca sin fin.
    pub fn podar_toques(&self, antes_de: i64) -> Resultado<usize> {
        self.con.execute("DELETE FROM toques WHERE cuando < ?1", params![antes_de]).map_err(err)
    }

    /// La actividad solo sirve para animar: se guarda poco tiempo.
    pub fn podar_actividad(&self, antes_de: i64) -> Resultado<usize> {
        self.con.execute("DELETE FROM actividad WHERE cuando < ?1", params![antes_de]).map_err(err)
    }

    /// Borra todo lo indexado y lo aprendido de la persona (al revocar el permiso).
    pub fn vaciar(&self) -> Resultado<()> {
        self.con
            .execute_batch(
                "DELETE FROM notas_fts; DELETE FROM notas; DELETE FROM usos_fts; DELETE FROM simbolos_fts; DELETE FROM simbolos;
                 DELETE FROM archivos; DELETE FROM proyectos; DELETE FROM habilidades_fts; DELETE FROM habilidades;
                 DELETE FROM toques; DELETE FROM lazos; DELETE FROM actividad; DELETE FROM aportes;
                 DELETE FROM meta WHERE clave = 'indexado'; VACUUM;",
            )
            .map_err(err)
    }

    /// Anota lo que BrainHUD le entregó a Claude (y poda lo de hace más de 30 días).
    /// Anota lo que hace Claude (para animar el HUD; no se aprende de esto).
    pub fn registrar_actividad(&self, a: &Actividad) -> Resultado<()> {
        let rutas = serde_json::to_string(&a.rutas).unwrap_or_else(|_| "[]".into());
        self.con
            .execute(
                "INSERT INTO actividad(sesion, tipo, detalle, rutas, cuando) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![a.sesion, a.tipo.como_texto(), a.detalle, rutas, a.cuando],
            )
            .map(|_| ())
            .map_err(err)
    }

    /// Actividad con número mayor que `despues_de` y hecha desde `desde`, de la más vieja a la más nueva.
    pub fn actividad_reciente(&self, despues_de: i64, desde: i64, n: usize) -> Resultado<Vec<(i64, Actividad)>> {
        let mut st = self
            .con
            .prepare(
                "SELECT id, sesion, tipo, detalle, rutas, cuando FROM actividad WHERE id > ?1 AND cuando >= ?2 ORDER BY id DESC LIMIT ?3",
            )
            .map_err(err)?;
        let filas = st
            .query_map(params![despues_de, desde, n as i64], |r| {
                let tipo: String = r.get(2)?;
                let rutas: String = r.get(4)?;
                Ok((
                    r.get::<_, i64>(0)?,
                    Actividad {
                        sesion: r.get(1)?,
                        tipo: TipoActividad::desde_texto(&tipo).unwrap_or(TipoActividad::Herramienta),
                        detalle: r.get(3)?,
                        rutas: serde_json::from_str(&rutas).unwrap_or_default(),
                        cuando: r.get(5)?,
                    },
                ))
            })
            .map_err(err)?;
        let mut v: Vec<(i64, Actividad)> = filas.collect::<rusqlite::Result<_>>().map_err(err)?;
        v.reverse();
        Ok(v)
    }
}

impl brainhud_dominio::puertos::RepositorioAportes for AlmacenSqlite {
    fn registrar_aporte(&self, a: &brainhud_dominio::metricas::Aporte) -> Resultado<()> {
        let rutas = serde_json::to_string(&a.rutas).unwrap_or_else(|_| "[]".into());
        self.con
            .execute(
                "INSERT INTO aportes(sesion, cuando, tipo, detalle, caracteres, rutas) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                params![a.sesion, a.cuando, a.tipo.como_texto(), a.detalle, a.caracteres as i64, rutas],
            )
            .map_err(err)?;
        self.con.execute("DELETE FROM aportes WHERE cuando < ?1", params![a.cuando - 30 * 86_400]).map_err(err)?;
        Ok(())
    }

    fn aportes_desde(&self, desde: i64) -> Resultado<Vec<brainhud_dominio::metricas::Aporte>> {
        use brainhud_dominio::metricas::{Aporte, TipoAporte};
        let mut st = self
            .con
            .prepare("SELECT sesion, cuando, tipo, detalle, caracteres, rutas FROM aportes WHERE cuando >= ?1 ORDER BY cuando")
            .map_err(err)?;
        let filas = st
            .query_map(params![desde], |r| {
                let tipo: String = r.get(2)?;
                let rutas: String = r.get(5)?;
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, tipo, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, rutas))
            })
            .map_err(err)?;
        let mut out = Vec::new();
        for f in filas {
            let (sesion, cuando, tipo, detalle, caracteres, rutas) = f.map_err(err)?;
            let Some(tipo) = TipoAporte::desde_texto(&tipo) else { continue };
            out.push(Aporte { sesion, cuando, tipo, detalle, caracteres: caracteres as usize, rutas: serde_json::from_str(&rutas).unwrap_or_default() });
        }
        Ok(out)
    }

    fn entregado_en_sesion(&self, sesion: &str, desde: i64) -> Resultado<usize> {
        self.con
            .query_row(
                "SELECT COALESCE(SUM(caracteres), 0) FROM aportes WHERE sesion = ?1 AND cuando >= ?2",
                params![sesion, desde],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n.max(0) as usize)
            .map_err(err)
    }
}

/// Expresión MATCH de FTS5: OR de los términos, con prefijo para los largos.
pub fn expresion_fts(c: &ConsultaExpandida) -> Option<String> {
    let mut partes: Vec<String> = Vec::new();
    for t in &c.terminos {
        let limpio: String = t.raiz.chars().filter(|c| c.is_alphanumeric()).collect();
        if limpio.is_empty() {
            continue;
        }
        let p = if limpio.chars().count() >= 4 { format!("\"{limpio}\"*") } else { format!("\"{limpio}\"") };
        if !partes.contains(&p) {
            partes.push(p);
        }
    }
    (!partes.is_empty()).then(|| partes.join(" OR "))
}

fn nota_de_fila(r: &rusqlite::Row<'_>) -> rusqlite::Result<Nota> {
    let enlaces: String = r.get("enlaces")?;
    Ok(Nota {
        ruta: r.get("ruta")?,
        nombre: r.get("nombre")?,
        descripcion: r.get("descripcion")?,
        tipo: TipoNota::desde_texto(&r.get::<_, String>("tipo")?),
        proyecto: r.get("proyecto")?,
        cuerpo: r.get("cuerpo")?,
        enlaces: serde_json::from_str(&enlaces).unwrap_or_default(),
        modificada: r.get("modificada")?,
        encabezado_completo: r.get::<_, i64>("encabezado")? != 0,
    })
}

fn simbolo_de_fila(r: &rusqlite::Row<'_>) -> rusqlite::Result<SimboloUbicado> {
    let lenguaje: String = r.get("lenguaje")?;
    let tipo: String = r.get("tipo")?;
    Ok(SimboloUbicado {
        proyecto: r.get("proyecto")?,
        ruta: r.get("ruta")?,
        lenguaje: Lenguaje::desde_texto(&lenguaje).unwrap_or(Lenguaje::Rust),
        simbolo: Simbolo {
            nombre: r.get("nombre")?,
            tipo: TipoSimbolo::desde_texto(&tipo).unwrap_or(TipoSimbolo::Funcion),
            linea: r.get("linea")?,
            linea_fin: r.get("linea_fin")?,
            firma: r.get("firma")?,
            doc: r.get("doc")?,
            contenedor: r.get("contenedor")?,
        },
    })
}

fn proyecto_de_fila(r: &rusqlite::Row<'_>) -> rusqlite::Result<ResumenProyecto> {
    let lenguajes: String = r.get("lenguajes")?;
    Ok(ResumenProyecto {
        proyecto: Proyecto {
            id: r.get("id")?,
            nombre: r.get("nombre")?,
            raiz: r.get("raiz")?,
            descripcion: r.get("descripcion")?,
            lenguajes: serde_json::from_str(&lenguajes).unwrap_or_default(),
            remoto: r.get("remoto")?,
        },
        archivos: r.get::<_, i64>("n_archivos")? as usize,
        simbolos: r.get::<_, i64>("n_simbolos")? as usize,
        notas: r.get::<_, i64>("n_notas")? as usize,
    })
}

const SQL_PROYECTOS: &str = "SELECT p.*,
    (SELECT COUNT(*) FROM archivos a WHERE a.proyecto = p.id) AS n_archivos,
    (SELECT COUNT(*) FROM simbolos s JOIN archivos a ON a.id = s.archivo WHERE a.proyecto = p.id) AS n_simbolos,
    (SELECT COUNT(*) FROM notas n WHERE n.proyecto = p.id) AS n_notas
    FROM proyectos p";

/// Partes de la ruta que ayudan a encontrar un símbolo (carpetas y archivo, sin la raíz).
fn ubicacion(ruta: &str, proyecto: &str, contenedor: Option<&str>) -> String {
    let partes: Vec<&str> = ruta.rsplit('/').take(4).collect();
    let mut t = format!("{proyecto} {}", partes.join(" "));
    if let Some(c) = contenedor {
        t.push(' ');
        t.push_str(c);
    }
    indexable(&t)
}

impl Lotes for AlmacenSqlite {
    fn abrir_lote(&self) -> Resultado<()> {
        self.con.execute_batch("BEGIN").map_err(err)
    }
    fn cerrar_lote(&self) -> Resultado<()> {
        self.con.execute_batch("COMMIT").map_err(err)
    }
}

impl RepositorioNotas for AlmacenSqlite {
    fn guardar_nota(&self, n: &Nota) -> Resultado<()> {
        self.borrar_nota(&n.ruta)?;
        self.con
            .execute(
                "INSERT INTO notas(ruta, nombre, descripcion, tipo, proyecto, cuerpo, enlaces, modificada, encabezado)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    n.ruta,
                    n.nombre,
                    n.descripcion,
                    n.tipo.como_texto(),
                    n.proyecto,
                    n.cuerpo,
                    serde_json::to_string(&n.enlaces).unwrap_or_default(),
                    n.modificada,
                    n.encabezado_completo as i64
                ],
            )
            .map_err(err)?;
        let id = self.con.last_insert_rowid();
        // El nombre de archivo cuenta como nombre (tienda_project → tienda project).
        let nombre = indexable(&format!("{} {}", n.nombre, n.clave()));
        self.con
            .execute(
                "INSERT INTO notas_fts(rowid, nombre, descripcion, cuerpo) VALUES(?1, ?2, ?3, ?4)",
                params![id, nombre, indexable(&n.descripcion), indexable(&n.cuerpo)],
            )
            .map_err(err)?;
        Ok(())
    }

    fn notas_guardadas(&self) -> Resultado<HashMap<String, i64>> {
        let mut st = self.con.prepare("SELECT ruta, modificada FROM notas").map_err(err)?;
        let filas = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn borrar_nota(&self, ruta: &str) -> Resultado<()> {
        let id: Option<i64> =
            self.con.query_row("SELECT id FROM notas WHERE ruta=?1", params![ruta], |r| r.get(0)).optional().map_err(err)?;
        if let Some(id) = id {
            self.con.execute("DELETE FROM notas_fts WHERE rowid=?1", params![id]).map_err(err)?;
            self.con.execute("DELETE FROM notas WHERE id=?1", params![id]).map_err(err)?;
        }
        Ok(())
    }

    fn nota(&self, ruta: &str) -> Resultado<Option<Nota>> {
        self.con
            .query_row("SELECT * FROM notas WHERE ruta=?1 COLLATE NOCASE", params![ruta], nota_de_fila)
            .optional()
            .map_err(err)
    }

    fn notas(&self) -> Resultado<Vec<Nota>> {
        let mut st = self.con.prepare("SELECT * FROM notas ORDER BY ruta").map_err(err)?;
        let filas = st.query_map([], nota_de_fila).map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn buscar_notas(&self, c: &ConsultaExpandida, limite: usize) -> Resultado<Vec<Candidato<Nota>>> {
        let Some(expr) = expresion_fts(c) else { return Ok(Vec::new()) };
        let mut st = self
            .con
            .prepare(
                "SELECT n.*, -bm25(notas_fts, 4.0, 2.5, 1.0) AS p,
                        f.nombre || ' ' || f.descripcion || ' ' || f.cuerpo AS idx
                 FROM notas_fts f JOIN notas n ON n.id = f.rowid
                 WHERE notas_fts MATCH ?1 ORDER BY p DESC LIMIT ?2",
            )
            .map_err(err)?;
        let filas = st
            .query_map(params![expr, limite as i64], |r| {
                Ok(Candidato { item: nota_de_fila(r)?, bm25: r.get("p")?, indexado: r.get("idx")? })
            })
            .map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn frecuencias(&self, raices: &[&str]) -> Resultado<(Vec<usize>, usize)> {
        let total: i64 = self.con.query_row("SELECT count(*) FROM notas", [], |r| r.get(0)).map_err(err)?;
        let mut st = self.con.prepare_cached("SELECT count(*) FROM notas_fts WHERE notas_fts MATCH ?1").map_err(err)?;
        let mut out = Vec::with_capacity(raices.len());
        for r in raices {
            let limpio: String = r.chars().filter(|c| c.is_alphanumeric()).collect();
            if limpio.is_empty() {
                out.push(total as usize);
                continue;
            }
            let expr = if limpio.chars().count() >= 4 { format!("\"{limpio}\"*") } else { format!("\"{limpio}\"") };
            let n: i64 = st.query_row(params![expr], |f| f.get(0)).map_err(err)?;
            out.push(n as usize);
        }
        Ok((out, total as usize))
    }

    fn notas_de_tipo(&self, tipo: brainhud_dominio::nota::TipoNota) -> Resultado<Vec<Nota>> {
        let mut st = self.con.prepare_cached("SELECT * FROM notas WHERE tipo=?1 ORDER BY ruta").map_err(err)?;
        let filas = st.query_map(params![tipo.como_texto()], nota_de_fila).map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }
}

impl RepositorioCodigo for AlmacenSqlite {
    fn archivos_guardados(&self, proyecto: &str) -> Resultado<HashMap<String, (i64, u64)>> {
        let mut st = self.con.prepare("SELECT ruta, modificado, tamano FROM archivos WHERE proyecto=?1").map_err(err)?;
        let filas = st
            .query_map(params![proyecto], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get::<_, i64>(2)? as u64))))
            .map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn guardar_archivo(&self, a: &ArchivoCodigo) -> Resultado<()> {
        self.borrar_archivo(&a.ruta)?;
        self.con
            .execute(
                "INSERT INTO archivos(ruta, proyecto, lenguaje, modificado, tamano) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![a.ruta, a.proyecto, a.lenguaje.como_texto(), a.modificado, a.tamano as i64],
            )
            .map_err(err)?;
        let archivo = self.con.last_insert_rowid();
        if !a.usos.is_empty() {
            self.con
                .prepare_cached("INSERT INTO usos_fts(rowid, usos) VALUES(?1, ?2)")
                .map_err(err)?
                .execute(params![archivo, a.usos.join(" ")])
                .map_err(err)?;
        }
        let mut ins = self
            .con
            .prepare_cached(
                "INSERT INTO simbolos(archivo, nombre, tipo, linea, linea_fin, firma, doc, contenedor)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )
            .map_err(err)?;
        let mut fts = self
            .con
            .prepare_cached("INSERT INTO simbolos_fts(rowid, nombre, firma, doc, ubicacion) VALUES(?1, ?2, ?3, ?4, ?5)")
            .map_err(err)?;
        for s in &a.simbolos {
            ins.execute(params![
                archivo,
                s.nombre,
                s.tipo.como_texto(),
                s.linea,
                s.linea_fin,
                s.firma,
                s.doc,
                s.contenedor
            ])
            .map_err(err)?;
            let id = self.con.last_insert_rowid();
            fts.execute(params![
                id,
                indexable(&s.nombre),
                indexable(&s.firma),
                indexable(&s.doc),
                ubicacion(&a.ruta, &a.proyecto, s.contenedor.as_deref())
            ])
            .map_err(err)?;
        }
        Ok(())
    }

    fn borrar_archivo(&self, ruta: &str) -> Resultado<()> {
        let id: Option<i64> = self
            .con
            .query_row("SELECT id FROM archivos WHERE ruta=?1", params![ruta], |r| r.get(0))
            .optional()
            .map_err(err)?;
        if let Some(id) = id {
            self.con
                .execute("DELETE FROM simbolos_fts WHERE rowid IN (SELECT id FROM simbolos WHERE archivo=?1)", params![id])
                .map_err(err)?;
            self.con.execute("DELETE FROM simbolos WHERE archivo=?1", params![id]).map_err(err)?;
            self.con.execute("DELETE FROM usos_fts WHERE rowid=?1", params![id]).map_err(err)?;
            self.con.execute("DELETE FROM archivos WHERE id=?1", params![id]).map_err(err)?;
        }
        Ok(())
    }

    fn buscar_simbolos(
        &self,
        c: &ConsultaExpandida,
        filtro: &FiltroCodigo,
        limite: usize,
    ) -> Resultado<Vec<Candidato<SimboloUbicado>>> {
        let Some(expr) = expresion_fts(c) else { return Ok(Vec::new()) };
        let mut st = self
            .con
            .prepare_cached(
                "SELECT s.*, a.ruta, a.proyecto, a.lenguaje, -bm25(simbolos_fts, 5.0, 1.5, 1.5, 1.0) AS p,
                        f.nombre || ' ' || f.firma || ' ' || f.doc || ' ' || f.ubicacion AS idx
                 FROM simbolos_fts f
                 JOIN simbolos s ON s.id = f.rowid
                 JOIN archivos a ON a.id = s.archivo
                 WHERE simbolos_fts MATCH ?1
                   AND (?2 IS NULL OR a.proyecto = ?2)
                   AND (?3 IS NULL OR a.lenguaje = ?3)
                   AND (?4 IS NULL OR s.tipo = ?4)
                 ORDER BY p DESC LIMIT ?5",
            )
            .map_err(err)?;
        let filas = st
            .query_map(
                params![
                    expr,
                    filtro.proyecto,
                    filtro.lenguaje.map(|l| l.como_texto()),
                    filtro.tipo.map(|t| t.como_texto()),
                    limite as i64
                ],
                |r| Ok(Candidato { item: simbolo_de_fila(r)?, bm25: r.get("p")?, indexado: r.get("idx")? }),
            )
            .map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn simbolos_de_archivo(&self, ruta: &str) -> Resultado<Vec<SimboloUbicado>> {
        let mut st = self
            .con
            .prepare(
                "SELECT s.*, a.ruta, a.proyecto, a.lenguaje FROM simbolos s JOIN archivos a ON a.id = s.archivo
                 WHERE a.ruta = ?1 COLLATE NOCASE ORDER BY s.linea",
            )
            .map_err(err)?;
        let filas = st.query_map(params![ruta], simbolo_de_fila).map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn simbolos_por_nombre(&self, nombre: &str, proyecto: Option<&str>, limite: usize) -> Resultado<Vec<SimboloUbicado>> {
        let mut st = self
            .con
            .prepare(
                "SELECT s.*, a.ruta, a.proyecto, a.lenguaje FROM simbolos s JOIN archivos a ON a.id = s.archivo
                 WHERE s.nombre = ?1 COLLATE NOCASE AND (?2 IS NULL OR a.proyecto = ?2)
                 ORDER BY (s.nombre = ?1) DESC LIMIT ?3",
            )
            .map_err(err)?;
        let filas = st.query_map(params![nombre, proyecto, limite as i64], simbolo_de_fila).map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn simbolos_de_tipo(&self, filtro: &FiltroCodigo, limite: usize) -> Resultado<Vec<SimboloUbicado>> {
        let mut st = self
            .con
            .prepare(
                "SELECT s.*, a.ruta, a.proyecto, a.lenguaje FROM simbolos s JOIN archivos a ON a.id = s.archivo
                 WHERE (?1 IS NULL OR a.proyecto = ?1)
                   AND (?2 IS NULL OR a.lenguaje = ?2)
                   AND (?3 IS NULL OR s.tipo = ?3)
                 ORDER BY (s.doc != '') DESC, COALESCE(s.linea_fin - s.linea, 0) DESC LIMIT ?4",
            )
            .map_err(err)?;
        let filas = st
            .query_map(
                params![
                    filtro.proyecto,
                    filtro.lenguaje.map(|l| l.como_texto()),
                    filtro.tipo.map(|t| t.como_texto()),
                    limite as i64
                ],
                simbolo_de_fila,
            )
            .map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn simbolos_de_proyecto(&self, proyecto: &str) -> Resultado<Vec<SimboloUbicado>> {
        let mut st = self
            .con
            .prepare(
                "SELECT s.*, a.ruta, a.proyecto, a.lenguaje FROM simbolos s JOIN archivos a ON a.id = s.archivo
                 WHERE a.proyecto = ?1 ORDER BY a.ruta, s.linea",
            )
            .map_err(err)?;
        let filas = st.query_map(params![proyecto], simbolo_de_fila).map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn usos_de_proyecto(&self, proyecto: &str) -> Resultado<Vec<(String, Vec<String>)>> {
        let mut st = self
            .con
            .prepare(
                "SELECT a.ruta, COALESCE(u.usos, '') FROM archivos a LEFT JOIN usos_fts u ON u.rowid = a.id
                 WHERE a.proyecto = ?1 ORDER BY a.ruta",
            )
            .map_err(err)?;
        let filas = st
            .query_map(params![proyecto], |r| {
                let usos: String = r.get(1)?;
                Ok((r.get::<_, String>(0)?, usos.split_whitespace().map(str::to_string).collect()))
            })
            .map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }
}

impl RepositorioProyectos for AlmacenSqlite {
    fn guardar_proyecto(&self, p: &Proyecto) -> Resultado<()> {
        self.con
            .execute(
                "INSERT OR REPLACE INTO proyectos(id, nombre, raiz, descripcion, lenguajes, remoto)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    p.id,
                    p.nombre,
                    p.raiz,
                    p.descripcion,
                    serde_json::to_string(&p.lenguajes).unwrap_or_default(),
                    p.remoto
                ],
            )
            .map(|_| ())
            .map_err(err)
    }

    fn podar_proyectos(&self, vivos: &HashSet<String>) -> Resultado<usize> {
        let ids: Vec<String> = {
            let mut st = self.con.prepare("SELECT id FROM proyectos").map_err(err)?;
            let f = st.query_map([], |r| r.get(0)).map_err(err)?;
            f.collect::<rusqlite::Result<_>>().map_err(err)?
        };
        let mut n = 0;
        for id in ids.into_iter().filter(|i| !vivos.contains(i)) {
            let rutas: Vec<String> = {
                let mut st = self.con.prepare("SELECT ruta FROM archivos WHERE proyecto=?1").map_err(err)?;
                let f = st.query_map(params![id], |r| r.get(0)).map_err(err)?;
                f.collect::<rusqlite::Result<_>>().map_err(err)?
            };
            for r in rutas {
                self.borrar_archivo(&r)?;
            }
            self.con.execute("DELETE FROM proyectos WHERE id=?1", params![id]).map_err(err)?;
            n += 1;
        }
        Ok(n)
    }

    fn proyectos(&self) -> Resultado<Vec<ResumenProyecto>> {
        let mut st = self.con.prepare(&format!("{SQL_PROYECTOS} ORDER BY p.nombre")).map_err(err)?;
        let filas = st.query_map([], proyecto_de_fila).map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn proyecto(&self, id: &str) -> Resultado<Option<ResumenProyecto>> {
        self.con
            .query_row(&format!("{SQL_PROYECTOS} WHERE p.id = ?1 COLLATE NOCASE"), params![id], proyecto_de_fila)
            .optional()
            .map_err(err)
    }
}

impl RepositorioHabilidades for AlmacenSqlite {
    fn reemplazar_habilidades(&self, hs: &[Habilidad]) -> Resultado<()> {
        self.con.execute_batch("DELETE FROM habilidades; DELETE FROM habilidades_fts;").map_err(err)?;
        for h in hs {
            self.con
                .execute(
                    "INSERT INTO habilidades(nombre, descripcion, ruta, origen, cuerpo) VALUES(?1, ?2, ?3, ?4, ?5)",
                    params![h.nombre, h.descripcion, h.ruta, h.origen, h.cuerpo],
                )
                .map_err(err)?;
            let id = self.con.last_insert_rowid();
            self.con
                .execute(
                    "INSERT INTO habilidades_fts(rowid, nombre, descripcion, cuerpo) VALUES(?1, ?2, ?3, ?4)",
                    params![id, indexable(&h.nombre), indexable(&h.descripcion), indexable(&h.cuerpo)],
                )
                .map_err(err)?;
        }
        Ok(())
    }

    fn habilidades(&self) -> Resultado<Vec<Habilidad>> {
        let mut st = self.con.prepare("SELECT * FROM habilidades ORDER BY origen, nombre").map_err(err)?;
        let filas = st
            .query_map([], |r| {
                Ok(Habilidad {
                    nombre: r.get("nombre")?,
                    descripcion: r.get("descripcion")?,
                    ruta: r.get("ruta")?,
                    origen: r.get("origen")?,
                    cuerpo: r.get("cuerpo")?,
                })
            })
            .map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }

    fn buscar_habilidades(&self, c: &ConsultaExpandida, limite: usize) -> Resultado<Vec<Candidato<Habilidad>>> {
        let Some(expr) = expresion_fts(c) else { return Ok(Vec::new()) };
        let mut st = self
            .con
            .prepare(
                "SELECT h.*, -bm25(habilidades_fts, 4.0, 3.0, 0.5) AS p,
                        f.nombre || ' ' || f.descripcion AS idx
                 FROM habilidades_fts f JOIN habilidades h ON h.id = f.rowid
                 WHERE habilidades_fts MATCH ?1 ORDER BY p DESC LIMIT ?2",
            )
            .map_err(err)?;
        let filas = st
            .query_map(params![expr, limite as i64], |r| {
                Ok(Candidato {
                    item: Habilidad {
                        nombre: r.get("nombre")?,
                        descripcion: r.get("descripcion")?,
                        ruta: r.get("ruta")?,
                        origen: r.get("origen")?,
                        cuerpo: r.get("cuerpo")?,
                    },
                    bm25: r.get("p")?,
                    indexado: r.get("idx")?,
                })
            })
            .map_err(err)?;
        filas.collect::<rusqlite::Result<_>>().map_err(err)
    }
}

impl RepositorioAprendizaje for AlmacenSqlite {
    fn registrar_toque(&self, t: &Toque) -> Resultado<()> {
        self.con
            .execute(
                "INSERT INTO toques(sesion, ruta, accion, cuando) VALUES(?1, ?2, ?3, ?4)",
                params![t.sesion, t.ruta, t.accion.como_texto(), t.cuando],
            )
            .map(|_| ())
            .map_err(err)
    }

    fn ultimos_toques(&self, sesion: &str, n: usize) -> Resultado<Vec<Toque>> {
        let mut st = self
            .con
            .prepare("SELECT sesion, ruta, accion, cuando FROM toques WHERE sesion=?1 ORDER BY id DESC LIMIT ?2")
            .map_err(err)?;
        let filas = st
            .query_map(params![sesion, n as i64], |r| {
                Ok(Toque {
                    sesion: r.get(0)?,
                    ruta: r.get(1)?,
                    accion: Accion::desde_texto(&r.get::<_, String>(2)?).unwrap_or(Accion::Leer),
                    cuando: r.get(3)?,
                })
            })
            .map_err(err)?;
        let mut v: Vec<Toque> = filas.collect::<rusqlite::Result<_>>().map_err(err)?;
        v.reverse();
        Ok(v)
    }

    fn toques_recientes(&self, despues_de: i64, desde: i64, n: usize) -> Resultado<Vec<(i64, Toque)>> {
        let mut st = self
            .con
            .prepare(
                "SELECT id, sesion, ruta, accion, cuando FROM toques WHERE id > ?1 AND cuando >= ?2 ORDER BY id DESC LIMIT ?3",
            )
            .map_err(err)?;
        let filas = st
            .query_map(params![despues_de, desde, n as i64], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    Toque {
                        sesion: r.get(1)?,
                        ruta: r.get(2)?,
                        accion: Accion::desde_texto(&r.get::<_, String>(3)?).unwrap_or(Accion::Leer),
                        cuando: r.get(4)?,
                    },
                ))
            })
            .map_err(err)?;
        let mut v: Vec<(i64, Toque)> = filas.collect::<rusqlite::Result<_>>().map_err(err)?;
        v.reverse();
        Ok(v)
    }

    fn reforzar(&self, a: &str, b: &str, peso: f64, cuando: i64) -> Resultado<()> {
        let (a, b) = aprendizaje::par(a, b);
        let previo: Option<(f64, i64)> = self
            .con
            .query_row("SELECT peso, cuando FROM lazos WHERE a=?1 AND b=?2", params![a, b], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(err)?;
        let nuevo = previo.map(|(p, c)| aprendizaje::peso_actual(p, c, cuando)).unwrap_or(0.0) + peso;
        self.con
            .execute("INSERT OR REPLACE INTO lazos(a, b, peso, cuando) VALUES(?1, ?2, ?3, ?4)", params![a, b, nuevo, cuando])
            .map(|_| ())
            .map_err(err)
    }

    fn vecinos(&self, ruta: &str, ahora: i64, n: usize) -> Resultado<Vec<(String, f64)>> {
        let mut st = self
            .con
            .prepare(
                "SELECT CASE WHEN a = ?1 THEN b ELSE a END, peso, cuando FROM lazos WHERE a = ?1 OR b = ?1",
            )
            .map_err(err)?;
        let filas = st
            .query_map(params![ruta], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?)))
            .map_err(err)?;
        let mut v: Vec<(String, f64)> = filas
            .filter_map(|f| f.ok())
            .map(|(o, p, c)| (o, aprendizaje::peso_actual(p, c, ahora)))
            .filter(|(_, p)| *p >= aprendizaje::PESO_MINIMO)
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.truncate(n);
        Ok(v)
    }

    fn lazos_mas_fuertes(&self, ahora: i64, n: usize) -> Resultado<Vec<Lazo>> {
        let mut st = self.con.prepare("SELECT a, b, peso, cuando FROM lazos").map_err(err)?;
        let filas = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, i64>(3)?)))
            .map_err(err)?;
        let mut v: Vec<Lazo> = filas
            .filter_map(|f| f.ok())
            .map(|(a, b, p, c)| Lazo { a, b, peso: aprendizaje::peso_actual(p, c, ahora) })
            .collect();
        v.sort_by(|x, y| y.peso.total_cmp(&x.peso));
        v.truncate(n);
        Ok(v)
    }

    fn olvidar(&self, ruta: &str, con: Option<&str>) -> Resultado<usize> {
        match con {
            Some(otra) => {
                let (a, b) = aprendizaje::par(ruta, otra);
                self.con.execute("DELETE FROM lazos WHERE a=?1 AND b=?2", params![a, b]).map_err(err)
            }
            None => self.con.execute("DELETE FROM lazos WHERE a=?1 OR b=?1", params![ruta]).map_err(err),
        }
    }

    fn podar_lazos(&self, ahora: i64) -> Resultado<usize> {
        let muertos: Vec<(String, String)> = {
            let mut st = self.con.prepare("SELECT a, b, peso, cuando FROM lazos").map_err(err)?;
            let f = st
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, i64>(3)?)))
                .map_err(err)?;
            f.filter_map(|x| x.ok())
                .filter(|(_, _, p, c)| aprendizaje::peso_actual(*p, *c, ahora) < aprendizaje::PESO_MINIMO)
                .map(|(a, b, _, _)| (a, b))
                .collect()
        };
        for (a, b) in &muertos {
            self.con.execute("DELETE FROM lazos WHERE a=?1 AND b=?2", params![a, b]).map_err(err)?;
        }
        Ok(muertos.len())
    }
}

#[cfg(test)]
mod pruebas_esquema {
    use super::*;

    #[test]
    fn al_subir_de_esquema_se_olvida_el_ultimo_indexado_y_antes_se_respalda() {
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("brainhud.db");
        {
            let a = AlmacenSqlite::abrir(&tmp).unwrap();
            a.poner_meta("indexado", "123").unwrap();
            // Una base de la versión anterior.
            a.con.execute("UPDATE meta SET valor = ?1 WHERE clave = 'esquema'", params![(VERSION_ESQUEMA - 1).to_string()]).unwrap();
        }
        let a = AlmacenSqlite::abrir(&tmp).unwrap();
        assert_eq!(a.meta("indexado"), None, "el índice se rearma: hay que volver a indexar ya");
        assert_eq!(a.meta("esquema").as_deref(), Some(VERSION_ESQUEMA.to_string().as_str()));
        drop(a);
        let hechos = crate::respaldo::listar(&crate::respaldo::carpeta_por_defecto(dir.path()));
        assert_eq!(hechos.len(), 1, "un respaldo antes de migrar");
        assert_eq!(hechos[0].manifiesto.motivo, brainhud_dominio::respaldo::Motivo::AntesDeMigrar);
        assert_eq!(hechos[0].manifiesto.esquema, VERSION_ESQUEMA - 1);
        // Abrir otra vez ya no respalda (el esquema está al día).
        drop(AlmacenSqlite::abrir(&tmp).unwrap());
        assert_eq!(crate::respaldo::listar(&crate::respaldo::carpeta_por_defecto(dir.path())).len(), 1);
    }

    #[test]
    fn el_proyecto_filtra_antes_del_limite_y_primero_el_nombre_exacto() {
        let a = AlmacenSqlite::en_memoria().unwrap();
        let sim = |n: &str, l: u32| Simbolo {
            nombre: n.into(),
            tipo: TipoSimbolo::Funcion,
            linea: l,
            linea_fin: None,
            firma: String::new(),
            doc: String::new(),
            contenedor: None,
        };
        // 60 funciones `config` en otro proyecto llenan cualquier límite antes que el struct buscado.
        for i in 0..60 {
            a.guardar_archivo(&ArchivoCodigo {
                ruta: format!("/otro/f{i}.rs"),
                proyecto: "otro".into(),
                lenguaje: Lenguaje::Rust,
                modificado: 0,
                tamano: 1,
                simbolos: vec![sim("config", 1)],
                usos: Vec::new(),
            })
            .unwrap();
        }
        a.guardar_archivo(&ArchivoCodigo {
            ruta: "/juego/motor.rs".into(),
            proyecto: "juego".into(),
            lenguaje: Lenguaje::Rust,
            modificado: 0,
            tamano: 1,
            simbolos: vec![sim("Config", 38)],
            usos: Vec::new(),
        })
        .unwrap();
        let v = a.simbolos_por_nombre("Config", Some("juego"), 50).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].ruta, "/juego/motor.rs");
        // Sin proyecto, el que coincide también en mayúsculas va primero.
        assert_eq!(a.simbolos_por_nombre("Config", None, 5).unwrap()[0].simbolo.nombre, "Config");
    }

    #[test]
    fn una_base_mas_nueva_no_se_rearma() {
        let tmp = std::env::temp_dir().join(format!("brainhud-esquema-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        {
            let a = AlmacenSqlite::abrir(&tmp).unwrap();
            a.con.execute("INSERT INTO proyectos(id, nombre, raiz, descripcion, lenguajes) VALUES('p','p','/p','','[]')", []).unwrap();
            // La escribió un BrainHUD más nuevo.
            a.con.execute("UPDATE meta SET valor = ?1 WHERE clave = 'esquema'", params![(VERSION_ESQUEMA + 1).to_string()]).unwrap();
        }
        let b = AlmacenSqlite::abrir(&tmp).unwrap();
        let n: i64 = b.con.query_row("SELECT COUNT(*) FROM proyectos", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "un binario viejo no debe borrar el índice de uno nuevo");
        let v: String = b.con.query_row("SELECT valor FROM meta WHERE clave = 'esquema'", [], |r| r.get(0)).unwrap();
        assert_eq!(v, (VERSION_ESQUEMA + 1).to_string(), "ni bajarle la versión");
        drop(b);
        let _ = std::fs::remove_file(&tmp);
    }
}
