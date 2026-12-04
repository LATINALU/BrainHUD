//! Casos de uso sobre el grafo de referencias: el mapa del repo (para orientarse en un proyecto
//! sin leer veinte archivos), el impacto de cambiar un símbolo y qué pruebas cubren un cambio.

use std::collections::{BTreeMap, HashMap, HashSet};

use brainhud_dominio::proyecto::Proyecto;
use brainhud_dominio::puertos::Almacen;
use brainhud_dominio::referencias::{es_prueba, EntradaMapa, Grafo};
use brainhud_dominio::simbolo::{Lenguaje, SimboloUbicado};
use brainhud_dominio::{ErrorDominio, Resultado};

use crate::proyectos::Proyectos;

pub struct GrafoProyecto {
    pub proyecto: Proyecto,
    pub grafo: Grafo,
    pub lenguajes: HashMap<String, Lenguaje>,
}

/// Arma el grafo de un proyecto (por id o nombre).
pub fn armar<A: Almacen + ?Sized>(almacen: &A, proyecto: &str) -> Resultado<GrafoProyecto> {
    let p = Proyectos { almacen }.resolver(proyecto)?.proyecto;
    let usos = almacen.usos_de_proyecto(&p.id)?;
    let simbolos = almacen.simbolos_de_proyecto(&p.id)?;
    let lenguajes = simbolos.iter().map(|s| (s.ruta.clone(), s.lenguaje)).collect();
    Ok(GrafoProyecto { grafo: Grafo::armar(&usos, simbolos), proyecto: p, lenguajes })
}

/// El mapa del repo: los archivos más centrales y lo que exponen.
pub struct MapaRepo {
    pub proyecto: Proyecto,
    pub total_archivos: usize,
    pub entradas: Vec<EntradaMapa>,
}

pub fn mapa<A: Almacen + ?Sized>(almacen: &A, proyecto: &str, max_archivos: usize) -> Resultado<MapaRepo> {
    let g = armar(almacen, proyecto)?;
    Ok(MapaRepo { total_archivos: g.grafo.rutas.len(), entradas: g.grafo.mapa(max_archivos, 6), proyecto: g.proyecto })
}

/// Quién se entera si cambia un símbolo.
#[derive(Debug, Clone)]
pub struct Impacto {
    pub definicion: SimboloUbicado,
    /// Archivos que lo usan (sin pruebas).
    pub usan: Vec<String>,
    /// Archivos de prueba que lo usan.
    pub pruebas: Vec<String>,
    /// Definido en demasiados archivos para seguirlo con certeza.
    pub generico: bool,
}

pub fn impacto<A: Almacen + ?Sized>(almacen: &A, nombre: &str, proyecto: Option<&str>) -> Resultado<Vec<Impacto>> {
    // El proyecto filtra en la consulta: un nombre común en otros proyectos no tapa al de este.
    let id = match proyecto {
        Some(p) => Some(Proyectos { almacen }.resolver(p)?.proyecto.id),
        None => None,
    };
    let defs = almacen.simbolos_por_nombre(nombre, id.as_deref(), 50)?;
    if defs.is_empty() {
        return Err(ErrorDominio::NoEncontrado(format!("símbolo «{nombre}»")));
    }
    let mut grafos: HashMap<String, GrafoProyecto> = HashMap::new();
    let mut out = Vec::new();
    for d in defs.into_iter().take(6) {
        if !grafos.contains_key(&d.proyecto) {
            grafos.insert(d.proyecto.clone(), armar(almacen, &d.proyecto)?);
        }
        let g = &grafos[&d.proyecto].grafo;
        let (pruebas, usan): (Vec<String>, Vec<String>) =
            g.usan_de(&d.simbolo.nombre, &d.ruta).into_iter().map(str::to_string).partition(|r| es_prueba(r));
        out.push(Impacto { generico: !g.rastreable(&d.simbolo.nombre), definicion: d, usan, pruebas });
    }
    Ok(out)
}

/// Las pruebas que conviene correr tras cambiar unos archivos, y cómo.
#[derive(Debug, Clone, Default)]
pub struct PlanPruebas {
    /// Prueba y por qué (qué nombres cambiados usa).
    pub pruebas: Vec<(String, Vec<String>)>,
    /// Comandos sugeridos para correr solo esas pruebas.
    pub comandos: Vec<String>,
    /// Archivos cambiados que ninguna prueba cubre.
    pub sin_cubrir: Vec<String>,
    /// Pruebas que también tocan el cambio pero lo hacen de lejos (nombres que usan casi todas).
    pub de_lejos: Vec<String>,
    /// Diagnósticos y barridos (diag_*, bench*) que tocan el cambio: largos, no se sugieren.
    pub diagnosticos: Vec<String>,
}

/// Cuántas pruebas sugerir como mucho, y desde qué fracción del mejor puntaje.
const MAX_PRUEBAS: usize = 5;
const CORTE_RELATIVO: f64 = 0.3;

/// Scripts de diagnóstico o barridos: largos, no son pruebas de lo cambiado.
fn es_diagnostico(ruta: &str) -> bool {
    let t = tallo(ruta);
    ["diag", "bench", "barrido", "perf", "stress", "soak"].iter().any(|m| t.starts_with(m))
}

/// `cambiados`: rutas absolutas (con `/`) de los archivos tocados.
pub fn pruebas_para<A: Almacen + ?Sized>(
    almacen: &A,
    proyecto: &str,
    cambiados: &[String],
    leer: &dyn Fn(&str) -> Option<String>,
) -> Resultado<PlanPruebas> {
    let g = armar(almacen, proyecto)?;
    let defs = almacen.simbolos_de_proyecto(&g.proyecto.id)?;
    Ok(plan_con(&g, &defs, cambiados, leer))
}

/// Al editar un archivo: quién depende de él y qué pruebas correr después.
#[derive(Debug, Clone)]
pub struct AvisoEdicion {
    pub proyecto: Proyecto,
    /// Archivos (no pruebas) que usan algo que este define.
    pub usan: Vec<String>,
    pub plan: PlanPruebas,
}

pub fn al_editar<A: Almacen + ?Sized>(
    almacen: &A,
    proyecto: &str,
    ruta: &str,
    leer: &dyn Fn(&str) -> Option<String>,
) -> Resultado<AvisoEdicion> {
    let g = armar(almacen, proyecto)?;
    let defs = almacen.simbolos_de_proyecto(&g.proyecto.id)?;
    let mut usan: Vec<String> = defs
        .iter()
        .filter(|s| s.ruta == ruta && g.grafo.rastreable(&s.simbolo.nombre))
        .flat_map(|s| g.grafo.usan_de(&s.simbolo.nombre, ruta))
        .filter(|u| !es_prueba(u))
        .map(str::to_string)
        .collect();
    usan.sort();
    usan.dedup();
    let plan = plan_con(&g, &defs, &[ruta.to_string()], leer);
    Ok(AvisoEdicion { proyecto: g.proyecto, usan, plan })
}

fn plan_con(g: &GrafoProyecto, defs: &[SimboloUbicado], cambiados: &[String], leer: &dyn Fn(&str) -> Option<String>) -> PlanPruebas {
    let mut por_prueba: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut cubiertos: HashSet<&str> = HashSet::new();
    for c in cambiados {
        if es_prueba(c) {
            por_prueba.entry(c.clone()).or_default().push("(se cambió la prueba)".into());
            cubiertos.insert(c);
            continue;
        }
        if pruebas_adentro(c, leer) {
            cubiertos.insert(c);
        }
        let tallo = tallo(c);
        // Las pruebas que usan lo que define el archivo cambiado.
        for s in defs.iter().filter(|s| &s.ruta == c && g.grafo.rastreable(&s.simbolo.nombre)) {
            for u in g.grafo.usan_de(&s.simbolo.nombre, c).into_iter().filter(|u| es_prueba(u)) {
                let v = por_prueba.entry(u.to_string()).or_default();
                if !v.contains(&s.simbolo.nombre) {
                    v.push(s.simbolo.nombre.clone());
                }
                cubiertos.insert(c);
            }
        }
        // Y las que se llaman como él (combate.gd ↔ test/pruebas_combate.gd, foo.rs ↔ foo_test.rs).
        for r in g.grafo.rutas.iter().filter(|r| es_prueba(r) && tallo.len() >= 4 && self::tallo(r).contains(&tallo)) {
            por_prueba.entry(r.clone()).or_default().push(format!("(nombre: {tallo})"));
            cubiertos.insert(c);
        }
    }
    // Un nombre que usan muchas pruebas no dice cuál prueba lo cambiado: pesa 1/(pruebas que lo usan).
    let mut df: HashMap<&str, usize> = HashMap::new();
    for m in por_prueba.values() {
        for n in m {
            *df.entry(n.as_str()).or_insert(0) += 1;
        }
    }
    let puntaje = |m: &Vec<String>| -> f64 {
        m.iter()
            .map(|n| if n.starts_with('(') { 2.0 } else { 1.0 / df.get(n.as_str()).copied().unwrap_or(1) as f64 })
            .sum()
    };
    let mut diagnosticos = Vec::new();
    let mut todas: Vec<(f64, String, Vec<String>)> = Vec::new();
    for (r, mut m) in por_prueba.clone() {
        if es_diagnostico(&r) {
            diagnosticos.push(r);
            continue;
        }
        let p = puntaje(&m);
        // Los motivos más específicos primero.
        m.sort_by_key(|n| df.get(n.as_str()).copied().unwrap_or(0));
        todas.push((p, r, m));
    }
    todas.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mejor = todas.first().map(|t| t.0).unwrap_or(0.0);
    let (elegidas, resto): (Vec<_>, Vec<_>) =
        todas.into_iter().enumerate().partition(|(i, t)| *i < MAX_PRUEBAS && t.0 >= mejor * CORTE_RELATIVO);
    let pruebas: Vec<(String, Vec<String>)> = elegidas.into_iter().map(|(_, (_, r, m))| (r, m)).collect();
    let de_lejos = resto.into_iter().map(|(_, (_, r, _))| r).collect();
    let comandos = comandos(g, &pruebas, cambiados, leer);
    let sin_cubrir = cambiados.iter().filter(|c| !cubiertos.contains(c.as_str())).cloned().collect();
    PlanPruebas { pruebas, comandos, sin_cubrir, de_lejos, diagnosticos }
}

/// Un .rs con su módulo de pruebas adentro (`#[cfg(test)]` al principio de una línea).
fn pruebas_adentro(ruta: &str, leer: &dyn Fn(&str) -> Option<String>) -> bool {
    ruta.ends_with(".rs") && leer(ruta).is_some_and(|t| t.lines().any(|l| l.trim_start().starts_with("#[cfg(test)]")))
}

fn tallo(ruta: &str) -> String {
    let n = ruta.rsplit('/').next().unwrap_or(ruta);
    n.split('.').next().unwrap_or(n).to_lowercase()
}

fn relativa(p: &Proyecto, ruta: &str) -> String {
    ruta.strip_prefix(&p.raiz).map(|r| r.trim_start_matches('/').to_string()).unwrap_or_else(|| ruta.to_string())
}

/// Comandos por lenguaje para correr solo lo que hace falta.
fn comandos(g: &GrafoProyecto, pruebas: &[(String, Vec<String>)], cambiados: &[String], leer: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let p = &g.proyecto;
    let mut por_lenguaje: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for (r, _) in pruebas.iter().take(12) {
        let lang = g.lenguajes.get(r).copied().or_else(|| r.rsplit_once('.').and_then(|(_, e)| Lenguaje::por_extension(e)));
        let clave = match lang {
            Some(Lenguaje::GdScript) => "godot",
            Some(Lenguaje::Dart) => "dart",
            Some(Lenguaje::Python) => "python",
            Some(Lenguaje::TypeScript | Lenguaje::JavaScript) => "js",
            Some(Lenguaje::Rust) => "rust",
            _ => continue,
        };
        por_lenguaje.entry(clave).or_default().push(relativa(p, r));
    }
    let mut out = Vec::new();
    for (lang, archivos) in &por_lenguaje {
        match *lang {
            "godot" => out.extend(archivos.iter().map(|a| format!("godot --headless --path . -s res://{a}"))),
            "dart" => out.push(format!("flutter test {}", archivos.join(" "))),
            "python" => out.push(format!("python -m pytest {}", archivos.join(" "))),
            "js" => {
                let pkg = leer(&format!("{}/package.json", p.raiz)).unwrap_or_default();
                let corredor = if pkg.contains("vitest") { "npx vitest run" } else if pkg.contains("jest") { "npx jest" } else { "npm test --" };
                out.push(format!("{corredor} {}", archivos.join(" ")));
            }
            "rust" => {
                for a in archivos {
                    // tests/x.rs de un crate: cargo test -p <crate> --test x
                    let (krate, prueba) = crate_de(p, a, leer);
                    out.push(match krate {
                        Some(k) => format!("cargo test -p {k} --test {prueba}"),
                        None => format!("cargo test --test {prueba}"),
                    });
                }
            }
            _ => {}
        }
    }
    // Rust también prueba dentro de los módulos (#[cfg(test)]): por cada .rs cambiado, su módulo.
    for c in cambiados.iter().filter(|c| c.ends_with(".rs") && !es_prueba(c)) {
        if pruebas_adentro(c, leer) {
            let rel = relativa(p, c);
            let (krate, _) = crate_de(p, &rel, leer);
            let modulo = tallo(c);
            out.push(match krate {
                Some(k) => format!("cargo test -p {k} {modulo}"),
                None => format!("cargo test {modulo}"),
            });
        }
    }
    out.dedup();
    out
}

/// El paquete de Cargo que contiene una ruta relativa, y el nombre de la prueba.
fn crate_de(p: &Proyecto, rel: &str, leer: &dyn Fn(&str) -> Option<String>) -> (Option<String>, String) {
    let partes: Vec<&str> = rel.split('/').collect();
    let prueba = tallo(rel);
    for corte in (1..partes.len()).rev() {
        let dir = partes[..corte].join("/");
        if let Some(toml) = leer(&format!("{}/{dir}/Cargo.toml", p.raiz)) {
            let nombre = toml
                .lines()
                .skip_while(|l| l.trim() != "[package]")
                .find_map(|l| l.trim().strip_prefix("name").and_then(|r| r.split('"').nth(1)).map(str::to_string));
            return (nombre, prueba);
        }
    }
    (None, prueba)
}
