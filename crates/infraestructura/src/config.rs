//! Configuración: dónde viven los datos y qué se indexa.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// `config.json` en la carpeta de datos. Todo es opcional: lo que falta toma
/// el valor de fábrica.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Carpetas cuyas subcarpetas con código son proyectos (de fábrica: las que existan entre el
    /// Escritorio, `~/code`, `~/projects`, `~/source/repos`… ver [`raices_de_fabrica`]).
    pub raices_proyectos: Vec<String>,
    /// Carpetas sueltas que también son proyectos.
    pub proyectos_extra: Vec<String>,
    /// Nombres de carpeta (o rutas) que no se indexan.
    pub excluir_proyectos: Vec<String>,
    /// Partes de ruta que no se indexan dentro de los proyectos (p. ej. `vendor/externo`).
    pub excluir_rutas: Vec<String>,
    /// Documentos o carpetas de markdown extra.
    pub documentos_extra: Vec<String>,
    /// Carpetas con skills (`*/SKILL.md`) además de las de Claude.
    pub carpetas_skills: Vec<String>,
    /// Archivos de código más grandes que esto no se leen.
    pub max_kb_archivo: u64,
    /// Tope de archivos de código por proyecto.
    pub max_archivos_proyecto: usize,
    /// Pasa contexto a Claude en cada pedido (hook UserPromptSubmit).
    pub contexto_automatico: bool,
    /// Relevancia mínima (0..1) para que el contexto automático hable.
    pub umbral_contexto: f64,
    /// Aprende de lo que Claude lee y edita.
    pub aprender: bool,
    /// Suma como proyectos las carpetas donde se usó Claude Code (charlas guardadas y hooks).
    pub carpetas_de_claude: bool,
    /// La regla del núcleo: BrainHUD va antes que cualquier skill (hook de inicio y PreToolUse de Skill).
    pub regla_nucleo: bool,
    /// Abrir el HUD (el cerebro en vivo) al iniciar cualquier editor de IA. `brainhud abrir-hud off` lo apaga.
    pub abrir_hud: bool,
    /// Lo que la persona permitió leer. `None` = todavía no se le preguntó: no se lee nada suyo.
    pub permiso: Option<crate::permiso::Permiso>,
    /// Topes de contexto automático, en caracteres: por pedido y por sesión.
    pub presupuesto: brainhud_dominio::presupuesto::Presupuesto,
    /// Al iniciar sesión, si faltan las dependencias (ECC, CLI-Anything), pedirle al agente que las ofrezca.
    pub pedir_dependencias: bool,
    /// Acceso remoto (`brainhud serve`): qué proyectos se comparten y con qué límites.
    pub remoto: ConfigRemota,
    /// Repositorio privado de contexto (`brainhud contexto`): qué repo, qué se excluye y si se sube solo.
    pub contexto: ConfigContexto,
}

/// El repo privado de contexto. Sin `repo`, no se sube nada.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ConfigContexto {
    /// `dueño/nombre` del repo privado en GitHub.
    pub repo: Option<String>,
    /// Palabras que dejan fuera una nota (en su ruta o en su texto), además de las de fábrica.
    pub excluir: Vec<String>,
    /// Subirlo al cerrar cada sesión de Claude Code.
    pub automatico: bool,
    /// La persona ya vio la lista exacta de lo que sube y de lo que queda fuera, y la aceptó.
    pub confirmado: bool,
    /// De dónde aceptó que salga (`brainhud`, `claude:<carpeta>`, `skill:<nombre>`). Si aparece
    /// uno nuevo, la subida automática se detiene hasta que lo revise (`brainhud contexto subir --si`).
    pub origenes: Vec<String>,
    /// Hasta cuándo (segundos Unix) está prendido el trabajo en conjunto entre PCs (`brainhud equipo conjunto`).
    /// Sin valor, o ya pasado, la bóveda solo se sincroniza cuando cambia la memoria de esta PC.
    pub conjunto_hasta: Option<i64>,
}

impl Default for ConfigContexto {
    fn default() -> Self {
        Self { repo: None, excluir: Vec::new(), automatico: true, confirmado: false, origenes: Vec::new(), conjunto_hasta: None }
    }
}

impl ConfigContexto {
    /// Si el trabajo en conjunto entre PCs sigue prendido.
    pub fn en_conjunto(&self, ahora: i64) -> bool {
        self.conjunto_hasta.is_some_and(|h| ahora < h)
    }

    /// La lista de exclusión completa: la de fábrica (notas de voz) más la de la persona.
    pub fn exclusiones(&self) -> Vec<String> {
        let mut v: Vec<String> = brainhud_dominio::contexto::EXCLUIR_DE_FABRICA.iter().map(|s| s.to_string()).collect();
        v.extend(self.excluir.iter().filter(|s| !s.trim().is_empty()).cloned());
        v
    }
}

/// Lo que comparte `brainhud serve`. Sin proyectos, no comparte nada.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ConfigRemota {
    /// Ids o nombres de los proyectos visibles por un cliente remoto.
    pub proyectos: Vec<String>,
    /// Sumar notas generales de memoria que nombren proyectos compartidos y ninguno oculto.
    pub memoria: bool,
    pub puerto: u16,
    /// Pedidos por minuto y por clave.
    pub por_minuto: u32,
    /// Cada cuántos minutos se rehace el índice remoto mientras `serve` corre.
    pub reindexar_min: u32,
    /// Proyectos cuyas notas de agentes remotos (`recordar`) entran sin revisión.
    pub auto_aprobar: Vec<String>,
}

impl Default for ConfigRemota {
    fn default() -> Self {
        Self {
            proyectos: Vec::new(),
            memoria: true,
            puerto: 8790,
            por_minuto: 120,
            reindexar_min: 15,
            auto_aprobar: Vec::new(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            raices_proyectos: raices_de_fabrica(&carpeta_personal()),
            proyectos_extra: Vec::new(),
            excluir_proyectos: Vec::new(),
            excluir_rutas: Vec::new(),
            documentos_extra: Vec::new(),
            carpetas_skills: Vec::new(),
            max_kb_archivo: 512,
            max_archivos_proyecto: 25_000,
            contexto_automatico: true,
            umbral_contexto: 0.6,
            aprender: true,
            carpetas_de_claude: true,
            regla_nucleo: true,
            permiso: None,
            abrir_hud: true,
            presupuesto: Default::default(),
            pedir_dependencias: true,
            remoto: ConfigRemota::default(),
            contexto: ConfigContexto::default(),
        }
    }
}

impl Config {
    pub fn cargar(datos: &Path) -> Self {
        let ruta = datos.join("config.json");
        match fs::read_to_string(&ruta) {
            Ok(t) => {
                let t = t.trim_start_matches('\u{feff}');
                let mut c: Self = serde_json::from_str(t).unwrap_or_else(|e| {
                    eprintln!("brainhud: config.json inválido ({e}); uso los valores de fábrica");
                    Self::default()
                });
                // Instalaciones de antes del permiso: quien ya escribió en su config qué carpetas leer, lo eligió.
                // Sin `raices_proyectos` escritas, las de fábrica no cuentan como elegidas.
                let json = serde_json::from_str::<serde_json::Value>(t).ok();
                let tiene = |clave: &str| json.as_ref().is_some_and(|v| v.get(clave).is_some());
                if !tiene("permiso") && tiene("raices_proyectos") && c.permiso.is_none() {
                    c.permiso = Some(crate::permiso::Permiso::todo());
                }
                c
            }
            Err(_) => Self::default(),
        }
    }

    /// El permiso vigente (sin decidir = denegado).
    pub fn permiso(&self) -> crate::permiso::Permiso {
        self.permiso.clone().unwrap_or(crate::permiso::Permiso { concedido: false, cuando: 0, memorias: Vec::new() })
    }

    pub fn guardar(&self, datos: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        crate::disco::escribir_atomico(&datos.join("config.json"), json.as_bytes())
    }
}

/// Carpetas donde la gente suele guardar sus proyectos, las que existan en `casa`.
pub fn raices_de_fabrica(casa: &Path) -> Vec<String> {
    let mut c: Vec<PathBuf> = Vec::new();
    // Escritorio: el de siempre, el de OneDrive (Windows) y el de XDG (Linux en otro idioma).
    for n in ["Desktop", "Escritorio"] {
        c.push(casa.join(n));
    }
    if let Ok(rd) = fs::read_dir(casa) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("OneDrive") {
                for n in ["Desktop", "Escritorio"] {
                    c.push(e.path().join(n));
                }
            }
        }
    }
    if let Some(x) = escritorio_xdg(casa) {
        c.push(x);
    }
    for n in [
        "code", "Code", "dev", "Dev", "develop", "Developer", "projects", "Projects", "proyectos", "Proyectos", "src",
        "repos", "Repos", "git", "GitHub", "workspace", "Workspace", "work", "source/repos", "Documents/GitHub",
        "Documentos/GitHub", "Documents/Projects", "Documents/projects", "Documentos/Proyectos", "go/src",
    ] {
        c.push(casa.join(n));
    }
    let mut vistas = std::collections::HashSet::new();
    c.into_iter()
        .filter(|p| p.is_dir())
        // En Windows y macOS `code` y `Code` son la misma carpeta.
        .filter_map(|p| fs::canonicalize(&p).ok().or(Some(p)))
        .map(|p| normalizar(&p))
        .filter(|p| vistas.insert(p.to_lowercase()))
        .collect()
}

/// `XDG_DESKTOP_DIR` de `~/.config/user-dirs.dirs` (Linux).
fn escritorio_xdg(casa: &Path) -> Option<PathBuf> {
    let t = fs::read_to_string(casa.join(".config/user-dirs.dirs")).ok()?;
    let l = t.lines().find(|l| l.trim_start().starts_with("XDG_DESKTOP_DIR="))?;
    let v = l.split_once('=')?.1.trim().trim_matches('"');
    let v = v.replace("$HOME", &casa.to_string_lossy());
    Some(PathBuf::from(v))
}

/// `%USERPROFILE%` o `$HOME`. Si el proceso corre con el entorno filtrado (algunos agentes lanzan
/// los servidores MCP sin esas variables), se le pregunta al sistema: `HOMEDRIVE`+`HOMEPATH` o el
/// perfil del usuario. Nunca la carpeta actual: eso creaba un cerebro vacío donde el agente trabajaba.
pub fn carpeta_personal() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    if let Some(p) = var("USERPROFILE").or_else(|| var("HOME")) {
        return PathBuf::from(p);
    }
    if let (Some(d), Some(p)) = (var("HOMEDRIVE"), var("HOMEPATH")) {
        let mut s = d;
        s.push(p);
        return PathBuf::from(s);
    }
    // El sistema operativo (en Windows, el perfil del usuario dueño del proceso).
    #[allow(deprecated)]
    if let Some(p) = std::env::home_dir().filter(|p| !p.as_os_str().is_empty()) {
        return p;
    }
    // Último recurso: la carpeta de AppData (o del ejecutable) antes que la carpeta actual.
    var("APPDATA").map(PathBuf::from).or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from))).unwrap_or_else(|| PathBuf::from("."))
}

/// `~/.claude`, o `CLAUDE_CONFIG_DIR` si está puesto.
pub fn carpeta_claude() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| carpeta_personal().join(".claude"))
}

/// Carpeta de datos: `BRAINHUD_DATOS` o `~/.brainhud`. No se usa la del plugin
/// porque Claude Code la borra al desinstalar y lo aprendido se perdería.
pub fn carpeta_datos() -> PathBuf {
    // Vacía cuenta como no puesta (si no, se crearía una base nueva en la carpeta actual).
    std::env::var_os("BRAINHUD_DATOS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| carpeta_personal().join(".brainhud"))
}

/// Ruta absoluta con `/`.
pub fn normalizar(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    s.trim_end_matches('/').to_string()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn guarda_y_carga_config_sin_temporales() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Config {
            raices_proyectos: vec!["/codigo".into()],
            permiso: Some(crate::permiso::Permiso { concedido: true, cuando: 42, memorias: vec!["claude".into()] }),
            ..Config::default()
        };
        c.guardar(tmp.path()).unwrap();

        let cargada = Config::cargar(tmp.path());
        assert_eq!(cargada.raices_proyectos, vec!["/codigo"]);
        assert_eq!(cargada.permiso, c.permiso);

        let sobras: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name() != "config.json")
            .collect();
        assert!(sobras.is_empty(), "{sobras:?}");
    }

    #[test]
    fn config_vieja_sin_carpetas_no_concede_permiso_sobre_las_de_fabrica() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("config.json"), r#"{ "max_kb_archivo": 100 }"#).unwrap();

        let c = Config::cargar(tmp.path());

        assert!(!c.permiso().concedido, "sin carpetas elegidas no hay permiso heredado");
    }

    #[test]
    fn config_vieja_con_carpetas_elegidas_conserva_su_permiso() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("config.json"), r#"{ "raices_proyectos": ["/codigo"] }"#).unwrap();

        let c = Config::cargar(tmp.path());

        assert!(c.permiso().concedido);
        assert_eq!(c.raices_proyectos, vec!["/codigo"]);
    }
}
