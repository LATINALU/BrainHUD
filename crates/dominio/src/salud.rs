//! Reglas de salud de la memoria (el «médico»).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::nota::{clave_de_ruta, Nota, TipoNota};
use crate::parecidas::{self, Comparador, Parentesco};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severidad {
    Peligro,
    Aviso,
    Revisar,
    Info,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Problema {
    pub regla: String,
    pub severidad: Severidad,
    pub ruta: String,
    pub mensaje: String,
}

/// Claude lee las primeras 200 líneas del índice al arrancar.
pub const INDICE_LINEAS_MAX: usize = 200;
pub const INDICE_BYTES_MAX: usize = 25 * 1024;
/// Largo de un buen gancho en MEMORY.md: título + para qué sirve, sin historial.
pub const GANCHO_IDEAL: usize = 200;

/// Revisa un conjunto de notas. `existe` responde si una ruta de código citada existe
/// (se usa para las rutas absolutas que nombran las notas).
pub fn revisar(notas: &[Nota]) -> Vec<Problema> {
    let mut out = Vec::new();
    // Claves conocidas: archivo y `name:` (por carpeta para la memoria).
    let mut claves: HashSet<String> = HashSet::new();
    for n in notas {
        claves.insert(clave_suelta(&n.clave()));
        claves.insert(clave_suelta(&n.nombre));
    }
    // Índices por carpeta de memoria.
    let mut indices: HashMap<&str, &Nota> = HashMap::new();
    for n in notas.iter().filter(|n| n.tipo == TipoNota::Indice) {
        indices.insert(n.carpeta(), n);
    }

    for n in notas {
        // Enlaces rotos (solo en la memoria: los docs enlazan archivos que no se indexan).
        let revisar_enlaces = n.es_memoria();
        for e in n.enlaces.iter().filter(|_| revisar_enlaces) {
            if !claves.contains(&clave_suelta(e)) && !e.contains('/') {
                out.push(Problema {
                    regla: "enlace_roto".into(),
                    severidad: if n.tipo == TipoNota::Indice { Severidad::Peligro } else { Severidad::Revisar },
                    ruta: n.ruta.clone(),
                    mensaje: format!("nombra «{e}», que no existe"),
                });
            }
        }
        if n.es_memoria() && n.tipo != TipoNota::Indice {
            if !n.encabezado_completo {
                out.push(Problema {
                    regla: "encabezado".into(),
                    severidad: Severidad::Aviso,
                    ruta: n.ruta.clone(),
                    mensaje: "le falta name, description o type en el encabezado".into(),
                });
            } else if n.descripcion.chars().count() < 15 {
                out.push(Problema {
                    regla: "descripcion_floja".into(),
                    severidad: Severidad::Info,
                    ruta: n.ruta.clone(),
                    mensaje: "la descripción es muy corta para decidir si leerla".into(),
                });
            }
            // El índice más cercano: el de su carpeta o, si no hay, el de una carpeta de arriba (las notas
            // que anexan los editores viven en `agentes/<editor>/` y se listan en `agentes/MEMORY.md`).
            let mut carpeta = n.carpeta();
            let mut ind_cercano = indices.get(carpeta);
            while ind_cercano.is_none() {
                match carpeta.rfind('/') {
                    Some(i) if i > 0 => {
                        carpeta = &carpeta[..i];
                        ind_cercano = indices.get(carpeta);
                    }
                    _ => break,
                }
            }
            match ind_cercano {
                Some(ind)
                    if !ind.enlaces.iter().any(|e| {
                        let e = clave_suelta(e.rsplit('/').next().unwrap_or(e));
                        e == clave_suelta(&n.clave()) || e == clave_suelta(&n.nombre)
                    }) =>
                {
                    out.push(Problema {
                        regla: "sin_indice".into(),
                        severidad: Severidad::Aviso,
                        ruta: n.ruta.clone(),
                        mensaje: "MEMORY.md no la lista: Claude no sabrá que existe".into(),
                    });
                }
                None => out.push(Problema {
                    regla: "sin_indice".into(),
                    severidad: Severidad::Aviso,
                    ruta: n.ruta.clone(),
                    mensaje: "su carpeta de memoria no tiene MEMORY.md".into(),
                }),
                _ => {}
            }
        }
        if n.tipo == TipoNota::Indice {
            let lineas = n.cuerpo.lines().count();
            let bytes = n.cuerpo.len();
            if lineas > INDICE_LINEAS_MAX || bytes > INDICE_BYTES_MAX {
                out.push(Problema {
                    regla: "indice_largo".into(),
                    severidad: Severidad::Peligro,
                    ruta: n.ruta.clone(),
                    mensaje: format!(
                        "{lineas} líneas y {} KB: Claude solo lee {INDICE_LINEAS_MAX} líneas / {} KB al arrancar",
                        bytes / 1024,
                        INDICE_BYTES_MAX / 1024
                    ),
                });
            }
            // Lo que cuesta: el índice entero entra en cada sesión.
            let tokens = |c: usize| c * 2 / 7; // ~3,5 caracteres por token
            let ahora: usize = n.cuerpo.chars().count();
            let compacto: usize = n.cuerpo.lines().map(|l| l.chars().count().min(GANCHO_IDEAL) + 1).sum();
            if tokens(ahora) > 1500 && tokens(ahora - compacto.min(ahora)) > 500 {
                out.push(Problema {
                    regla: "costo_indice".into(),
                    severidad: Severidad::Revisar,
                    ruta: n.ruta.clone(),
                    mensaje: format!(
                        "~{} tokens en cada sesión; con ganchos de hasta {GANCHO_IDEAL} caracteres (el detalle en cada nota) serían ~{}",
                        tokens(ahora),
                        tokens(compacto)
                    ),
                });
            }
            for (i, l) in n.cuerpo.lines().enumerate() {
                if l.chars().count() > 400 {
                    out.push(Problema {
                        regla: "gancho_largo".into(),
                        severidad: Severidad::Revisar,
                        ruta: n.ruta.clone(),
                        mensaje: format!(
                            "línea {}: {} caracteres; el índice es para ganchos cortos, el detalle va en la nota «{}»",
                            i + 1,
                            l.chars().count(),
                            primer_enlace(l).unwrap_or_default()
                        ),
                    });
                }
            }
        }
    }
    duplicadas(notas, &mut out);
    out.sort_by(|a, b| a.severidad.cmp(&b.severidad).then(a.ruta.cmp(&b.ruta)));
    out
}

/// Memorias que repiten a otra, y partes de lo mismo que no se nombran entre sí.
fn duplicadas(notas: &[Nota], out: &mut Vec<Problema>) {
    let memoria: Vec<Nota> = notas.iter().filter(|n| n.es_memoria()).cloned().collect();
    if memoria.len() < 2 {
        return;
    }
    let por_ruta: HashMap<&str, &Nota> = memoria.iter().map(|n| (n.ruta.as_str(), n)).collect();
    // El IDF sale de todas las notas: así «inventario» pesa lo que pesa en toda la memoria.
    let c = Comparador::nuevo(notas);
    for p in c.pares(parecidas::MINIMO) {
        let (Some(a), Some(b)) = (por_ruta.get(p.a.as_str()), por_ruta.get(p.b.as_str())) else { continue };
        if a.carpeta() != b.carpeta() {
            continue;
        }
        let comparten = p.comparten.join(", ");
        match p.parentesco {
            Parentesco::Distinta if p.puntaje >= parecidas::CASI_IGUAL => out.push(Problema {
                regla: "casi_igual".into(),
                severidad: Severidad::Revisar,
                ruta: a.ruta.clone(),
                mensaje: format!(
                    "se parece {:.0} % a «{}» (comparten {comparten}): ¿una repite a la otra? Si es lo mismo, júntalas",
                    p.puntaje * 100.0,
                    b.clave()
                ),
            }),
            Parentesco::Partes if !se_nombran(a, b) => out.push(Problema {
                regla: "partes_sueltas".into(),
                severidad: Severidad::Info,
                ruta: a.ruta.clone(),
                mensaje: format!("parece parte de lo mismo que «{}» y ninguna nombra a la otra", b.clave()),
            }),
            _ => {}
        }
    }
}

fn se_nombran(a: &Nota, b: &Nota) -> bool {
    let nombra = |x: &Nota, y: &Nota| {
        let claves = [clave_suelta(&y.clave()), clave_suelta(&y.nombre)];
        x.enlaces.iter().any(|e| claves.contains(&clave_suelta(e)))
    };
    nombra(a, b) || nombra(b, a)
}

/// `mi-juego-project`, `mi_juego_project` y `Mi Juego Project` son la misma nota.
pub fn clave_suelta(s: &str) -> String {
    s.to_lowercase().chars().map(|c| if c == '-' || c == ' ' { '_' } else { c }).collect()
}

fn primer_enlace(linea: &str) -> Option<String> {
    let i = linea.find("](")?;
    let resto = &linea[i + 2..];
    let f = resto.find(')')?;
    Some(clave_de_ruta(&resto[..f]))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn nota(ruta: &str, tipo: TipoNota, cuerpo: &str, enlaces: &[&str]) -> Nota {
        Nota {
            ruta: ruta.into(),
            nombre: clave_de_ruta(ruta),
            descripcion: "una descripción suficiente".into(),
            tipo,
            proyecto: None,
            cuerpo: cuerpo.into(),
            enlaces: enlaces.iter().map(|s| s.to_string()).collect(),
            modificada: 0,
            encabezado_completo: true,
        }
    }

    #[test]
    fn detecta_sin_indice_y_enlace_roto() {
        let notas = vec![
            nota("/m/memory/MEMORY.md", TipoNota::Indice, "- [A](a.md)", &["a"]),
            nota("/m/memory/a.md", TipoNota::Proyecto, "ver [[fantasma]]", &["fantasma"]),
            nota("/m/memory/b.md", TipoNota::Feedback, "", &[]),
        ];
        let p = revisar(&notas);
        assert!(p.iter().any(|x| x.regla == "enlace_roto" && x.ruta.ends_with("a.md")));
        assert!(p.iter().any(|x| x.regla == "sin_indice" && x.ruta.ends_with("b.md")));
        assert!(!p.iter().any(|x| x.regla == "sin_indice" && x.ruta.ends_with("a.md")));
        // Guion y guion bajo son lo mismo.
        let notas = vec![
            nota("/m/memory/MEMORY.md", TipoNota::Indice, "- [A](mi_nota.md)", &["mi_nota"]),
            nota("/m/memory/mi_nota.md", TipoNota::Proyecto, "ver [[mi-nota]]", &["mi-nota"]),
        ];
        assert!(revisar(&notas).is_empty(), "{:?}", revisar(&notas));
        // Un índice de la carpeta de arriba cubre las subcarpetas.
        let notas = vec![
            nota("/m/memory/agentes/MEMORY.md", TipoNota::Indice, "- [x](devin/ficha.md)", &["devin/ficha"]),
            nota("/m/memory/agentes/devin/ficha.md", TipoNota::Proyecto, "", &[]),
        ];
        assert!(revisar(&notas).is_empty(), "{:?}", revisar(&notas));
    }

    #[test]
    fn avisa_memorias_repetidas() {
        let temas = ["jardín plantas riego", "música guitarra acordes", "cocina recetas horno", "viajes mapas trenes"];
        let mut notas: Vec<Nota> = (0..8)
            .map(|i| nota(&format!("/m/memory/{}.md", ["sol", "luna", "mar", "rio", "pan", "te", "flor", "nube"][i]), TipoNota::Proyecto, temas[i % 4], &[]))
            .collect();
        let texto = "Inventario del gimnasio: productos, existencias, ventas en caja y cortes de turno.";
        notas.push(nota("/m/memory/gym.md", TipoNota::Proyecto, texto, &[]));
        notas.push(nota("/m/memory/gimnasio.md", TipoNota::Proyecto, texto, &[]));
        notas.push(nota("/m/memory/viaje.md", TipoNota::Proyecto, "Diario de viaje: trenes nocturnos, mochila y hostales baratos en Europa", &[]));
        notas.push(nota("/m/memory/viaje_2.md", TipoNota::Proyecto, "Diario de viaje: trenes nocturnos, mochila y hostales baratos en Asia", &[]));
        let p = revisar(&notas);
        let casi: Vec<_> = p.iter().filter(|x| x.regla == "casi_igual").collect();
        assert!(casi.iter().any(|x| x.ruta.ends_with("gimnasio.md") || x.ruta.ends_with("gym.md")), "{p:?}");
        assert!(p.iter().any(|x| x.regla == "partes_sueltas" && x.ruta.ends_with("viaje.md")), "{p:?}");
        assert!(!p.iter().any(|x| x.regla == "partes_sueltas" && !x.ruta.contains("viaje")), "{p:?}");
    }
}
