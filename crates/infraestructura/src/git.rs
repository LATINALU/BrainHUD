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

/// Estado de git de la carpeta, o `None` si no es un repositorio.
pub fn estado(carpeta: &Path) -> Option<EstadoGit> {
    if !carpeta.join(".git").exists() {
        return None;
    }
    let status = git(carpeta, &["status", "--porcelain=v2", "--branch", "--untracked-files=normal"])?;
    let e = EstadoGit::desde_porcelana(&status);
    Some(match git(carpeta, &["log", "-1", "--format=%h%x1f%ct%x1f%s"]) {
        Some(log) => e.con_ultimo(&log),
        None => e,
    })
}
