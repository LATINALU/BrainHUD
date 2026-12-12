//! Disco del acceso remoto: las claves (solo su huella SHA-256) en `<datos>/remoto/claves.json`
//! y la auditoría en `<datos>/remoto/auditoria.jsonl` (una línea por pedido, sin contenido).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use brainhud_dominio::remoto::{
    huellas_iguales, nombre_de_clave_valido, Alcance, ClaveRemota, EntradaAuditoria, Propuesta,
};

use crate::disco::escribir_atomico;

const PREFIJO_CLAVE: &str = "bh_";
const BYTES_CLAVE: usize = 32;
/// La auditoría se rota al pasar este tamaño (queda una copia `.1`).
const MAX_AUDITORIA: u64 = 5 * 1024 * 1024;

pub fn carpeta_remota(datos: &Path) -> PathBuf {
    datos.join("remoto")
}

pub fn huella(clave: &str) -> String {
    Sha256::digest(clave.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

pub struct AlmacenClaves {
    ruta: PathBuf,
}

impl AlmacenClaves {
    pub fn en(datos: &Path) -> Self {
        Self { ruta: carpeta_remota(datos).join("claves.json") }
    }

    pub fn todas(&self) -> Vec<ClaveRemota> {
        fs::read_to_string(&self.ruta).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn guardar(&self, claves: &[ClaveRemota]) -> anyhow::Result<()> {
        let texto = serde_json::to_vec_pretty(claves)?;
        escribir_atomico(&self.ruta, &texto)?;
        Ok(())
    }

    /// Crea una clave y devuelve el texto de la clave: es la única vez que se puede ver.
    /// Si ya hay una vigente con ese nombre, se reemplaza (la vieja deja de servir).
    pub fn crear(&self, nombre: &str, alcances: Vec<Alcance>, ahora: i64) -> anyhow::Result<String> {
        if !nombre_de_clave_valido(nombre) {
            anyhow::bail!("el nombre de la clave va sin espacios: letras, números, - y _ (hasta 40)");
        }
        if alcances.is_empty() {
            anyhow::bail!("la clave necesita al menos un alcance");
        }
        let mut aleatorio = [0u8; BYTES_CLAVE];
        getrandom::fill(&mut aleatorio).map_err(|e| anyhow::anyhow!("no hay azar del sistema: {e}"))?;
        let clave: String =
            format!("{PREFIJO_CLAVE}{}", aleatorio.iter().map(|b| format!("{b:02x}")).collect::<String>());
        let mut claves: Vec<ClaveRemota> = self.todas().into_iter().filter(|c| c.nombre != nombre).collect();
        claves.push(ClaveRemota { nombre: nombre.to_string(), huella: huella(&clave), alcances, creada: ahora, revocada: None });
        self.guardar(&claves)?;
        Ok(clave)
    }

    /// Revoca una clave por nombre. Devuelve `false` si no había una vigente con ese nombre.
    pub fn revocar(&self, nombre: &str, ahora: i64) -> anyhow::Result<bool> {
        let mut claves = self.todas();
        let mut hubo = false;
        for c in claves.iter_mut().filter(|c| c.nombre == nombre && c.vigente()) {
            c.revocada = Some(ahora);
            hubo = true;
        }
        if hubo {
            self.guardar(&claves)?;
        }
        Ok(hubo)
    }

    /// La clave vigente que corresponde a este texto, si hay.
    pub fn validar(&self, clave: &str) -> Option<ClaveRemota> {
        if !clave.starts_with(PREFIJO_CLAVE) {
            return None;
        }
        let h = huella(clave);
        self.todas().into_iter().find(|c| c.vigente() && huellas_iguales(&c.huella, &h))
    }
}

/// Bandeja de revisión: una propuesta por archivo en `<datos>/remoto/bandeja/<id>.json`.
pub struct Bandeja {
    carpeta: PathBuf,
}

impl Bandeja {
    pub fn en(datos: &Path) -> Self {
        Self { carpeta: carpeta_remota(datos).join("bandeja") }
    }

    fn ruta(&self, id: &str) -> Option<PathBuf> {
        // El id sale de nosotros, pero también llega por la consola: nada de rutas.
        id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-').then(|| self.carpeta.join(format!("{id}.json")))
    }

    /// Guarda la propuesta con un id nuevo (hora + azar) y lo devuelve.
    pub fn guardar(&self, mut p: Propuesta) -> anyhow::Result<String> {
        let mut azar = [0u8; 3];
        getrandom::fill(&mut azar).map_err(|e| anyhow::anyhow!("{e}"))?;
        p.id = format!("{}-{}", p.cuando, azar.iter().map(|b| format!("{b:02x}")).collect::<String>());
        let ruta = self.ruta(&p.id).ok_or_else(|| anyhow::anyhow!("id inválido"))?;
        escribir_atomico(&ruta, &serde_json::to_vec_pretty(&p)?)?;
        Ok(p.id)
    }

    pub fn listar(&self) -> Vec<Propuesta> {
        let mut v: Vec<Propuesta> = fs::read_dir(&self.carpeta)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| fs::read_to_string(e.path()).ok())
                    .filter_map(|t| serde_json::from_str(&t).ok())
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by_key(|p| p.cuando);
        v
    }

    pub fn ver(&self, id: &str) -> Option<Propuesta> {
        fs::read_to_string(self.ruta(id)?).ok().and_then(|t| serde_json::from_str(&t).ok())
    }

    /// Saca una propuesta de la bandeja (al aprobarla o rechazarla).
    pub fn quitar(&self, id: &str) -> bool {
        self.ruta(id).is_some_and(|r| fs::remove_file(r).is_ok())
    }
}

pub struct Auditoria {
    ruta: PathBuf,
}

impl Auditoria {
    pub fn en(datos: &Path) -> Self {
        Self { ruta: carpeta_remota(datos).join("auditoria.jsonl") }
    }

    pub fn ruta(&self) -> &Path {
        &self.ruta
    }

    /// Anota una entrada. Si falla escribir, el pedido sigue (la auditoría no corta el servicio).
    pub fn anotar(&self, e: &EntradaAuditoria) {
        if fs::metadata(&self.ruta).map(|m| m.len() > MAX_AUDITORIA).unwrap_or(false) {
            let _ = fs::rename(&self.ruta, self.ruta.with_extension("jsonl.1"));
        }
        if let Some(padre) = self.ruta.parent() {
            let _ = fs::create_dir_all(padre);
        }
        if let (Ok(mut f), Ok(linea)) =
            (OpenOptions::new().create(true).append(true).open(&self.ruta), serde_json::to_string(e))
        {
            let _ = writeln!(f, "{linea}");
        }
    }

    /// Las últimas `n` entradas.
    pub fn ultimas(&self, n: usize) -> Vec<EntradaAuditoria> {
        let texto = fs::read_to_string(&self.ruta).unwrap_or_default();
        let todas: Vec<EntradaAuditoria> = texto.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        todas.into_iter().rev().take(n).collect::<Vec<_>>().into_iter().rev().collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::remoto::ResultadoAuditoria;

    #[test]
    fn la_clave_se_ve_una_vez_y_se_guarda_solo_su_huella() {
        let dir = tempfile::tempdir().unwrap();
        let a = AlmacenClaves::en(dir.path());
        let clave = a.crear("agente", vec![Alcance::Lectura], 1).unwrap();
        assert!(clave.starts_with("bh_") && clave.len() == 3 + 64);
        let guardado = fs::read_to_string(carpeta_remota(dir.path()).join("claves.json")).unwrap();
        assert!(!guardado.contains(&clave[3..]), "la clave no puede quedar en disco");
        assert_eq!(a.validar(&clave).map(|c| c.nombre), Some("agente".into()));
        assert!(a.validar("bh_otra").is_none());
        assert!(a.validar("").is_none());
    }

    #[test]
    fn revocar_corta_el_acceso_y_recrear_invalida_la_vieja() {
        let dir = tempfile::tempdir().unwrap();
        let a = AlmacenClaves::en(dir.path());
        let vieja = a.crear("agente", vec![Alcance::Lectura], 1).unwrap();
        let nueva = a.crear("agente", vec![Alcance::Lectura], 2).unwrap();
        assert!(a.validar(&vieja).is_none());
        assert!(a.validar(&nueva).is_some());
        assert!(a.revocar("agente", 3).unwrap());
        assert!(a.validar(&nueva).is_none());
        assert!(!a.revocar("agente", 4).unwrap());
        assert!(a.crear("con espacio", vec![Alcance::Lectura], 5).is_err());
    }

    #[test]
    fn la_bandeja_guarda_lista_y_quita() {
        let dir = tempfile::tempdir().unwrap();
        let b = Bandeja::en(dir.path());
        let p = Propuesta {
            id: String::new(),
            fuente: "agente".into(),
            nombre: "n".into(),
            descripcion: "d".into(),
            cuerpo: "c".into(),
            tipo: "project".into(),
            proyecto: None,
            cuando: 5,
            parecida: None,
        };
        let id = b.guardar(p).unwrap();
        assert_eq!(b.listar().len(), 1);
        assert_eq!(b.ver(&id).map(|x| x.fuente), Some("agente".into()));
        assert!(b.ver("../config").is_none());
        assert!(b.quitar(&id));
        assert!(b.listar().is_empty());
    }

    #[test]
    fn la_auditoria_guarda_lineas_sin_contenido() {
        let dir = tempfile::tempdir().unwrap();
        let au = Auditoria::en(dir.path());
        let e = EntradaAuditoria {
            cuando: 1,
            clave: "agente".into(),
            metodo: "tools/call".into(),
            herramienta: Some("sobre".into()),
            proyecto: None,
            resultado: ResultadoAuditoria::Ok,
        };
        au.anotar(&e);
        au.anotar(&e);
        assert_eq!(au.ultimas(10).len(), 2);
        assert_eq!(au.ultimas(1)[0], e);
    }
}
