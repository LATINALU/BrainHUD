//! Quién lanzó este proceso. Algunos editores se presentan por MCP con un nombre genérico (Devin
//! manda `rmcp`, el del SDK de Rust): el nombre del programa padre (`devin.exe`) dice cuál es.

/// Nombres de cliente MCP que no dicen qué editor es.
const GENERICOS: &[&str] = &["rmcp", "mcp", "client", "mcp-client", "mcp client", "agent", "unknown", "test", "fastmcp", "python-mcp", "rust-mcp-sdk", "agente"];
/// Programas que están en el medio (el editor es el de más arriba).
const INTERMEDIOS: &[&str] = &["cmd", "powershell", "pwsh", "node", "python", "python3", "bash", "sh", "zsh", "conhost", "npx", "uv", "uvx", "bun", "deno"];

/// El nombre del editor: el que manda el cliente, salvo que sea genérico; entonces, el del programa padre.
pub fn nombre_del_editor(cliente: &str) -> String {
    let c = cliente.trim().to_lowercase();
    if !c.is_empty() && !GENERICOS.contains(&c.as_str()) {
        return cliente.to_string();
    }
    match padre() {
        Some(p) => normalizar_programa(&p),
        None => cliente.to_string(),
    }
}

fn normalizar_programa(exe: &str) -> String {
    let n = exe.to_lowercase();
    let n = n.rsplit(['/', char::from(92u8)]).next().unwrap_or(&n).trim_end_matches(".exe").to_string();
    match n.as_str() {
        "code" | "code - insiders" | "code-insiders" => "vscode".into(),
        x if x.starts_with("windsurf") => "windsurf".into(),
        x if x.starts_with("devin") => "devin".into(),
        x if x.starts_with("cursor") => "cursor".into(),
        x => x.to_string(),
    }
}

/// El primer programa padre que no es un intermediario (shell, node, python…).
fn padre() -> Option<String> {
    let mut pid = mi_padre()?;
    for _ in 0..3 {
        let (nombre, abuelo) = info(pid)?;
        let corto = normalizar_programa(&nombre);
        if !INTERMEDIOS.contains(&corto.as_str()) {
            return Some(nombre);
        }
        pid = abuelo?;
    }
    None
}

#[cfg(windows)]
fn procesos() -> Vec<(u32, u32, String)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    let mut out = Vec::new();
    // SAFETY: API de Windows con un buffer del tamaño que pide; el handle se cierra al final.
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(h, &mut e) != 0 {
            loop {
                let largo = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..largo])));
                if Process32NextW(h, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(h);
    }
    out
}

#[cfg(windows)]
fn mi_padre() -> Option<u32> {
    let yo = std::process::id();
    procesos().into_iter().find(|(p, _, _)| *p == yo).map(|(_, padre, _)| padre)
}

#[cfg(windows)]
fn info(pid: u32) -> Option<(String, Option<u32>)> {
    procesos().into_iter().find(|(p, _, _)| *p == pid).map(|(_, padre, n)| (n, Some(padre)))
}

#[cfg(unix)]
fn mi_padre() -> Option<u32> {
    Some(std::os::unix::process::parent_id())
}

#[cfg(unix)]
fn info(pid: u32) -> Option<(String, Option<u32>)> {
    // Linux: /proc; macOS: ps.
    if let Ok(st) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        let nombre = st.split('(').nth(1)?.split(')').next()?.to_string();
        let ppid = st.rsplit(')').next()?.split_whitespace().nth(1)?.parse().ok();
        return Some((nombre, ppid));
    }
    let o = std::process::Command::new("ps").args(["-o", "ppid=,comm=", "-p", &pid.to_string()]).output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout);
    let mut partes = t.trim().splitn(2, char::is_whitespace);
    let ppid = partes.next()?.trim().parse().ok();
    Some((partes.next()?.trim().to_string(), ppid))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombres() {
        assert_eq!(nombre_del_editor("opencode"), "opencode");
        assert_eq!(normalizar_programa("C:/Users/x/Devin.exe"), "devin");
        assert_eq!(normalizar_programa("Code.exe"), "vscode");
        assert_eq!(normalizar_programa("Windsurf - Next.exe"), "windsurf");
    }
}
