//! Arma las piezas: carpeta de datos, config, almacén, fuente y extractor.

use brainhud_dominio::puertos::RepositorioAportes;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};

use brainhud_aplicacion::indexar::{Indexar, InformeIndexado};
use brainhud_dominio::puertos::{Reloj, RepositorioCodigo, RepositorioNotas};
use brainhud_infraestructura::config::{carpeta_datos, normalizar, Config};
use brainhud_infraestructura::arbol::ExtractorArbol;
use brainhud_infraestructura::fuente::FuenteDisco;
use brainhud_infraestructura::sqlite::AlmacenSqlite;
use brainhud_infraestructura::RelojSistema;

pub struct App {
    pub datos: PathBuf,
    pub config: Config,
    pub almacen: AlmacenSqlite,
}

impl App {
    pub fn abrir() -> Result<Self> {
        let datos = carpeta_datos();
        fs::create_dir_all(&datos).with_context(|| format!("no pude crear {}", datos.display()))?;
        let config = Config::cargar(&datos);
        let almacen = AlmacenSqlite::abrir(&datos.join("brainhud.db")).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Self { datos, config, almacen })
    }

    /// Un App sobre otra carpeta de datos (el índice remoto de `serve`), con la config dada.
    pub fn abrir_en(datos: PathBuf, config: Config) -> Result<Self> {
        fs::create_dir_all(&datos).with_context(|| format!("no pude crear {}", datos.display()))?;
        let almacen = AlmacenSqlite::abrir(&datos.join("brainhud.db")).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Self { datos, config, almacen })
    }

    /// Métricas de lo que BrainHUD entregó en los últimos `dias` días.
    pub fn metricas(&self, dias: i64) -> anyhow::Result<brainhud_dominio::metricas::Metricas> {
        use brainhud_dominio::puertos::RepositorioAprendizaje;
        let desde = self.ahora() - dias.max(1) * 86_400;
        let aportes = self.almacen.aportes_desde(desde).map_err(|e| anyhow::anyhow!("{e}"))?;
        let toques: Vec<_> = self
            .almacen
            .toques_recientes(0, desde, 500_000)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        Ok(brainhud_dominio::metricas::calcular(&aportes, &toques, desde))
    }

    /// Lo que gastaron las sesiones de Claude en los últimos `dias` días, según ECC (si lo midió).
    pub fn costos(&self, dias: i64) -> Option<brainhud_dominio::ecc::ResumenCostos> {
        let ecc = brainhud_infraestructura::ecc::EccDisco::del_sistema();
        let desde = self.ahora() - dias.max(1) * 86_400;
        brainhud_aplicacion::costos::ResumirCostos { fuente: &ecc }.ejecutar(desde).ok().flatten()
    }

    /// Métricas propias y, si ECC midió el gasto, los costos (`costos`), en un solo JSON.
    pub fn metricas_json(&self, dias: i64) -> anyhow::Result<serde_json::Value> {
        let mut v = serde_json::to_value(self.metricas(dias)?)?;
        v["costos"] = serde_json::to_value(self.costos(dias))?;
        Ok(v)
    }

    /// Carpeta raíz de un proyecto por su id (vacía si no se conoce).
    pub fn almacen_raiz(&self, proyecto: &str) -> String {
        use brainhud_dominio::puertos::RepositorioProyectos;
        self.almacen.proyecto(proyecto).ok().flatten().map(|p| p.proyecto.raiz).unwrap_or_default()
    }

    pub fn ahora(&self) -> i64 {
        RelojSistema.ahora()
    }

    /// Carpeta de skills propias: `<plugin>/skills`, junto a `bin/`.
    pub fn skills_propias() -> Option<PathBuf> {
        if let Some(r) = std::env::var_os("CLAUDE_PLUGIN_ROOT") {
            let p = PathBuf::from(r).join("skills");
            if p.is_dir() {
                return Some(p);
            }
        }
        let exe = std::env::current_exe().ok()?;
        for anc in exe.ancestors().skip(1).take(4) {
            let p = anc.join("skills");
            if p.is_dir() && anc.join(".claude-plugin").is_dir() {
                return Some(p);
            }
        }
        None
    }

    pub fn indexar(&self, solo: Option<String>, progreso: &mut dyn FnMut(&str)) -> Result<InformeIndexado> {
        let _cerrojo = Cerrojo::tomar(&self.datos)?;
        let fuente = FuenteDisco::new(self.config.clone(), Self::skills_propias())
            .con_carpetas_vistas(self.carpetas_vistas())
            .con_datos(self.datos.clone());
        let extractor = ExtractorArbol::new();
        let hilos = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(12);
        let caso = Indexar { almacen: &self.almacen, fuente: &fuente, extractor: &extractor, solo_proyecto: solo, hilos };
        let inf = caso.ejecutar(progreso).map_err(|e| anyhow::anyhow!("{e}"))?;
        self.almacen.poner_meta("indexado", &self.ahora().to_string()).ok();
        // Mantenimiento: toques de más de 90 días.
        self.almacen.podar_toques(self.ahora() - 90 * 86_400).ok();
        self.almacen.podar_actividad(self.ahora() - 2 * 86_400).ok();
        Ok(inf)
    }

    /// Carpetas de trabajo que vieron los hooks, de la más nueva a la más vieja.
    pub fn carpetas_vistas(&self) -> Vec<String> {
        self.almacen.meta("carpetas_vistas").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }

    /// Anota una carpeta de trabajo. Devuelve `true` si no se conocía.
    pub fn ver_carpeta(&self, cwd: &str) -> bool {
        let cwd = normalizar(std::path::Path::new(cwd));
        if cwd.is_empty() {
            return false;
        }
        let mut v = self.carpetas_vistas();
        let nueva = !v.iter().any(|c| c.eq_ignore_ascii_case(&cwd));
        v.retain(|c| !c.eq_ignore_ascii_case(&cwd));
        v.insert(0, cwd);
        v.truncate(200);
        if let Ok(t) = serde_json::to_string(&v) {
            self.almacen.poner_meta("carpetas_vistas", &t).ok();
        }
        nueva
    }

    /// Si el índice todavía no sirve (nunca se indexó o es el primer indexado y sigue corriendo),
    /// una línea que lo explique: así un «no encontré nada» no se lee como «no existe».
    pub fn aviso_indice(&self) -> Option<String> {
        let indexando = Cerrojo::ocupado(&self.datos);
        match (self.edad_indice(), indexando) {
            (None, true) => Some(
                "BrainHUD está indexando por primera vez los proyectos y la memoria; hasta que termine (unos minutos) los resultados estarán incompletos."
                    .into(),
            ),
            (None, false) => Some("BrainHUD todavía no indexó nada: corre `brainhud indexar` (o /brainhud:indexar).".into()),
            _ => None,
        }
    }

    /// Segundos desde el último indexado (o `None` si nunca).
    pub fn edad_indice(&self) -> Option<i64> {
        self.almacen.meta("indexado").and_then(|v| v.parse::<i64>().ok()).map(|t| self.ahora() - t)
    }

    /// Una ruta que BrainHUD conoce (nota o archivo de código indexado).
    pub fn ruta_conocida(&self, ruta: &str) -> Option<String> {
        let r = ruta.replace('\\', "/");
        if let Ok(Some(n)) = self.almacen.nota(&r) {
            return Some(n.ruta);
        }
        if let Ok(s) = self.almacen.simbolos_de_archivo(&r) {
            if let Some(x) = s.first() {
                return Some(x.ruta.clone());
            }
        }
        None
    }

    /// Lanza un indexado en segundo plano, sin ventana, si el índice está viejo.
    pub fn indexar_en_fondo_si_viejo(&self, max_edad: i64) {
        if self.edad_indice().is_some_and(|e| e < max_edad) || Cerrojo::ocupado(&self.datos) {
            return;
        }
        Self::en_fondo(&["indexar", "--silencioso"]);
    }

    /// Indexa y analiza los proyectos (una memoria por proyecto), en segundo plano.
    pub fn indexar_y_analizar_en_fondo(&self) {
        if !Cerrojo::ocupado(&self.datos) {
            Self::en_fondo(&["indexar", "--silencioso", "--analizar"]);
        }
    }

    /// Sube el repo de contexto en segundo plano (al cerrar una sesión).
    pub fn subir_contexto_en_fondo(&self) {
        Self::en_fondo(&["contexto", "subir", "--silencioso"]);
    }

    fn en_fondo(args: &[&str]) {
        let Ok(exe) = std::env::current_exe() else { return };
        let mut cmd = std::process::Command::new(exe);
        cmd.args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
        }
        // En macOS/Linux, en su propio grupo: así no muere con el hook que lo lanzó.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let _ = cmd.spawn();
    }
}

/// Evita dos indexados a la vez. Un cerrojo de más de 30 minutos se da por muerto.
pub struct Cerrojo(PathBuf);

impl Cerrojo {
    fn ruta(datos: &std::path::Path) -> PathBuf {
        datos.join("indexando.lock")
    }

    pub fn ocupado(datos: &std::path::Path) -> bool {
        fs::metadata(Self::ruta(datos))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|e| e < Duration::from_secs(30 * 60))
    }

    pub fn tomar(datos: &std::path::Path) -> Result<Self> {
        let r = Self::ruta(datos);
        if Self::ocupado(datos) {
            anyhow::bail!("ya hay un indexado en curso ({}); si no es así, borra ese archivo", normalizar(&r));
        }
        fs::write(&r, std::process::id().to_string())?;
        Ok(Self(r))
    }
}

impl Drop for Cerrojo {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
