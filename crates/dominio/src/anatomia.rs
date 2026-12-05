//! La anatomía del cerebro del HUD: su forma y la geometría de líneas que la dibuja.
//!
//! Todo se calcula aquí, una vez y de forma determinista (el cerebro sale igual cada vez), y el HUD
//! solo lo pinta. La forma crece por escalones con la cantidad de nodos: con más proyectos y notas el
//! cerebro es más grande, para que nada quede encimado.
//!
//! Unidades del mundo del HUD. `x` = de un hemisferio al otro (−1 memoria, +1 código), `y` = alto,
//! `z` = largo (frente = +z). Cada vértice de línea son 10 números: posición (3), color RGBA (4) y
//! normal (3), que el sombreador usa para el brillo de borde.

use serde::Serialize;

/// Números por vértice de línea.
pub const POR_VERTICE: usize = 10;

const MEMORIA: [f32; 3] = [0.30, 0.42, 1.0];
const CODIGO: [f32; 3] = [0.02, 0.75, 0.95];
const AMBAR: [f32; 3] = [1.0, 0.62, 0.24];
const CIAN: [f32; 3] = [0.1, 0.8, 1.0];
const FIBRA: [f32; 3] = [0.35, 0.6, 1.0];

type V3 = [f64; 3];

/// Un lóbulo del cerebelo (donde viven las skills): centro y radios.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Lobulo {
    /// −1 izquierdo (skills propias), 1 derecho (externas), 0 el vermis.
    pub lado: i8,
    pub vermis: bool,
    pub c: V3,
    pub r: V3,
}

/// La forma del cerebro para una cantidad de nodos.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Forma {
    pub escala: f64,
    /// Medio ancho total (los dos hemisferios).
    #[serde(rename = "BX")]
    pub bx: f64,
    /// Medio alto.
    #[serde(rename = "BY")]
    pub by: f64,
    /// Medio largo.
    #[serde(rename = "BZ")]
    pub bz: f64,
    /// Media cisura (la separación entre hemisferios).
    #[serde(rename = "SEP")]
    pub sep: f64,
    /// Medio ancho de un hemisferio.
    #[serde(rename = "RX")]
    pub rx: f64,
    pub cerebelo: Vec<Lobulo>,
}

/// Escalones de tamaño: (hasta cuántos nodos, escala). Escalones y no una curva, para que el cerebro
/// no cambie de tamaño con cada nota nueva.
const ESCALONES: &[(usize, f64)] = &[(200, 1.15), (450, 1.3), (800, 1.45), (1400, 1.6), (2400, 1.75)];
const ESCALA_MAXIMA: f64 = 1.9;

impl Forma {
    pub fn para(nodos: usize) -> Self {
        let escala = ESCALONES.iter().find(|(hasta, _)| nodos <= *hasta).map_or(ESCALA_MAXIMA, |(_, e)| *e);
        Self::con_escala(escala)
    }

    pub fn con_escala(escala: f64) -> Self {
        let (bx, by, bz) = (560.0 * escala, 430.0 * escala, 680.0 * escala);
        let lob = |lado: i8, vermis: bool, c: V3, r: V3| Lobulo { lado, vermis, c, r };
        Self {
            escala,
            bx,
            by,
            bz,
            sep: 14.0 * escala,
            rx: bx / 2.0,
            cerebelo: vec![
                lob(-1, false, [-bx * 0.25, -by * 0.95, -bz * 0.22], [bx * 0.27, by * 0.24, bz * 0.27]),
                lob(1, false, [bx * 0.25, -by * 0.95, -bz * 0.22], [bx * 0.27, by * 0.24, bz * 0.27]),
                lob(0, true, [0.0, -by * 0.93, -bz * 0.22], [bx * 0.06, by * 0.23, bz * 0.25]),
            ],
        }
    }

    /// Centro del hemisferio `s` (−1 o 1).
    pub fn centro_hemi(&self, s: f64) -> V3 {
        [s * (self.rx + self.sep), 0.0, 0.0]
    }

    /// El núcleo: entre los hemisferios, donde estaría el tálamo.
    pub fn nucleo(&self) -> V3 {
        [0.0, -self.by * 0.1, -self.bz * 0.05]
    }

    /// Punto de la corteza lisa del hemisferio `s` en la dirección unitaria `d` desde su centro.
    fn superficie_lisa(&self, s: f64, d: V3) -> V3 {
        let c = self.centro_hemi(s);
        let mut dx = d[0];
        // Cara medial plana (la que mira a la cisura).
        if dx * s < 0.0 {
            dx = dx.signum() * dx.abs().powf(0.45);
        }
        // Lóbulo temporal: abajo y afuera, el hemisferio se ensancha y baja un poco más.
        let temporal = (-d[1]).max(0.0) * (d[0] * s).max(0.0) * (1.0 - (d[2] - 0.15).abs()).max(0.0);
        let abajo = if d[1] < 0.0 { 0.7 + 0.16 * temporal } else { 1.0 };
        // Más alto atrás que adelante (lóbulo frontal más bajo).
        let alto = self.by * abajo * (1.0 - 0.1 * d[2].max(0.0));
        [c[0] + dx * self.rx * (1.0 + 0.1 * temporal), c[1] + d[1] * alto, c[2] + d[2] * self.bz]
    }

    /// Punto de la corteza con relieve: los pliegues (surcos y giros) hunden y levantan la superficie.
    pub fn superficie(&self, s: f64, d: V3) -> V3 {
        let p = self.superficie_lisa(s, d);
        let c = self.centro_hemi(s);
        // Relieve en unidades sin escala, para que los pliegues crezcan con el cerebro.
        let q = [p[0] / self.escala, p[1] / self.escala, p[2] / self.escala];
        let k = 1.0 + 0.05 * (pliegue(q) - 0.5);
        [c[0] + (p[0] - c[0]) * k, c[1] + (p[1] - c[1]) * k, c[2] + (p[2] - c[2]) * k]
    }

    fn normal(&self, s: f64, p: V3) -> V3 {
        let c = self.centro_hemi(s);
        norm([(p[0] - c[0]) / (self.rx * self.rx), (p[1] - c[1]) / (self.by * self.by), (p[2] - c[2]) / (self.bz * self.bz)])
    }

    /// La cara medial se ve de canto y se suma consigo misma: se apaga cerca de la cisura.
    fn lateral(&self, p: V3) -> f64 {
        let t = ((p[0].abs() - self.sep) / (self.rx * 0.7)).clamp(0.0, 1.0);
        0.08 + 0.92 * t * t * (3.0 - 2.0 * t)
    }

    /// Si un punto está dentro del volumen útil del hemisferio `s` (donde pueden ir nodos).
    pub fn dentro(&self, s: f64, p: V3) -> bool {
        self.exceso(s, p) <= 1.0 && s * p[0] >= self.borde_cisura()
    }

    /// Cuánto se sale un punto del volumen útil (≤ 1 = adentro).
    pub fn exceso(&self, s: f64, p: V3) -> f64 {
        let c = self.centro_hemi(s);
        let ex = (p[0] - c[0]) / (self.rx * 0.82);
        let ey = p[1] / (self.by * if p[1] < 0.0 { 0.58 } else { 0.82 });
        let ez = p[2] / (self.bz * 0.84);
        ex * ex + ey * ey + ez * ez
    }

    /// Lo más cerca de la cisura que puede estar un nodo.
    pub fn borde_cisura(&self) -> f64 {
        self.sep + 26.0
    }
}

// ---------- ruido determinista ----------

fn hash3(x: i32, y: i32, z: i32) -> f64 {
    let mut h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263)).wrapping_add(z.wrapping_mul(1_440_662_683));
    h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1_274_126_177);
    f64::from((h ^ ((h as u32) >> 16) as i32) as u32) / 4_294_967_295.0
}

fn ruido(x: f64, y: f64, z: f64) -> f64 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let (fx, fy, fz) = (x - xi, y - yi, z - zi);
    let suave = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v, w) = (suave(fx), suave(fy), suave(fz));
    let l = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let h = |i: i32, j: i32, k: i32| hash3(xi as i32 + i, yi as i32 + j, zi as i32 + k);
    l(
        l(l(h(0, 0, 0), h(1, 0, 0), u), l(h(0, 1, 0), h(1, 1, 0), u), v),
        l(l(h(0, 0, 1), h(1, 0, 1), u), l(h(0, 1, 1), h(1, 1, 1), u), v),
        w,
    )
}

/// El campo de pliegues: dos octavas (giros grandes y surcos finos), 0..1.
fn pliegue(p: V3) -> f64 {
    let f = 1.0 / 150.0;
    ruido(p[0] * f, p[1] * f, p[2] * f) * 0.62
        + ruido(p[0] * f * 2.3 + 7.0, p[1] * f * 2.3, p[2] * f * 2.3) * 0.26
        + ruido(p[0] * f * 5.1, p[1] * f * 5.1 + 3.0, p[2] * f * 5.1) * 0.12
}

/// Azar reproducible (LCG): la misma semilla da el mismo cerebro.
struct Azar(u32);

impl Azar {
    fn sig(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.0) / 4_294_967_296.0
    }
    fn direccion(&mut self) -> V3 {
        let z = self.sig() * 2.0 - 1.0;
        let a = self.sig() * std::f64::consts::TAU;
        let r = (1.0 - z * z).sqrt();
        [r * a.cos(), z, r * a.sin()]
    }
}

fn norm(v: V3) -> V3 {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l == 0.0 {
        [0.0, 0.0, 0.0]
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}

fn cruz(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

// ---------- líneas ----------

/// Junta segmentos como pares de vértices.
#[derive(Default)]
struct Lineas(Vec<f32>);

impl Lineas {
    fn vertice(&mut self, p: V3, col: [f32; 3], alfa: f64, n: V3) {
        self.0.extend([p[0] as f32, p[1] as f32, p[2] as f32, col[0], col[1], col[2], alfa as f32, n[0] as f32, n[1] as f32, n[2] as f32]);
    }

    fn seg(&mut self, a: V3, b: V3, col: [f32; 3], alfa: f64, na: V3, nb: V3) {
        self.vertice(a, col, alfa, na);
        self.vertice(b, col, alfa, nb);
    }

    /// Una tira de puntos; `alfa(i)` da la opacidad del tramo que sale del punto `i`.
    fn tira(&mut self, puntos: &[V3], col: [f32; 3], normales: Option<&[V3]>, alfa: impl Fn(usize) -> f64) {
        let n = |i: usize| normales.map_or([0.0; 3], |v| v[i]);
        for i in 0..puntos.len().saturating_sub(1) {
            self.seg(puntos[i], puntos[i + 1], col, alfa(i), n(i), n(i + 1));
        }
    }
}

/// La geometría fija del HUD, lista para subir a la tarjeta gráfica.
#[derive(Debug, Clone, PartialEq)]
pub struct Geometria {
    /// Hemisferios, cerebelo, tronco y fibras internas.
    pub corteza: Vec<f32>,
    /// La mesa holográfica: anillos fijos, arcos, guiones y el giroscopio (cada uno gira por su lado).
    pub mesa_fija: Vec<f32>,
    pub mesa_arcos: Vec<f32>,
    pub mesa_guiones: Vec<f32>,
    pub mesa_giro: Vec<f32>,
}

impl Geometria {
    /// Empaquetada para el navegador: «BHG1», cantidad de secciones y, por sección, cuántos números
    /// trae y los números (f32, little-endian). Orden: corteza, mesa fija, arcos, guiones, giro.
    pub fn empaquetar(&self) -> Vec<u8> {
        let secciones = [&self.corteza, &self.mesa_fija, &self.mesa_arcos, &self.mesa_guiones, &self.mesa_giro];
        let total: usize = secciones.iter().map(|s| 4 + s.len() * 4).sum();
        let mut out = Vec::with_capacity(8 + total);
        out.extend_from_slice(b"BHG1");
        out.extend_from_slice(&(secciones.len() as u32).to_le_bytes());
        // Primero todos los largos (así los números quedan alineados a 4 bytes) y después los datos.
        for s in secciones {
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        }
        for s in secciones {
            for v in s.iter() {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }
}

/// Arma toda la geometría fija para una forma.
pub fn geometria(f: &Forma) -> Geometria {
    let mesa = mesa(f);
    Geometria { corteza: corteza(f), mesa_fija: mesa.0, mesa_arcos: mesa.1, mesa_guiones: mesa.2, mesa_giro: mesa.3 }
}

/// Circunvoluciones por hemisferio y pasos de cada una.
const GIROS: usize = 320;
const PASOS_GIRO: usize = 56;

fn corteza(f: &Forma) -> Vec<f32> {
    let mut azar = Azar(1_234_567);
    let mut l = Lineas::default();
    let e = f.escala;
    for s in [-1.0, 1.0] {
        let col = if s < 0.0 { MEMORIA } else { CODIGO };
        let c = f.centro_hemi(s);
        let direccion = |q: V3| norm([(q[0] - c[0]) / f.rx, (q[1] - c[1]) / f.by, (q[2] - c[2]) / f.bz]);
        // Circunvoluciones: siguen las isolíneas del campo de pliegues sobre la superficie.
        for _ in 0..GIROS {
            let mut p = f.superficie(s, azar.direccion());
            let mut pts = vec![p];
            let mut nrm = vec![f.normal(s, p)];
            for _ in 0..PASOS_GIRO {
                let q = [p[0] / e, p[1] / e, p[2] / e];
                let d = 2.5;
                let g = [
                    pliegue([q[0] + d, q[1], q[2]]) - pliegue([q[0] - d, q[1], q[2]]),
                    pliegue([q[0], q[1] + d, q[2]]) - pliegue([q[0], q[1] - d, q[2]]),
                    pliegue([q[0], q[1], q[2] + d]) - pliegue([q[0], q[1], q[2] - d]),
                ];
                let t = norm(cruz(nrm[nrm.len() - 1], g));
                let paso = 16.0 * e;
                p = f.superficie(s, direccion([p[0] + t[0] * paso, p[1] + t[1] * paso, p[2] + t[2] * paso]));
                pts.push(p);
                nrm.push(f.normal(s, p));
            }
            let brillo = 0.13 + azar.sig() * 0.2;
            l.tira(&pts, col, Some(&nrm), |i| {
                brillo * ((i as f64 / PASOS_GIRO as f64) * std::f64::consts::PI).sin().sqrt() * f.lateral(pts[i])
            });
        }
        // Cortes horizontales, como en una resonancia.
        for k in -4..=6 {
            let ty = f64::from(k) / 7.2;
            let r = (1.0 - ty * ty).max(0.0).sqrt();
            let (pts, nrm) = anillo(128, |a| {
                let p = f.superficie(s, norm([a.cos() * r, ty, a.sin() * r]));
                (p, f.normal(s, p))
            });
            l.tira(&pts, col, Some(&nrm), |i| 0.06 * f.lateral(pts[i]));
        }
        // Las dos grandes cisuras de cada hemisferio, un poco más marcadas: la central (de arriba hacia
        // el costado, separa frontal de parietal) y la lateral o de Silvio (sobre el lóbulo temporal).
        let central: Vec<V3> = (0..=40)
            .map(|i| {
                let t = f64::from(i) / 40.0;
                let ang = t * 1.25;
                f.superficie(s, norm([s * ang.sin(), ang.cos(), 0.12 - 0.22 * t]))
            })
            .collect();
        let silvio: Vec<V3> = (0..=40)
            .map(|i| {
                let t = f64::from(i) / 40.0;
                f.superficie(s, norm([s * 0.93, -0.16 + 0.1 * t, 0.55 - 0.95 * t]))
            })
            .collect();
        for cisura in [&central, &silvio] {
            let nrm: Vec<V3> = cisura.iter().map(|p| f.normal(s, *p)).collect();
            l.tira(cisura, col, Some(&nrm), |i| 0.3 * ((i as f64 / 40.0) * std::f64::consts::PI).sin());
        }
        // Fibras de proyección: del núcleo a la corteza (la sustancia blanca), apenas visibles.
        let nucleo = f.nucleo();
        for _ in 0..70 {
            let mut d = azar.direccion();
            // Hacia afuera del hemisferio, no hacia la cisura.
            d[0] = s * d[0].abs().max(0.15);
            let destino = f.superficie(s, norm(d));
            let medio = [c[0] * 0.55 + destino[0] * 0.2, nucleo[1] + (destino[1] - nucleo[1]) * 0.35, destino[2] * 0.45];
            let pts = curva(nucleo, medio, [destino[0] * 0.93 + c[0] * 0.07, destino[1] * 0.93, destino[2] * 0.93], 18);
            l.tira(&pts, FIBRA, None, |i| 0.05 * (1.0 - i as f64 / 18.0).max(0.15));
        }
    }
    // Cuerpo calloso: las fibras que unen los dos hemisferios, en arco sobre el núcleo.
    for k in 0..46 {
        let t = f64::from(k) / 45.0;
        let z = f.bz * (-0.42 + 0.84 * t);
        let alto = f.by * (0.16 + 0.12 * (t * std::f64::consts::PI).sin());
        let ancho = f.rx * (0.5 + 0.18 * azar.sig());
        let caida = f.by * (0.08 + 0.1 * azar.sig());
        let pts = curva([-ancho, alto - caida, z], [0.0, alto + f.by * 0.07, z], [ancho, alto - caida, z], 20);
        l.tira(&pts, FIBRA, None, |i| 0.09 * ((i as f64 / 20.0) * std::f64::consts::PI).sin());
    }
    // Cerebelo: dos lóbulos y el vermis, abajo entre los hemisferios. Folias = láminas finas casi
    // horizontales, con un leve ondulado; en ámbar, porque ahí viven las skills.
    for lob in &f.cerebelo {
        for k in -14i32..=14 {
            let lat = (f64::from(k) / 15.0) * std::f64::consts::FRAC_PI_2;
            let (pts, nrm) = anillo(96, |a| {
                let onda = 1.0 + 0.04 * (a * 11.0 + f64::from(k) * 1.7).sin();
                let d = [lat.cos() * a.sin() * onda, lat.sin(), lat.cos() * a.cos() * onda];
                ([lob.c[0] + d[0] * lob.r[0], lob.c[1] + d[1] * lob.r[1], lob.c[2] + d[2] * lob.r[2]], norm([d[0] / lob.r[0], d[1] / lob.r[1], d[2] / lob.r[2]]))
            });
            let alfa = if lob.vermis { 0.11 } else { 0.17 * (1.0 - f64::from(k.abs()) / 20.0) };
            l.tira(&pts, AMBAR, Some(&nrm), |_| alfa);
        }
    }
    // Tronco encefálico: se afina hacia abajo, con anillos (protuberancia y bulbo).
    let radio = |t: f64| e * (78.0 - 30.0 * t + 9.0 * (t * 6.0).sin().max(0.0));
    let eje = |t: f64| [0.0, -f.by * (0.42 + 0.92 * t), f.bz * (0.08 + 0.05 * t)];
    for i in 0..16 {
        let a = (f64::from(i) / 16.0) * std::f64::consts::TAU;
        let pts: Vec<V3> = (0..=12)
            .map(|j| {
                let t = f64::from(j) / 12.0;
                let c = eje(t);
                [c[0] + a.cos() * radio(t), c[1], c[2] + a.sin() * radio(t)]
            })
            .collect();
        let nrm = vec![[a.cos(), 0.0, a.sin()]; pts.len()];
        l.tira(&pts, [0.2, 0.55, 1.0], Some(&nrm), |_| 0.13);
    }
    for j in 0..=6 {
        let t = f64::from(j) / 6.0;
        let c = eje(t);
        let (pts, nrm) = anillo(40, |a| ([c[0] + a.cos() * radio(t), c[1], c[2] + a.sin() * radio(t)], [a.cos(), 0.0, a.sin()]));
        l.tira(&pts, [0.2, 0.55, 1.0], Some(&nrm), |_| 0.07);
    }
    l.0
}

/// Un anillo cerrado de `n` tramos: puntos y normales.
fn anillo(n: usize, f: impl Fn(f64) -> (V3, V3)) -> (Vec<V3>, Vec<V3>) {
    (0..=n).map(|i| f((i as f64 / n as f64) * std::f64::consts::TAU)).unzip()
}

/// Curva de Bézier cuadrática de `a` a `c` pasando cerca de `b`, en `n` tramos.
fn curva(a: V3, b: V3, c: V3, n: usize) -> Vec<V3> {
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            [a[0] * u + b[0] * v + c[0] * w, a[1] * u + b[1] * v + c[1] * w, a[2] * u + b[2] * v + c[2] * w]
        })
        .collect()
}

/// Mesa holográfica: anillos y rejilla polar bajo el cerebro, arcos, guiones y un giroscopio.
fn mesa(f: &Forma) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
    let y = -f.by * 1.42;
    let r = f.bz * 1.22;
    let ambar = [1.0, 0.55, 0.1];
    let arco = |radio: f64, n: usize, a0: f64, a1: f64| -> Vec<V3> {
        (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f64 / n as f64;
                [a.cos() * radio, y, a.sin() * radio]
            })
            .collect()
    };
    let tau = std::f64::consts::TAU;
    let mut fija = Lineas::default();
    for k in 1..=4 {
        fija.tira(&arco(r * f64::from(k) / 4.0, 128, 0.0, tau), CIAN, None, |_| 0.05 + if k == 4 { 0.1 } else { 0.0 });
    }
    for k in 0..12 {
        let a = (f64::from(k) / 12.0) * tau;
        fija.seg([a.cos() * r * 0.12, y, a.sin() * r * 0.12], [a.cos() * r, y, a.sin() * r], CIAN, 0.05, [0.0; 3], [0.0; 3]);
    }
    for k in (0..360).step_by(5) {
        let a = f64::from(k).to_radians();
        let (largo, alfa) = if k % 30 == 0 { (46.0 * f.escala, 0.35) } else { (18.0 * f.escala, 0.16) };
        fija.seg([a.cos() * r, y, a.sin() * r], [a.cos() * (r + largo), y, a.sin() * (r + largo)], CIAN, alfa, [0.0; 3], [0.0; 3]);
    }
    let mut arcos = Lineas::default();
    for k in 0..3 {
        let a0 = (f64::from(k) / 3.0) * tau;
        arcos.tira(&arco(r * 1.1, 48, a0, a0 + 1.25), CIAN, None, |_| 0.42);
        arcos.tira(&arco(r * 1.1 + 10.0 * f.escala, 20, a0 + 1.3, a0 + 1.6), ambar, None, |_| 0.5);
    }
    let mut guiones = Lineas::default();
    for k in 0..72 {
        let a0 = (f64::from(k) / 72.0) * tau;
        guiones.tira(&arco(r * 0.78, 2, a0, a0 + 0.045), CIAN, None, |_| 0.3);
    }
    // Giroscopio: un meridiano que envuelve el cerebro.
    let mut giro = Lineas::default();
    let pg: Vec<V3> = (0..=160)
        .map(|i| {
            let a = (f64::from(i) / 160.0) * tau;
            [0.0, a.sin() * f.bz * 1.12 - f.by * 0.1, a.cos() * f.bz * 1.12]
        })
        .collect();
    giro.tira(&pg, CIAN, None, |i| 0.05 + 0.13 * (i as f64 / 8.0).sin().max(0.0));
    (fija.0, arcos.0, guiones.0, giro.0)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_cerebro_crece_por_escalones_con_los_nodos() {
        assert_eq!(Forma::para(0).escala, 1.15);
        assert_eq!(Forma::para(200).escala, 1.15);
        assert_eq!(Forma::para(201).escala, 1.3);
        assert_eq!(Forma::para(430), Forma::para(260), "dentro de un escalón no cambia");
        assert_eq!(Forma::para(100_000).escala, ESCALA_MAXIMA);
        let (chico, grande) = (Forma::para(100), Forma::para(2_000));
        assert!(grande.rx > chico.rx && grande.bz > chico.bz);
    }

    #[test]
    fn la_geometria_es_determinista_y_bien_formada() {
        let f = Forma::para(430);
        let g = geometria(&f);
        assert_eq!(g, geometria(&f), "el cerebro sale igual cada vez");
        for seccion in [&g.corteza, &g.mesa_fija, &g.mesa_arcos, &g.mesa_guiones, &g.mesa_giro] {
            assert!(!seccion.is_empty());
            assert_eq!(seccion.len() % (2 * POR_VERTICE), 0, "segmentos enteros de dos vértices");
            assert!(seccion.iter().all(|v| v.is_finite()));
        }
        // Más compleja que la anterior (≈ 23 000 tramos), sin pasarse.
        let tramos = g.corteza.len() / (2 * POR_VERTICE);
        assert!((35_000..90_000).contains(&tramos), "{tramos} tramos");
    }

    #[test]
    fn la_corteza_queda_alrededor_del_volumen_de_los_nodos() {
        let f = Forma::para(430);
        let g = geometria(&f);
        // Ningún vértice se dispara lejos del cerebro (la mesa va aparte).
        for v in g.corteza.as_chunks::<POR_VERTICE>().0 {
            assert!(f64::from(v[0].abs()) <= f.bx * 1.2 && f64::from(v[1].abs()) <= f.by * 1.5 && f64::from(v[2].abs()) <= f.bz * 1.15, "{v:?}");
        }
        // Y los nodos caben adentro: el centro de cada hemisferio es volumen útil, la cisura no.
        assert!(f.dentro(1.0, f.centro_hemi(1.0)) && f.dentro(-1.0, f.centro_hemi(-1.0)));
        assert!(!f.dentro(1.0, [0.0, 0.0, 0.0]));
        assert!(!f.dentro(1.0, [f.bx * 2.0, 0.0, 0.0]));
    }

    #[test]
    fn el_paquete_se_puede_leer_de_vuelta() {
        let g = geometria(&Forma::para(10));
        let b = g.empaquetar();
        assert_eq!(&b[..4], b"BHG1");
        let u32_en = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        assert_eq!(u32_en(4), 5);
        let largos: Vec<usize> = (0..5).map(|k| u32_en(8 + k * 4)).collect();
        assert_eq!(largos[0], g.corteza.len());
        assert_eq!(b.len(), 28 + largos.iter().sum::<usize>() * 4);
        let primero = f32::from_le_bytes([b[28], b[29], b[30], b[31]]);
        assert_eq!(primero, g.corteza[0]);
    }
}
