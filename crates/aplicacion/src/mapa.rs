//! El mapa del HUD: notas, proyectos y archivos como neuronas; enlaces, pertenencia
//! y lo aprendido del uso como conexiones.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use brainhud_dominio::anatomia::Forma;
use brainhud_dominio::disposicion::{disponer, Clase, Cuerpo, Lazo};
use brainhud_dominio::nota::{Nota, TipoNota};
use brainhud_dominio::parecidas::{Comparador, Parentesco};
use brainhud_dominio::proyecto::ResumenProyecto;
use brainhud_dominio::puertos::Almacen;
use brainhud_dominio::salud::clave_suelta;
use brainhud_dominio::{texto, Resultado};

/// Cuántas uniones aprendidas entran al mapa (las más fuertes).
pub const MAX_LAZOS: usize = 600;
/// Parecidas: desde qué puntaje y cuántas por nota, para no llenar el mapa de hilos.
pub const MINIMO_PARECIDA: f64 = 0.35;
pub const PARECIDAS_POR_NOTA: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaseNodo {
    Nota,
    Proyecto,
    Archivo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaseArista {
    /// Una nota nombra a otra.
    Enlace,
    /// Una nota o un archivo es de un proyecto.
    Pertenece,
    /// Una nota de memoria habla de un proyecto (su nombre la nombra).
    Habla,
    /// Se usaron juntos (hooks).
    Aprendido,
    /// Hablan de lo mismo (TF-IDF), sin que ninguna nombre a la otra.
    Parecida,
}

#[derive(Debug, Clone, Serialize)]
pub struct Nodo {
    pub id: String,
    pub clase: ClaseNodo,
    pub etiqueta: String,
    pub detalle: String,
    /// Tipo de nota, o lenguajes del proyecto, o extensión del archivo.
    pub tipo: String,
    pub proyecto: Option<String>,
    /// Para agrupar y colorear: carpeta de memoria, proyecto o «claude».
    pub grupo: String,
    /// Tamaño relativo (1 = normal).
    pub peso: f64,
    /// Su lugar en el cerebro (lo calcula `dominio::disposicion`; el HUD solo lo dibuja).
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Arista {
    pub a: String,
    pub b: String,
    pub clase: ClaseArista,
    pub peso: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Mapa {
    pub nodos: Vec<Nodo>,
    pub aristas: Vec<Arista>,
    /// La forma del cerebro con la que se dispusieron los nodos (crece con la cantidad).
    pub forma: Forma,
}

pub fn id_proyecto(id: &str) -> String {
    format!("p:{id}")
}

/// Proyecto (el de raíz más larga) que contiene una ruta.
pub fn proyecto_de_ruta(proyectos: &[ResumenProyecto], ruta: &str) -> Option<String> {
    proyectos
        .iter()
        .filter(|p| p.proyecto.contiene(ruta))
        .max_by_key(|p| p.proyecto.raiz.len())
        .map(|p| p.proyecto.id.clone())
}

/// Grupo de una nota: la carpeta de proyecto de su memoria (`C--Users-Brain`), su proyecto, o «claude».
pub fn grupo_de_nota(n: &Nota) -> String {
    if n.es_memoria() {
        let c = n.carpeta();
        let sin = c.strip_suffix("/memory").unwrap_or(c);
        return format!("memoria:{}", sin.rsplit('/').next().unwrap_or(sin));
    }
    match &n.proyecto {
        Some(p) => p.clone(),
        None => "claude".into(),
    }
}

pub struct ArmarMapa<'a, A: Almacen + ?Sized> {
    pub almacen: &'a A,
    pub ahora: i64,
}

impl<'a, A: Almacen + ?Sized> ArmarMapa<'a, A> {
    pub fn ejecutar(&self) -> Resultado<Mapa> {
        let proyectos = self.almacen.proyectos()?;
        let notas = self.almacen.notas()?;
        let mut nodos = Vec::new();
        let mut aristas = Vec::new();
        let mut ids: HashSet<String> = HashSet::new();

        for p in &proyectos {
            let id = id_proyecto(&p.proyecto.id);
            ids.insert(id.clone());
            nodos.push(Nodo {
                id,
                clase: ClaseNodo::Proyecto,
                etiqueta: p.proyecto.nombre.clone(),
                detalle: p.proyecto.descripcion.clone(),
                tipo: p.proyecto.lenguajes.join(", "),
                proyecto: Some(p.proyecto.id.clone()),
                grupo: p.proyecto.id.clone(),
                peso: 1.5 + (p.simbolos as f64 + 1.0).log10(),
                x: 0.0,
                y: 0.0,
                z: 0.0,
            });
        }

        // Claves para resolver `[[x]]` y `(x.md)`, preferentemente en la misma carpeta.
        let mut por_clave: HashMap<String, Vec<&Nota>> = HashMap::new();
        for n in &notas {
            por_clave.entry(clave_suelta(&n.clave())).or_default().push(n);
            let nom = clave_suelta(&n.nombre);
            if nom != clave_suelta(&n.clave()) {
                por_clave.entry(nom).or_default().push(n);
            }
        }
        let mut entrantes: HashMap<&str, usize> = HashMap::new();
        let mut enlaces = Vec::new();
        for n in &notas {
            let mut vistos = HashSet::new();
            for e in &n.enlaces {
                let Some(cands) = por_clave.get(&clave_suelta(e)) else { continue };
                let destino = cands.iter().find(|c| c.carpeta() == n.carpeta()).or_else(|| cands.first());
                if let Some(d) = destino {
                    if d.ruta != n.ruta && vistos.insert(d.ruta.as_str()) {
                        *entrantes.entry(d.ruta.as_str()).or_default() += 1;
                        enlaces.push((n.ruta.clone(), d.ruta.clone()));
                    }
                }
            }
        }

        for n in &notas {
            ids.insert(n.ruta.clone());
            let base = match n.tipo {
                TipoNota::Indice => 2.2,
                TipoNota::ClaudeMd => 1.6,
                _ => 1.0,
            };
            let ent = entrantes.get(n.ruta.as_str()).copied().unwrap_or(0) as f64;
            nodos.push(Nodo {
                id: n.ruta.clone(),
                clase: ClaseNodo::Nota,
                etiqueta: if n.tipo == TipoNota::Indice { "MEMORY.md".into() } else { n.nombre.clone() },
                detalle: n.descripcion.clone(),
                tipo: n.tipo.como_texto().into(),
                proyecto: n.proyecto.clone(),
                grupo: grupo_de_nota(n),
                peso: base + (ent + 1.0).ln() * 0.5,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            });
            if let Some(p) = &n.proyecto {
                let pid = id_proyecto(p);
                if ids.contains(&pid) {
                    aristas.push(Arista { a: n.ruta.clone(), b: pid, clase: ClaseArista::Pertenece, peso: 1.0 });
                }
            }
        }
        // Puentes memoria ⟷ proyecto: `tienda_project.md` habla de TIENDA.
        let nombres: Vec<(String, String)> = proyectos
            .iter()
            .map(|p| (id_proyecto(&p.proyecto.id), texto::palabras(&p.proyecto.nombre).concat()))
            .filter(|(_, n)| n.chars().count() >= 3)
            .collect();
        for n in notas.iter().filter(|n| n.es_memoria() && n.proyecto.is_none() && n.tipo != TipoNota::Indice) {
            let clave = texto::palabras(&n.nombre).concat() + " " + &texto::palabras(&n.clave()).concat();
            if let Some((pid, _)) = nombres.iter().filter(|(_, nom)| clave.contains(nom.as_str())).max_by_key(|(_, nom)| nom.len()) {
                aristas.push(Arista { a: n.ruta.clone(), b: pid.clone(), clase: ClaseArista::Habla, peso: 1.0 });
            }
        }
        // Parecidas que no se nombran: las de la misma plantilla (README, CLAUDE.md) no cuentan.
        let unidas: HashSet<(&str, &str)> =
            enlaces.iter().flat_map(|(a, b)| [(a.as_str(), b.as_str()), (b.as_str(), a.as_str())]).collect();
        let mut por_nota: HashMap<String, usize> = HashMap::new();
        let mut parecidas = Vec::new();
        for p in Comparador::nuevo(&notas).pares(MINIMO_PARECIDA) {
            if p.parentesco == Parentesco::Serie || unidas.contains(&(p.a.as_str(), p.b.as_str())) {
                continue;
            }
            let (na, nb) = (por_nota.get(&p.a).copied().unwrap_or(0), por_nota.get(&p.b).copied().unwrap_or(0));
            if na >= PARECIDAS_POR_NOTA || nb >= PARECIDAS_POR_NOTA {
                continue;
            }
            *por_nota.entry(p.a.clone()).or_default() += 1;
            *por_nota.entry(p.b.clone()).or_default() += 1;
            parecidas.push(Arista { a: p.a, b: p.b, clase: ClaseArista::Parecida, peso: p.puntaje });
        }
        for (a, b) in enlaces {
            aristas.push(Arista { a, b, clase: ClaseArista::Enlace, peso: 1.0 });
        }
        aristas.extend(parecidas);

        // Lo aprendido: si un extremo es código de un proyecto, ese archivo entra al mapa.
        for l in self.almacen.lazos_mas_fuertes(self.ahora, MAX_LAZOS)? {
            let mut ok = true;
            for r in [&l.a, &l.b] {
                if ids.contains(r) {
                    continue;
                }
                match proyecto_de_ruta(&proyectos, r) {
                    Some(p) => {
                        ids.insert(r.clone());
                        nodos.push(nodo_archivo(r, &p));
                        aristas.push(Arista {
                            a: r.clone(),
                            b: id_proyecto(&p),
                            clase: ClaseArista::Pertenece,
                            peso: 0.5,
                        });
                    }
                    None => ok = false,
                }
            }
            if ok {
                aristas.push(Arista { a: l.a, b: l.b, clase: ClaseArista::Aprendido, peso: l.peso });
            }
        }
        let forma = Forma::para(nodos.len());
        disponer_nodos(&forma, &mut nodos, &aristas);
        Ok(Mapa { nodos, aristas, forma })
    }
}

/// Calcula y anota el lugar de cada nodo dentro del cerebro.
fn disponer_nodos(forma: &Forma, nodos: &mut [Nodo], aristas: &[Arista]) {
    let indice: HashMap<&str, usize> = nodos.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let lazos: Vec<Lazo> = aristas
        .iter()
        .filter_map(|a| {
            // «Pertenece» ya lo resuelve la estructura; «habla» cruza de hemisferio y no acerca.
            let fuerza = match a.clase {
                ClaseArista::Enlace => 1.0,
                ClaseArista::Aprendido => (a.peso / 3.0).clamp(0.2, 1.0),
                ClaseArista::Parecida => (a.peso * 0.6).clamp(0.2, 0.6),
                ClaseArista::Pertenece | ClaseArista::Habla => return None,
            };
            Some(Lazo { a: *indice.get(a.a.as_str())?, b: *indice.get(a.b.as_str())?, fuerza })
        })
        .collect();
    // De qué proyecto habla cada nota de memoria (la arista «habla»): irá enfrente de él.
    let habla: HashMap<&str, &str> = aristas
        .iter()
        .filter(|a| a.clase == ClaseArista::Habla)
        .filter_map(|a| Some((a.a.as_str(), nodos[*indice.get(a.b.as_str())?].proyecto.as_deref()?)))
        .collect();
    let cuerpos: Vec<Cuerpo<'_>> = nodos
        .iter()
        .map(|n| Cuerpo {
            id: &n.id,
            clase: match n.clase {
                ClaseNodo::Proyecto => Clase::Proyecto,
                ClaseNodo::Nota => Clase::Nota,
                ClaseNodo::Archivo => Clase::Archivo,
            },
            proyecto: n.proyecto.as_deref(),
            grupo: &n.grupo,
            habla_de: habla.get(n.id.as_str()).copied(),
            peso: n.peso,
        })
        .collect();
    let posiciones = disponer(forma, &cuerpos, &lazos);
    for (n, p) in nodos.iter_mut().zip(posiciones) {
        (n.x, n.y, n.z) = (p[0] as f32, p[1] as f32, p[2] as f32);
    }
}

/// Nodo de un archivo de código (también lo usa el HUD cuando aparece uno en vivo).
pub fn nodo_archivo(ruta: &str, proyecto: &str) -> Nodo {
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta).to_string();
    let ext = nombre.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    Nodo {
        id: ruta.to_string(),
        clase: ClaseNodo::Archivo,
        etiqueta: nombre,
        detalle: ruta.to_string(),
        tipo: ext,
        proyecto: Some(proyecto.to_string()),
        grupo: proyecto.to_string(),
        peso: 0.7,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn grupo_de_memoria() {
        let n = Nota {
            ruta: "C:/Users/x/.claude/projects/C--Users-x/memory/a.md".into(),
            nombre: "a".into(),
            descripcion: String::new(),
            tipo: TipoNota::Proyecto,
            proyecto: None,
            cuerpo: String::new(),
            enlaces: vec![],
            modificada: 0,
            encabezado_completo: true,
        };
        assert_eq!(grupo_de_nota(&n), "memoria:C--Users-x");
    }
}
