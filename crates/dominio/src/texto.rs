//! Reglas de texto: normalizar, partir identificadores, sacar raíces y expandir
//! consultas. Lo mismo se aplica al indexar y al buscar, así que lo que importa
//! es que sea parejo, no que sea lingüística perfecta.

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

/// Quita tildes y pasa a minúsculas (solo letras latinas comunes).
pub fn plegar(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'a',
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

/// Palabras crudas de un texto: separa por todo lo que no es letra o dígito y además
/// parte `camelCase`, `PascalCase` y `snake_case`. Devuelve en minúsculas sin tildes.
/// Un identificador compuesto también se devuelve entero (`guardarpartida`).
pub fn palabras(texto: &str) -> Vec<String> {
    let mut out = Vec::new();
    for trozo in texto.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        if trozo.is_empty() {
            continue;
        }
        let partes = partir_identificador(trozo);
        if partes.len() > 1 {
            let entero: String = partes.concat();
            if entero.len() <= 40 {
                out.push(entero);
            }
        }
        out.extend(partes);
    }
    out
}

fn partir_identificador(trozo: &str) -> Vec<String> {
    let mut partes: Vec<String> = Vec::new();
    for seg in trozo.split('_').filter(|s| !s.is_empty()) {
        let cs: Vec<char> = seg.chars().collect();
        let mut actual = String::new();
        for i in 0..cs.len() {
            let c = cs[i];
            if i > 0 && !actual.is_empty() {
                let prev = cs[i - 1];
                let sig = cs.get(i + 1).copied();
                let corte = (c.is_uppercase() && prev.is_lowercase())
                    || (c.is_uppercase() && prev.is_uppercase() && sig.is_some_and(|s| s.is_lowercase()))
                    || (c.is_ascii_digit() != prev.is_ascii_digit());
                if corte {
                    partes.push(std::mem::take(&mut actual));
                }
            }
            actual.push(plegar(c));
        }
        if !actual.is_empty() {
            partes.push(actual);
        }
    }
    partes
}

const VACIAS: &[&str] = &[
    // español
    "de", "la", "que", "el", "en", "y", "a", "los", "del", "se", "las", "por", "un", "para", "con", "no", "una",
    "su", "al", "lo", "como", "mas", "pero", "sus", "le", "ya", "o", "este", "si", "porque", "esta", "entre",
    "cuando", "muy", "sin", "sobre", "tambien", "me", "hasta", "hay", "donde", "quien", "desde", "todo", "nos",
    "durante", "todos", "uno", "les", "ni", "contra", "otros", "ese", "eso", "ante", "ellos", "e", "esto", "mi",
    "antes", "algunos", "unos", "yo", "otro", "otras", "otra", "tanto", "esa", "estos", "mucho", "quienes",
    "nada", "muchos", "cual", "poco", "ella", "estar", "estas", "algunas", "algo", "nosotros", "es", "son", "fue",
    "ser", "hace", "hacer", "tiene", "tengo", "puedo", "quiero", "dame", "haz", "ahi", "aqui", "asi", "cada",
    "solo", "va", "vamos", "sea", "tu", "te", "dime", "ya",
    // inglés
    "the", "of", "and", "to", "in", "is", "it", "that", "for", "on", "with", "as", "be", "at", "by", "this",
    "an", "are", "or", "from", "was", "but", "not", "have", "has", "had", "do", "does", "did", "how", "what",
    "where", "when", "which", "who", "can", "will", "would", "should", "my", "your", "we", "you", "i", "me", "so",
    "if", "then", "else", "into", "about", "any", "all", "some",
    // ruido de código
    "pub", "fn", "let", "var", "const", "self", "mut", "def", "func", "function", "return", "new", "void",
    "static", "async", "await", "impl", "use", "import", "export", "class", "struct", "enum", "true", "false",
    "null", "none", "nil", "string", "str", "int", "bool", "md", "https", "www", "com",
];

fn vacias() -> &'static HashSet<&'static str> {
    static V: OnceLock<HashSet<&'static str>> = OnceLock::new();
    V.get_or_init(|| VACIAS.iter().copied().collect())
}

pub fn es_vacia(p: &str) -> bool {
    vacias().contains(p)
}

const FINALES: &[&str] = &[
    "aciones", "amientos", "imientos", "amiento", "imiento", "idades", "acion", "mente", "ables", "ibles", "istas",
    "ismos", "adoras", "adores", "adora", "ador", "idad", "able", "ible", "ista", "ismo", "ados", "adas", "idos",
    "idas", "ando", "iendo", "ings", "ing", "ies", "ado", "ada", "ido", "ida", "ers", "ed", "ar", "er", "ir", "es",
    "os", "as", "s", "a", "o", "e",
];

/// Raíz de una palabra: corta un final común si quedan al menos 3 letras
/// (4 para finales largos). Vale para español e inglés a la vez.
pub fn raiz(p: &str) -> String {
    if p.chars().count() <= 3 || p.chars().any(|c| c.is_ascii_digit()) {
        return p.to_string();
    }
    for f in FINALES {
        if let Some(r) = p.strip_suffix(f) {
            let minimo = if f.len() >= 4 { 4 } else { 3 };
            if r.chars().count() >= minimo {
                if *f == "ies" {
                    return format!("{r}y");
                }
                return r.to_string();
            }
        }
    }
    p.to_string()
}

/// Términos indexables de un texto: palabras sin vacías, en raíz.
pub fn terminos(texto: &str) -> Vec<String> {
    palabras(texto)
        .into_iter()
        .filter(|p| p.chars().count() >= 2 && p.len() <= 40 && !es_vacia(p))
        .map(|p| raiz(&p))
        .collect()
}

/// Texto listo para guardar en una columna FTS: términos separados por espacio.
pub fn indexable(texto: &str) -> String {
    terminos(texto).join(" ")
}

/// Grupos de palabras equivalentes en español e inglés del mundo de la programación,
/// para que «guardar partida» encuentre `save_game`.
const SINONIMOS: &[&[&str]] = &[
    &["guardar", "guardado", "save", "persist", "store", "salvar"],
    &["cargar", "load", "leer", "read", "abrir", "open"],
    &["escribir", "write"],
    &["borrar", "eliminar", "delete", "remove", "quitar"],
    &["crear", "create", "nuevo", "add", "agregar", "insert"],
    &["actualizar", "update", "editar", "edit", "modificar"],
    &["buscar", "search", "find", "query", "consulta", "filtrar", "filter"],
    &["usuario", "user", "cuenta", "account"],
    &["cliente", "customer", "client"],
    &["producto", "product", "articulo", "item"],
    &["precio", "price", "costo", "cost"],
    &["venta", "sale", "sell", "vender"],
    &["compra", "purchase", "buy", "comprar"],
    &["pago", "payment", "pay", "pagar", "cobro", "cobrar", "charge"],
    &["inventario", "inventory", "stock", "existencia"],
    &["caja", "cash", "register", "pos"],
    &["ticket", "recibo", "receipt", "factura", "invoice"],
    &["reporte", "report", "informe"],
    &["permiso", "permission", "rol", "role", "acceso", "access"],
    &["sesion", "session", "login", "auth", "autenticacion", "authentication"],
    &["contrasena", "password", "clave"],
    &["correo", "email", "mail"],
    &["archivo", "file", "fichero"],
    &["carpeta", "folder", "directorio", "directory"],
    &["imagen", "image", "foto", "photo", "picture"],
    &["fecha", "date", "calendario", "calendar"],
    &["hora", "time", "tiempo", "timer", "temporizador", "reloj", "clock"],
    &["lista", "list", "arreglo", "array", "vector"],
    &["tabla", "table", "grid"],
    &["base", "database", "db", "sqlite", "bd"],
    &["red", "network", "net", "socket"],
    &["servidor", "server", "backend", "api"],
    &["descargar", "download"],
    &["subir", "upload"],
    &["sincronizar", "sync", "synchronize", "offline"],
    &["respaldo", "backup"],
    &["configuracion", "config", "settings", "ajustes", "opciones", "options"],
    &["idioma", "language", "lang", "traducir", "translate", "i18n"],
    &["notificacion", "notification", "aviso", "alert"],
    &["error", "fallo", "exception", "excepcion"],
    &["prueba", "test", "tests", "testing"],
    &["aleatorio", "random", "azar", "rng"],
    &["imprimir", "print", "impresora", "printer"],
    &["boton", "button"],
    // Sin «page»: su raíz («pag») es la de «pago».
    &["pantalla", "screen", "vista", "view", "pagina"],
    &["ventana", "window", "dialogo", "dialog", "modal"],
    &["grafica", "chart", "graph", "grafico"],
    &["jugador", "player"],
    &["enemigo", "enemy", "mob", "monstruo", "monster"],
    &["jefe", "boss"],
    &["arma", "weapon", "gun"],
    &["dano", "damage", "golpe", "hit"],
    &["vida", "health", "hp"],
    &["salto", "jump", "saltar"],
    &["mover", "move", "movimiento", "movement"],
    &["colision", "collision", "collide", "hitbox"],
    &["fisica", "physics"],
    &["camara", "camera"],
    &["nivel", "level", "piso", "floor"],
    &["mapa", "map", "mundo", "world"],
    &["puntaje", "score", "puntos", "points"],
    &["partida", "game", "juego"],
    &["sonido", "sound", "audio", "sfx"],
    &["musica", "music"],
    &["animacion", "animation", "anim", "sprite"],
    &["textura", "texture"],
    &["particula", "particle"],
    &["luz", "light", "iluminacion", "lighting"],
    &["sombra", "shadow"],
    &["habilidad", "skill", "ability", "poder", "power"],
    &["tienda", "shop"],
    &["dinero", "money", "moneda", "currency", "coin"],
    &["mision", "quest", "mission"],
    &["controles", "input", "teclado", "keyboard", "mando", "gamepad"],
    &["generar", "generate", "generador", "generator", "procedural"],
    &["ruta", "path", "camino", "pathfinding"],
    &["entrenador", "trainer", "coach"],
    &["socio", "member", "miembro"],
    &["rutina", "routine", "workout", "ejercicio", "exercise"],
    &["nomina", "payroll"],
    &["empleado", "employee", "staff"],
    &["proveedor", "supplier", "vendor"],
    &["descuento", "discount", "promocion", "promotion"],
    &["impuesto", "tax", "iva"],
    &["credito", "credit"],
    &["devolucion", "refund"],
    &["garantia", "warranty"],
    &["escanear", "scan", "scanner", "lector"],
    &["exportar", "export"],
    &["importar", "import"],
    &["excel", "xlsx", "csv", "spreadsheet"],
    &["cifrar", "encrypt", "encriptar", "hash"],
    &["validar", "validate", "validacion", "validation"],
    &["ordenar", "sort"],
    &["cola", "queue"],
    &["evento", "event", "senal", "signal"],
    &["estado", "state", "status"],
    &["memoria", "memory", "cache"],
    &["hilo", "thread", "concurrencia", "concurrency"],
    &["render", "renderizar", "dibujar", "draw"],
    // Oficio de programar: el vocabulario de las skills, comandos y agentes de ECC (en inglés).
    &["revisar", "revision", "revisor", "review", "reviewer", "auditar", "auditoria", "audit"],
    &["seguridad", "seguro", "security", "secure", "vulnerabilidad", "vulnerability"],
    &["patron", "patrones", "pattern", "patterns"],
    &["diseno", "disenar", "design"],
    &["arquitectura", "architecture", "architect"],
    &["refactorizar", "refactor", "refactoring", "limpieza", "cleanup"],
    // Sin «rendimiento»: su raíz («rend») es la de «render» y mezclaría los dos grupos.
    &["performance", "optimizar", "optimize", "optimization"],
    &["desplegar", "despliegue", "deploy", "deployment"],
    &["documentacion", "documentation", "docs"],
    &["compilar", "compilacion", "build", "construir"],
    &["codigo", "code"],
    &["depurar", "debug", "debugging", "bug"],
    &["planear", "plan", "planificar", "planner"],
    &["cobertura", "coverage"],
    &["accesibilidad", "accessibility", "a11y"],
    &["dependencia", "dependency"],
    &["migracion", "migration"],
    &["agente", "agent", "subagente", "subagent"],
];

/// Para cada raíz, las raíces equivalentes en el otro idioma.
fn tabla_sinonimos() -> &'static BTreeMap<String, Vec<String>> {
    static T: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    T.get_or_init(|| {
        let mut t: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for grupo in SINONIMOS {
            let raices: Vec<String> = grupo.iter().map(|p| raiz(&plegar_texto(p))).collect();
            for r in &raices {
                let e = t.entry(r.clone()).or_default();
                for o in &raices {
                    if o != r && !e.contains(o) {
                        e.push(o.clone());
                    }
                }
            }
        }
        t
    })
}

fn plegar_texto(s: &str) -> String {
    s.chars().map(plegar).collect()
}

/// Un término de una consulta con el peso con que cuenta.
#[derive(Debug, Clone, PartialEq)]
pub struct Termino {
    pub raiz: String,
    pub peso: f64,
    /// Si es una de las palabras escritas (y no una expansión).
    pub original: bool,
    /// Índice de la palabra escrita de la que salió.
    pub grupo: usize,
}

/// Consulta lista para buscar: las palabras escritas y sus expansiones.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConsultaExpandida {
    pub terminos: Vec<Termino>,
    /// Cuántas palabras escritas cuentan (grupos).
    pub grupos: usize,
    /// Peso de cada grupo por lo rara que es la palabra (IDF, 0..1). Vacío = todas pesan 1.
    pub pesos: Vec<f64>,
}

impl ConsultaExpandida {
    pub fn vacia(&self) -> bool {
        self.terminos.is_empty()
    }

    pub fn raices(&self) -> impl Iterator<Item = &str> {
        self.terminos.iter().map(|t| t.raiz.as_str())
    }

    /// Peso del grupo `g` (1 si no se ponderó).
    pub fn peso(&self, g: usize) -> f64 {
        self.pesos.get(g).copied().unwrap_or(1.0)
    }

    /// Cuánto «dice» la consulta: la suma de los pesos de sus palabras. Una consulta
    /// de palabras que están en todas partes («proyecto», «error») pesa casi cero.
    pub fn masa(&self) -> f64 {
        (0..self.grupos).map(|g| self.peso(g)).sum()
    }

    /// La raíz escrita de cada grupo.
    pub fn originales(&self) -> Vec<&str> {
        let mut v = vec![""; self.grupos];
        for t in self.terminos.iter().filter(|t| t.original) {
            v[t.grupo] = t.raiz.as_str();
        }
        v
    }

    /// Pondera cada grupo por IDF: `frecuencias[g]` = en cuántos de `total` documentos está.
    pub fn ponderar(&mut self, frecuencias: &[usize], total: usize) {
        let n = total.max(1) as f64;
        self.pesos = (0..self.grupos)
            .map(|g| {
                let df = frecuencias.get(g).copied().unwrap_or(0) as f64;
                (((n + 1.0) / (df + 1.0)).ln() / (n + 1.0).ln()).clamp(0.05, 1.0)
            })
            .collect();
    }
}

/// Palabras de charla: piden algo a Claude pero no nombran un tema
/// («sigue», «listo», «haz commit»). El contexto automático no las busca.
const CHARLA: &[&str] = &[
    "listo", "lista", "ok", "okay", "dale", "bien", "perfecto", "gracias", "porfa", "favor", "ahora", "luego",
    "despues", "sigue", "seguir", "continua", "continuar", "siguiente", "inicia", "iniciar", "comienza",
    "comenzar", "empieza", "empezar", "arranca", "arrancar", "reinicie", "reinicia", "reiniciar", "termina",
    "terminar", "hazlo", "hazla", "haz", "pon", "ponle", "ponlo", "revisa", "revisar", "checa", "checar", "mira",
    "ve", "ver", "avisa", "avisame", "dime", "explica", "explicame", "opinas", "opinion", "piensas", "crees",
    "cual", "cuales", "que", "mejor", "peor", "opcion", "opciones", "funcione", "funciona", "funcionar", "sale",
    "salga", "arregla", "arreglar", "corrige", "corregir", "falla", "error", "errores", "compilar", "compila",
    "commit", "push", "pushea", "pushear", "sube", "todo", "todos", "toda", "todas", "algo", "cosa", "cosas",
    "proyecto", "proyectos", "codigo", "programa", "app", "aplicacion", "integracion", "integra", "integrar",
    "loop", "vuelta", "vez", "otra", "gusta", "gustan", "profesional", "mas", "menos", "mucho", "poco", "bueno",
    "malo", "nuevo", "usa", "usar", "puedes", "podemos", "necesito", "quiero", "ayuda", "ayudame", "listo",
    "hiciste", "hicimos", "hice", "hazme", "intenta", "intentar", "forma", "manera", "mejora", "mejorar",
    "cambia", "cambiar", "cambios", "feo", "bonito", "quedo", "queda", "falta", "faltan", "hoy", "ayer", "resumen",
    "go", "next", "continue", "please", "thanks", "fix", "check", "run", "start", "keep", "going", "done",
];

fn charla() -> &'static HashSet<String> {
    static C: OnceLock<HashSet<String>> = OnceLock::new();
    C.get_or_init(|| CHARLA.iter().map(|p| raiz(&plegar_texto(p))).collect())
}

/// Palabras en minúscula y sin tildes, partidas por cualquier signo, sin partir identificadores
/// por mayúsculas («TIENDA-APP» → tienda, app; «TorreDefensa» → torredefensa).
pub fn palabras_sueltas(texto: &str) -> Vec<String> {
    texto
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.chars().map(plegar).collect::<String>().to_lowercase())
        .collect()
}

/// Lo que la persona escribió de verdad en un pedido. `None` si el «pedido» lo generó el sistema: el informe
/// de un subagente, el aviso de una tarea en segundo plano o el de un límite de uso. Esos textos son largos y
/// calzan con cualquier nota (en las métricas reales eran más de la mitad de lo entregado y nunca usado).
/// De un texto pegado (`<pasted_content …>`) se queda el contenido; los `<system-reminder>` se quitan.
pub fn lo_que_escribio(pedido: &str) -> Option<String> {
    const AUTOMATICOS: &[&str] = &["<agent-message", "<task-notification", "<system-reminder", "<local-command-", "your claude.ai usage limit", "[subagent hand-back]"];
    let t = pedido.trim_start();
    let bajo: String = t.chars().take(40).collect::<String>().to_lowercase();
    if AUTOMATICOS.iter().any(|a| bajo.starts_with(a)) {
        return None;
    }
    let mut out = String::with_capacity(t.len());
    let mut resto = t;
    // Fuera los recordatorios del sistema que vienen pegados al pedido.
    while let Some(i) = resto.find("<system-reminder") {
        out.push_str(&resto[..i]);
        match resto[i..].find("</system-reminder>") {
            Some(f) => resto = &resto[i + f + "</system-reminder>".len()..],
            None => {
                resto = "";
            }
        }
    }
    out.push_str(resto);
    // Las etiquetas del texto pegado se van; su contenido queda.
    for etiqueta in ["</pasted_content", "<pasted_content"] {
        while let Some(i) = out.find(etiqueta) {
            let fin = out[i..].find('>').map(|f| i + f + 1).unwrap_or(out.len());
            out.replace_range(i..fin, " ");
        }
    }
    Some(out.trim().to_string())
}

/// El pedido sin las palabras de charla, listo para `expandir`.
pub fn sin_charla(pedido: &str) -> String {
    pedido
        .split_whitespace()
        .filter(|w| {
            let t = terminos(w);
            t.is_empty() || !t.iter().all(|r| charla().contains(r))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Convierte lo que escribió el usuario en términos: raíces (peso 1) y
/// sinónimos del otro idioma (peso 0,7).
pub fn expandir(consulta: &str) -> ConsultaExpandida {
    let mut vistos: HashSet<String> = HashSet::new();
    let mut out = ConsultaExpandida::default();
    for r in terminos(consulta) {
        if !vistos.insert(r.clone()) {
            continue;
        }
        let g = out.grupos;
        out.grupos += 1;
        out.terminos.push(Termino { raiz: r.clone(), peso: 1.0, original: true, grupo: g });
        if let Some(sin) = tabla_sinonimos().get(&r) {
            for s in sin {
                if vistos.insert(s.clone()) {
                    out.terminos.push(Termino { raiz: s.clone(), peso: 0.7, original: false, grupo: g });
                }
            }
        }
    }
    out
}

/// Parte de la consulta que cubre un texto ya indexado (0..1), por grupos. Cada palabra
/// escrita cuenta con el peso del mejor término que la cubre: la propia palabra 1, un
/// sinónimo 0,7.
pub fn cobertura(consulta: &ConsultaExpandida, texto_indexado: &str) -> f64 {
    if consulta.grupos == 0 {
        return 0.0;
    }
    // Una pasada por las palabras distintas (antes: por cada término, otra vuelta por todas las palabras
    // buscando prefijos; en una nota larga era la mitad del hook de cada pedido).
    let mut vistas: HashSet<&str> = HashSet::new();
    let mut cubierto = vec![false; consulta.terminos.len()];
    let mut faltan = consulta.terminos.len();
    for p in texto_indexado.split(' ') {
        if faltan == 0 {
            break;
        }
        if p.is_empty() || !vistas.insert(p) {
            continue;
        }
        for (k, t) in consulta.terminos.iter().enumerate() {
            if !cubierto[k] && (p == t.raiz || (t.raiz.len() >= 4 && p.starts_with(t.raiz.as_str()))) {
                cubierto[k] = true;
                faltan -= 1;
            }
        }
    }
    let mut cubiertos = vec![0.0f64; consulta.grupos];
    for (k, t) in consulta.terminos.iter().enumerate() {
        if cubierto[k] {
            cubiertos[t.grupo] = cubiertos[t.grupo].max(t.peso);
        }
    }
    let masa = consulta.masa();
    if masa <= 0.0 {
        return 0.0;
    }
    cubiertos.iter().enumerate().map(|(g, c)| c * consulta.peso(g)).sum::<f64>() / masa
}

/// Recorta un texto a `n` caracteres sin cortar a mitad de un carácter.
pub fn recortar(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut r: String = s.chars().take(n.saturating_sub(1)).collect();
    r.push('…');
    r
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn parte_identificadores() {
        let p = palabras("guardarPartida save_game HTTPServer v2");
        for w in ["guardar", "partida", "guardarpartida", "save", "game", "http", "server"] {
            assert!(p.contains(&w.to_string()), "falta {w} en {p:?}");
        }
    }

    #[test]
    fn raices_parejas() {
        assert_eq!(raiz("guardar"), raiz("guardado"));
        assert_eq!(raiz("saving"), raiz("saves"));
        assert_eq!(raiz("inventarios"), raiz("inventario"));
        assert_eq!(raiz("entities"), "entity");
    }

    #[test]
    fn charla_no_cuenta() {
        assert!(expandir(&sin_charla("listo, reinicié: inicia el proyecto")).vacia());
        assert_eq!(terminos(&sin_charla("sigue con el guardado de NAVES")), vec![raiz("guardado"), raiz("naves")]);
    }

    #[test]
    fn idf_pesa_lo_raro() {
        let mut c = expandir("guardado naves");
        c.ponderar(&[90, 1], 100);
        assert!(c.peso(1) > 0.7 && c.peso(0) < 0.1);
        // Cubrir solo la palabra común casi no cuenta.
        assert!(cobertura(&c, &indexable("guardado")) < 0.15);
        assert!(cobertura(&c, &indexable("naves")) > 0.85);
    }

    #[test]
    fn tildes_y_vacias() {
        assert_eq!(terminos("¿Cómo está la Configuración?"), vec![raiz("configuracion")]);
    }

    #[test]
    fn sinonimos_cruzan_idioma() {
        let c = expandir("guardar partida");
        let r: Vec<&str> = c.raices().collect();
        assert!(r.contains(&raiz("save").as_str()));
        assert!(r.contains(&raiz("game").as_str()));
        assert_eq!(c.grupos, 2);
        let idx = indexable("fn save_game(state: &State)");
        assert!((cobertura(&c, &idx) - 0.7).abs() < 1e-9, "solo por sinónimos");
        let idx = indexable("fn guardar_partida()");
        assert!((cobertura(&c, &idx) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn el_oficio_en_espanol_llega_a_las_skills_en_ingles() {
        let c = expandir("revisión de seguridad");
        let idx = indexable("security-review: Security review checklist and patterns");
        assert!(cobertura(&c, &idx) >= 0.5, "{}", cobertura(&c, &idx));
        let c = expandir("patrones de rust");
        assert!(cobertura(&c, &indexable("rust-patterns: Idiomatic Rust patterns")) >= 0.5);
    }

    #[test]
    fn ninguna_raiz_en_dos_grupos_de_sinonimos() {
        let mut dueno: BTreeMap<String, usize> = BTreeMap::new();
        for (i, grupo) in SINONIMOS.iter().enumerate() {
            for p in *grupo {
                let r = raiz(&plegar_texto(p));
                if let Some(&j) = dueno.get(&r) {
                    assert_eq!(i, j, "«{p}» (raíz «{r}») está en dos grupos: {:?} y {:?}", SINONIMOS[j], grupo);
                }
                dueno.insert(r, i);
            }
        }
    }

    #[test]
    fn pedidos_que_no_escribio_la_persona() {
        assert_eq!(lo_que_escribio("<agent-message from=\"a1\">
[Subagent hand-back] informe largo"), None);
        assert_eq!(lo_que_escribio("  <task-notification> <task-id>b1</task-id>"), None);
        assert_eq!(lo_que_escribio("Your claude.ai usage limit has reset. Continue the task"), None);
        let pegado = lo_que_escribio("<pasted_content id=\"b6\">
2. Hooks para Codex
</pasted_content id=\"b6\">

 en loop").unwrap();
        assert_eq!(pegado.split_whitespace().collect::<Vec<_>>().join(" "), "2. Hooks para Codex en loop");
        assert_eq!(lo_que_escribio("arregla el login <system-reminder>nota del sistema</system-reminder> del gym").as_deref(), Some("arregla el login  del gym"));
    }
}
