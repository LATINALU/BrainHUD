//! Notas parecidas: cada nota se vuelve un vector TF-IDF de sus raíces y se comparan
//! por coseno. Sirve para ver de qué otras notas está cerca una, para avisar cuando una
//! memoria nueva repite a una que ya existe y para que el médico señale duplicados.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::nota::{Nota, TipoNota};
use crate::salud::clave_suelta;
use crate::texto;

/// Desde aquí dos notas se muestran como parecidas.
pub const MINIMO: f64 = 0.30;
/// Desde aquí el médico pregunta si una repite a la otra.
pub const CASI_IGUAL: f64 = 0.70;
/// Nombre y descripción dicen de qué trata la nota: pesan como varias líneas del cuerpo.
const PESO_FICHA: f64 = 3.0;
/// Una raíz que está en más de esta fracción de las notas no distingue nada.
const TOPE_DF: f64 = 0.30;
const LETRAS_MINIMAS: usize = 3;

/// Cómo están emparentadas dos notas por su nombre de archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Parentesco {
    /// Nada en el nombre las une: si se parecen, quizá una repite a la otra.
    Distinta,
    /// Mismo nombre en carpetas distintas (`README.md`, `CLAUDE.md`): de la misma plantilla a propósito.
    Serie,
    /// El mismo nombre salvo un número (`historial` y `historial_2`): partes de lo mismo.
    Partes,
}

/// Lo que se cuenta de una nota: peso de cada raíz y la palabra que la representa.
#[derive(Debug, Clone, Default)]
pub struct Conteo {
    pub tf: HashMap<String, f64>,
    pub forma: HashMap<String, String>,
}

impl Conteo {
    pub fn de_nota(n: &Nota) -> Self {
        let mut c = Self::default();
        c.sumar(&n.cuerpo, 1.0);
        c.sumar(&format!("{}\n{}", n.nombre.replace(['_', '-'], " "), n.descripcion), PESO_FICHA);
        c
    }

    fn sumar(&mut self, t: &str, peso: f64) {
        // Las direcciones web son ruido: `https`, `github`, `com`…
        let mut limpio = String::with_capacity(t.len());
        for w in t.split_whitespace() {
            if !w.contains("://") && !w.starts_with("www.") {
                limpio.push_str(w);
                limpio.push(' ');
            }
        }
        // Una palabra se repite mucho: su raíz se calcula una vez.
        let mut raices: HashMap<String, Option<String>> = HashMap::new();
        for p in texto::palabras(&limpio) {
            let r = match raices.get(&p) {
                Some(r) => r.clone(),
                None => {
                    let util = p.chars().count() >= LETRAS_MINIMAS
                        && p.len() <= 40
                        && !p.chars().all(|c| c.is_ascii_digit())
                        && !texto::es_vacia(&p);
                    let r = util.then(|| texto::raiz(&p));
                    raices.insert(p.clone(), r.clone());
                    r
                }
            };
            let Some(r) = r else { continue };
            match self.tf.get_mut(&r) {
                Some(x) => *x += peso,
                None => {
                    self.forma.insert(r.clone(), p);
                    self.tf.insert(r, peso);
                }
            }
        }
    }
}

/// Vector TF-IDF normalizado (largo 1).
pub type Vector = HashMap<String, f64>;

/// Una nota parecida a otra.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parecido {
    pub ruta: String,
    pub puntaje: f64,
    /// Las palabras que más pesan en las dos.
    pub comparten: Vec<String>,
    pub parentesco: Parentesco,
}

/// Un par de notas parecidas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Par {
    pub a: String,
    pub b: String,
    pub puntaje: f64,
    pub comparten: Vec<String>,
    pub parentesco: Parentesco,
}

/// Compara un conjunto de notas entre sí (y contra textos nuevos).
pub struct Comparador<'a> {
    notas: Vec<&'a Nota>,
    conteos: Vec<Conteo>,
    vectores: Vec<Vector>,
    /// En cuántas notas está cada raíz.
    df: HashMap<String, usize>,
}

/// Si una nota entra en la comparación: el índice (MEMORY.md) se parece a todo.
pub fn comparable(n: &Nota) -> bool {
    n.tipo != TipoNota::Indice
}

impl<'a> Comparador<'a> {
    pub fn nuevo(notas: &'a [Nota]) -> Self {
        let notas: Vec<&Nota> = notas.iter().filter(|n| comparable(n)).collect();
        let conteos = contar_todas(&notas);
        let total = conteos.len();
        let mut df: HashMap<String, usize> = HashMap::new();
        for c in &conteos {
            for r in c.tf.keys() {
                *df.entry(r.clone()).or_default() += 1;
            }
        }
        let vectores = conteos.iter().map(|c| vectorizar(c, |r| idf(df.get(r).copied().unwrap_or(0), total))).collect();
        Self { notas, conteos, vectores, df }
    }

    pub fn cuantas(&self) -> usize {
        self.notas.len()
    }

    /// Todos los pares con puntaje desde `minimo`, del más parecido al menos.
    pub fn pares(&self, minimo: f64) -> Vec<Par> {
        // Listas invertidas: solo se suman los productos de raíces en común.
        let mut listas: HashMap<&str, Vec<(usize, f64)>> = HashMap::new();
        for (i, v) in self.vectores.iter().enumerate() {
            for (r, x) in v {
                listas.entry(r.as_str()).or_default().push((i, *x));
            }
        }
        // Matriz densa (i < j): unos cientos de notas caben de sobra y es mucho más rápida que un mapa.
        let n = self.vectores.len();
        let mut suma = vec![0.0f64; n * n];
        for lista in listas.values() {
            for (k, (i, xi)) in lista.iter().enumerate() {
                for (j, xj) in &lista[k + 1..] {
                    suma[i * n + j] += xi * xj;
                }
            }
        }
        let mut out: Vec<Par> = (0..n)
            .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
            .map(|(i, j)| ((i, j), suma[i * n + j]))
            .filter(|(_, s)| *s >= minimo)
            .map(|((i, j), s)| Par {
                a: self.notas[i].ruta.clone(),
                b: self.notas[j].ruta.clone(),
                puntaje: redondear(s),
                comparten: comparten(&self.vectores[i], &self.vectores[j], &self.conteos[i], 5),
                parentesco: parentesco(&self.notas[i].ruta, &self.notas[j].ruta),
            })
            .collect();
        out.sort_by(|x, y| y.puntaje.total_cmp(&x.puntaje).then_with(|| x.a.cmp(&y.a)).then_with(|| x.b.cmp(&y.b)));
        out
    }

    /// Las `n` notas más parecidas a una del conjunto. `None` si no está (o es el índice).
    pub fn vecinas(&self, ruta: &str, n: usize, minimo: f64) -> Option<Vec<Parecido>> {
        let i = self.notas.iter().position(|x| x.ruta == ruta)?;
        Some(self.contra_vector(&self.vectores[i], &self.conteos[i], ruta, n, minimo))
    }

    /// Las `n` notas más parecidas a una nota de afuera (por ejemplo, recién escrita).
    /// Se la cuenta como una nota más (si no, una palabra que solo comparte con una de
    /// las notas no pesaría nada), así que se rehacen los vectores con ella adentro.
    pub fn contra(&self, nota: &Nota, n: usize, minimo: f64) -> Vec<Parecido> {
        let c = Conteo::de_nota(nota);
        let total = self.notas.iter().filter(|x| x.ruta != nota.ruta).count() + 1;
        let propia = self.notas.iter().position(|x| x.ruta == nota.ruta);
        let peso = |r: &str| {
            let mut d = self.df.get(r).copied().unwrap_or(0) + usize::from(c.tf.contains_key(r));
            if let Some(i) = propia {
                d -= usize::from(self.conteos[i].tf.contains_key(r));
            }
            idf(d, total)
        };
        let v = vectorizar(&c, peso);
        let otros: Vec<Vector> = self.conteos.iter().map(|x| vectorizar(x, peso)).collect();
        self.contra_vectores(&v, &c, &otros, &nota.ruta, n, minimo)
    }

    fn contra_vector(&self, v: &Vector, c: &Conteo, ruta: &str, n: usize, minimo: f64) -> Vec<Parecido> {
        self.contra_vectores(v, c, &self.vectores, ruta, n, minimo)
    }

    fn contra_vectores(&self, v: &Vector, c: &Conteo, otros: &[Vector], ruta: &str, n: usize, minimo: f64) -> Vec<Parecido> {
        let mut out: Vec<Parecido> = otros
            .iter()
            .enumerate()
            .filter(|(j, _)| self.notas[*j].ruta != ruta)
            .filter_map(|(j, w)| {
                let s = coseno(v, w);
                (s >= minimo).then(|| Parecido {
                    ruta: self.notas[j].ruta.clone(),
                    puntaje: redondear(s),
                    comparten: comparten(v, w, c, 5),
                    parentesco: parentesco(ruta, &self.notas[j].ruta),
                })
            })
            .collect();
        out.sort_by(|a, b| b.puntaje.total_cmp(&a.puntaje).then_with(|| a.ruta.cmp(&b.ruta)));
        out.truncate(n);
        out
    }
}

/// Peso de una raíz que está en `df` de `total` notas: nada si está en una sola (no une
/// a nadie) o en demasiadas (no distingue).
fn idf(df: usize, total: usize) -> Option<f64> {
    let tope = ((total as f64 * TOPE_DF) as usize).max(3);
    (df >= 2 && df <= tope).then(|| (total as f64 / df as f64).ln())
}

/// Contar es lo que más tarda (todo el texto de la memoria y la documentación): se reparte en hilos.
fn contar_todas(notas: &[&Nota]) -> Vec<Conteo> {
    let hilos = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8);
    if hilos < 2 || notas.len() < 16 {
        return notas.iter().map(|n| Conteo::de_nota(n)).collect();
    }
    let trozo = notas.len().div_ceil(hilos);
    std::thread::scope(|s| {
        let tareas: Vec<_> = notas
            .chunks(trozo)
            .map(|parte| s.spawn(move || parte.iter().map(|n| Conteo::de_nota(n)).collect::<Vec<_>>()))
            .collect();
        tareas.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    })
}

fn vectorizar(c: &Conteo, idf: impl Fn(&str) -> Option<f64>) -> Vector {
    let mut v: Vector = c
        .tf
        .iter()
        .filter_map(|(r, tf)| idf(r).map(|w| (r.clone(), (1.0 + tf.ln()) * w)))
        .collect();
    let norma = v.values().map(|x| x * x).sum::<f64>().sqrt();
    if norma > 0.0 {
        v.values_mut().for_each(|x| *x /= norma);
    }
    v
}

pub fn coseno(a: &Vector, b: &Vector) -> f64 {
    let (chico, grande) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    chico.iter().filter_map(|(r, x)| grande.get(r).map(|y| x * y)).sum()
}

/// Las palabras que más aportan al parecido, con la forma que tienen en la primera nota.
fn comparten(a: &Vector, b: &Vector, conteo_a: &Conteo, n: usize) -> Vec<String> {
    let mut comunes: Vec<(f64, &str)> = a.iter().filter_map(|(r, x)| b.get(r).map(|y| (x * y, r.as_str()))).collect();
    comunes.sort_by(|x, y| y.0.total_cmp(&x.0).then_with(|| x.1.cmp(y.1)));
    comunes
        .into_iter()
        .take(n)
        .map(|(_, r)| conteo_a.forma.get(r).cloned().unwrap_or_else(|| r.to_string()))
        .collect()
}

fn redondear(x: f64) -> f64 {
    (x.min(1.0) * 1000.0).round() / 1000.0
}

/// Nombre de archivo sin `.md`, en minúsculas.
fn tallo(ruta: &str) -> String {
    crate::nota::clave_de_ruta(ruta)
}

fn carpeta(ruta: &str) -> &str {
    ruta.rsplit_once('/').map(|(c, _)| c).unwrap_or("")
}

/// El nombre sin números ni separadores: `historial_2` y `historial` dan lo mismo.
fn sin_numeros(nombre: &str) -> String {
    nombre.chars().filter(|c| c.is_alphabetic()).collect()
}

pub fn parentesco(a: &str, b: &str) -> Parentesco {
    let (ta, tb) = (tallo(a), tallo(b));
    if clave_suelta(&ta) == clave_suelta(&tb) {
        return if carpeta(a) == carpeta(b) { Parentesco::Distinta } else { Parentesco::Serie };
    }
    let (sa, sb) = (sin_numeros(&ta), sin_numeros(&tb));
    if sa.chars().count() >= 3 && sa == sb {
        return Parentesco::Partes;
    }
    Parentesco::Distinta
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn nota(ruta: &str, nombre: &str, cuerpo: &str) -> Nota {
        Nota {
            ruta: ruta.into(),
            nombre: nombre.into(),
            descripcion: String::new(),
            tipo: TipoNota::Proyecto,
            proyecto: None,
            cuerpo: cuerpo.into(),
            enlaces: vec![],
            modificada: 0,
            encabezado_completo: true,
        }
    }

    fn relleno(i: usize) -> Nota {
        let temas = ["jardín plantas riego", "música guitarra acordes", "cocina recetas horno", "viajes mapas trenes"];
        nota(&format!("/m/memory/r{i}.md"), &format!("r{i}"), temas[i % temas.len()])
    }

    #[test]
    fn encuentra_la_mas_parecida() {
        let mut notas: Vec<Nota> = (0..8).map(relleno).collect();
        notas.push(nota(
            "/m/memory/gym.md",
            "gym",
            "Inventario del gimnasio: productos, existencias, ventas en caja y cortes de turno.",
        ));
        notas.push(nota(
            "/m/memory/gym_inventario.md",
            "gym inventario",
            "El inventario guarda existencias de productos; la caja descuenta en cada venta.",
        ));
        notas.push(nota("/m/memory/naves.md", "naves", "Metroidvania con jefes, reliquias y runas por piso."));
        notas.push(nota("/m/memory/MEMORY.md", "memory", "inventario productos jefes reliquias"));
        notas.last_mut().unwrap().tipo = TipoNota::Indice;

        let c = Comparador::nuevo(&notas);
        assert_eq!(c.cuantas(), 11, "el índice no entra");
        let v = c.vecinas("/m/memory/gym.md", 3, 0.1).unwrap();
        assert_eq!(v[0].ruta, "/m/memory/gym_inventario.md");
        assert!(v[0].comparten.iter().any(|p| p.starts_with("inventari")), "{:?}", v[0].comparten);
        assert!(!v.iter().any(|p| p.ruta.ends_with("naves.md")));
        assert!(c.vecinas("/m/memory/MEMORY.md", 3, 0.1).is_none());

        let pares = c.pares(0.1);
        assert!(pares.iter().any(|p| p.a.ends_with("gym.md") && p.b.ends_with("gym_inventario.md")));

        // Una nota nueva que repite a otra.
        let nueva = nota("/m/memory/nueva.md", "nueva", "Inventario del gimnasio: productos, existencias, ventas en caja.");
        let r = c.contra(&nueva, 2, 0.3);
        assert_eq!(r[0].ruta, "/m/memory/gym.md");
    }

    #[test]
    fn parentescos() {
        assert_eq!(parentesco("/a/README.md", "/b/README.md"), Parentesco::Serie);
        assert_eq!(parentesco("/m/historial.md", "/m/historial_2.md"), Parentesco::Partes);
        assert_eq!(parentesco("/m/tienda.md", "/m/naves.md"), Parentesco::Distinta);
    }
}
