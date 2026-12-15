//! `brainhud contexto`: la bóveda de contexto, un repo **privado** de GitHub con lo que BrainHUD
//! sabe (notas, fichas de proyectos propios y de terceros, skills propias), para tenerlo en una PC
//! nueva sin copiar código.
//!
//! - `ver`: la lista exacta de lo que subiría y de lo que queda fuera (y por qué), y el último error
//!   de la subida automática, si hubo.
//! - `subir`: la primera vez solo muestra esa lista; sube con `--si` (y queda aceptada). Después
//!   sube sola al cerrar cada sesión, en segundo plano, si `contexto.automatico`. Si aparece un
//!   origen nuevo (otra carpeta de memoria, otra skill), se detiene hasta que se revise otra vez.
//! - `bajar <dueño/repo>`: en una PC nueva, trae el contexto a su lugar sin pisar lo que ya haya.
//! - `crear <dueño/repo>`: crea el repo privado con `gh` y lo anota en la config.
//!
//! Con varias PCs, la subida decide archivo por archivo con la base (lo último que esta PC
//! sincronizó): no pisa lo que otra PC cambió y esta no vio; lo trae. Si cambiaron las dos, los
//! índices se combinan y el resto lo gana el más nuevo ([`brainhud_dominio::sincronia`]).
//!
//! Nunca se sube a un repo que no sea privado. Lo que decide qué viaja está en el dominio
//! ([`brainhud_dominio::contexto`]). La subida es aditiva: lo que se borró en esta PC sigue en el
//! repo (otra PC pudo aportarlo), salvo lo que ahora cae en la lista de exclusión o es un secreto,
//! que se quita del repo. Quitarlo del repo **no** lo borra de su historial de git.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use brainhud_dominio::contexto::{origen_de, planear, readme, Candidato, Origen, Plan};
use brainhud_dominio::remoto::Redactor;
use brainhud_dominio::sincronia::{canonico, decidir, huella, Decision, Version};
use brainhud_infraestructura::config::carpeta_claude;
use brainhud_infraestructura::permiso::memorias_claude;

use crate::app::App;

/// Clon local del repo, dentro de los datos de BrainHUD. Es una caché: se puede rehacer.
pub(crate) const CLON: &str = "contexto";
/// Cerrojo para no tocar el clon desde dos procesos a la vez.
const CERROJO: &str = "contexto.lock";
/// Un cerrojo más viejo que esto se da por muerto.
const CERROJO_MAX_S: u64 = 30 * 60;
/// Último error de la subida automática (se muestra en `ver`; se borra al subir bien).
const ERROR: &str = "contexto_error.txt";
/// Archivos más grandes que esto no viajan (el repo es de contexto, no de datos).
const MAX_BYTES: u64 = 1024 * 1024;
/// Extensiones de texto que viajan.
const TEXTO: &[&str] = &["md", "txt", "json", "toml", "yaml", "yml", "py", "sh", "ps1", "js", "ts", "mjs"];
/// Carpetas de `~/.claude/skills` que no son de la persona: las sincroniza claude.ai por su cuenta.
const SKILLS_AJENAS: &[&str] = &["synced"];
/// Lo único del clon que BrainHUD agrega a git (nada suelto que haya caído ahí).
const RUTAS_GIT: &[&str] = &["memoria", "skills", crate::equipo::CARPETA, "README.md"];
/// Intentos de subida si otra PC subió en medio.
const INTENTOS: usize = 2;
/// Huella de cada archivo tal como quedó en el repo la última vez que esta PC sincronizó.
const BASE: &str = "contexto_base.json";
/// Lo de esta PC que se reemplazó al traer algo más nuevo del repo.
const RESPALDOS: &str = "contexto-respaldo";

fn es_texto(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| TEXTO.contains(&e.to_ascii_lowercase().as_str()))
}

/// Archivos de texto bajo `base` (recursivo, sin carpetas ocultas ni enlaces), con su ruta relativa en `/`.
pub(crate) fn archivos(base: &Path) -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    let mut pila = vec![base.to_path_buf()];
    while let Some(d) = pila.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let oculto = e.file_name().to_string_lossy().starts_with('.');
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && !oculto {
                pila.push(p);
            } else if t.is_file() && es_texto(&p) && e.metadata().is_ok_and(|m| m.len() <= MAX_BYTES) {
                if let Ok(rel) = p.strip_prefix(base) {
                    v.push((rel.to_string_lossy().replace('\\', "/"), p));
                }
            }
        }
    }
    v
}

fn leer(origen: Origen, base: &Path) -> Vec<Candidato> {
    archivos(base)
        .into_iter()
        .filter_map(|(rel, p)| fs::read_to_string(p).ok().map(|texto| Candidato { origen: origen.clone(), rel, texto }))
        .collect()
}

/// Todo lo que podría viajar: la memoria de BrainHUD (con las fichas de proyectos), la de Claude
/// Code (solo si la persona dio permiso de leerla) y las skills propias.
fn candidatos(app: &App) -> Vec<Candidato> {
    bases(app).into_iter().flat_map(|(origen, base)| leer(origen, &base)).collect()
}

/// Las carpetas de donde sale lo que viaja, con su origen.
pub(crate) fn bases(app: &App) -> Vec<(Origen, PathBuf)> {
    let mut v = vec![(Origen::Brainhud, app.datos.join("memory"))];
    let claude = carpeta_claude();
    if app.config.permiso().memoria("claude") {
        for m in memorias_claude(&claude) {
            if let Some(c) = m.parent().and_then(Path::file_name) {
                v.push((Origen::Claude(c.to_string_lossy().into_owned()), m.clone()));
            }
        }
    }
    if let Ok(rd) = fs::read_dir(claude.join("skills")) {
        for e in rd.flatten().filter(|e| e.path().is_dir()) {
            let n = e.file_name().to_string_lossy().into_owned();
            if !SKILLS_AJENAS.contains(&n.as_str()) && !n.starts_with('.') {
                v.push((Origen::Skill(n), e.path()));
            }
        }
    }
    v
}

pub fn plan(app: &App) -> Plan {
    planear(candidatos(app), &app.config.contexto.exclusiones(), &Redactor::nuevo())
}

/// Clave de origen de un destino del repo: `brainhud`, `claude:<carpeta>`, `skill:<nombre>`.
fn clave_origen(destino: &str) -> Option<String> {
    origen_de(destino).map(|(o, _)| match o {
        Origen::Brainhud => "brainhud".to_string(),
        Origen::Claude(c) => format!("claude:{c}"),
        Origen::Skill(n) => format!("skill:{n}"),
    })
}

/// Los orígenes de lo que subiría este plan.
fn origenes(plan: &Plan) -> BTreeSet<String> {
    plan.archivos.iter().filter_map(|a| clave_origen(&a.destino)).collect()
}

/// Orígenes del plan que la persona todavía no aceptó.
fn origenes_nuevos(app: &App, plan: &Plan) -> Vec<String> {
    let aceptados: BTreeSet<&str> = app.config.contexto.origenes.iter().map(String::as_str).collect();
    origenes(plan).into_iter().filter(|o| !aceptados.contains(o.as_str())).collect()
}

/// La lista exacta, para que la persona la revise.
pub fn mostrar(app: &App, plan: &Plan) -> String {
    let mut s = String::new();
    if let Ok(e) = fs::read_to_string(app.datos.join(ERROR)) {
        s.push_str(&format!("⚠ La última subida automática no se hizo: {}\n\n", e.trim()));
    }
    s.push_str(&format!(
        "Repo: {}\nLista de exclusión: {}\n\nSube {} archivo(s):\n",
        app.config.contexto.repo.as_deref().unwrap_or("(sin repo: `brainhud contexto crear <dueño/nombre>`)"),
        app.config.contexto.exclusiones().join(", "),
        plan.archivos.len()
    ));
    for a in &plan.archivos {
        s.push_str(&format!("  + {}\n", a.destino));
    }
    s.push_str(&format!("\nFuera o recortado ({}):\n", plan.excluidos.len()));
    for e in &plan.excluidos {
        s.push_str(&format!("  - {}  ({})\n", e.destino, e.motivo));
    }
    let nuevos = origenes_nuevos(app, plan);
    if app.config.contexto.confirmado && !nuevos.is_empty() {
        s.push_str(&format!("\nOrígenes nuevos sin revisar: {}. Para aceptarlos: `brainhud contexto subir --si`.\n", nuevos.join(", ")));
    }
    s
}

/// Corre `git`/`gh` sin ventanas ni preguntas (sin terminal, sin firmar): en el hook nadie las vería.
fn correr(c: &mut Command, que: &str) -> Result<String> {
    c.env("GIT_TERMINAL_PROMPT", "0").env("GCM_INTERACTIVE", "never").env("GH_PROMPT_DISABLED", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let s = c.output().with_context(|| format!("{que}: no se pudo ejecutar"))?;
    if !s.status.success() {
        bail!("{que}: {}", String::from_utf8_lossy(&s.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&s.stdout).into_owned())
}

fn git(clon: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(clon).args(["-c", "user.name=BrainHUD", "-c", "user.email=brainhud@users.noreply.github.com", "-c", "commit.gpgsign=false"]);
    c
}

/// `dueño/nombre`, sin nada raro (va a la línea de comandos de `gh`).
pub(crate) fn validar_repo(repo: &str) -> Result<()> {
    let ok = |s: &str| !s.is_empty() && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    match repo.split_once('/') {
        Some((d, n)) if ok(d) && ok(n) => Ok(()),
        _ => bail!("el repo va como dueño/nombre (por ejemplo usuario/brainhud-context-vault); llegó «{repo}»"),
    }
}

/// El repo existe, se puede leer con la cuenta de `gh` y es **privado**. Si no, no se toca.
fn exigir_privado(repo: &str) -> Result<()> {
    let privado = correr(Command::new("gh").args(["repo", "view", repo, "--json", "isPrivate", "-q", ".isPrivate"]), "comprobar el repo en GitHub")?;
    if privado.trim() != "true" {
        bail!("{repo} no es privado: la bóveda de contexto solo se usa con repos privados (nada se subió ni se bajó)");
    }
    Ok(())
}

/// `https://github.com/Dueño/Repo(.git)` y `git@github.com:Dueño/Repo.git` → `dueño/repo`.
fn repo_de_url(url: &str) -> String {
    let u = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let resto = u.rsplit_once("github.com").map_or(u, |(_, r)| r).trim_start_matches([':', '/']);
    resto.to_ascii_lowercase()
}

/// Ramas del remoto (sin `origin/HEAD`).
fn rama_remota(clon: &Path) -> Result<Option<String>> {
    let salida = correr(git(clon).args(["branch", "-r", "--format=%(refname:short)"]), "git branch")?;
    Ok(salida.lines().map(str::trim).find(|l| !l.is_empty() && !l.ends_with("/HEAD") && *l != "origin").map(str::to_string))
}

/// Deja el clon igual al repo: lo clona si falta o si apunta a otro repo, y si no lo trae y lo
/// iguala (es una caché: lo local sin subir se vuelve a escribir desde las notas en cada subida).
pub(crate) fn al_dia(app: &App, repo: &str) -> Result<PathBuf> {
    let clon = app.datos.join(CLON);
    if clon.join(".git").is_dir() {
        let origen = correr(git(&clon).args(["remote", "get-url", "origin"]), "git remote").unwrap_or_default();
        if repo_de_url(&origen) != repo.to_ascii_lowercase() {
            fs::remove_dir_all(&clon).with_context(|| format!("rehacer el clon de {}", clon.display()))?;
        }
    }
    if !clon.join(".git").is_dir() {
        correr(Command::new("gh").args(["repo", "clone", repo]).arg(&clon).args(["--", "-q"]), "clonar la bóveda de contexto")?;
        return Ok(clon);
    }
    correr(git(&clon).args(["fetch", "-q", "--prune", "origin"]), "traer la bóveda de contexto")?;
    if let Some(rama) = rama_remota(&clon)? {
        correr(git(&clon).args(["reset", "-q", "--hard", &rama]), "igualar el clon")?;
    }
    correr(git(&clon).args(["clean", "-q", "-fd"]), "limpiar el clon")?;
    Ok(clon)
}

pub(crate) fn escribir(clon: &Path, rel: &str, contenido: &str) -> Result<()> {
    brainhud_infraestructura::disco::escribir_atomico(&clon.join(rel), contenido.as_bytes()).with_context(|| format!("escribir {rel}"))
}

/// Pasa TODO el clon por el plan, junto: quita lo que ya no puede viajar (lista de exclusión nueva,
/// secretos, archivos ilegibles) y reescribe lo que cambia al limpiarlo (índices con líneas de lo
/// excluido, secretos sin tapar que haya subido otra PC). Devuelve cuántos quitó.
fn limpiar_clon(app: &App, clon: &Path) -> Result<usize> {
    let mut en_clon = Vec::new();
    let mut quitados = 0;
    for (rel, p) in archivos(clon) {
        let Some((origen, dentro)) = origen_de(&rel) else { continue };
        match fs::read_to_string(&p) {
            Ok(texto) => en_clon.push((rel, p, Candidato { origen, rel: dentro, texto })),
            Err(_) => {
                fs::remove_file(&p).with_context(|| format!("quitar {rel} (no es texto) del repo"))?;
                quitados += 1;
            }
        }
    }
    let plan = planear(en_clon.iter().map(|(_, _, c)| c.clone()).collect(), &app.config.contexto.exclusiones(), &Redactor::nuevo());
    for (rel, p, c) in &en_clon {
        match plan.archivos.iter().find(|a| &a.destino == rel) {
            None => {
                fs::remove_file(p).with_context(|| format!("quitar {rel} del repo"))?;
                quitados += 1;
            }
            Some(a) if a.contenido != c.texto => escribir(clon, rel, &a.contenido)?,
            Some(_) => {}
        }
    }
    Ok(quitados)
}

/// Cerrojo atómico (`create_new`): solo un proceso toca el clon. Se suelta solo si es suyo.
pub(crate) struct Cerrojo {
    ruta: PathBuf,
    marca: String,
}

impl Cerrojo {
    /// `Ok(None)` si otro proceso lo tiene.
    pub(crate) fn tomar(datos: &Path) -> Result<Option<Self>> {
        let ruta = datos.join(CERROJO);
        let marca = format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        for intento in 0..2 {
            match fs::OpenOptions::new().write(true).create_new(true).open(&ruta) {
                Ok(mut f) => {
                    f.write_all(marca.as_bytes()).context("escribir el cerrojo")?;
                    return Ok(Some(Self { ruta, marca }));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let viejo = fs::metadata(&ruta).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() >= CERROJO_MAX_S);
                    if !viejo || intento > 0 {
                        return Ok(None);
                    }
                    let _ = fs::remove_file(&ruta);
                }
                Err(e) => return Err(e).context("crear el cerrojo de la bóveda"),
            }
        }
        Ok(None)
    }
}

impl Drop for Cerrojo {
    fn drop(&mut self) {
        if fs::read_to_string(&self.ruta).is_ok_and(|m| m == self.marca) {
            let _ = fs::remove_file(&self.ruta);
        }
    }
}

/// Anota el error de la subida automática (para `ver`); un error al anotarlo se avisa por stderr.
pub fn anotar_error(app: &App, e: &anyhow::Error) {
    if let Err(err) = fs::write(app.datos.join(ERROR), format!("{e:#}")) {
        eprintln!("brainhud: no pude anotar el error de la bóveda ({err}): {e:#}");
    }
}

/// Sube el contexto. Devuelve qué pasó, en una línea.
pub fn subir(app: &mut App, si: bool) -> Result<String> {
    let Some(repo) = app.config.contexto.repo.clone() else {
        bail!("no hay bóveda de contexto: créala con `brainhud contexto crear <dueño/nombre>`");
    };
    validar_repo(&repo)?;
    let plan = plan(app);
    let nuevos = origenes_nuevos(app, &plan);
    if !app.config.contexto.confirmado || !nuevos.is_empty() {
        if !si {
            if app.config.contexto.confirmado {
                bail!("hay orígenes nuevos sin revisar ({}): mira la lista con `brainhud contexto ver` y acéptala con `brainhud contexto subir --si`", nuevos.join(", "));
            }
            return Ok(format!("{}\nRevisa la lista. Para subirla (y que se suba sola al cerrar cada sesión): `brainhud contexto subir --si`.", mostrar(app, &plan)));
        }
        exigir_privado(&repo)?;
        app.config.contexto.confirmado = true;
        let mut todos: BTreeSet<String> = app.config.contexto.origenes.iter().cloned().collect();
        todos.extend(origenes(&plan));
        app.config.contexto.origenes = todos.into_iter().collect();
        app.config.guardar(&app.datos).context("guardar la config")?;
    }
    exigir_privado(&repo)?;
    let Some(_cerrojo) = Cerrojo::tomar(&app.datos)? else {
        return Ok("la bóveda ya se está usando en otro proceso; se sube en la próxima".into());
    };
    let mut ultimo = None;
    for _ in 0..INTENTOS {
        // El plan se rehace en cada intento: el anterior pudo traer a esta PC lo de otra.
        let plan = self::plan(app);
        let clon = al_dia(app, &repo)?;
        let cuenta = sincronizar(app, &clon, &plan)?;
        crate::equipo::dejar_ficha(app, &clon)?;
        escribir(&clon, "README.md", &readme(&plan))?;
        let quitados = limpiar_clon(app, &clon)?;
        correr(git(&clon).arg("add").arg("-A").arg("--").args(RUTAS_GIT.iter().filter(|r| clon.join(r).exists())), "git add")?;
        if correr(git(&clon).args(["diff", "--cached", "--name-only"]), "git diff")?.trim().is_empty() {
            anotar_base(app, &clon, plan.archivos.iter().map(|a| a.destino.as_str()))?;
            let _ = fs::remove_file(app.datos.join(ERROR));
            crate::equipo::anotar_sincro(app);
            return Ok(format!("bóveda al día en {repo} ({} archivo(s), nada que subir{})", plan.archivos.len(), cuenta.resumen()));
        }
        let mensaje = format!("chore: sincronizar contexto ({} archivo(s))", plan.archivos.len());
        correr(git(&clon).args(["commit", "-q", "-m", &mensaje]), "git commit")?;
        match correr(git(&clon).args(["push", "-q", "-u", "origin", "HEAD"]), "subir la bóveda de contexto") {
            Ok(_) => {
                anotar_base(app, &clon, plan.archivos.iter().map(|a| a.destino.as_str()))?;
                let _ = fs::remove_file(app.datos.join(ERROR));
                crate::equipo::anotar_sincro(app);
                let extra = if quitados > 0 { format!("; se quitaron {quitados} del repo (siguen en su historial de git)") } else { String::new() };
                return Ok(format!("contexto subido a {repo}: {} archivo(s), {} fuera o recortados{}{extra}", plan.archivos.len(), plan.excluidos.len(), cuenta.resumen()));
            }
            // Otra PC subió en medio: se trae lo suyo y se vuelve a decidir archivo por archivo.
            Err(e) => ultimo = Some(e),
        }
    }
    Err(ultimo.unwrap_or_else(|| anyhow::anyhow!("no se pudo subir la bóveda")))
}

/// Huellas de cada archivo tal como quedó en el repo la última vez que esta PC sincronizó.
type Base = BTreeMap<String, String>;

fn leer_base(datos: &Path) -> Base {
    fs::read_to_string(datos.join(BASE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Anota como base lo que hay ahora en el clon para esos destinos.
fn anotar_base<'a>(app: &App, clon: &Path, destinos: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut base = leer_base(&app.datos);
    for d in destinos {
        if let Ok(t) = fs::read_to_string(clon.join(d)) {
            base.insert(d.to_string(), huella(&t));
        }
    }
    let json = serde_json::to_string_pretty(&base).context("preparar la base de la bóveda")?;
    brainhud_infraestructura::disco::escribir_atomico(&app.datos.join(BASE), json.as_bytes()).context("guardar la base de la bóveda")
}

/// Cuándo cambió por última vez cada archivo del repo (segundos Unix), con un solo `git log`.
fn fechas_repo(clon: &Path) -> HashMap<String, u64> {
    let mut fechas = HashMap::new();
    let Ok(salida) = correr(git(clon).args(["-c", "core.quotepath=off", "log", "--format=@%ct", "--name-only"]), "git log") else {
        return fechas;
    };
    let mut ahora = 0;
    for l in salida.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match l.strip_prefix('@').and_then(|n| n.parse().ok()) {
            Some(t) => ahora = t,
            None => {
                fechas.entry(l.to_string()).or_insert(ahora);
            }
        }
    }
    fechas
}

fn fecha_de(p: &Path) -> u64 {
    fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// Qué pasó con cada archivo en una subida.
#[derive(Default)]
struct Cuenta {
    traidos: usize,
    combinados: usize,
    gano_local: usize,
    gano_repo: usize,
    sin_traer: usize,
    respaldo: Option<PathBuf>,
}

impl Cuenta {
    fn resumen(&self) -> String {
        let mut partes = Vec::new();
        if self.traidos > 0 {
            partes.push(format!("{} más nuevo(s) de otra PC se dejaron y se trajeron aquí", self.traidos));
        }
        if self.combinados > 0 {
            partes.push(format!("{} índice(s) combinados", self.combinados));
        }
        if self.gano_local > 0 {
            partes.push(format!("{} cambiados en las dos: ganó lo de esta PC, más nuevo (lo otro sigue en el historial de git)", self.gano_local));
        }
        if self.gano_repo > 0 {
            partes.push(format!("{} cambiados en las dos: ganó el repo, más nuevo", self.gano_repo));
        }
        if self.sin_traer > 0 {
            partes.push(format!("{} del repo no se trajeron porque aquí tienen secretos o líneas excluidas", self.sin_traer));
        }
        if let Some(r) = &self.respaldo {
            partes.push(format!("lo reemplazado de esta PC quedó en {}", r.display()));
        }
        partes.iter().map(|p| format!("; {p}")).collect()
    }
}

/// Escribe en el clon lo que toca subir y trae a esta PC lo que el repo tiene más nuevo. Nunca
/// pisa en el repo un cambio de otra PC que esta no haya visto (ver [`brainhud_dominio::sincronia`]).
fn sincronizar(app: &App, clon: &Path, plan: &Plan) -> Result<Cuenta> {
    let base = leer_base(&app.datos);
    let fechas = fechas_repo(clon);
    let mut cuenta = Cuenta::default();
    for a in &plan.archivos {
        let en_repo = fs::read_to_string(clon.join(&a.destino)).ok();
        let local = local_de(app, &a.destino);
        let version_local = Version { texto: &a.contenido, fecha: local.as_deref().map_or(0, fecha_de) };
        let version_repo = en_repo.as_deref().map(|t| Version { texto: t, fecha: fechas.get(&a.destino).copied().unwrap_or(0) });
        match decidir(&a.destino, version_local, version_repo, base.get(&a.destino).map(String::as_str)) {
            Decision::Igual => {}
            Decision::Subir => escribir(clon, &a.destino, &a.contenido)?,
            Decision::GanaLocal => {
                escribir(clon, &a.destino, &a.contenido)?;
                cuenta.gano_local += 1;
            }
            Decision::Traer => {
                let traido = traer(app, &mut cuenta, &a.destino, en_repo.as_deref().unwrap_or_default(), &a.contenido, false)?;
                cuenta.traidos += usize::from(traido);
            }
            Decision::GanaRepo => {
                traer(app, &mut cuenta, &a.destino, en_repo.as_deref().unwrap_or_default(), &a.contenido, true)?;
                cuenta.gano_repo += 1;
            }
            Decision::Combinar(texto) => {
                escribir(clon, &a.destino, &texto)?;
                traer(app, &mut cuenta, &a.destino, &texto, &a.contenido, true)?;
                cuenta.combinados += 1;
            }
        }
    }
    Ok(cuenta)
}

/// El archivo de esta PC que corresponde a un destino del repo, si es una ruta segura.
fn local_de(app: &App, destino: &str) -> Option<PathBuf> {
    let (origen, rel) = origen_de(destino)?;
    let (ruta, base) = lugar(app, &origen, &rel);
    (ruta.starts_with(&base) && sin_enlaces(&base, &ruta)).then_some(ruta)
}

/// Pone en esta PC el texto del repo. Solo si lo local es exactamente lo que se iba a subir: si se
/// le taparon secretos o se le quitaron líneas excluidas, traerlo los borraría de aquí, y se deja.
/// Con `respaldar`, guarda antes lo local en la carpeta de respaldos. Devuelve si lo trajo.
fn traer(app: &App, cuenta: &mut Cuenta, destino: &str, texto: &str, planeado: &str, respaldar: bool) -> Result<bool> {
    let Some(ruta) = local_de(app, destino) else { return Ok(false) };
    let actual = fs::read_to_string(&ruta).unwrap_or_default();
    if canonico(&actual) != canonico(planeado) {
        cuenta.sin_traer += 1;
        return Ok(false);
    }
    if canonico(&actual) == canonico(texto) {
        return Ok(true);
    }
    if respaldar {
        let carpeta = cuenta.respaldo.get_or_insert_with(|| app.datos.join(RESPALDOS).join(fecha_de_hoy())).clone();
        brainhud_infraestructura::disco::escribir_atomico(&carpeta.join(destino), actual.as_bytes()).with_context(|| format!("respaldar {}", ruta.display()))?;
    }
    brainhud_infraestructura::disco::escribir_atomico(&ruta, texto.as_bytes()).with_context(|| format!("traer {}", ruta.display()))?;
    Ok(true)
}

/// Nombre de carpeta para los respaldos de esta subida (segundos Unix: ordena solo).
fn fecha_de_hoy() -> String {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()).to_string()
}

/// Dónde va en esta PC un archivo del repo, y la carpeta de la que no puede salir.
fn lugar(app: &App, origen: &Origen, rel: &str) -> (PathBuf, PathBuf) {
    let base = match origen {
        Origen::Brainhud => app.datos.join("memory"),
        Origen::Claude(c) => carpeta_claude().join("projects").join(c).join("memory"),
        Origen::Skill(n) => carpeta_claude().join("skills").join(n),
    };
    (base.join(rel), base)
}

/// Ninguna carpeta entre `base` y `destino` es un enlace (que llevaría la escritura a otro lado).
fn sin_enlaces(base: &Path, destino: &Path) -> bool {
    let Ok(rel) = destino.strip_prefix(base) else { return false };
    let mut actual = base.to_path_buf();
    for parte in rel.components() {
        actual.push(parte);
        if fs::symlink_metadata(&actual).is_ok_and(|m| m.file_type().is_symlink()) {
            return false;
        }
    }
    true
}

/// Trae el contexto a esta PC. Sin `pisar`, lo que ya existe y es distinto se deja como está.
/// Solo de un repo privado; si es otro repo que el anotado, la subida automática queda pausada
/// hasta revisar la lista otra vez.
pub fn bajar(app: &mut App, repo: &str, pisar: bool) -> Result<String> {
    validar_repo(repo)?;
    exigir_privado(repo)?;
    let Some(_cerrojo) = Cerrojo::tomar(&app.datos)? else {
        bail!("la bóveda ya se está usando en otro proceso; prueba en un momento");
    };
    let clon = al_dia(app, repo)?;
    let (mut nuevos, mut pisados, mut dejados, mut rechazados) = (0, 0, 0, 0);
    let mut iguales = Vec::new();
    for (rel, p) in archivos(&clon) {
        let Some((origen, dentro)) = origen_de(&rel) else { continue };
        let (destino, base) = lugar(app, &origen, &dentro);
        if !destino.starts_with(&base) || !sin_enlaces(&base, &destino) {
            rechazados += 1;
            continue;
        }
        let contenido = fs::read(&p).with_context(|| format!("leer {rel}"))?;
        match fs::read(&destino) {
            Ok(actual) if actual == contenido => {
                iguales.push(rel);
                continue;
            }
            Ok(_) if !pisar => {
                dejados += 1;
                continue;
            }
            Ok(_) => pisados += 1,
            Err(_) => nuevos += 1,
        }
        brainhud_infraestructura::disco::escribir_atomico(&destino, &contenido).with_context(|| format!("escribir {}", destino.display()))?;
        iguales.push(rel);
    }
    anotar_base(app, &clon, iguales.iter().map(String::as_str))?;
    if app.config.contexto.repo.as_deref() != Some(repo) {
        app.config.contexto.repo = Some(repo.to_string());
        app.config.contexto.confirmado = false;
        app.config.contexto.origenes.clear();
        app.config.guardar(&app.datos).context("guardar la config")?;
    }
    let mut aviso = String::new();
    if dejados > 0 {
        aviso.push_str(&format!("; {dejados} ya existían distintos y se dejaron (con --pisar se reemplazan)"));
    }
    if rechazados > 0 {
        aviso.push_str(&format!("; {rechazados} se rechazaron por apuntar fuera de su carpeta"));
    }
    Ok(format!("contexto bajado de {repo}: {nuevos} nuevo(s), {pisados} reemplazado(s){aviso}"))
}

/// Crea el repo privado y lo anota. No sube nada todavía.
pub fn crear(app: &mut App, repo: &str) -> Result<String> {
    validar_repo(repo)?;
    correr(
        Command::new("gh").args(["repo", "create", repo, "--private", "--description", "BrainHUD Context Vault: memory notes, project briefs and skills. Private."]),
        "crear el repo en GitHub",
    )?;
    exigir_privado(repo)?;
    app.config.contexto.repo = Some(repo.to_string());
    app.config.contexto.confirmado = false;
    app.config.contexto.origenes.clear();
    app.config.guardar(&app.datos).context("guardar la config")?;
    Ok(format!("bóveda privada {repo} creada. Revisa qué subiría con `brainhud contexto subir`."))
}

/// Al cerrar una sesión: sube en segundo plano, solo si hay repo, la persona aceptó la lista y lo quiere automático.
pub fn toca_subir(app: &App) -> bool {
    let c = &app.config.contexto;
    c.repo.is_some() && c.automatico && c.confirmado
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_repo_tiene_que_ser_dueno_barra_nombre_sin_opciones_escondidas() {
        assert!(validar_repo("usuario/brainhud-context-vault").is_ok());
        assert!(validar_repo("a_b/c.d").is_ok());
        for malo in ["solo", "a/b/c", "-x/y", "a/--web", "a/b c", "../x", "a/"] {
            assert!(validar_repo(malo).is_err(), "{malo}");
        }
    }

    #[test]
    fn reconoce_el_repo_del_clon_por_su_url() {
        assert_eq!(repo_de_url("https://github.com/Dueno/Boveda.git\n"), "dueno/boveda");
        assert_eq!(repo_de_url("git@github.com:dueno/boveda.git"), "dueno/boveda");
        assert_ne!(repo_de_url("https://github.com/otro/boveda"), "dueno/boveda");
    }

    #[test]
    fn solo_viajan_textos_chicos_y_no_las_carpetas_ocultas() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("sub")).unwrap();
        fs::create_dir_all(d.path().join(".git")).unwrap();
        fs::write(d.path().join("a.md"), "x").unwrap();
        fs::write(d.path().join("sub/b.py"), "x").unwrap();
        fs::write(d.path().join("foto.png"), "x").unwrap();
        fs::write(d.path().join(".git/config"), "x").unwrap();
        fs::write(d.path().join("grande.md"), vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        let mut v: Vec<String> = archivos(d.path()).into_iter().map(|(r, _)| r).collect();
        v.sort();
        assert_eq!(v, vec!["a.md", "sub/b.py"]);
    }

    #[test]
    fn el_cerrojo_es_de_uno_solo_y_cada_uno_suelta_solo_el_suyo() {
        let d = tempfile::tempdir().unwrap();
        let primero = Cerrojo::tomar(d.path()).unwrap().expect("libre");
        assert!(Cerrojo::tomar(d.path()).unwrap().is_none(), "ocupado");
        drop(primero);
        let segundo = Cerrojo::tomar(d.path()).unwrap().expect("se soltó");
        fs::write(d.path().join(CERROJO), "de otro").unwrap();
        drop(segundo);
        assert!(d.path().join(CERROJO).exists(), "no borra un cerrojo que ya no es suyo");
    }

    #[test]
    fn no_escribe_a_traves_de_una_ruta_que_sale_de_su_carpeta() {
        let d = tempfile::tempdir().unwrap();
        assert!(sin_enlaces(d.path(), &d.path().join("a/b.md")));
        assert!(!sin_enlaces(&d.path().join("x"), &d.path().join("y/b.md")));
    }
}
