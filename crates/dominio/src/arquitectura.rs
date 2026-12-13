//! Guardián de arquitectura: reglas de dependencia entre capas de un proyecto
//! («el dominio no depende de la infraestructura») revisadas sobre el código.
//!
//! Las reglas salen de `<proyecto>/.brainhud/arquitectura.json`; si no hay, y el proyecto tiene
//! carpetas de capas DDD reconocibles (dominio/domain, aplicacion/application, …), se aplica la
//! regla de dependencias de siempre. La capa de un archivo es la carpeta de capa más profunda de
//! su ruta: `lib/src/domain/data/x.dart` es dominio.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Una capa y cómo reconocer sus archivos: nombres de carpeta («dominio») o globs
/// relativos a la raíz del proyecto («src/core/**»).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capa {
    pub nombre: String,
    pub carpetas: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prohibicion {
    /// Capa cuyos archivos no pueden depender de…
    pub desde: String,
    /// …estas capas.
    pub hacia: Vec<String>,
    /// Por qué (se muestra en el aviso).
    #[serde(default)]
    pub por: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextoProhibido {
    /// Capa donde no puede aparecer.
    pub en: String,
    /// Texto literal (p. ej. `package:supabase`, `rusqlite`, `std::fs`).
    pub texto: String,
    #[serde(default)]
    pub por: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReglasArquitectura {
    pub capas: Vec<Capa>,
    #[serde(default)]
    pub prohibido: Vec<Prohibicion>,
    #[serde(default)]
    pub textos: Vec<TextoProhibido>,
    /// Rutas (globs) que no se revisan: generados, pruebas, referencias.
    #[serde(default)]
    pub ignorar: Vec<String>,
    /// Composition root: archivos (globs) que arman la aplicación registrando piezas de todas las capas
    /// (inyección de dependencias). Ahí mezclar capas es su trabajo, así que no se revisan. Nunca se llena
    /// solo: el guardián lo PROPONE (ver `parece_raiz_composicion`) y la persona decide.
    #[serde(default)]
    pub raiz_composicion: Vec<String>,
    /// Id de la arquitectura del catálogo ([`crate::patrones`]) elegida para el proyecto, si se eligió una.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arquitectura: Option<String>,
    /// De dónde salieron (archivo o «detectadas»); no se lee del JSON.
    #[serde(skip)]
    pub origen: String,
}

const DDD: &[(&str, &[&str])] = &[
    ("dominio", &["dominio", "domain"]),
    ("aplicacion", &["aplicacion", "application", "casos_de_uso", "usecases", "use_cases"]),
    ("infraestructura", &["infraestructura", "infrastructure", "adaptadores", "adapters"]),
    ("presentacion", &["presentacion", "presentation", "ui"]),
];

impl ReglasArquitectura {
    /// Las reglas DDD de siempre, si el proyecto tiene el dominio y al menos otra capa.
    pub fn detectar<'a>(rutas_relativas: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        let mut presentes: HashSet<&str> = HashSet::new();
        for r in rutas_relativas {
            for seg in r.split('/') {
                let s = seg.to_lowercase();
                for (capa, nombres) in DDD {
                    if nombres.contains(&s.as_str()) {
                        presentes.insert(capa);
                    }
                }
            }
        }
        if !presentes.contains("dominio") || presentes.len() < 2 {
            return None;
        }
        let capas: Vec<Capa> = DDD
            .iter()
            .filter(|(c, _)| presentes.contains(c))
            .map(|(c, n)| Capa { nombre: c.to_string(), carpetas: n.iter().map(|x| x.to_string()).collect() })
            .collect();
        let hay = |c: &str| presentes.contains(c);
        let solo = |v: &[&str]| v.iter().filter(|c| hay(c)).map(|c| c.to_string()).collect::<Vec<_>>();
        let mut prohibido = vec![Prohibicion {
            desde: "dominio".into(),
            hacia: solo(&["aplicacion", "infraestructura", "presentacion"]),
            por: "el dominio no depende de las otras capas".into(),
        }];
        if hay("aplicacion") {
            prohibido.push(Prohibicion {
                desde: "aplicacion".into(),
                hacia: solo(&["infraestructura", "presentacion"]),
                por: "los casos de uso hablan con puertos, no con adaptadores ni con la UI".into(),
            });
        }
        if hay("infraestructura") && hay("presentacion") {
            prohibido.push(Prohibicion {
                desde: "infraestructura".into(),
                hacia: vec!["presentacion".into()],
                por: "los adaptadores no dependen de la UI".into(),
            });
        }
        prohibido.retain(|p| !p.hacia.is_empty());
        Some(Self {
            capas,
            prohibido,
            textos: Vec::new(),
            ignorar: vec!["**/test/**".into(), "**/tests/**".into(), "**/referencia*/**".into()],
            raiz_composicion: Vec::new(),
            arquitectura: None,
            origen: "detectadas (DDD)".into(),
        })
    }

    pub fn desde_json(texto: &str, origen: &str) -> Result<Self, String> {
        let mut r: Self = serde_json::from_str(texto).map_err(|e| e.to_string())?;
        r.origen = origen.to_string();
        let nombres: HashSet<&str> = r.capas.iter().map(|c| c.nombre.as_str()).collect();
        for p in &r.prohibido {
            for c in std::iter::once(&p.desde).chain(&p.hacia) {
                if !nombres.contains(c.as_str()) {
                    return Err(format!("la regla nombra la capa «{c}», que no está en `capas`"));
                }
            }
        }
        Ok(r)
    }

    pub fn ignorado(&self, rel: &str) -> bool {
        self.ignorar.iter().any(|g| glob(g, rel)) || self.raiz_composicion.iter().any(|g| glob(g, rel))
    }

    /// Capa de un archivo (ruta relativa a la raíz): la carpeta de capa más profunda, o el glob que coincide.
    pub fn capa_de(&self, rel: &str) -> Option<&str> {
        let segs: Vec<String> = rel.split('/').map(|s| s.to_lowercase()).collect();
        let mut mejor: Option<(usize, &str)> = None;
        for c in &self.capas {
            for p in &c.carpetas {
                let prof = if p.contains('/') || p.contains('*') {
                    glob(p, rel).then_some(usize::MAX / 2 + p.len())
                } else {
                    let p = p.to_lowercase();
                    // Solo carpetas (no el nombre del archivo).
                    segs[..segs.len().saturating_sub(1)].iter().rposition(|s| *s == p)
                };
                if let Some(d) = prof {
                    if mejor.is_none_or(|(m, _)| d > m) {
                        mejor = Some((d, c.nombre.as_str()));
                    }
                }
            }
        }
        mejor.map(|(_, c)| c)
    }

    /// Capas de las que `capa` no puede depender, con el motivo.
    pub fn prohibidas_para(&self, capa: &str) -> HashMap<&str, &str> {
        let mut m = HashMap::new();
        for p in self.prohibido.iter().filter(|p| p.desde == capa) {
            for h in &p.hacia {
                m.insert(h.as_str(), p.por.as_str());
            }
        }
        m
    }

    /// Revisa un archivo. `definiciones`: nombre → rutas relativas (misma familia de lenguaje)
    /// que lo definen. Solo cuenta un nombre si TODAS sus definiciones están en capas prohibidas
    /// (si también lo define una capa permitida, puede ser el propio).
    pub fn revisar(&self, rel: &str, texto: &str, definiciones: &HashMap<String, Vec<String>>) -> Vec<Violacion> {
        let mut out = Vec::new();
        if self.ignorado(rel) {
            return out;
        }
        let Some(capa) = self.capa_de(rel) else { return out };
        let prohibidas = self.prohibidas_para(capa);
        let textos: Vec<&TextoProhibido> = self.textos.iter().filter(|t| t.en == capa).collect();
        if prohibidas.is_empty() && textos.is_empty() {
            return out;
        }
        let mut vistos: HashSet<String> = HashSet::new();
        for (i, linea) in texto.lines().enumerate() {
            if es_comentario(linea) {
                continue;
            }
            for t in &textos {
                if linea.contains(&t.texto) && vistos.insert(format!("t:{}", t.texto)) {
                    out.push(Violacion {
                        archivo: rel.to_string(),
                        linea: i as u32 + 1,
                        capa: capa.to_string(),
                        usa: t.texto.clone(),
                        de: None,
                        capa_destino: None,
                        por: t.por.clone(),
                        codigo: linea.trim().to_string(),
                    });
                }
            }
            if prohibidas.is_empty() {
                continue;
            }
            // Un import cuya ruta nombra la carpeta de una capa prohibida.
            if es_import(linea) {
                let segs: Vec<String> = linea
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_lowercase())
                    .collect();
                for (destino, por) in &prohibidas {
                    let Some(c) = self.capas.iter().find(|c| c.nombre == *destino) else { continue };
                    let carpeta = c.carpetas.iter().filter(|f| !f.contains('/') && !f.contains('*')).find(|f| segs.contains(&f.to_lowercase()));
                    if let Some(f) = carpeta {
                        if vistos.insert(format!("i:{i}")) {
                            out.push(Violacion {
                                archivo: rel.to_string(),
                                linea: i as u32 + 1,
                                capa: capa.to_string(),
                                usa: f.clone(),
                                de: Some(format!("import de {f}/")),
                                capa_destino: Some(destino.to_string()),
                                por: por.to_string(),
                                codigo: linea.trim().to_string(),
                            });
                        }
                    }
                }
                continue;
            }
            for nombre in dependencias_de_linea(linea) {
                // Por nombre solo cuentan los tipos (PascalCase): campos, valores de enum y
                // parámetros coinciden por casualidad con columnas o métodos de otras capas.
                if !nombre.starts_with(|c: char| c.is_ascii_uppercase()) || nombre.chars().all(|c| !c.is_ascii_lowercase()) {
                    continue;
                }
                let Some(defs) = definiciones.get(&nombre) else { continue };
                if defs.is_empty() || defs.len() > crate::referencias::MAX_DEFINICIONES || vistos.contains(&nombre) {
                    continue;
                }
                let capas: Vec<Option<&str>> = defs.iter().map(|d| self.capa_de(d)).collect();
                if !capas.iter().all(|c| c.is_some_and(|c| prohibidas.contains_key(c))) {
                    continue;
                }
                let destino = capas[0].unwrap_or_default();
                vistos.insert(nombre.clone());
                out.push(Violacion {
                    archivo: rel.to_string(),
                    linea: i as u32 + 1,
                    capa: capa.to_string(),
                    usa: nombre,
                    de: Some(defs[0].clone()),
                    capa_destino: Some(destino.to_string()),
                    por: prohibidas.get(destino).copied().unwrap_or_default().to_string(),
                    codigo: linea.trim().to_string(),
                });
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Violacion {
    pub archivo: String,
    pub linea: u32,
    pub capa: String,
    /// El nombre (o texto) que no debería usar.
    pub usa: String,
    /// Archivo que lo define, si es un nombre.
    pub de: Option<String>,
    pub capa_destino: Option<String>,
    pub por: String,
    /// La línea de código, recortada.
    pub codigo: String,
}

impl Violacion {
    /// Una línea para el aviso.
    pub fn resumen(&self) -> String {
        let que = match (&self.de, &self.capa_destino) {
            (Some(de), Some(c)) => format!("usa `{}` de {de} ({} → {c})", self.usa, self.capa),
            _ => format!("contiene «{}», prohibido en {}", self.usa, self.capa),
        };
        let por = if self.por.is_empty() { String::new() } else { format!(" — {}", self.por) };
        format!("{}:{} {que}{por}", self.archivo, self.linea)
    }
}

/// Si un archivo parece un composition root (el lugar que registra las dependencias de todas las capas):
/// por el nombre (`presentation_di.dart`, `injection.ts`, `container.rs`, `bootstrap.py`…) o porque registra
/// varias piezas en un contenedor (`getIt.registerFactory`, `services.AddScoped`, `container.bind`…).
/// Solo sirve para proponer la excepción; quién decide es la persona.
pub fn parece_raiz_composicion(rel: &str, texto: &str) -> bool {
    let archivo = rel.rsplit('/').next().unwrap_or(rel).to_lowercase();
    let tallo = archivo.split('.').next().unwrap_or(&archivo);
    let partes: Vec<&str> = tallo.split(['_', '-']).collect();
    const NOMBRES: &[&str] = &["di", "ioc", "injection", "injector", "inyeccion", "container", "contenedor", "composition", "composicion", "locator", "bootstrap", "wiring", "dependencies", "dependencias", "providers", "registry"];
    if partes.iter().any(|p| NOMBRES.contains(p)) || NOMBRES.iter().any(|n| n.len() > 3 && tallo.contains(n)) {
        return true;
    }
    const REGISTROS: &[&str] = &[
        "registerFactory", "registerSingleton", "registerLazySingleton", "isRegistered<", "AddScoped", "AddSingleton", "AddTransient",
        "container.bind", "container.register", ".bind(", "provide(", "@Module", "@Provides",
    ];
    REGISTROS.iter().map(|r| texto.matches(r).count()).sum::<usize>() >= 2
}

/// Nombres de los que depende una línea de código: sin comentarios al final ni textos entre
/// comillas, y sin accesos a miembros (`x.campo`) ni claves con nombre (`campo:`), que
/// suelen coincidir con nombres de otras capas sin depender de ellas.
pub fn dependencias_de_linea(linea: &str) -> Vec<String> {
    let mut limpio = String::with_capacity(linea.len());
    let mut comillas: Option<char> = None;
    let mut previo = ' ';
    let cs: Vec<char> = linea.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        match comillas {
            Some(q) => {
                if c == q && previo != '\\' {
                    comillas = None;
                }
                limpio.push(' ');
            }
            None => {
                if c == '"' || c == '\'' || c == '`' {
                    comillas = Some(c);
                    limpio.push(' ');
                } else if c == '/' && cs.get(i + 1) == Some(&'/') {
                    break;
                } else if c == '#' && !limpio.trim().is_empty() && previo == ' ' {
                    // Comentario al final en GDScript/Python (no `#[atributo]` al empezar).
                    break;
                } else {
                    limpio.push(c);
                }
            }
        }
        previo = c;
        i += 1;
    }
    let b = limpio.as_bytes();
    let mut out = Vec::new();
    let mut j = 0;
    while j < b.len() {
        if b[j].is_ascii_alphabetic() || b[j] == b'_' {
            let ini = j;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                j += 1;
            }
            let antes = limpio[..ini].trim_end().chars().next_back();
            let despues = limpio[j..].trim_start().chars().next();
            let miembro = antes == Some('.') || (despues == Some(':') && limpio[j..].trim_start().chars().nth(1) != Some(':'));
            let w = &limpio[ini..j];
            if !miembro && w.len() >= 3 && !out.iter().any(|x| x == w) &&crate::referencias::identificadores(&limpio[ini..]).first().is_some_and(|x| x == w) {
                out.push(w.to_string());
            }
        } else {
            j += 1;
        }
    }
    out
}

/// Una línea que trae código de otro archivo, en los lenguajes comunes.
fn es_import(l: &str) -> bool {
    let t = l.trim_start();
    ["import ", "from ", "use ", "pub use ", "require(", "#include", "using ", "part "]
        .iter()
        .any(|p| t.starts_with(p))
        || (t.starts_with("export") && t.contains(" from "))
        || t.contains("require(")
        || t.contains("preload(\"res://")
        || t.contains("load(\"res://")
}

fn es_comentario(l: &str) -> bool {
    let t = l.trim_start();
    t.starts_with("//") || t.starts_with('#') || t.starts_with("/*") || t.starts_with('*') || t.starts_with("--") || t.starts_with("\"\"\"")
}

/// Glob simple sobre rutas con `/`: `**` = cualquier cantidad de carpetas, `*` = parte de un nombre.
pub fn glob(patron: &str, ruta: &str) -> bool {
    fn segs(p: &[&str], r: &[&str]) -> bool {
        match (p.first(), r.first()) {
            (None, None) => true,
            (Some(&"**"), _) => segs(&p[1..], r) || (!r.is_empty() && segs(p, &r[1..])),
            (Some(x), Some(y)) => nombre(x, y) && segs(&p[1..], &r[1..]),
            _ => false,
        }
    }
    /// `*` = cero o más caracteres, sin distinguir mayúsculas.
    fn nombre(p: &str, n: &str) -> bool {
        let p: Vec<char> = p.to_lowercase().chars().collect();
        let n: Vec<char> = n.to_lowercase().chars().collect();
        let (mut i, mut j, mut estrella, mut marca) = (0, 0, None, 0);
        while j < n.len() {
            if i < p.len() && p[i] == '*' {
                estrella = Some(i);
                marca = j;
                i += 1;
            } else if i < p.len() && p[i] == n[j] {
                i += 1;
                j += 1;
            } else if let Some(e) = estrella {
                i = e + 1;
                marca += 1;
                j = marca;
            } else {
                return false;
            }
        }
        p[i..].iter().all(|c| *c == '*')
    }
    let p: Vec<&str> = patron.split('/').filter(|s| !s.is_empty()).collect();
    let r: Vec<&str> = ruta.split('/').filter(|s| !s.is_empty()).collect();
    segs(&p, &r)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn globs() {
        assert!(glob("**/test/**", "a/b/test/x.gd"));
        assert!(glob("**/referencia*/**", "referencia_ts/src/a.ts"));
        assert!(glob("src/*.rs", "src/main.rs"));
        assert!(!glob("src/*.rs", "src/x/main.rs"));
        assert!(glob("**/*_test.dart", "lib/a/b_test.dart"));
    }

    #[test]
    fn detecta_y_ubica_capas() {
        let r = ReglasArquitectura::detectar(["lib/src/domain/data/x.dart", "lib/src/infrastructure/repo.dart", "lib/src/presentation/p.dart"]).unwrap();
        assert_eq!(r.capa_de("lib/src/domain/data/x.dart"), Some("dominio"));
        assert_eq!(r.capa_de("lib/src/infrastructure/repo.dart"), Some("infraestructura"));
        assert_eq!(r.capa_de("lib/main.dart"), None);
        assert!(r.prohibidas_para("dominio").contains_key("infraestructura"));
        assert!(ReglasArquitectura::detectar(["src/a.rs", "src/ui/b.rs"]).is_none(), "sin dominio no hay reglas");
    }

    #[test]
    fn revisa_violaciones() {
        let r = ReglasArquitectura::detectar(["dominio/partida.gd", "ui/hud.gd", "infraestructura/guardado.gd"]).unwrap();
        let mut defs: HashMap<String, Vec<String>> = HashMap::new();
        defs.insert("HudVida".into(), vec!["ui/hud.gd".into()]);
        defs.insert("Partida".into(), vec!["dominio/partida.gd".into()]);
        // Definido en dominio y en ui: podría ser el propio, no se acusa.
        defs.insert("Stats".into(), vec!["ui/hud.gd".into(), "dominio/stats.gd".into()]);
        let texto = "class_name Partida\n# HudVida en un comentario no cuenta\nfunc f():\n\tvar h := HudVida.new()\n\tvar s := Stats.new()\n";
        let v = r.revisar("dominio/partida.gd", texto, &defs);
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!((v[0].linea, v[0].usa.as_str()), (4, "HudVida"));
        assert!(v[0].resumen().contains("dominio → presentacion"));
        // La UI sí puede usar el dominio.
        assert!(r.revisar("ui/hud.gd", "var p := Partida.new()", &defs).is_empty());
    }

    #[test]
    fn linea_sin_ruido() {
        assert_eq!(dependencias_de_linea("name: 'User', // Will be overridden by AuthBloc"), Vec::<String>::new());
        assert_eq!(dependencias_de_linea("Nature._('Adamant', EvStat.attack, EvStat.specialAttack);"), vec!["Nature", "EvStat"]);
        assert_eq!(dependencias_de_linea("if (command.phone != null) {"), Vec::<String>::new());
        assert_eq!(dependencias_de_linea("var h := HudVida.new() # usa HudPanel"), vec!["HudVida"]);
        assert_eq!(dependencias_de_linea("let a = crate::infra::AlmacenSqlite::abrir(x);"), vec!["AlmacenSqlite", "abrir"]);
    }

    #[test]
    fn imports_y_solo_tipos() {
        let r = ReglasArquitectura::detectar(["lib/src/domain/a.dart", "lib/src/infrastructure/db.dart"]).unwrap();
        let mut defs: HashMap<String, Vec<String>> = HashMap::new();
        defs.insert("specialAttack".into(), vec!["lib/src/infrastructure/db.dart".into()]);
        defs.insert("AppDatabase".into(), vec!["lib/src/infrastructure/db.dart".into()]);
        let t = "import '../../infrastructure/db.dart';
enum Ev { specialAttack('x') }
final AppDatabase db;
";
        let v = r.revisar("lib/src/domain/a.dart", t, &defs);
        let usos: Vec<(u32, &str)> = v.iter().map(|x| (x.linea, x.usa.as_str())).collect();
        assert_eq!(usos, vec![(1, "infrastructure"), (3, "AppDatabase")], "{v:?}");
    }

    #[test]
    fn reglas_propias_con_textos() {
        let json = r#"{"capas":[{"nombre":"core","carpetas":["src/core/**"]},{"nombre":"io","carpetas":["io"]}],
            "prohibido":[{"desde":"core","hacia":["io"],"por":"core puro"}],
            "textos":[{"en":"core","texto":"rusqlite","por":"nada de SQL en el núcleo"}]}"#;
        let r = ReglasArquitectura::desde_json(json, "x").unwrap();
        assert_eq!(r.capa_de("src/core/a.rs"), Some("core"));
        let v = r.revisar("src/core/a.rs", "use rusqlite::Connection;", &HashMap::new());
        assert_eq!(v.len(), 1);
        assert!(v[0].resumen().contains("rusqlite"));
        assert!(ReglasArquitectura::desde_json(r#"{"capas":[],"prohibido":[{"desde":"x","hacia":[]}]}"#, "x").is_err());
    }

    #[test]
    fn raiz_de_composicion_se_propone_y_se_respeta() {
        assert!(parece_raiz_composicion("lib/src/infrastructure/config/presentation_di.dart", ""));
        assert!(parece_raiz_composicion("src/injection.ts", ""));
        assert!(parece_raiz_composicion("app/wire.py", "c.bind(A)
c.bind(B)
"));
        assert!(!parece_raiz_composicion("src/infraestructura/sqlite.rs", "fn guardar() {}"));
        assert!(!parece_raiz_composicion("src/dominio/disco.rs", ""), "«di» solo cuenta como palabra entera");
        let mut r = ReglasArquitectura::detectar(["lib/domain/a.dart", "lib/infrastructure/b.dart", "lib/presentation/c.dart"]).unwrap();
        let rel = "lib/infrastructure/presentation_di.dart";
        assert_eq!(r.capa_de(rel), Some("infraestructura"));
        let texto = "import '../presentation/bloc.dart';
";
        assert!(!r.revisar(rel, texto, &HashMap::new()).is_empty(), "sin declararla, avisa");
        r.raiz_composicion.push("**/*_di.dart".into());
        assert!(r.revisar(rel, texto, &HashMap::new()).is_empty(), "declarada, se respeta");
    }
}
