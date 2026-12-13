//! Catálogo de arquitecturas de software: las más usadas, con cuándo conviene cada una, sus capas
//! y reglas de dependencia, y hacia dónde crece. Sirve para elegir la arquitectura de un proyecto
//! nuevo, recomendar según su perfil y darle al guardián ([`crate::arquitectura`]) las reglas que
//! debe hacer cumplir desde el primer archivo.
//!
//! Las de fábrica viven en `catalogo.json` (compilado dentro). La persona puede registrar las suyas
//! con el mismo formato (`~/.brainhud/arquitecturas/*.json`): así el catálogo crece sin tocar código.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::arquitectura::{Capa, Prohibicion, ReglasArquitectura};

const DE_FABRICA: &str = include_str!("catalogo.json");

/// Tipos de proyecto que el catálogo reconoce.
pub const TIPOS: &[&str] = &["backend", "web", "movil", "escritorio", "juego", "cli", "biblioteca", "datos", "ia", "embebido"];

/// Nivel de 1 (bajo) a 5 (alto).
const NIVEL: std::ops::RangeInclusive<u8> = 1..=5;

pub const ARCHIVO_REGLAS: &str = ".brainhud/arquitectura.json";
pub const ARCHIVO_GUIA: &str = "ARQUITECTURA.md";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapaPatron {
    pub nombre: String,
    /// Nombres de carpeta (o globs) por los que se reconoce; la primera es la que se crea.
    pub carpetas: Vec<String>,
    /// Qué va en esta capa, en una línea.
    #[serde(default)]
    pub que_va: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglaPatron {
    pub desde: String,
    pub hacia: Vec<String>,
    #[serde(default)]
    pub por: String,
}

/// Una arquitectura del catálogo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Patron {
    pub id: String,
    pub nombre: String,
    /// Otros nombres, también en inglés (para encontrarla por cualquiera).
    #[serde(default)]
    pub alias: Vec<String>,
    pub resumen: String,
    #[serde(default)]
    pub cuando_usar: Vec<String>,
    #[serde(default)]
    pub cuando_no: Vec<String>,
    /// Cuánto cuesta aplicarla bien (1-5).
    pub complejidad: u8,
    /// Cuánto aguanta crecer en código, equipo y carga (1-5).
    pub escalabilidad: u8,
    /// Tipos de proyecto donde encaja (de [`TIPOS`]).
    #[serde(default)]
    pub tipos: Vec<String>,
    #[serde(default)]
    pub etiquetas: Vec<String>,
    #[serde(default)]
    pub capas: Vec<CapaPatron>,
    #[serde(default)]
    pub prohibido: Vec<ReglaPatron>,
    /// Árbol de carpetas de ejemplo.
    #[serde(default)]
    pub estructura: String,
    /// Hacia qué arquitecturas se suele migrar cuando el proyecto crece.
    #[serde(default)]
    pub evoluciona_a: Vec<String>,
    #[serde(default)]
    pub combina_con: Vec<String>,
    #[serde(default)]
    pub fuentes: Vec<String>,
}

impl Patron {
    /// Las reglas que el guardián hace cumplir en un proyecto con esta arquitectura.
    pub fn reglas(&self) -> ReglasArquitectura {
        ReglasArquitectura {
            capas: self.capas.iter().map(|c| Capa { nombre: c.nombre.clone(), carpetas: c.carpetas.clone() }).collect(),
            prohibido: self
                .prohibido
                .iter()
                .map(|r| Prohibicion { desde: r.desde.clone(), hacia: r.hacia.clone(), por: r.por.clone() })
                .collect(),
            textos: Vec::new(),
            ignorar: vec!["**/test/**".into(), "**/tests/**".into(), "**/node_modules/**".into(), "**/target/**".into()],
            raiz_composicion: Vec::new(),
            arquitectura: Some(self.id.clone()),
            origen: format!("arquitectura «{}»", self.nombre),
        }
    }

    /// Si `texto` nombra esta arquitectura (id, nombre o alias, sin importar mayúsculas, acentos ni separadores).
    pub fn se_llama(&self, texto: &str) -> bool {
        let t = normalizar(texto);
        !t.is_empty()
            && (normalizar(&self.id) == t || normalizar(&self.nombre) == t || self.alias.iter().any(|a| normalizar(a) == t))
    }

    /// Qué está mal en su definición (vacío si está bien).
    pub fn problemas(&self) -> Vec<String> {
        let mut p = Vec::new();
        let id_valido = !self.id.is_empty() && self.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !id_valido {
            p.push(format!("id «{}»: solo minúsculas, números y guiones", self.id));
        }
        for (campo, v) in [("complejidad", self.complejidad), ("escalabilidad", self.escalabilidad)] {
            if !NIVEL.contains(&v) {
                p.push(format!("{campo} {v}: va de 1 a 5"));
            }
        }
        for t in self.tipos.iter().filter(|t| !TIPOS.contains(&t.as_str())) {
            p.push(format!("tipo «{t}» desconocido (válidos: {})", TIPOS.join(", ")));
        }
        if RESERVADOS_WINDOWS.contains(&self.id.as_str()) {
            p.push(format!("id «{}»: es un nombre reservado de Windows", self.id));
        }
        for c in &self.capas {
            match c.carpetas.first() {
                None => p.push(format!("la capa «{}» no dice sus carpetas", c.nombre)),
                Some(primera) if primera.contains(['*', '?']) => {
                    p.push(format!("la capa «{}»: su primera carpeta «{primera}» se crea, no puede ser un glob", c.nombre));
                }
                Some(_) => {}
            }
            for carpeta in c.carpetas.iter().filter(|r| !carpeta_relativa(r)) {
                p.push(format!("la capa «{}»: «{carpeta}» debe ser una carpeta relativa dentro del proyecto", c.nombre));
            }
        }
        let capas: BTreeSet<&str> = self.capas.iter().map(|c| c.nombre.as_str()).collect();
        for c in self.prohibido.iter().flat_map(|r| std::iter::once(&r.desde).chain(&r.hacia)) {
            if !capas.contains(c.as_str()) {
                p.push(format!("una regla nombra la capa «{c}», que no está en `capas`"));
            }
        }
        p
    }
}

/// Nombres que Windows no deja usar como archivo (`con.json` no se puede crear).
const RESERVADOS_WINDOWS: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2",
    "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Una carpeta del andamiaje: relativa, con `/`, sin `..`, unidad, flujos NTFS (`:`) ni caracteres
/// que Windows prohíbe. `*` y `?` se admiten porque las carpetas de reconocimiento pueden ser globs.
fn carpeta_relativa(r: &str) -> bool {
    !r.is_empty()
        && !r.starts_with('/')
        && !r.contains(['\\', ':', '<', '>', '"', '|'])
        && !r.chars().any(char::is_control)
        && r.split('/').all(|parte| !parte.is_empty() && parte != "..")
}

/// Minúsculas, sin acentos ni separadores: «Clean Architecture» = «clean-architecture».
fn normalizar(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            'á' | 'Á' => Some('a'),
            'é' | 'É' => Some('e'),
            'í' | 'Í' => Some('i'),
            'ó' | 'Ó' => Some('o'),
            'ú' | 'Ú' | 'ü' | 'Ü' => Some('u'),
            'ñ' | 'Ñ' => Some('n'),
            c if c.is_alphanumeric() => Some(c.to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}

/// El catálogo: las de fábrica más las que registró la persona.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalogo {
    pub patrones: Vec<Patron>,
}

impl Catalogo {
    pub fn de_fabrica() -> Self {
        // El JSON se compila dentro y una prueba lo valida: si fallara sería un error de compilación nuestro.
        let patrones: Vec<Patron> = serde_json::from_str(DE_FABRICA).expect("catalogo.json de fábrica inválido");
        Self { patrones }
    }

    /// Suma las de la persona: una con el mismo id reemplaza a la de fábrica. Devuelve, con su origen,
    /// las que no se pudieron sumar, sin romper el resto.
    pub fn con_propias(self, propias: Vec<(String, Patron)>) -> (Self, Vec<String>) {
        let mut patrones = self.patrones;
        let mut avisos = Vec::new();
        for (origen, p) in propias {
            let problemas = p.problemas();
            if !problemas.is_empty() {
                avisos.push(format!("{origen}: {}", problemas.join("; ")));
                continue;
            }
            match patrones.iter().position(|x| x.id == p.id) {
                Some(i) => patrones[i] = p,
                None => patrones.push(p),
            }
        }
        (Self { patrones }, avisos)
    }

    pub fn buscar(&self, texto: &str) -> Option<&Patron> {
        self.patrones.iter().find(|p| p.se_llama(texto))
    }
}

/// Lo que se sabe del proyecto nuevo para recomendar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Perfil {
    /// Uno de [`TIPOS`].
    pub tipo: Option<String>,
    /// Personas que lo van a mantener (0 = no se sabe; se toma 1).
    pub equipo: u32,
    /// Cuánto se espera que crezca (1: prototipo, 3: producto, 5: escala masiva; 0 = no se sabe, 3).
    pub crecimiento: u8,
    /// Reglas de negocio ricas.
    pub dominio_complejo: bool,
    /// Asíncrono, tiempo real o integración entre sistemas.
    pub eventos: bool,
    /// Terceros o módulos que se agregan (plugins).
    pub extensible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recomendacion<'a> {
    pub patron: &'a Patron,
    pub puntaje: i32,
    pub razones: Vec<String>,
}

const CRECIMIENTO_POR_DEFECTO: u8 = 3;
const EQUIPO_PEQUENO: u32 = 2;
/// Una arquitectura pensada para hasta tantos tipos de proyecto le gana, en su terreno, a una genérica.
const ESPECIALIZADA: usize = 2;

/// Recomienda arquitecturas para un perfil, de la que más encaja a la que menos. Penaliza la
/// complejidad que el equipo o el crecimiento no justifican: lo simple gana mientras alcance.
pub fn recomendar<'a>(catalogo: &'a Catalogo, perfil: &Perfil) -> Vec<Recomendacion<'a>> {
    let mut v: Vec<Recomendacion> = catalogo.patrones.iter().map(|p| puntuar(p, perfil)).collect();
    v.sort_by(|a, b| b.puntaje.cmp(&a.puntaje).then_with(|| a.patron.complejidad.cmp(&b.patron.complejidad)));
    v
}

fn puntuar<'a>(p: &'a Patron, perfil: &Perfil) -> Recomendacion<'a> {
    let crecimiento = i32::from(if perfil.crecimiento == 0 { CRECIMIENTO_POR_DEFECTO } else { perfil.crecimiento.min(5) });
    let pequeno = perfil.equipo <= EQUIPO_PEQUENO;
    let tiene = |etiquetas: &[&str]| p.etiquetas.iter().any(|x| etiquetas.contains(&x.as_str()));
    let mut puntaje = 0;
    let mut razones = Vec::new();

    if let Some(t) = &perfil.tipo {
        if p.tipos.iter().any(|x| x == t) {
            puntaje += 4;
            razones.push(format!("encaja en proyectos {t}"));
            if p.tipos.len() <= ESPECIALIZADA {
                puntaje += 2;
                razones.push(format!("especializada en {}", p.tipos.join(" y ")));
            }
        } else {
            puntaje -= 4;
        }
    }
    let afinidades = [
        (perfil.dominio_complejo, &["dominio-complejo", "dominio"][..], 3, "protege las reglas de negocio"),
        (perfil.eventos, &["eventos", "asincrono", "tiempo-real"][..], 3, "hecha para eventos y asincronía"),
        (perfil.extensible, &["extensible", "plugins"][..], 4, "pensada para plugins y extensiones"),
    ];
    for (pide, etiquetas, peso, razon) in afinidades {
        if pide && tiene(etiquetas) {
            puntaje += peso;
            razones.push(razon.to_string());
        }
    }
    // Lo que se espera crecer contra lo que aguanta.
    let escala = i32::from(p.escalabilidad);
    if escala >= crecimiento {
        puntaje += 2;
        razones.push(format!("aguanta el crecimiento esperado (escala {escala}/5)"));
    } else {
        puntaje -= 2 * (crecimiento - escala);
    }
    // Complejidad que no se justifica.
    let tope = if pequeno { crecimiento.min(3) } else { crecimiento + 1 };
    let sobra = i32::from(p.complejidad) - tope;
    if sobra > 0 {
        puntaje -= 2 * sobra;
    } else if pequeno {
        razones.push(format!("complejidad {}/5, manejable para el equipo", p.complejidad));
    }
    Recomendacion { patron: p, puntaje, razones }
}

/// Lo que se crea en un proyecto al aplicarle una arquitectura. Nada se escribe aquí: la
/// infraestructura lo lleva al disco sin pisar lo que ya exista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Andamiaje {
    /// Carpetas relativas a la raíz (la primera de cada capa).
    pub carpetas: Vec<String>,
    /// (ruta relativa, contenido).
    pub archivos: Vec<(String, String)>,
}

/// Carpetas, reglas del guardián y una guía `ARQUITECTURA.md` para el proyecto. `base` es la carpeta
/// donde van las capas (`src`, `lib`, … o vacío para la raíz).
pub fn andamiaje(p: &Patron, base: &str) -> Andamiaje {
    let base = base.trim_matches('/');
    let unir = |c: &str| if base.is_empty() { c.to_string() } else { format!("{base}/{c}") };
    let carpetas = p.capas.iter().filter_map(|c| c.carpetas.first()).filter(|c| !c.contains('*')).map(|c| unir(c)).collect();
    let reglas = serde_json::to_string_pretty(&p.reglas()).expect("ReglasArquitectura siempre se serializa");
    Andamiaje { carpetas, archivos: vec![(ARCHIVO_REGLAS.into(), reglas), (ARCHIVO_GUIA.into(), guia(p))] }
}

/// La guía de la arquitectura en markdown: para la persona y para cualquier agente que abra el proyecto.
pub fn guia(p: &Patron) -> String {
    let lista = |v: &[String]| v.iter().map(|x| format!("- {x}")).collect::<Vec<_>>().join("\n");
    let mut s = format!("# Arquitectura: {}\n\n{}\n\n", p.nombre, p.resumen);
    s += &format!("Complejidad {}/5 · escalabilidad {}/5\n\n", p.complejidad, p.escalabilidad);
    if !p.capas.is_empty() {
        s += "## Capas\n\n| Capa | Carpetas | Qué va |\n|---|---|---|\n";
        for c in &p.capas {
            s += &format!("| {} | {} | {} |\n", c.nombre, c.carpetas.join(", "), c.que_va);
        }
        s += "\n";
    }
    if !p.prohibido.is_empty() {
        s += "## Reglas de dependencia\n\nBrainHUD las revisa (`brainhud arquitectura <proyecto>`) y avisa al editar.\n\n";
        for r in &p.prohibido {
            s += &format!("- **{}** no depende de **{}**: {}\n", r.desde, r.hacia.join(", "), r.por);
        }
        s += "\n";
    }
    if !p.estructura.is_empty() {
        s += &format!("## Estructura\n\n```text\n{}\n```\n\n", p.estructura);
    }
    s += &format!("## Cuándo usarla\n\n{}\n\n## Cuándo no\n\n{}\n\n", lista(&p.cuando_usar), lista(&p.cuando_no));
    if !p.evoluciona_a.is_empty() {
        s += &format!("## Si el proyecto crece\n\nSuele evolucionar hacia: {}.\n\n", p.evoluciona_a.join(", "));
    }
    if !p.fuentes.is_empty() {
        s += &format!("## Fuentes\n\n{}\n", lista(&p.fuentes));
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cat() -> Catalogo {
        Catalogo::de_fabrica()
    }

    #[test]
    fn rechaza_carpetas_fuera_del_proyecto_y_ids_reservados() {
        let mut p = cat().patrones[0].clone();
        for mala in ["../fuera", "/abs", "C:/x", "a\\b", "src//x", "datos:flujo", "*"] {
            p.capas[0].carpetas = vec![mala.to_string()];
            assert!(!p.problemas().is_empty(), "debió rechazar «{mala}»");
        }
        p.capas[0].carpetas = vec!["src/core".into(), "**/core".into()];
        assert!(p.problemas().is_empty(), "{:?}", p.problemas());
        p.id = "con".into();
        assert!(!p.problemas().is_empty());
    }

    #[test]
    fn el_catalogo_de_fabrica_es_valido_y_coherente() {
        let c = cat();
        assert!(c.patrones.len() >= 15, "las más usadas: {}", c.patrones.len());
        let ids: BTreeSet<&str> = c.patrones.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids.len(), c.patrones.len(), "ids repetidos");
        for p in &c.patrones {
            assert!(p.problemas().is_empty(), "{}: {:?}", p.id, p.problemas());
            for otro in p.evoluciona_a.iter().chain(&p.combina_con) {
                assert!(ids.contains(otro.as_str()), "{} nombra a «{otro}», que no está", p.id);
            }
            let json = serde_json::to_string(&p.reglas()).unwrap();
            ReglasArquitectura::desde_json(&json, "prueba").unwrap_or_else(|e| panic!("{}: {e}", p.id));
        }
    }

    #[test]
    fn se_encuentra_por_id_nombre_o_alias_en_cualquier_idioma() {
        let c = cat();
        assert_eq!(c.buscar("hexagonal").unwrap().id, "hexagonal");
        assert_eq!(c.buscar("Ports and Adapters").unwrap().id, "hexagonal");
        assert_eq!(c.buscar("clean architecture").unwrap().id, "limpia");
        assert_eq!(c.buscar("Monolito Modular").unwrap().id, "monolito-modular");
        assert!(c.buscar("no-existe").is_none());
        assert!(c.buscar("  ").is_none());
    }

    #[test]
    fn las_reglas_de_ddd_son_las_que_el_guardian_ya_conocia() {
        let ddd = cat().buscar("ddd").unwrap().reglas();
        let detectadas =
            ReglasArquitectura::detectar(["dominio/a.rs", "aplicacion/b.rs", "infraestructura/c.rs", "presentacion/d.rs"]).unwrap();
        assert_eq!(ddd.prohibido, detectadas.prohibido);
        assert_eq!(ddd.arquitectura.as_deref(), Some("ddd"));
    }

    #[test]
    fn un_prototipo_de_una_persona_no_recibe_microservicios() {
        let c = cat();
        let r = recomendar(&c, &Perfil { tipo: Some("backend".into()), equipo: 1, crecimiento: 1, ..Default::default() });
        let primeros: Vec<&str> = r.iter().take(3).map(|x| x.patron.id.as_str()).collect();
        assert!(!primeros.contains(&"microservicios"), "{primeros:?}");
        assert!(r[0].patron.complejidad <= 2, "lo simple gana mientras alcance: {primeros:?}");
    }

    #[test]
    fn el_perfil_cambia_la_recomendacion() {
        let c = cat();
        let juego = recomendar(&c, &Perfil { tipo: Some("juego".into()), equipo: 3, crecimiento: 4, ..Default::default() });
        assert_eq!(juego[0].patron.id, "ecs");
        let negocio = recomendar(
            &c,
            &Perfil { tipo: Some("backend".into()), equipo: 4, crecimiento: 4, dominio_complejo: true, ..Default::default() },
        );
        assert!(["ddd", "hexagonal", "limpia", "monolito-modular"].contains(&negocio[0].patron.id.as_str()), "{}", negocio[0].patron.id);
        let editor = recomendar(
            &c,
            &Perfil { tipo: Some("escritorio".into()), equipo: 2, crecimiento: 3, extensible: true, ..Default::default() },
        );
        assert_eq!(editor[0].patron.id, "microkernel");
        assert!(!editor[0].razones.is_empty());
    }

    #[test]
    fn una_propia_reemplaza_o_se_suma_y_una_mala_se_informa_sin_romper() {
        let mut nueva = cat().buscar("capas").unwrap().clone();
        nueva.id = "mi-arquitectura".into();
        let mut mala = nueva.clone();
        mala.id = "Mala Id".into();
        mala.complejidad = 9;
        let mut reemplazo = cat().buscar("mvc").unwrap().clone();
        reemplazo.resumen = "la mía".into();
        let total = cat().patrones.len();
        let (c, avisos) =
            cat().con_propias(vec![("a.json".into(), nueva), ("b.json".into(), mala), ("c.json".into(), reemplazo)]);
        assert!(c.buscar("mi-arquitectura").is_some());
        assert_eq!(c.patrones.len(), total + 1);
        assert_eq!(c.buscar("mvc").unwrap().resumen, "la mía");
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].starts_with("b.json:") && avisos[0].contains("1 a 5"), "{avisos:?}");
    }

    #[test]
    fn el_andamiaje_trae_carpetas_reglas_y_guia() {
        let p = cat().buscar("hexagonal").unwrap().clone();
        let a = andamiaje(&p, "src/");
        assert_eq!(a.carpetas, vec!["src/core", "src/adapters", "src/bootstrap"]);
        let (ruta, reglas) = &a.archivos[0];
        assert_eq!(ruta, ARCHIVO_REGLAS);
        let r = ReglasArquitectura::desde_json(reglas, ruta).unwrap();
        assert_eq!(r.arquitectura.as_deref(), Some("hexagonal"));
        let (_, guia) = &a.archivos[1];
        assert!(guia.starts_with("# Arquitectura: Hexagonal") && guia.contains("no depende de"));
        assert_eq!(andamiaje(&p, "").carpetas[0], "core");
    }
}
