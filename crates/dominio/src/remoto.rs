//! Reglas del acceso remoto (`brainhud serve`): qué herramientas se pueden usar con cada
//! alcance, qué proyectos ve un cliente remoto, qué archivos nunca se sirven, cómo se tapan
//! los secretos en el texto, cuántos pedidos por minuto y qué se anota en la auditoría.
//! Todo puro: sin red, sin disco, con la hora inyectada.

use std::collections::VecDeque;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Lo que puede hacer una clave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alcance {
    /// Consultar: sobre, buscar código, proyectos, mapa, impacto…
    Lectura,
    /// Guardar notas (`recordar`). Va aparte de la lectura.
    Recordar,
}

/// Una clave de acceso remoto tal como se guarda: solo su huella (SHA-256), nunca la clave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaveRemota {
    pub nombre: String,
    /// SHA-256 de la clave, en hexadecimal.
    pub huella: String,
    pub alcances: Vec<Alcance>,
    pub creada: i64,
    /// Cuándo se revocó; una clave revocada ya no abre nada.
    #[serde(default)]
    pub revocada: Option<i64>,
}

impl ClaveRemota {
    pub fn vigente(&self) -> bool {
        self.revocada.is_none()
    }
}

/// Nombre válido para una clave: corto, sin espacios raros (sale en la auditoría).
pub fn nombre_de_clave_valido(nombre: &str) -> bool {
    !nombre.is_empty()
        && nombre.len() <= 40
        && nombre.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Compara dos huellas en tiempo constante (no delata por cuánto tarda cuántos caracteres coinciden).
pub fn huellas_iguales(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Herramientas que no escriben nada: las únicas del alcance `Lectura`.
pub const HERRAMIENTAS_LECTURA: &[&str] =
    &["sobre", "buscar_codigo", "ver_codigo", "proyectos", "mapa_repo", "impacto", "parecidas"];

/// Herramientas que escriben, cada una con el alcance que pide.
pub const HERRAMIENTAS_ESCRITURA: &[(&str, Alcance)] = &[("recordar", Alcance::Recordar)];

/// Si una herramienta se puede usar con estos alcances. Lo que no está en ninguna lista
/// (permiso, conceder_permiso, anexar_contexto…) nunca se sirve en remoto.
pub fn herramienta_permitida(nombre: &str, alcances: &[Alcance]) -> bool {
    if HERRAMIENTAS_LECTURA.contains(&nombre) {
        return alcances.contains(&Alcance::Lectura);
    }
    HERRAMIENTAS_ESCRITURA
        .iter()
        .any(|(h, a)| *h == nombre && alcances.contains(a))
}

/// Proyectos que puede ver un cliente remoto (por id o por nombre, sin distinguir mayúsculas).
/// Vacía = ninguno: el acceso remoto nunca abre todo por omisión.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListaProyectos(pub Vec<String>);

impl ListaProyectos {
    pub fn permite(&self, id: &str, nombre: &str) -> bool {
        self.0
            .iter()
            .any(|p| p.eq_ignore_ascii_case(id) || p.eq_ignore_ascii_case(nombre))
    }

    pub fn vacia(&self) -> bool {
        self.0.is_empty()
    }
}

/// Si `texto` nombra `palabra` como palabra entera (sin distinguir mayúsculas).
fn nombra(texto: &str, palabra: &str) -> bool {
    let palabra = palabra.trim();
    if palabra.chars().count() < 3 {
        return false;
    }
    let t = texto.to_lowercase();
    let w = palabra.to_lowercase();
    let es_letra = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    t.match_indices(&w).any(|(i, _)| {
        let antes = t[..i].chars().next_back().is_none_or(|c| !es_letra(c));
        let despues = t[i + w.len()..].chars().next().is_none_or(|c| !es_letra(c));
        antes && despues
    })
}

/// Si una nota se puede servir en remoto.
/// - Nota de un proyecto: solo si ese proyecto está permitido.
/// - Nota general (memoria del usuario): solo con `incluir_memoria`, si nombra algún proyecto
///   permitido y NINGUNO oculto (así no se filtran nombres ni decisiones de lo que no se compartió).
pub fn nota_visible(
    proyecto_de_la_nota: Option<&str>,
    texto: &str,
    permitidos: &[(String, String)],
    ocultos: &[(String, String)],
    incluir_memoria: bool,
) -> bool {
    if let Some(p) = proyecto_de_la_nota {
        return permitidos.iter().any(|(id, nombre)| p.eq_ignore_ascii_case(id) || p.eq_ignore_ascii_case(nombre));
    }
    if !incluir_memoria {
        return false;
    }
    let menciona = |l: &[(String, String)]| l.iter().any(|(id, nombre)| nombra(texto, id) || nombra(texto, nombre));
    menciona(permitidos) && !menciona(ocultos)
}

/// Archivos que nunca se indexan ni se sirven en remoto: llaves, credenciales y `.env`.
pub fn es_archivo_secreto(ruta: &str) -> bool {
    let ruta = ruta.replace('\\', "/").to_ascii_lowercase();
    let nombre = ruta.rsplit('/').next().unwrap_or("");
    ruta.contains("/.ssh/")
        || nombre == ".env"
        || nombre.starts_with(".env.")
        || nombre.ends_with(".env")
        || nombre.starts_with("id_rsa")
        || nombre.starts_with("id_ed25519")
        || nombre.starts_with("id_ecdsa")
        || nombre.starts_with("credentials")
        || nombre.starts_with("secrets")
        || nombre.starts_with("service-account")
        || [".pem", ".key", ".p12", ".pfx", ".keystore", ".jks", ".asc", ".gpg"]
            .iter()
            .any(|e| nombre.ends_with(e))
        || [".npmrc", ".pypirc", ".netrc", ".git-credentials", ".htpasswd"].contains(&nombre)
}

/// Tapa secretos reconocibles en un texto antes de servirlo.
pub struct Redactor {
    patrones: Vec<Regex>,
    /// `nombre = "valor"` (entre comillas) con nombre de secreto.
    entre_comillas: Regex,
    /// Líneas estilo `.env`: `NOMBRE=valor` solas en su línea.
    estilo_env: Regex,
}

pub const TAPADO: &str = "«secreto tapado»";

/// Palabras que delatan un secreto en el nombre de una variable o campo.
const NOMBRE_SECRETO: &str =
    "(?:password|passwd|contrase[ñn]a|secret|token|api[_-]?key|private[_-]?key|access[_-]?key|client[_-]?secret)";

impl Default for Redactor {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl Redactor {
    pub fn nuevo() -> Self {
        let p = |r: &str| Regex::new(r).expect("patrón de secreto inválido");
        Self {
            patrones: vec![
                // Bloques de llave privada.
                p(r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----"),
                // AWS, GitHub, Slack, Stripe, OpenAI/Anthropic, Google.
                p(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
                p(r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{30,}\b"),
                p(r"\bgithub_pat_[A-Za-z0-9_]{40,}\b"),
                p(r"\bxox[abprs]-[A-Za-z0-9-]{10,}\b"),
                p(r"\b(?:sk|rk|pk)_(?:live|test)_[A-Za-z0-9]{16,}\b"),
                p(r"\bsk-(?:ant-)?[A-Za-z0-9_-]{20,}\b"),
                p(r"\bAIza[0-9A-Za-z_-]{35}\b"),
                // JWT.
                p(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b"),
            ],
            entre_comillas: p(&format!(r#"(?i)\b([A-Za-z0-9_.-]*{NOMBRE_SECRETO}[A-Za-z0-9_.-]*["']?\s*[:=]\s*)(["'])([^"'\s]{{6,}})(["'])"#)),
            estilo_env: p(&format!(r"(?im)^(\s*(?:export\s+)?[A-Z0-9_]*{NOMBRE_SECRETO}[A-Z0-9_]*\s*=\s*)([^\s#]{{6,}})\s*$")),
        }
    }

    pub fn redactar(&self, texto: &str) -> String {
        let mut out = texto.to_string();
        for r in &self.patrones {
            out = r.replace_all(&out, TAPADO).into_owned();
        }
        let out = self
            .entre_comillas
            .replace_all(&out, |c: &regex::Captures| format!("{}{}{TAPADO}{}", &c[1], &c[2], &c[4]))
            .into_owned();
        self.estilo_env
            .replace_all(&out, |c: &regex::Captures| format!("{}{TAPADO}", &c[1]))
            .into_owned()
    }
}

/// Ventana deslizante de pedidos por minuto, por clave.
#[derive(Debug, Clone)]
pub struct Limitador {
    maximo: usize,
    ventana_s: i64,
    pedidos: VecDeque<i64>,
}

impl Limitador {
    pub fn por_minuto(maximo: usize) -> Self {
        Self { maximo: maximo.max(1), ventana_s: 60, pedidos: VecDeque::new() }
    }

    /// `true` si el pedido entra (y lo cuenta); `false` si pasa el tope.
    pub fn permitir(&mut self, ahora: i64) -> bool {
        while self.pedidos.front().is_some_and(|t| ahora - t >= self.ventana_s) {
            self.pedidos.pop_front();
        }
        if self.pedidos.len() >= self.maximo {
            return false;
        }
        self.pedidos.push_back(ahora);
        true
    }
}

/// Una nota que un agente remoto quiere guardar. No entra a la memoria hasta que el dueño la
/// aprueba (o su proyecto está en `auto_aprobar`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Propuesta {
    pub id: String,
    /// Nombre de la clave que la mandó (el origen: `fuente: agente`).
    pub fuente: String,
    pub nombre: String,
    pub descripcion: String,
    pub cuerpo: String,
    pub tipo: String,
    pub proyecto: Option<String>,
    pub cuando: i64,
    /// Nota existente que se le parece (ruta y puntaje), para decidir si suma o duplica.
    pub parecida: Option<(String, f64)>,
}

pub const MAX_CUERPO_PROPUESTA: usize = 20_000;
/// Desde este parecido la propuesta se descarta: ya está anotado.
pub const PARECIDO_DUPLICADO: f64 = 0.85;

/// Revisa una propuesta antes de encolarla. `Err` con el motivo para el agente remoto.
pub fn validar_propuesta(p: &Propuesta, permitidos: &ListaProyectos) -> Result<(), String> {
    if p.nombre.trim().is_empty() || p.nombre.chars().count() > 80 {
        return Err("el nombre va de 1 a 80 letras".into());
    }
    if p.descripcion.trim().is_empty() || p.descripcion.chars().count() > 300 {
        return Err("la descripción va de 1 a 300 letras".into());
    }
    if p.cuerpo.trim().is_empty() || p.cuerpo.len() > MAX_CUERPO_PROPUESTA {
        return Err(format!("el cuerpo va de 1 a {MAX_CUERPO_PROPUESTA} caracteres"));
    }
    if let Some(proy) = &p.proyecto {
        if !permitidos.permite(proy, proy) {
            return Err("ese proyecto no está compartido contigo".into());
        }
    }
    if let Some((ruta, puntaje)) = &p.parecida {
        if *puntaje >= PARECIDO_DUPLICADO {
            return Err(format!("ya está anotado casi igual en «{ruta}»: no se repite"));
        }
    }
    Ok(())
}

/// Si la propuesta entra directo a la memoria (su proyecto está en `auto_aprobar`).
pub fn se_aprueba_sola(p: &Propuesta, auto_aprobar: &ListaProyectos) -> bool {
    p.proyecto.as_deref().is_some_and(|proy| auto_aprobar.permite(proy, proy))
}

/// Una línea de auditoría: quién, qué herramienta, sobre qué proyecto y cómo terminó. Nunca
/// guarda el contenido de la consulta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntradaAuditoria {
    pub cuando: i64,
    pub clave: String,
    pub metodo: String,
    pub herramienta: Option<String>,
    pub proyecto: Option<String>,
    pub resultado: ResultadoAuditoria,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultadoAuditoria {
    Ok,
    SinClave,
    ClaveInvalida,
    Denegado,
    Limitado,
    Error,
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_lectura_no_abre_herramientas_que_escriben() {
        let lectura = [Alcance::Lectura];
        assert!(herramienta_permitida("sobre", &lectura));
        assert!(herramienta_permitida("buscar_codigo", &lectura));
        assert!(!herramienta_permitida("recordar", &lectura));
        assert!(!herramienta_permitida("conceder_permiso", &lectura));
        assert!(!herramienta_permitida("anexar_contexto", &[Alcance::Lectura, Alcance::Recordar]));
        assert!(herramienta_permitida("recordar", &[Alcance::Recordar]));
        assert!(!herramienta_permitida("sobre", &[Alcance::Recordar]));
    }

    #[test]
    fn la_lista_vacia_no_deja_ver_nada() {
        let l = ListaProyectos::default();
        assert!(!l.permite("brainhud", "BrainHUD"));
        let l = ListaProyectos(vec!["brainhud".into()]);
        assert!(l.permite("x", "BrainHUD"));
        assert!(!l.permite("otro", "Otro"));
    }

    #[test]
    fn reconoce_archivos_secretos() {
        for r in [
            "/p/.env",
            "/p/.env.local",
            "/p/prod.env",
            "C:\\p\\llave.pem",
            "/p/certs/servidor.key",
            "/home/u/.ssh/config",
            "/p/credentials.json",
            "/p/service-account-123.json",
            "/p/.npmrc",
        ] {
            assert!(es_archivo_secreto(r), "{r}");
        }
        for r in ["/p/src/main.rs", "/p/README.md", "/p/environment.ts", "/p/teclado.dart"] {
            assert!(!es_archivo_secreto(r), "{r}");
        }
    }

    #[test]
    fn tapa_secretos_y_deja_el_resto() {
        let r = Redactor::nuevo();
        let t = "API_KEY=\"abcdef123456\"\nnombre = \"Ana\"\nghp_0123456789abcdefghijklmnopqrstuvwxyz\nfn guardar() {}";
        let o = r.redactar(t);
        assert!(!o.contains("abcdef123456"), "{o}");
        assert!(!o.contains("ghp_0123456789"), "{o}");
        assert!(o.contains("nombre = \"Ana\""));
        assert!(o.contains("fn guardar() {}"));
        assert!(o.contains("API_KEY="));
        let llave = "-----BEGIN RSA PRIVATE KEY-----\nMIIEow\n-----END RSA PRIVATE KEY-----";
        assert_eq!(r.redactar(llave), TAPADO);
        // El código que solo nombra un secreto no se toca.
        assert_eq!(r.redactar("let token = obtener_token();"), "let token = obtener_token();");
        assert_eq!(r.redactar("password: input.value,"), "password: input.value,");
        // Pero un .env, sí.
        assert_eq!(r.redactar("DB_PASSWORD=hunter22secreto"), format!("DB_PASSWORD={TAPADO}"));
        assert!(!r.redactar("{\"client_secret\": \"abc123xyz789\"}").contains("abc123xyz789"));
    }

    #[test]
    fn una_nota_general_solo_se_ve_si_no_nombra_lo_oculto() {
        let p = |a: &str| (a.to_string(), a.to_string());
        let permitidos = [p("brainhud")];
        let ocultos = [p("tienda"), p("huerto")];
        let v = |proy: Option<&str>, t: &str, mem: bool| nota_visible(proy, t, &permitidos, &ocultos, mem);
        assert!(v(Some("brainhud"), "lo que sea", false));
        assert!(!v(Some("tienda"), "brainhud", true));
        assert!(v(None, "En BrainHUD decidí usar SQLite.", true));
        assert!(!v(None, "En BrainHUD decidí usar SQLite.", false), "memoria apagada");
        assert!(!v(None, "BrainHUD y la tienda comparten cobros.", true), "nombra un oculto");
        assert!(!v(None, "Prefiero respuestas cortas.", true), "no nombra ningún permitido");
        // «huertos» no es «huerto».
        assert!(v(None, "brainhud y los huertos", true));
    }

    #[test]
    fn claves_nombres_y_huellas() {
        assert!(nombre_de_clave_valido("agente"));
        assert!(!nombre_de_clave_valido("mi clave"));
        assert!(!nombre_de_clave_valido(""));
        assert!(huellas_iguales("abc", "abc"));
        assert!(!huellas_iguales("abc", "abd"));
        assert!(!huellas_iguales("abc", "abcd"));
    }

    fn propuesta() -> Propuesta {
        Propuesta {
            id: "1".into(),
            fuente: "agente".into(),
            nombre: "cobros".into(),
            descripcion: "cómo se cobra".into(),
            cuerpo: "con pasarela propia".into(),
            tipo: "project".into(),
            proyecto: Some("tienda".into()),
            cuando: 1,
            parecida: None,
        }
    }

    #[test]
    fn las_propuestas_se_validan_y_las_duplicadas_no_entran() {
        let permitidos = ListaProyectos(vec!["tienda".into()]);
        assert!(validar_propuesta(&propuesta(), &permitidos).is_ok());
        let oculto = Propuesta { proyecto: Some("boveda".into()), ..propuesta() };
        assert!(validar_propuesta(&oculto, &permitidos).is_err());
        let vacia = Propuesta { cuerpo: " ".into(), ..propuesta() };
        assert!(validar_propuesta(&vacia, &permitidos).is_err());
        let duplicada = Propuesta { parecida: Some(("/m/cobros.md".into(), 0.9)), ..propuesta() };
        assert!(validar_propuesta(&duplicada, &permitidos).unwrap_err().contains("ya está anotado"));
        let parecida = Propuesta { parecida: Some(("/m/cobros.md".into(), 0.5)), ..propuesta() };
        assert!(validar_propuesta(&parecida, &permitidos).is_ok());
    }

    #[test]
    fn solo_se_aprueban_solas_las_de_proyectos_en_auto_aprobar() {
        let auto = ListaProyectos(vec!["tienda".into()]);
        assert!(se_aprueba_sola(&propuesta(), &auto));
        assert!(!se_aprueba_sola(&Propuesta { proyecto: None, ..propuesta() }, &auto));
        assert!(!se_aprueba_sola(&propuesta(), &ListaProyectos::default()));
    }

    #[test]
    fn el_limitador_corta_y_se_recupera() {
        let mut l = Limitador::por_minuto(2);
        assert!(l.permitir(0));
        assert!(l.permitir(10));
        assert!(!l.permitir(20));
        assert!(l.permitir(61));
    }
}
