//! Windows Terminal para la consola de BrainHUD: la consola clásica de `cmd` no puede dibujar el
//! estilo powerline, Windows Terminal sí.
//!
//! - Si Windows Terminal ya está instalado (Microsoft Store, `wt.exe`), se le agrega un perfil
//!   «BrainHUD» como *fragmento* (no se toca la configuración de la persona).
//! - Si no está (Windows LTSC, servidores), se baja la versión portable fija del catálogo, se
//!   comprueba su SHA-256 **antes** de descomprimirla y queda en `<datos>/terminal`, sin
//!   administrador. Se baja con el `curl.exe` y se descomprime con el `tar.exe` de Windows,
//!   llamados por su ruta en System32 (no por el PATH).
//! - El acceso «BrainHUD» del escritorio abre ese perfil: `cmd` con la Nerd Font de BrainHUD y la
//!   paleta One Half Dark. Su ruta se anota en `<datos>/acceso_terminal.txt`; así se sabe si sigue.

use std::fs;
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use brainhud_dominio::dependencias::Terminal;
use brainhud_dominio::{ErrorDominio, Resultado};

/// Dónde se anota la ruta del acceso creado.
const MARCA: &str = "acceso_terminal.txt";
/// Carpeta de la versión portable dentro de los datos de BrainHUD.
#[cfg(windows)]
const CARPETA: &str = "terminal";
// El perfil se abre por GUID (`wt -p {guid}`): un perfil propio llamado igual no lo tapa.
/// Cómo nombra Windows la familia de la Nerd Font que instala BrainHUD (la que pide Windows Terminal).
pub const FAMILIA_FUENTE: &str = "JetBrainsMono NFM";
/// Identificador fijo del perfil «BrainHUD» (el mismo en el fragmento y en la versión portable).
const GUID_PERFIL: &str = "{6b1f2b2e-4a7d-5c3e-9b1a-b4a1d0c0e7f1}";

/// Si el acceso del escritorio sigue donde se creó.
pub fn acceso_hecho(datos: &Path) -> bool {
    fs::read_to_string(datos.join(MARCA)).is_ok_and(|ruta| Path::new(ruta.trim()).is_file())
}

/// El SHA-256 de lo bajado tiene que ser el del catálogo; si no, no se usa.
pub fn comprobar(bytes: &[u8], esperado: &str) -> Resultado<()> {
    let real: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    if real.eq_ignore_ascii_case(esperado) {
        Ok(())
    } else {
        Err(ErrorDominio::Invalido(format!("la descarga de Windows Terminal no coincide con su SHA-256 (esperado {esperado}, llegó {real}): no se usó")))
    }
}

/// El perfil «BrainHUD»: `cmd` con la Nerd Font y la paleta de las imágenes del README.
fn perfil(t: &Terminal) -> serde_json::Value {
    serde_json::json!({
        "guid": GUID_PERFIL,
        "name": t.perfil,
        "commandline": "%SystemRoot%\\System32\\cmd.exe",
        "startingDirectory": "%USERPROFILE%",
        "font": { "face": FAMILIA_FUENTE, "size": 11 },
        "colorScheme": "One Half Dark",
        "hidden": false
    })
}

/// Fragmento para un Windows Terminal ya instalado: solo agrega el perfil.
pub fn fragmento(t: &Terminal) -> String {
    let v = serde_json::json!({ "profiles": [perfil(t)] });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

/// Configuración de la versión portable de BrainHUD: el perfil «BrainHUD» es el de inicio, y la
/// ventana es ancha para que quepan las tareas en segundo plano de la consola.
pub fn ajustes_portable(t: &Terminal) -> String {
    let v = serde_json::json!({
        "$schema": "https://aka.ms/terminal-profiles-schema",
        "defaultProfile": GUID_PERFIL,
        "initialCols": 150,
        "initialRows": 40,
        "copyOnSelect": true,
        "profiles": { "defaults": {}, "list": [perfil(t)] },
        "actions": []
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

/// Argumentos con los que el acceso abre el perfil: por su GUID, que no choca con un perfil propio
/// de la persona que también se llame «BrainHUD».
pub fn argumentos_acceso(_: &Terminal) -> String {
    format!("-p \"{GUID_PERFIL}\"")
}

/// Deja Windows Terminal listo y crea el acceso del escritorio. Devuelve qué hizo.
#[cfg(windows)]
pub fn preparar(t: &Terminal, datos: &Path) -> Resultado<String> {
    let (ejecutable, como) = match instalado() {
        Some(wt) => {
            escribir_fragmento(t)?;
            (wt, "el Windows Terminal instalado")
        }
        None => (portable(t, datos)?, "Windows Terminal portable (bajado de Microsoft y comprobado)"),
    };
    let acceso = crear_acceso(t, &ejecutable)?;
    crate::disco::escribir_atomico(&datos.join(MARCA), acceso.to_string_lossy().as_bytes()).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
    Ok(format!("acceso «{}» en {} con {como}", t.perfil, acceso.display()))
}

#[cfg(not(windows))]
pub fn preparar(_: &Terminal, _: &Path) -> Resultado<String> {
    Err(ErrorDominio::Invalido("el acceso a Windows Terminal es solo para Windows".into()))
}

#[cfg(windows)]
fn var(nombre: &str) -> Option<PathBuf> {
    std::env::var_os(nombre).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// `wt.exe` de la Microsoft Store (alias de aplicación del usuario), si está.
#[cfg(windows)]
fn instalado() -> Option<PathBuf> {
    let wt = var("LOCALAPPDATA")?.join(r"Microsoft\WindowsApps\wt.exe");
    // Es un alias de aplicación (reparse point): `exists()` puede fallar al seguirlo.
    fs::symlink_metadata(&wt).is_ok().then_some(wt)
}

#[cfg(windows)]
fn escribir_fragmento(t: &Terminal) -> Resultado<()> {
    let carpeta = var("LOCALAPPDATA")
        .ok_or_else(|| ErrorDominio::Lectura("no está LOCALAPPDATA".into()))?
        .join(r"Microsoft\Windows Terminal\Fragments\BrainHUD");
    crate::disco::escribir_atomico(&carpeta.join("brainhud.json"), fragmento(t).as_bytes()).map_err(|e| ErrorDominio::Almacen(e.to_string()))
}

/// Una herramienta de Windows por su ruta en System32 (no por el PATH).
#[cfg(windows)]
fn de_system32(programa: &str) -> Resultado<PathBuf> {
    let ruta = var("SystemRoot").unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join("System32").join(programa);
    if ruta.is_file() {
        Ok(ruta)
    } else {
        Err(ErrorDominio::Lectura(format!("no está {} (Windows 10 1803 o más nuevo lo trae)", ruta.display())))
    }
}

#[cfg(windows)]
fn correr(c: &mut std::process::Command, que: &str) -> Resultado<()> {
    use std::os::windows::process::CommandExt;
    let s = c.creation_flags(0x0800_0000).output().map_err(|e| ErrorDominio::Lectura(format!("{que}: {e}")))?;
    if s.status.success() {
        Ok(())
    } else {
        Err(ErrorDominio::Almacen(format!("{que} terminó con {}: {}", s.status, String::from_utf8_lossy(&s.stderr).trim())))
    }
}

/// La versión portable en `<datos>/terminal`: la reusa si ya está; si no, la baja y la comprueba.
#[cfg(windows)]
fn portable(t: &Terminal, datos: &Path) -> Resultado<PathBuf> {
    let destino = datos.join(CARPETA);
    let exe = destino.join("WindowsTerminal.exe");
    if !exe.is_file() {
        // Carpeta única por proceso: dos instalaciones a la vez no se pisan. Se borra al terminar, salga bien o mal.
        let temporal = datos.join(format!("terminal_descarga_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temporal);
        fs::create_dir_all(&temporal).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
        let r = bajar_y_extraer(t, &temporal, &destino);
        let _ = fs::remove_dir_all(&temporal);
        r?;
    }
    // Modo portable: la configuración vive en su carpeta. La de la persona no se pisa nunca.
    fs::write(destino.join(".portable"), b"").map_err(|e| ErrorDominio::Almacen(format!("marcar Windows Terminal como portable: {e}")))?;
    let ajustes = destino.join("settings").join("settings.json");
    if !ajustes.exists() {
        crate::disco::escribir_atomico(&ajustes, ajustes_portable(t).as_bytes()).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
    }
    Ok(exe)
}

/// Tope de la descarga: el zip pesa ~20 MB; nada legítimo pasa de esto.
#[cfg(windows)]
const MAX_DESCARGA: &str = "200000000";

/// Baja el zip (solo HTTPS, también en las redirecciones, con tope de tamaño), comprueba su SHA-256
/// y extrae **esos mismos bytes ya comprobados**, copiados a un archivo nuevo: lo que se extrae es lo
/// que se verificó, aunque alguien tocara la descarga en medio.
#[cfg(windows)]
fn bajar_y_extraer(t: &Terminal, temporal: &Path, destino: &Path) -> Resultado<()> {
    use std::io::Write as _;
    let bajado = temporal.join("bajado.zip");
    correr(
        std::process::Command::new(de_system32("curl.exe")?)
            .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-filesize", MAX_DESCARGA, "--max-time", "600", "-o"])
            .arg(&bajado)
            .arg(t.url),
        "bajar Windows Terminal",
    )?;
    let bytes = fs::read(&bajado).map_err(|e| ErrorDominio::Lectura(e.to_string()))?;
    comprobar(&bytes, t.sha256)?;
    let zip = temporal.join("comprobado.zip");
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&zip).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
    f.write_all(&bytes).and_then(|_| f.sync_all()).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
    drop(f);
    let extraido = temporal.join("x");
    fs::create_dir_all(&extraido).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
    // `tar` de Windows (bsdtar) no escribe fuera de la carpeta: rechaza rutas absolutas y `..`.
    correr(std::process::Command::new(de_system32("tar.exe")?).arg("-xf").arg(&zip).arg("-C").arg(&extraido), "descomprimir Windows Terminal")?;
    let raiz = extraido.join(format!("terminal-{}", t.version));
    if !raiz.join("WindowsTerminal.exe").is_file() {
        return Err(ErrorDominio::Invalido("el zip de Windows Terminal no trae lo esperado".into()));
    }
    // Si quedó una portable a medias (sin el exe), se reemplaza pero se conserva su configuración.
    let ajustes = destino.join("settings").join("settings.json");
    let previa = fs::read(&ajustes).ok();
    let _ = fs::remove_dir_all(destino);
    fs::rename(&raiz, destino).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
    if let Some(p) = previa {
        crate::disco::escribir_atomico(&ajustes, &p).map_err(|e| ErrorDominio::Almacen(e.to_string()))?;
    }
    Ok(())
}

/// El acceso `.lnk` en el escritorio (el de verdad: también si está redirigido a OneDrive). Las
/// rutas pasan por variables de entorno, no dentro del texto del guion.
#[cfg(windows)]
fn crear_acceso(t: &Terminal, ejecutable: &Path) -> Resultado<PathBuf> {
    // Salida en UTF-8: con la página de códigos de la consola, un Escritorio con acentos («María»,
    // OneDrive en español) llegaría con la ruta rota.
    const GUION: &str = "[Console]::OutputEncoding=New-Object Text.UTF8Encoding $false;\
        $d=[Environment]::GetFolderPath('Desktop');\
        $l=Join-Path $d ($env:BH_NOMBRE+'.lnk');\
        $s=(New-Object -ComObject WScript.Shell).CreateShortcut($l);\
        $s.TargetPath=$env:BH_EXE;$s.Arguments=$env:BH_ARGS;\
        $s.WorkingDirectory=[Environment]::GetFolderPath('UserProfile');\
        $s.IconLocation=$env:BH_EXE+',0';$s.Description='Consola de BrainHUD en Windows Terminal';\
        $s.Save();[Console]::Out.Write($l)";
    use std::os::windows::process::CommandExt;
    let powershell = de_system32(r"WindowsPowerShell\v1.0\powershell.exe")?;
    let s = std::process::Command::new(powershell)
        .args(["-NoProfile", "-NonInteractive", "-Command", GUION])
        .env("BH_NOMBRE", t.perfil)
        .env("BH_EXE", ejecutable)
        .env("BH_ARGS", argumentos_acceso(t))
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| ErrorDominio::Lectura(format!("crear el acceso: {e}")))?;
    let ruta = PathBuf::from(String::from_utf8_lossy(&s.stdout).trim());
    if s.status.success() && ruta.is_file() {
        Ok(ruta)
    } else {
        Err(ErrorDominio::Almacen(format!("no se pudo crear el acceso del escritorio: {}", String::from_utf8_lossy(&s.stderr).trim())))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::dependencias::WINDOWS_TERMINAL;

    #[test]
    fn solo_acepta_la_descarga_con_la_huella_del_catalogo() {
        // SHA-256 de "abc".
        assert!(comprobar(b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").is_ok());
        assert!(comprobar(b"abc", "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD").is_ok());
        let e = comprobar(b"otra cosa", WINDOWS_TERMINAL.sha256).unwrap_err().to_string();
        assert!(e.contains("no coincide"), "{e}");
    }

    #[test]
    fn el_perfil_abre_cmd_con_la_nerd_font_y_one_half_dark() {
        for texto in [fragmento(&WINDOWS_TERMINAL), ajustes_portable(&WINDOWS_TERMINAL)] {
            let v: serde_json::Value = serde_json::from_str(&texto).unwrap();
            let p = v.pointer("/profiles/0").or_else(|| v.pointer("/profiles/list/0")).unwrap();
            assert_eq!(p["name"], "BrainHUD");
            assert_eq!(p["font"]["face"], FAMILIA_FUENTE);
            assert_eq!(p["colorScheme"], "One Half Dark");
            assert!(p["commandline"].as_str().unwrap().ends_with("cmd.exe"));
        }
        let v: serde_json::Value = serde_json::from_str(&ajustes_portable(&WINDOWS_TERMINAL)).unwrap();
        assert_eq!(v["defaultProfile"], GUID_PERFIL, "la portable abre directo en el perfil de BrainHUD");
        assert_eq!(argumentos_acceso(&WINDOWS_TERMINAL), format!("-p \"{GUID_PERFIL}\""), "por GUID, no por nombre");
    }

    #[test]
    fn el_acceso_cuenta_solo_si_el_archivo_sigue_existiendo() {
        let d = tempfile::tempdir().unwrap();
        assert!(!acceso_hecho(d.path()));
        let lnk = d.path().join("BrainHUD.lnk");
        fs::write(d.path().join(MARCA), lnk.to_string_lossy().as_bytes()).unwrap();
        assert!(!acceso_hecho(d.path()), "anotado pero borrado del escritorio: falta");
        fs::write(&lnk, b"x").unwrap();
        assert!(acceso_hecho(d.path()));
    }
}
