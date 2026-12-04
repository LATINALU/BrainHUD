//! Adaptador de ECC (Everything Claude Code): lee lo que ECC deja en disco. Si ECC no está
//! instalado no hay nada que leer y todo devuelve vacío; BrainHUD no depende de él.
//!
//! - Costos: `~/.claude/metrics/costs.jsonl` (hook `cost-tracker`).
//! - Instintos: `${XDG_DATA_HOME:-~/.local/share}/ecc-homunculus/` (v2.1) y `~/.claude/homunculus/`
//!   (v2.0): `instintos/{personal,inherited}` globales y `projects/<hash>/instincts/…` por proyecto.

use std::fs;
use std::path::PathBuf;

use ignore::WalkBuilder;

use brainhud_dominio::ecc::{segundos_iso, FilaCosto, Instinto};
use brainhud_dominio::nota::TipoNota;
use brainhud_dominio::puertos::{DocumentoCrudo, FuenteEcc};
use brainhud_dominio::{ErrorDominio, Resultado};

use crate::config::{carpeta_claude, carpeta_personal, normalizar};

/// Un archivo de instintos más grande que esto no es un instinto.
const MAX_BYTES_INSTINTO: u64 = 64 * 1024;
/// Instintos que se leen como mucho (ECC los poda, pero por las dudas).
const MAX_INSTINTOS: usize = 2_000;

pub struct EccDisco {
    claude: PathBuf,
    homunculos: Vec<PathBuf>,
}

impl EccDisco {
    /// Las carpetas de ECC de esta máquina.
    pub fn del_sistema() -> Self {
        let datos = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| carpeta_personal().join(".local").join("share"));
        let claude = carpeta_claude();
        Self { homunculos: vec![datos.join("ecc-homunculus"), claude.join("homunculus")], claude }
    }

    /// Para pruebas: carpetas explícitas.
    pub fn en(claude: PathBuf, homunculos: Vec<PathBuf>) -> Self {
        Self { claude, homunculos }
    }

    fn costos(&self) -> PathBuf {
        self.claude.join("metrics").join("costs.jsonl")
    }

    /// Si ECC dejó algo en esta máquina (para ofrecerlo como fuente de memoria).
    pub fn instalado(&self) -> bool {
        self.costos().is_file() || self.homunculos.iter().any(|h| h.is_dir())
    }

    /// Los instintos con confianza suficiente, como documentos de memoria.
    pub fn documentos_instintos(&self) -> Vec<DocumentoCrudo> {
        let mut out = Vec::new();
        for h in self.homunculos.iter().filter(|h| h.is_dir()) {
            // Globales y de cada proyecto; `evolved/` son skills generadas, no instintos.
            for e in WalkBuilder::new(h).max_depth(Some(5)).hidden(true).git_ignore(false).build().flatten() {
                if out.len() >= MAX_INSTINTOS {
                    return out;
                }
                let ruta = e.path();
                let rel = ruta.strip_prefix(h).map(normalizar).unwrap_or_default();
                let partes: Vec<&str> = rel.split('/').collect();
                if !partes.contains(&"instincts") || partes.contains(&"evolved") {
                    continue;
                }
                let es_texto = ruta.extension().is_some_and(|x| {
                    let x = x.to_string_lossy().to_ascii_lowercase();
                    matches!(x.as_str(), "md" | "yaml" | "yml")
                });
                let Ok(meta) = fs::metadata(ruta) else { continue };
                if !es_texto || !meta.is_file() || meta.len() > MAX_BYTES_INSTINTO {
                    continue;
                }
                let Ok(texto) = fs::read_to_string(ruta) else { continue };
                let instintos: Vec<Instinto> = Instinto::de_texto(&texto).into_iter().filter(Instinto::vale).collect();
                let varios = instintos.len() > 1;
                let modificada = meta
                    .modified()
                    .ok()
                    .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                for i in instintos {
                    let base = normalizar(ruta);
                    out.push(DocumentoCrudo {
                        // Un archivo con varios instintos: uno por ancla, para que cada uno sea su nota.
                        ruta: if varios { format!("{base}#{}", i.id) } else { base },
                        texto: i.como_nota(),
                        modificada,
                        tipo: Some(TipoNota::Referencia),
                        proyecto: None,
                    });
                }
            }
        }
        out
    }
}

/// Una línea de `costs.jsonl` como fila de dominio (`None` si le falta lo esencial).
fn fila(linea: &str) -> Option<FilaCosto> {
    let v: serde_json::Value = serde_json::from_str(linea).ok()?;
    let n = |k: &str| v.get(k).and_then(serde_json::Value::as_u64).unwrap_or(0);
    Some(FilaCosto {
        sesion: v.get("session_id")?.as_str()?.to_string(),
        cuando: segundos_iso(v.get("timestamp")?.as_str()?)?,
        modelo: v.get("model").and_then(serde_json::Value::as_str).unwrap_or("?").to_string(),
        entrada: n("input_tokens"),
        salida: n("output_tokens"),
        cache_escrita: n("cache_write_tokens"),
        cache_leida: n("cache_read_tokens"),
        usd: v.get("estimated_cost_usd").and_then(serde_json::Value::as_f64).unwrap_or(0.0),
    })
}

impl FuenteEcc for EccDisco {
    fn filas_costo(&self, desde: i64) -> Resultado<Vec<FilaCosto>> {
        let ruta = self.costos();
        let texto = match fs::read_to_string(&ruta) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(ErrorDominio::Lectura(format!("{}: {e}", ruta.display()))),
        };
        Ok(texto.lines().filter_map(fila).filter(|f| f.cuando >= desde).collect())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::Path;

    /// Carpeta de pruebas con la forma de ECC.
    fn armar(n: &str) -> (PathBuf, EccDisco) {
        let d = std::env::temp_dir().join(format!("brainhud-ecc-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let e = EccDisco::en(d.join("claude"), vec![d.join("ecc-homunculus")]);
        (d, e)
    }
    
    fn escribir(ruta: &Path, t: &str) {
        fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        fs::write(ruta, t).unwrap();
    }

    #[test]
    fn sin_ecc_todo_vacio() {
        let (d, e) = armar("vacio");
        assert!(!e.instalado());
        assert!(e.filas_costo(0).unwrap().is_empty());
        assert!(e.documentos_instintos().is_empty());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn lee_costos_y_salta_lineas_rotas() {
        let (d, e) = armar("costos");
        escribir(
            &d.join("claude/metrics/costs.jsonl"),
            "{\"timestamp\":\"2026-12-04T21:31:07.642Z\",\"session_id\":\"s1\",\"model\":\"opus\",\"input_tokens\":58,\"output_tokens\":13621,\"cache_write_tokens\":87234,\"cache_read_tokens\":2303346,\"estimated_cost_usd\":1.17}\nroto\n{\"timestamp\":\"1970-01-01T00:00:00Z\",\"session_id\":\"vieja\"}\n",
        );
        assert!(e.instalado());
        let v = e.filas_costo(1_000).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].sesion.as_str(), v[0].salida, v[0].cache_leida), ("s1", 13_621, 2_303_346));
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn instintos_globales_y_de_proyecto_con_confianza() {
        let (d, e) = armar("instintos");
        let h = d.join("ecc-homunculus");
        escribir(&h.join("instincts/personal/test-first.md"), "---\nid: test-first\ntrigger: when fixing bugs\nconfidence: 0.8\nscope: global\n---\nWrite the test first.\n");
        escribir(&h.join("projects/ab12/instincts/personal/flojo.md"), "---\nid: flojo\nconfidence: 0.3\n---\nNo.\n");
        escribir(
            &h.join("projects/ab12/instincts/inherited/varios.yaml"),
            "---\nid: uno\nconfidence: 0.9\n---\nA\n---\nid: dos\nconfidence: 0.6\n---\nB\n",
        );
        escribir(&h.join("evolved/skills/instincts/x.md"), "---\nid: evolucionado\nconfidence: 0.9\n---\nno\n");
        let mut v: Vec<String> = e.documentos_instintos().into_iter().map(|x| x.ruta.rsplit('/').next().unwrap().to_string()).collect();
        v.sort();
        assert_eq!(v, vec!["test-first.md", "varios.yaml#dos", "varios.yaml#uno"]);
        let _ = fs::remove_dir_all(d);
    }
}
