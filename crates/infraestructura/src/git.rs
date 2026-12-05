//! Lee el estado de git de una carpeta llamando al `git` del sistema. Si no hay git o la
//! carpeta no es un repositorio, devuelve `None`: es un dato de más, nunca un error.

use std::path::Path;
use std::process::{Command, Stdio};

use brainhud_dominio::git::EstadoGit;

fn git(carpeta: &Path, args: &[&str]) -> Option<String> {
    let mut c = Command::new("git");
    c.arg("-C").arg(carpeta).args(args).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Sin ventana de consola (los hooks corren en segundo plano).
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Líneas agregadas y quitadas por archivo respecto del último commit (`git diff --numstat HEAD`):
/// ruta relativa → (agregadas, quitadas). Vacío si no es un repositorio o no hay commits.
pub fn cambios_por_archivo(carpeta: &Path) -> std::collections::HashMap<String, (u32, u32)> {
    if !carpeta.join(".git").exists() {
        return Default::default();
    }
    git(carpeta, &["diff", "--numstat", "HEAD"]).map(|t| leer_numstat(&t)).unwrap_or_default()
}

/// Cada línea de `--numstat`: «agregadas<TAB>quitadas<TAB>ruta» (los binarios traen «-» y se saltan).
fn leer_numstat(texto: &str) -> std::collections::HashMap<String, (u32, u32)> {
    texto
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            let (mas, menos, ruta) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?);
            Some((ruta.trim().to_string(), (mas, menos)))
        })
        .collect()
}

/// Estado de git de la carpeta, o `None` si no es un repositorio.
pub fn estado(carpeta: &Path) -> Option<EstadoGit> {
    if !carpeta.join(".git").exists() {
        return None;
    }
    // Los dos a la vez: en Windows cada `git` tarda ~80 ms y esto corre en el hook de inicio.
    let (status, log) = std::thread::scope(|s| {
        let log = s.spawn(|| git(carpeta, &["log", "-1", "--format=%h%x1f%ct%x1f%s"]));
        let status = git(carpeta, &["status", "--porcelain=v2", "--branch", "--untracked-files=normal"]);
        (status, log.join().ok().flatten())
    });
    let e = EstadoGit::desde_porcelana(&status?);
    Some(match log {
        Some(log) => e.con_ultimo(&log),
        None => e,
    })
}

/// El médico pregunta por commits y archivos con esto. Recuerda los archivos de cada proyecto
/// que ya recorrió en disco (una sola pasada por proyecto).
#[derive(Default)]
pub struct LectorGit {
    en_disco: std::sync::Mutex<std::collections::HashMap<String, std::collections::HashMap<String, Vec<String>>>>,
}

/// Carpetas que no se recorren al buscar en disco: dependencias y salidas pesadas.
const PESADAS: &[&str] = &["node_modules", ".git", "target", "build", "dist", ".dart_tool", ".godot", ".next", "venv", ".venv", "__pycache__", "Pods", "obj", "bin"];

impl brainhud_dominio::puertos::LectorRepositorio for LectorGit {
    fn es_repositorio(&self, raiz: &str) -> bool {
        Path::new(raiz).join(".git").exists()
    }

    fn commits_existentes(&self, raiz: &str, hashes: &[String]) -> std::collections::HashSet<String> {
        use std::io::Write;
        let mut out = std::collections::HashSet::new();
        if hashes.is_empty() || !self.es_repositorio(raiz) {
            return out;
        }
        // Una sola llamada por repo: `cat-file --batch-check` con todos los hashes.
        let mut c = Command::new("git");
        c.arg("-C").arg(raiz).args(["cat-file", "--batch-check"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let Ok(mut hijo) = c.spawn() else { return out };
        if let Some(mut entrada) = hijo.stdin.take() {
            let pedido: String = hashes.iter().map(|h| format!("{h}^{{commit}}\n")).collect();
            let _ = entrada.write_all(pedido.as_bytes());
        }
        let Ok(salida) = hijo.wait_with_output() else { return out };
        let texto = String::from_utf8_lossy(&salida.stdout);
        // Una línea por pedido, en orden: «<sha> commit <tamaño>» o «<pedido> missing».
        for (h, l) in hashes.iter().zip(texto.lines()) {
            if l.split_whitespace().nth(1) == Some("commit") {
                out.insert(h.clone());
            }
        }
        out
    }

    fn buscar(&self, raiz: &str, rel: &str) -> Option<String> {
        let nombre = rel.rsplit('/').next()?.to_lowercase();
        let mut cache = self.en_disco.lock().ok()?;
        let mapa = cache.entry(raiz.to_string()).or_insert_with(|| {
            // Sin respetar .gitignore: lo que se busca puede ser una salida o un ejemplo (fuera del índice).
            let mut m: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
            let w = ignore::WalkBuilder::new(raiz)
                .standard_filters(false)
                .max_depth(Some(12))
                .filter_entry(|e| !PESADAS.contains(&e.file_name().to_string_lossy().as_ref()))
                .build();
            for e in w.flatten() {
                if e.file_type().is_some_and(|t| t.is_file()) {
                    m.entry(e.file_name().to_string_lossy().to_lowercase()).or_default().push(crate::config::normalizar(e.path()));
                }
            }
            m
        });
        mapa.get(&nombre)?.iter().find(|r| brainhud_dominio::citas::calza(rel, r)).cloned()
    }

    fn lineas(&self, ruta: &str) -> Option<usize> {
        let b = std::fs::read(ruta).ok()?;
        Some(b.iter().filter(|&&c| c == b'\n').count() + usize::from(!b.is_empty() && *b.last().unwrap() != b'\n'))
    }
}

#[cfg(test)]
mod pruebas_numstat {
    use super::*;

    #[test]
    fn lee_agregadas_y_quitadas_y_salta_binarios() {
        let m = leer_numstat("12\t3\tsrc/a.rs\n-\t-\timagen.png\n0\t7\tdocs/con espacio.md\nbasura\n");
        assert_eq!(m.len(), 2);
        assert_eq!(m["src/a.rs"], (12, 3));
        assert_eq!(m["docs/con espacio.md"], (0, 7));
    }
}
