//! Indexar: pasa al almacén lo que hay en disco, solo lo que cambió.

use std::collections::HashSet;
use std::time::Instant;

use serde::Serialize;

use brainhud_dominio::nota::Nota;
use brainhud_dominio::puertos::{Almacen, ArchivoFuente, ExtractorSimbolos, FuenteConocimiento};
use brainhud_dominio::simbolo::ArchivoCodigo;
use brainhud_dominio::Resultado;

/// Agrupa escrituras en una transacción (opcional para el almacén).
pub trait Lotes {
    fn abrir_lote(&self) -> Resultado<()>;
    fn cerrar_lote(&self) -> Resultado<()>;
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct InformeIndexado {
    pub notas_total: usize,
    pub notas_cambiadas: usize,
    pub notas_borradas: usize,
    pub proyectos: usize,
    pub proyectos_borrados: usize,
    pub archivos_total: usize,
    pub archivos_cambiados: usize,
    pub archivos_borrados: usize,
    pub simbolos_nuevos: usize,
    pub habilidades: usize,
    pub errores: Vec<String>,
    pub milisegundos: u128,
}

pub struct Indexar<'a, A: Almacen + Lotes> {
    pub almacen: &'a A,
    pub fuente: &'a (dyn FuenteConocimiento + Sync),
    pub extractor: &'a (dyn ExtractorSimbolos + Sync),
    /// Si se da, solo reindexa el código de este proyecto (las notas siempre).
    pub solo_proyecto: Option<String>,
    pub hilos: usize,
}

impl<'a, A: Almacen + Lotes> Indexar<'a, A> {
    pub fn ejecutar(&self, progreso: &mut dyn FnMut(&str)) -> Resultado<InformeIndexado> {
        let t0 = Instant::now();
        let mut inf = InformeIndexado::default();

        // 1. Notas.
        progreso("notas");
        let docs = self.fuente.documentos()?;
        let guardadas = self.almacen.notas_guardadas()?;
        let vivas: HashSet<String> = docs.iter().map(|d| d.ruta.clone()).collect();
        self.almacen.abrir_lote()?;
        for d in &docs {
            if guardadas.get(&d.ruta) == Some(&d.modificada) {
                continue;
            }
            self.almacen.guardar_nota(&Nota::desde_documento(d))?;
            inf.notas_cambiadas += 1;
        }
        for r in guardadas.keys().filter(|r| !vivas.contains(*r)) {
            self.almacen.borrar_nota(r)?;
            inf.notas_borradas += 1;
        }
        inf.notas_total = docs.len();

        // 2. Skills.
        let habilidades = self.fuente.habilidades()?;
        inf.habilidades = habilidades.len();
        self.almacen.reemplazar_habilidades(&habilidades)?;
        self.almacen.cerrar_lote()?;

        // 3. Proyectos y su código.
        progreso("proyectos");
        let proyectos = self.fuente.proyectos()?;
        inf.proyectos = proyectos.len();
        if self.solo_proyecto.is_none() {
            let ids: HashSet<String> = proyectos.iter().map(|p| p.id.clone()).collect();
            inf.proyectos_borrados = self.almacen.podar_proyectos(&ids)?;
        }
        for p in &proyectos {
            self.almacen.guardar_proyecto(p)?;
            if self.solo_proyecto.as_ref().is_some_and(|s| s != &p.id) {
                continue;
            }
            progreso(&p.nombre);
            let en_disco = match self.fuente.archivos_de_codigo(p) {
                Ok(a) => a,
                Err(e) => {
                    inf.errores.push(format!("{}: {e}", p.nombre));
                    continue;
                }
            };
            inf.archivos_total += en_disco.len();
            // Los lenguajes salen de los archivos de código reales: un `package.json` de
            // herramientas no convierte en JavaScript a un proyecto Python.
            let lenguajes = lenguajes_finales(&p.lenguajes, &en_disco);
            if lenguajes != p.lenguajes {
                let mut p2 = p.clone();
                p2.lenguajes = lenguajes;
                self.almacen.guardar_proyecto(&p2)?;
            }
            let guardados = self.almacen.archivos_guardados(&p.id)?;
            let vivos: HashSet<&str> = en_disco.iter().map(|a| a.ruta.as_str()).collect();
            let cambiados: Vec<&ArchivoFuente> = en_disco
                .iter()
                .filter(|a| guardados.get(&a.ruta) != Some(&(a.modificado, a.tamano)))
                .collect();
            let leidos = self.leer_y_extraer(&p.id, &cambiados, &mut inf.errores);
            self.almacen.abrir_lote()?;
            for a in &leidos {
                inf.simbolos_nuevos += a.simbolos.len();
                self.almacen.guardar_archivo(a)?;
            }
            inf.archivos_cambiados += leidos.len();
            for r in guardados.keys().filter(|r| !vivos.contains(r.as_str())) {
                self.almacen.borrar_archivo(r)?;
                inf.archivos_borrados += 1;
            }
            self.almacen.cerrar_lote()?;
        }
        inf.milisegundos = t0.elapsed().as_millis();
        Ok(inf)
    }

    /// Lee y extrae en paralelo; el almacén se escribe después, en un solo hilo.
    fn leer_y_extraer(&self, proyecto: &str, archivos: &[&ArchivoFuente], errores: &mut Vec<String>) -> Vec<ArchivoCodigo> {
        if archivos.is_empty() {
            return Vec::new();
        }
        let hilos = self.hilos.max(1).min(archivos.len());
        let trozo = archivos.len().div_ceil(hilos);
        let fuente = self.fuente;
        let extractor = self.extractor;
        let resultados: Vec<(Vec<ArchivoCodigo>, Vec<String>)> = std::thread::scope(|s| {
            let manejadores: Vec<_> = archivos
                .chunks(trozo)
                .map(|parte| {
                    // Pila grande: el árbol de sintaxis de un archivo muy anidado (generado, minificado)
                    // se recorre en profundidad y con los 2 MB por defecto tumbaba el proceso.
                    std::thread::Builder::new()
                        .name("brainhud-indexar".into())
                        .stack_size(PILA_HILO_INDEXAR)
                        .spawn_scoped(s, move || {
                        let mut ok = Vec::with_capacity(parte.len());
                        let mut mal = Vec::new();
                        for a in parte {
                            match fuente.leer(&a.ruta) {
                                Ok(texto) => {
                                    // Una sola pasada: símbolos y usos (sin comentarios ni textos si hay árbol).
                                    let (simbolos, usos) = extractor.analizar(a.lenguaje, &texto);
                                    ok.push(ArchivoCodigo {
                                        ruta: a.ruta.clone(),
                                        proyecto: proyecto.to_string(),
                                        lenguaje: a.lenguaje,
                                        modificado: a.modificado,
                                        tamano: a.tamano,
                                        simbolos,
                                        usos,
                                    })
                                }
                                Err(e) => mal.push(format!("{}: {e}", a.ruta)),
                            }
                        }
                        (ok, mal)
                    })
                    .expect("no se pudo crear un hilo de indexado (sin memoria)")
                })
                .collect();
            manejadores.into_iter().filter_map(|m| m.join().ok()).collect()
        });
        let mut out = Vec::with_capacity(archivos.len());
        for (ok, mal) in resultados {
            out.extend(ok);
            errores.extend(mal.into_iter().take(20));
        }
        out
    }
}

/// Lenguajes de un proyecto: por sus archivos de código si tiene; si no, los de sus
/// marcadores (`Cargo.toml`, `package.json`…).
pub fn lenguajes_finales(marcadores: &[String], archivos: &[ArchivoFuente]) -> Vec<String> {
    let por_archivos = lenguajes_de_archivos(archivos);
    if por_archivos.is_empty() {
        marcadores.to_vec()
    } else {
        por_archivos
    }
}

/// Pila de cada hilo de indexado (ver el comentario donde se crean).
const PILA_HILO_INDEXAR: usize = 64 * 1024 * 1024;

/// Los lenguajes con más archivos (hasta 3, y cada uno con al menos el 10 % de los archivos).
pub fn lenguajes_de_archivos(archivos: &[ArchivoFuente]) -> Vec<String> {
    let mut cuenta: std::collections::HashMap<&'static str, usize> = std::collections::HashMap::new();
    for a in archivos {
        *cuenta.entry(a.lenguaje.como_texto()).or_default() += 1;
    }
    let total = archivos.len().max(1);
    let mut v: Vec<(&str, usize)> = cuenta.into_iter().filter(|(_, n)| n * 10 >= total).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    v.into_iter().take(3).map(|(l, _)| l.to_string()).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::simbolo::Lenguaje;

    #[test]
    fn lenguajes_por_archivos() {
        let a = |l| ArchivoFuente { ruta: String::new(), lenguaje: l, modificado: 0, tamano: 0 };
        let mut v: Vec<ArchivoFuente> = (0..12).map(|_| a(Lenguaje::Python)).collect();
        v.push(a(Lenguaje::Lua)); // menos del 10 %: no cuenta
        v.extend((0..3).map(|_| a(Lenguaje::JavaScript)));
        assert_eq!(lenguajes_de_archivos(&v), vec!["python", "javascript"]);
    }

    #[test]
    fn un_package_json_no_tapa_un_proyecto_python() {
        let a = |l| ArchivoFuente { ruta: String::new(), lenguaje: l, modificado: 0, tamano: 0 };
        let archivos: Vec<ArchivoFuente> = (0..20).map(|_| a(Lenguaje::Python)).collect();
        let marcadores = vec!["javascript".to_string(), "python".to_string()];
        assert_eq!(lenguajes_finales(&marcadores, &archivos), vec!["python"]);
        // Sin archivos de código, quedan los marcadores.
        assert_eq!(lenguajes_finales(&marcadores, &[]), marcadores);
    }
}
