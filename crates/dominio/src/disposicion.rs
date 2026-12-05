//! Dónde va cada nodo dentro del cerebro.
//!
//! Antes lo resolvía el navegador con una simulación de fuerzas cuadro a cuadro (todos contra todos,
//! con azar: el mapa cambiaba en cada carga). Ahora se calcula aquí, una vez y determinista:
//!
//! 1. **Estructura**: cada proyecto tiene su lugar en el hemisferio del código (los más grandes más
//!    al centro) y sus notas y archivos lo rodean; la memoria general se agrupa por carpeta en el
//!    hemisferio de la memoria. Repartidos con la espiral áurea para llenar el volumen parejo.
//! 2. **Ajuste**: unas pocas pasadas separan lo que se encima (con una rejilla espacial, no todos
//!    contra todos), acercan lo que está enlazado y mantienen todo dentro de su hemisferio.
//!
//! El mismo mapa da siempre las mismas posiciones: la memoria visual no se «baraja» al recargar.

use std::collections::{BTreeMap, HashMap};

use crate::anatomia::Forma;

type V3 = [f64; 3];

/// Qué es un nodo, para decidir su lugar y su tamaño.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clase {
    Proyecto,
    Nota,
    Archivo,
}

/// Lo que la disposición necesita saber de un nodo.
#[derive(Debug, Clone, PartialEq)]
pub struct Cuerpo<'a> {
    pub id: &'a str,
    pub clase: Clase,
    /// Id del proyecto al que pertenece (un proyecto se nombra a sí mismo).
    pub proyecto: Option<&'a str>,
    /// Grupo de la memoria general (carpeta de memoria).
    pub grupo: &'a str,
    /// Proyecto del que habla una nota de memoria (su id), si habla de alguno: va enfrente de él.
    pub habla_de: Option<&'a str>,
    pub peso: f64,
}

impl Cuerpo<'_> {
    /// −1 = hemisferio de la memoria, 1 = hemisferio del código.
    pub fn lado(&self) -> f64 {
        if self.clase == Clase::Nota && self.proyecto.is_none() {
            -1.0
        } else {
            1.0
        }
    }

    /// Radio que ocupa (para que no se encime con sus vecinos).
    fn radio(&self) -> f64 {
        match self.clase {
            Clase::Proyecto => 34.0 + self.peso * 7.0,
            Clase::Archivo => 15.0,
            Clase::Nota => 15.0 + self.peso * 5.0,
        }
    }
}

/// Un enlace que acerca dos nodos (índices en la lista de cuerpos) con cierta fuerza (0..1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lazo {
    pub a: usize,
    pub b: usize,
    pub fuerza: f64,
}

const PASADAS: usize = 70;
/// Lado de la celda de la rejilla: nada más lejos que esto se empuja.
const CELDA: f64 = 160.0;
/// Aire entre dos nodos, además de sus radios.
const MARGEN: f64 = 10.0;

/// Hash FNV-1a de un texto, a 0..1: el «azar» estable de cada nodo.
fn fraccion(texto: &str, sal: u64) -> f64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ sal.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for b in texto.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Punto `i` de `n` repartidos parejo DENTRO de una esfera de radio 1.
///
/// La dirección sale de la espiral áurea y la distancia al centro de otra secuencia pareja e
/// independiente (raíz cúbica: densidad uniforme en volumen). Si las dos dependieran del mismo
/// orden, los puntos formarían una espiral del polo al borde en vez de llenar la bola.
fn en_bola(i: usize, n: usize) -> V3 {
    let d = espiral(i, n);
    // Secuencia de baja discrepancia (razón plástica): recorre 0..1 sin repetirse ni agruparse.
    let u = ((i as f64 + 0.5) * 0.754_877_666_246_693).fract();
    let r = u.cbrt();
    [d[0] * r, d[1] * r, d[2] * r]
}

/// Dirección `i` de `n` repartidas parejo sobre una esfera (espiral áurea).
fn espiral(i: usize, n: usize) -> V3 {
    let oro = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let y = 1.0 - 2.0 * (i as f64 + 0.5) / n.max(1) as f64;
    let r = (1.0 - y * y).max(0.0).sqrt();
    let a = oro * i as f64;
    [r * a.cos(), y, r * a.sin()]
}

/// El volumen útil de un hemisferio visto como una esfera del mismo volumen. Empaquetar se hace en ese
/// espacio «redondo» (todo es esferas) y después se estira a la forma real del hemisferio.
struct Hemisferio {
    centro: V3,
    estirar: V3,
    radio: f64,
}

impl Hemisferio {
    fn de(f: &Forma, s: f64) -> Self {
        // Semiejes del volumen útil (los de `Forma::exceso`): más alto arriba (0,82) que abajo (0,58).
        let (ax, ay, az) = (f.rx * 0.82, f.by * 0.70, f.bz * 0.84);
        let radio = (ax * ay * az).cbrt();
        let c = f.centro_hemi(s);
        Self { centro: [c[0], f.by * 0.12, 0.0], estirar: [ax / radio, ay / radio, az / radio], radio }
    }

    fn volumen(&self) -> f64 {
        4.0 / 3.0 * std::f64::consts::PI * self.radio.powi(3)
    }

    /// Del mundo al espacio redondo.
    fn del_mundo(&self, p: V3) -> V3 {
        [(p[0] - self.centro[0]) / self.estirar[0], (p[1] - self.centro[1]) / self.estirar[1], (p[2] - self.centro[2]) / self.estirar[2]]
    }

    /// Del espacio redondo al mundo.
    fn al_mundo(&self, p: V3) -> V3 {
        [self.centro[0] + p[0] * self.estirar[0], self.centro[1] + p[1] * self.estirar[1], self.centro[2] + p[2] * self.estirar[2]]
    }
}

/// Un grupo de nodos que van juntos: un proyecto con lo suyo, o una carpeta de la memoria.
struct Nube {
    /// El nodo del centro (el proyecto), si lo hay.
    centro: Option<usize>,
    miembros: Vec<usize>,
    /// Dónde conviene que quede (espacio redondo): la nube arranca ahí y se mantiene cerca.
    cerca: Option<V3>,
}

/// Cuánto del volumen del hemisferio ocupan las nubes (el resto es el aire entre ellas).
const LLENADO: f64 = 0.52;
/// Volumen de una nube de `k` nodos a distancia `paso`: `VOLUMEN_NODO · paso³ · k` (esferas al 74 %).
const VOLUMEN_NODO: f64 = 1.351;
/// Límites de la distancia entre vecinos: ni encimados ni tan lejos que la nube no se lea como una.
const PASO_MINIMO: f64 = 52.0;
const PASO_MAXIMO: f64 = 165.0;
/// Cuánto del diámetro del hemisferio ocupa el conjunto de nodos en cada eje.
const OCUPAR: f64 = 0.94;
/// Cuánto se puede estirar el conjunto para llegar a eso.
const EXPANSION_MAXIMA: f64 = 1.8;

/// Reparte las nubes de un hemisferio en todo su volumen y coloca cada nodo.
///
/// La distancia entre vecinos sale del espacio disponible: `LLENADO` del volumen repartido entre los
/// nodos del hemisferio. Con pocos nodos quedan holgados; con muchos se aprietan, pero siempre usando
/// todo el interior. Las nubes se empaquetan como esferas (se empujan hasta no solaparse).
fn repartir(f: &Forma, s: f64, cuerpos: &[Cuerpo<'_>], mut nubes: Vec<Nube>, pos: &mut [V3]) {
    if nubes.is_empty() {
        return;
    }
    let h = Hemisferio::de(f, s);
    let total: usize = nubes.iter().map(|n| n.miembros.len() + usize::from(n.centro.is_some())).sum();
    let paso = (LLENADO * h.volumen() / (VOLUMEN_NODO * total.max(1) as f64)).cbrt().clamp(PASO_MINIMO, PASO_MAXIMO);
    // Radio de cada nube: el de una esfera donde caben sus nodos a `paso` uno de otro.
    let cuenta = |n: &Nube| (n.miembros.len() + usize::from(n.centro.is_some())) as f64;
    let radio_de = |n: &Nube| (paso * (cuenta(n) * 0.3225).cbrt()).max(paso * 0.55).min(h.radio * 0.96);
    // Las más grandes primero (van al centro); empates por el id de su primer nodo.
    let clave = |n: &Nube| n.centro.or(n.miembros.first().copied()).map_or("", |i| cuerpos[i].id);
    nubes.sort_by(|a, b| cuenta(b).total_cmp(&cuenta(a)).then(clave(a).cmp(clave(b))));
    let radios: Vec<f64> = nubes.iter().map(radio_de).collect();
    let k = nubes.len();

    // Arranque: repartidas por volumen (raíz cúbica) en toda la esfera.
    let mut centros: Vec<V3> = (0..k)
        .map(|i| {
            if let Some(c) = nubes[i].cerca {
                return c;
            }
            let d = en_bola(i, k);
            let r = (h.radio - radios[i]).max(0.0);
            [d[0] * r, d[1] * r, d[2] * r]
        })
        .collect();
    // Empaquetado: las nubes que se solapan se empujan (la más chica cede más) y ninguna sale de la esfera.
    for _ in 0..260 {
        for i in 0..k {
            for j in i + 1..k {
                let d = [centros[i][0] - centros[j][0], centros[i][1] - centros[j][1], centros[i][2] - centros[j][2]];
                let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(0.01);
                let minimo = (radios[i] + radios[j]) * 1.04;
                if dist < minimo {
                    let falta = (minimo - dist) / dist * 0.5;
                    let (pi, pj) = (radios[j] / (radios[i] + radios[j]), radios[i] / (radios[i] + radios[j]));
                    for e in 0..3 {
                        centros[i][e] += d[e] * falta * pi;
                        centros[j][e] -= d[e] * falta * pj;
                    }
                }
            }
        }
        // Las que tienen un lugar preferido vuelven hacia él (sin dejar de ceder a los empujones).
        for (c, nube) in centros.iter_mut().zip(&nubes) {
            if let Some(meta) = nube.cerca {
                for e in 0..3 {
                    c[e] += (meta[e] - c[e]) * 0.06;
                }
            }
        }
        for (c, r) in centros.iter_mut().zip(&radios) {
            let lejos = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
            let tope = (h.radio - r * 0.9).max(0.0);
            if lejos > tope {
                let m = tope / lejos.max(0.01);
                for e in c.iter_mut() {
                    *e *= m;
                }
            }
        }
    }
    // Cada nodo dentro de su nube (todavía en el espacio redondo): el centro en el centro y el resto
    // repartido en toda la bola.
    let mut redondo: Vec<(usize, V3)> = Vec::with_capacity(total);
    for ((nube, c), r) in nubes.iter().zip(&centros).zip(&radios) {
        let adentro = if let Some(i) = nube.centro {
            redondo.push((i, *c));
            // Lo que rodea a un proyecto empieza fuera de su cuerpo.
            (cuerpos[i].radio() + 14.0).min(r * 0.6)
        } else {
            0.0
        };
        let m = nube.miembros.len();
        for (j, &i) in nube.miembros.iter().enumerate() {
            let d = en_bola(j, m);
            let largo = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
            let rr = (adentro + (r - adentro) * largo) / largo;
            redondo.push((i, [c[0] + d[0] * rr, c[1] + d[1] * rr, c[2] + d[2] * rr]));
        }
    }
    // Expansión: si el conjunto no llega a los bordes en algún eje (pocas nubes, o nubes chicas), se
    // estira desde su centro hasta ocupar el interior. Nunca encoge y tiene tope, para no deformar de más.
    for eje in 0..3 {
        let (a, b) = redondo.iter().fold((f64::MAX, f64::MIN), |(a, b), (_, q)| (a.min(q[eje]), b.max(q[eje])));
        let tramo = b - a;
        if tramo > 1.0 {
            let factor = (OCUPAR * 2.0 * h.radio / tramo).clamp(1.0, EXPANSION_MAXIMA);
            let medio = (a + b) / 2.0;
            for (_, q) in &mut redondo {
                q[eje] = (q[eje] - medio) * factor;
            }
        }
    }
    for (i, mut q) in redondo {
        // Lo que la expansión sacó por las esquinas vuelve adentro de la esfera.
        let lejos = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
        if lejos > h.radio * 0.98 {
            let m = h.radio * 0.98 / lejos;
            q = [q[0] * m, q[1] * m, q[2] * m];
        }
        pos[i] = h.al_mundo(q);
    }
}

/// Mete un punto dentro del volumen útil de su hemisferio y lejos de la cisura.
fn contener(f: &Forma, s: f64, p: &mut V3) {
    let c = f.centro_hemi(s);
    let exceso = f.exceso(s, *p);
    if exceso > 1.0 {
        let k = 1.0 / exceso.sqrt();
        p[0] = c[0] + (p[0] - c[0]) * k;
        p[1] *= k;
        p[2] *= k;
    }
    let borde = f.borde_cisura();
    if s * p[0] < borde {
        p[0] = s * borde;
    }
}

/// La posición de cada cuerpo, en el mismo orden.
pub fn disponer(f: &Forma, cuerpos: &[Cuerpo<'_>], lazos: &[Lazo]) -> Vec<V3> {
    let n = cuerpos.len();
    let mut pos: Vec<V3> = vec![[0.0; 3]; n];

    // ---- 1. Estructura ----
    // Hemisferio del código: una nube por proyecto, con sus notas y archivos.
    let mut de_proyecto: HashMap<&str, usize> = HashMap::new();
    let mut nubes_codigo: Vec<Nube> = Vec::new();
    for (i, c) in cuerpos.iter().enumerate() {
        if c.clase == Clase::Proyecto {
            if let Some(p) = c.proyecto {
                de_proyecto.insert(p, nubes_codigo.len());
            }
            nubes_codigo.push(Nube { centro: Some(i), miembros: Vec::new(), cerca: None });
        }
    }
    // Hemisferio de la memoria: una nube por carpeta de memoria.
    let mut grupos: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut sueltos: Vec<usize> = Vec::new();
    // Memoria que habla de un proyecto: nube del proyecto (índice en `nubes_codigo`) → sus notas.
    let mut espejos: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, c) in cuerpos.iter().enumerate() {
        if c.clase == Clase::Proyecto {
            continue;
        }
        if c.lado() < 0.0 {
            if let Some(&nube) = c.habla_de.and_then(|p| de_proyecto.get(p)) {
                espejos.entry(nube).or_default().push(i);
                continue;
            }
        }
        match c.proyecto.and_then(|p| de_proyecto.get(p)) {
            Some(&nube) => nubes_codigo[nube].miembros.push(i),
            None if c.lado() < 0.0 => grupos.entry(c.grupo).or_default().push(i),
            // Del lado del código pero sin proyecto en el mapa: van juntos, como una nube más.
            None => sueltos.push(i),
        }
    }
    if !sueltos.is_empty() {
        nubes_codigo.push(Nube { centro: None, miembros: sueltos, cerca: None });
    }
    for nube in &mut nubes_codigo {
        // Las notas más cerca del proyecto que los archivos; dentro de cada clase, orden estable.
        nube.miembros.sort_by(|&a, &b| {
            (cuerpos[a].clase == Clase::Archivo).cmp(&(cuerpos[b].clase == Clase::Archivo)).then(cuerpos[a].id.cmp(cuerpos[b].id))
        });
    }
    let nubes_memoria: Vec<Nube> = grupos
        .into_values()
        .map(|mut miembros| {
            // Las notas de más peso (índices, reglas) al centro de su grupo.
            miembros.sort_by(|&a, &b| cuerpos[b].peso.total_cmp(&cuerpos[a].peso).then(cuerpos[a].id.cmp(cuerpos[b].id)));
            Nube { centro: None, miembros, cerca: None }
        })
        .collect();
    let duenos: Vec<Option<usize>> = nubes_codigo.iter().map(|n| n.centro).collect();
    repartir(f, 1.0, cuerpos, nubes_codigo, &mut pos);
    // Con los proyectos ya en su lugar, la memoria que habla de cada uno va enfrente: mismo alto y
    // mismo largo, al otro lado de la cisura. El puente memoria ⟷ proyecto queda corto y derecho.
    let (derecho, izquierdo) = (Hemisferio::de(f, 1.0), Hemisferio::de(f, -1.0));
    let mut nubes_memoria = nubes_memoria;
    for (nube, mut miembros) in espejos {
        let Some(dueno) = duenos[nube] else { continue };
        let q = derecho.del_mundo(pos[dueno]);
        // Enfrente, pero no pegado a la cisura: a media profundidad del hemisferio como mínimo.
        let x = (-q[0]).clamp(-izquierdo.radio * 0.75, izquierdo.radio * 0.75);
        miembros.sort_by(|&a, &b| cuerpos[a].id.cmp(cuerpos[b].id));
        nubes_memoria.push(Nube { centro: None, miembros, cerca: Some([x, q[1], q[2]]) });
    }
    repartir(f, -1.0, cuerpos, nubes_memoria, &mut pos);
    // Un desvío mínimo y estable por nodo: dos nodos nunca nacen exactamente en el mismo punto.
    for (i, c) in cuerpos.iter().enumerate() {
        for (eje, p) in pos[i].iter_mut().enumerate() {
            *p += (fraccion(c.id, eje as u64) - 0.5) * 6.0;
        }
        contener(f, c.lado(), &mut pos[i]);
    }
    let origen = pos.clone();

    // ---- 2. Ajuste ----
    let radios: Vec<f64> = cuerpos.iter().map(Cuerpo::radio).collect();
    let celda = |p: V3| ((p[0] / CELDA).floor() as i32, (p[1] / CELDA).floor() as i32, (p[2] / CELDA).floor() as i32);
    for pasada in 0..PASADAS {
        let calor = 1.0 - pasada as f64 / PASADAS as f64;
        let mut mover: Vec<V3> = vec![[0.0; 3]; n];
        // Separar lo encimado, mirando solo las celdas vecinas.
        let mut rejilla: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
        for (i, p) in pos.iter().enumerate() {
            rejilla.entry(celda(*p)).or_default().push(i);
        }
        for (i, p) in pos.iter().enumerate() {
            let (cx, cy, cz) = celda(*p);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(vecinos) = rejilla.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
                        for &j in vecinos.iter().filter(|&&j| j > i) {
                            let q = pos[j];
                            let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
                            let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(0.01);
                            let minimo = radios[i] + radios[j] + MARGEN;
                            if dist < minimo {
                                // Cada uno se corre la mitad de lo que falta (el más liviano podría más,
                                // pero así queda simétrico y estable).
                                let k = (minimo - dist) / dist * 0.5 * 0.6;
                                for e in 0..3 {
                                    mover[i][e] += d[e] * k;
                                    mover[j][e] -= d[e] * k;
                                }
                            }
                        }
                    }
                }
            }
        }
        // Acercar lo enlazado (solo dentro del mismo hemisferio: nada cruza la cisura).
        for l in lazos {
            if l.a >= n || l.b >= n || cuerpos[l.a].lado() != cuerpos[l.b].lado() {
                continue;
            }
            let (a, b) = (pos[l.a], pos[l.b]);
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(0.01);
            let reposo = radios[l.a] + radios[l.b] + 40.0;
            if dist > reposo {
                // Suave: acerca un poco lo enlazado sin desarmar el reparto (un índice enlaza a todo su grupo).
                let k = (dist - reposo) / dist * 0.004 * l.fuerza.clamp(0.0, 1.0) * calor;
                for e in 0..3 {
                    mover[l.a][e] += d[e] * k;
                    mover[l.b][e] -= d[e] * k;
                }
            }
        }
        for i in 0..n {
            for e in 0..3 {
                // Un tirón suave hacia su lugar de la estructura: los enlaces acercan, no desarman.
                let vuelta = (origen[i][e] - pos[i][e]) * 0.03;
                pos[i][e] += (mover[i][e] + vuelta).clamp(-40.0, 40.0);
            }
            contener(f, cuerpos[i].lado(), &mut pos[i]);
        }
    }
    pos
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Qué es cada nodo de prueba: clase, índice de su proyecto y de su grupo.
    type Que = (Clase, Option<usize>, usize);

    fn mapa(proyectos: usize, por_proyecto: usize, memoria: usize) -> (Vec<String>, Vec<Que>) {
        let mut ids = Vec::new();
        let mut que = Vec::new();
        for p in 0..proyectos {
            ids.push(format!("p:proy{p}"));
            que.push((Clase::Proyecto, Some(p), 0));
            for k in 0..por_proyecto {
                ids.push(format!("/proy{p}/nota{k}.md"));
                que.push((if k % 3 == 0 { Clase::Archivo } else { Clase::Nota }, Some(p), 0));
            }
        }
        for m in 0..memoria {
            ids.push(format!("/memoria/m{m}.md"));
            que.push((Clase::Nota, None, m % 4));
        }
        (ids, que)
    }

    fn cuerpos<'a>(ids: &'a [String], que: &[Que], nombres: &'a [String], grupos: &'a [String]) -> Vec<Cuerpo<'a>> {
        ids.iter()
            .zip(que)
            .map(|(id, (clase, p, g))| Cuerpo {
                id,
                clase: *clase,
                proyecto: p.map(|p| nombres[p].as_str()),
                grupo: &grupos[*g],
                habla_de: None,
                peso: if *clase == Clase::Proyecto { 2.0 + (p.unwrap_or(0) % 3) as f64 } else { 1.0 },
            })
            .collect()
    }

    fn armar(proyectos: usize, por_proyecto: usize, memoria: usize) -> (Forma, Vec<V3>, Vec<(Clase, f64)>) {
        let (ids, que) = mapa(proyectos, por_proyecto, memoria);
        let nombres: Vec<String> = (0..proyectos).map(|p| format!("proy{p}")).collect();
        let grupos: Vec<String> = (0..4).map(|g| format!("grupo{g}")).collect();
        let cs = cuerpos(&ids, &que, &nombres, &grupos);
        let f = Forma::para(cs.len());
        let pos = disponer(&f, &cs, &[]);
        let info = cs.iter().map(|c| (c.clase, c.lado())).collect();
        (f, pos, info)
    }

    #[test]
    fn la_bola_se_llena_pareja_en_todas_las_direcciones() {
        let n = 400;
        let ps: Vec<V3> = (0..n).map(|i| en_bola(i, n)).collect();
        assert!(ps.iter().all(|p| p[0] * p[0] + p[1] * p[1] + p[2] * p[2] <= 1.0 + 1e-9));
        // Ocho octantes y dos capas (adentro/afuera de r = 0,794, que parte el volumen en dos): parejos.
        let mut cajas = [0usize; 16];
        for p in &ps {
            let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            let k = usize::from(p[0] > 0.0) | usize::from(p[1] > 0.0) << 1 | usize::from(p[2] > 0.0) << 2 | usize::from(r > 0.7937) << 3;
            cajas[k] += 1;
        }
        let esperado = n / 16;
        assert!(cajas.iter().all(|c| *c * 2 >= esperado && *c <= esperado * 2), "{cajas:?}");
    }

    #[test]
    fn es_determinista() {
        assert_eq!(armar(12, 6, 40).1, armar(12, 6, 40).1);
    }

    #[test]
    fn cada_nodo_queda_dentro_de_su_hemisferio() {
        let (f, pos, info) = armar(42, 9, 120);
        for (p, (_, lado)) in pos.iter().zip(&info) {
            assert!(p.iter().all(|v| v.is_finite()));
            assert!(lado * p[0] >= f.borde_cisura() - 1e-6, "cruzó la cisura: {p:?}");
            assert!(f.exceso(*lado, *p) <= 1.0 + 1e-6, "fuera del cerebro: {p:?}");
        }
    }

    #[test]
    fn los_proyectos_no_se_enciman_ni_con_muchos() {
        // 42 proyectos como los de una máquina real, y 90 para el siguiente escalón.
        for (proyectos, por_proyecto) in [(42, 9), (90, 6)] {
            let (_, pos, info) = armar(proyectos, por_proyecto, 100);
            let ps: Vec<V3> = pos.iter().zip(&info).filter(|(_, (c, _))| *c == Clase::Proyecto).map(|(p, _)| *p).collect();
            let mut minima = f64::MAX;
            for i in 0..ps.len() {
                for j in i + 1..ps.len() {
                    let d = ((ps[i][0] - ps[j][0]).powi(2) + (ps[i][1] - ps[j][1]).powi(2) + (ps[i][2] - ps[j][2]).powi(2)).sqrt();
                    minima = minima.min(d);
                }
            }
            assert!(minima >= 80.0, "{proyectos} proyectos: dos quedaron a {minima:.0}");
        }
    }

    #[test]
    fn casi_nada_queda_encimado() {
        let (_, pos, info) = armar(42, 9, 120);
        let mut encimados = 0;
        for i in 0..pos.len() {
            for j in i + 1..pos.len() {
                let d = ((pos[i][0] - pos[j][0]).powi(2) + (pos[i][1] - pos[j][1]).powi(2) + (pos[i][2] - pos[j][2]).powi(2)).sqrt();
                if d < 22.0 {
                    encimados += 1;
                }
            }
        }
        let total = info.len();
        assert!(encimados * 50 <= total, "{encimados} pares encimados de {total} nodos");
    }

    /// Cuánto ocupan los nodos de un lado en cada eje, y la distancia media al vecino más cercano.
    fn ocupacion(pos: &[V3], info: &[(Clase, f64)], lado: f64) -> ([f64; 3], f64) {
        let ps: Vec<V3> = pos.iter().zip(info).filter(|(_, (_, l))| *l == lado).map(|(p, _)| *p).collect();
        let mut tramo = [0.0; 3];
        for (eje, t) in tramo.iter_mut().enumerate() {
            let (a, b) = ps.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[eje]), b.max(p[eje])));
            *t = b - a;
        }
        let vecino: f64 = ps
            .iter()
            .enumerate()
            .map(|(i, p)| {
                ps.iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, q)| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt())
                    .fold(f64::MAX, f64::min)
            })
            .sum::<f64>()
            / ps.len().max(1) as f64;
        (tramo, vecino)
    }

    #[test]
    fn los_nodos_ocupan_todo_el_interior_de_los_dos_hemisferios() {
        // Como una máquina real: muchos nodos del lado del código y pocos del lado de la memoria.
        let (f, pos, info) = armar(42, 7, 50);
        let util = [f.rx * 2.0 * 0.82, f.by * 1.4, f.bz * 2.0 * 0.84];
        for lado in [1.0, -1.0] {
            let (tramo, _) = ocupacion(&pos, &info, lado);
            // Con pocas nubes (4 grupos de memoria) las esferas no llegan a todos los rincones.
            let minimo = if lado > 0.0 { 0.85 } else { 0.75 };
            for eje in 0..3 {
                assert!(tramo[eje] >= util[eje] * minimo, "lado {lado}, eje {eje}: ocupa {:.0} de {:.0}", tramo[eje], util[eje]);
            }
        }
    }

    #[test]
    fn el_espacio_entre_nodos_sale_del_volumen_libre() {
        // Pocos nodos quedan holgados; muchos, más juntos, pero nunca encimados.
        let (_, pos, info) = armar(42, 7, 50);
        let (_, codigo) = ocupacion(&pos, &info, 1.0);
        let (_, memoria) = ocupacion(&pos, &info, -1.0);
        assert!(codigo >= 50.0, "código: vecino medio a {codigo:.0}");
        assert!(memoria >= 95.0, "memoria (50 nodos en todo un hemisferio): vecino medio a {memoria:.0}");
        assert!(memoria > codigo * 1.3, "con menos nodos hay más aire: {memoria:.0} vs {codigo:.0}");
    }

    #[test]
    fn la_memoria_que_habla_de_un_proyecto_queda_enfrente() {
        let (ids, que) = mapa(12, 3, 24);
        let nombres: Vec<String> = (0..12).map(|p| format!("proy{p}")).collect();
        let grupos: Vec<String> = (0..4).map(|g| format!("grupo{g}")).collect();
        let mut cs = cuerpos(&ids, &que, &nombres, &grupos);
        // Las primeras 12 notas de memoria hablan cada una de un proyecto.
        let memoria: Vec<usize> = (0..cs.len()).filter(|&i| cs[i].lado() < 0.0).collect();
        for (k, &i) in memoria.iter().take(12).enumerate() {
            cs[i].habla_de = Some(nombres[k].as_str());
        }
        let f = Forma::para(cs.len());
        let pos = disponer(&f, &cs, &[]);
        let proyecto_de = |k: usize| cs.iter().position(|c| c.clase == Clase::Proyecto && c.proyecto == Some(nombres[k].as_str())).unwrap();
        let en_plano = |a: V3, b: V3| ((a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let mut suma_propio = 0.0;
        let mut suma_ajeno = 0.0;
        for (k, &i) in memoria.iter().take(12).enumerate() {
            assert!(pos[i][0] < 0.0, "sigue del lado de la memoria");
            suma_propio += en_plano(pos[i], pos[proyecto_de(k)]);
            suma_ajeno += en_plano(pos[i], pos[proyecto_de((k + 6) % 12)]);
        }
        // Mismo alto y largo que su proyecto: mucho más cerca (en ese plano) del suyo que de otro.
        assert!(suma_propio < suma_ajeno * 0.5, "propio {:.0}, ajeno {:.0}", suma_propio / 12.0, suma_ajeno / 12.0);
    }

    #[test]
    fn lo_enlazado_queda_mas_cerca() {
        let (ids, que) = mapa(6, 0, 30);
        let nombres: Vec<String> = (0..6).map(|p| format!("proy{p}")).collect();
        let grupos: Vec<String> = (0..4).map(|g| format!("grupo{g}")).collect();
        let cs = cuerpos(&ids, &que, &nombres, &grupos);
        let f = Forma::para(cs.len());
        // Dos notas de grupos distintos, enlazadas.
        let (a, b) = (6, 7);
        let d = |p: &[V3]| ((p[a][0] - p[b][0]).powi(2) + (p[a][1] - p[b][1]).powi(2) + (p[a][2] - p[b][2]).powi(2)).sqrt();
        let sin = disponer(&f, &cs, &[]);
        let con = disponer(&f, &cs, &[Lazo { a, b, fuerza: 1.0 }]);
        assert!(d(&con) < d(&sin), "{} !< {}", d(&con), d(&sin));
    }

    #[test]
    fn los_satelites_rodean_a_su_proyecto() {
        let (_, pos, info) = armar(10, 8, 0);
        // El nodo que sigue a cada proyecto es su primer satélite: más cerca de él que de la media.
        let c0 = pos[0];
        let d = |p: V3| ((p[0] - c0[0]).powi(2) + (p[1] - c0[1]).powi(2) + (p[2] - c0[2]).powi(2)).sqrt();
        let propios: f64 = (1..=8).map(|i| d(pos[i])).sum::<f64>() / 8.0;
        let ajenos: f64 = (9..pos.len()).filter(|&i| info[i].0 != Clase::Proyecto).map(|i| d(pos[i])).sum::<f64>() / (pos.len() - 9 - 9) as f64;
        assert!(propios < ajenos * 0.6, "propios {propios:.0}, ajenos {ajenos:.0}");
    }
}
