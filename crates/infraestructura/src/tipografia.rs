//! La Nerd Font que necesita la consola de BrainHUD, incluida en el binario (licencia OFL 1.1, que
//! permite redistribuirla junto con su licencia: `fuentes/OFL.txt` se instala al lado).
//!
//! - Buscar: nombres de archivo en las carpetas de fuentes del sistema y del usuario.
//! - Instalar: copiarla a la carpeta de fuentes del usuario, sin administrador ni internet. En
//!   Windows además se registra en `HKCU` y se avisa al sistema para que la use sin reiniciar.

use std::fs;
use std::path::{Path, PathBuf};

use brainhud_dominio::dependencias::Fuente;
use brainhud_dominio::{ErrorDominio, Resultado};

/// JetBrainsMono Nerd Font Mono: los íconos ocupan una columna, como necesita una terminal.
const ARCHIVO: &str = "JetBrainsMonoNerdFontMono-Regular.ttf";
const TTF: &[u8] = include_bytes!("../fuentes/JetBrainsMonoNerdFontMono-Regular.ttf");
const LICENCIA: &str = "JetBrainsMonoNerdFont-OFL.txt";
const OFL: &[u8] = include_bytes!("../fuentes/OFL.txt");
/// Cómo la nombra Windows en el registro de fuentes.
#[cfg(windows)]
const NOMBRE_REGISTRO: &str = "JetBrainsMono Nerd Font Mono Regular (TrueType)";

/// Hasta dónde se baja dentro de una carpeta de fuentes (Linux las agrupa en subcarpetas).
const PROFUNDIDAD: usize = 2;

fn env_ruta(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

#[cfg(not(windows))]
fn casa() -> Option<PathBuf> {
    env_ruta("HOME")
}

/// Las carpetas de fuentes de esta máquina; la primera es la del usuario (donde se instala).
#[cfg(windows)]
fn carpetas() -> Vec<PathBuf> {
    let mut v = Vec::new();
    v.extend(env_ruta("LOCALAPPDATA").map(|d| d.join(r"Microsoft\Windows\Fonts")));
    v.extend(env_ruta("WINDIR").map(|d| d.join("Fonts")));
    v
}

#[cfg(target_os = "macos")]
fn carpetas() -> Vec<PathBuf> {
    let mut v = Vec::new();
    v.extend(casa().map(|h| h.join("Library/Fonts")));
    v.push("/Library/Fonts".into());
    v
}

#[cfg(not(any(windows, target_os = "macos")))]
fn carpetas() -> Vec<PathBuf> {
    let mut v = Vec::new();
    v.extend(casa().map(|h| h.join(".local/share/fonts")));
    v.extend(casa().map(|h| h.join(".fonts")));
    v.push("/usr/share/fonts".into());
    v.push("/usr/local/share/fonts".into());
    v
}

/// `JetBrains Mono Nerd Font.ttf` y `JetBrainsMonoNerdFont-Regular.ttf` se reconocen igual.
fn normalizar(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '_').flat_map(char::to_lowercase).collect()
}

/// Si hay alguna fuente cuyo archivo lleve el `id` de la fuente, en estas carpetas.
pub fn instalada_en(carpetas: &[PathBuf], fuente: &Fuente) -> bool {
    let id = normalizar(fuente.id);
    carpetas.iter().any(|c| busca(c, &id, PROFUNDIDAD))
}

fn busca(carpeta: &Path, id: &str, profundidad: usize) -> bool {
    let Ok(entradas) = fs::read_dir(carpeta) else { return false };
    entradas.flatten().any(|e| {
        let ruta = e.path();
        if ruta.is_dir() {
            return profundidad > 0 && busca(&ruta, id, profundidad - 1);
        }
        let es_fuente = ruta.extension().is_some_and(|x| x.eq_ignore_ascii_case("ttf") || x.eq_ignore_ascii_case("otf"));
        es_fuente && normalizar(&e.file_name().to_string_lossy()).contains(id)
    })
}

pub fn instalada(fuente: &Fuente) -> bool {
    instalada_en(&carpetas(), fuente)
}

/// Copia la fuente y su licencia a `carpeta` (si ya está igual, no la reescribe). Devuelve la ruta.
pub fn copiar_en(carpeta: &Path) -> Resultado<PathBuf> {
    let error = |e: std::io::Error| ErrorDominio::Almacen(format!("no se pudo copiar la fuente a {}: {e}", carpeta.display()));
    fs::create_dir_all(carpeta).map_err(error)?;
    let destino = carpeta.join(ARCHIVO);
    if fs::read(&destino).map(|b| b != TTF).unwrap_or(true) {
        fs::write(&destino, TTF).map_err(error)?;
    }
    fs::write(carpeta.join(LICENCIA), OFL).map_err(error)?;
    Ok(destino)
}

/// Instala la fuente para el usuario y dice qué hizo.
pub fn instalar(fuente: &Fuente) -> Resultado<String> {
    let carpeta = carpetas()
        .into_iter()
        .next()
        .ok_or_else(|| ErrorDominio::Invalido("no se encontró la carpeta de fuentes del usuario".into()))?;
    let ruta = copiar_en(&carpeta)?;
    registrar(&ruta)?;
    Ok(format!(
        "Fuente {} instalada en {}. Elígela en tu terminal (la consola clásica de Windows no muestra los íconos: usa Windows Terminal, VS Code u otra terminal moderna).",
        fuente.nombre,
        ruta.display()
    ))
}

#[cfg(windows)]
fn amplio(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Registra la fuente para el usuario (`HKCU`) y avisa a las ventanas abiertas.
#[cfg(windows)]
fn registrar(ruta: &Path) -> Resultado<()> {
    use windows_sys::Win32::Graphics::Gdi::AddFontResourceW;
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_FONTCHANGE};

    let clave = amplio(r"Software\Microsoft\Windows NT\CurrentVersion\Fonts");
    let nombre = amplio(NOMBRE_REGISTRO);
    let valor = amplio(&ruta.to_string_lossy());
    let bytes = u32::try_from(valor.len() * 2).map_err(|_| ErrorDominio::Invalido("ruta de fuente demasiado larga".into()))?;
    // SAFETY: las tres cadenas terminan en 0 y viven hasta el final de la función; `bytes` es el largo
    // exacto de `valor` en bytes, el 0 final incluido, como pide REG_SZ.
    let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr(), REG_SZ, valor.as_ptr().cast(), bytes) };
    if r != 0 {
        return Err(ErrorDominio::Almacen(format!("no se pudo registrar la fuente (error {r})")));
    }
    // SAFETY: `valor` es una ruta terminada en 0 a un archivo de fuente que existe.
    unsafe { AddFontResourceW(valor.as_ptr()) };
    let mut resultado = 0usize;
    // SAFETY: WM_FONTCHANGE no lleva datos; el tiempo límite evita colgarse con ventanas que no responden.
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_FONTCHANGE, 0, 0, SMTO_ABORTIFHUNG, 1000, &mut resultado) };
    Ok(())
}

/// En Linux se actualiza la caché de fuentes si está `fc-cache`; en macOS no hace falta nada.
#[cfg(not(windows))]
fn registrar(_ruta: &Path) -> Resultado<()> {
    if cfg!(target_os = "linux") {
        let _ = std::process::Command::new("fc-cache").arg("-f").output();
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::dependencias::NERD_FONT;

    #[test]
    fn la_reconoce_aunque_cambie_como_se_escribe() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("truetype/jetbrains");
        fs::create_dir_all(&sub).unwrap();
        let carpetas = vec![d.path().to_path_buf()];
        assert!(!instalada_en(&carpetas, &NERD_FONT));
        fs::write(sub.join("JetBrains Mono Regular Nerd Font Complete.ttf"), b"x").unwrap();
        assert!(instalada_en(&carpetas, &NERD_FONT), "v2: con espacios y en una subcarpeta");
    }

    #[test]
    fn un_archivo_que_no_es_fuente_no_cuenta() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("NerdFont-notas.txt"), b"x").unwrap();
        assert!(!instalada_en(&[d.path().to_path_buf()], &NERD_FONT));
    }

    #[test]
    fn copiarla_deja_la_fuente_con_su_licencia_y_se_reconoce() {
        let d = tempfile::tempdir().unwrap();
        let ruta = copiar_en(d.path()).unwrap();
        assert_eq!(fs::read(&ruta).unwrap(), TTF);
        assert!(d.path().join(LICENCIA).is_file(), "la OFL pide que la licencia vaya con la fuente");
        assert!(instalada_en(&[d.path().to_path_buf()], &NERD_FONT));
        copiar_en(d.path()).unwrap();
    }
}
