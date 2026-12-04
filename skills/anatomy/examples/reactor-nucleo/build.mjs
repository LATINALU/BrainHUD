// Núcleo de un reactor de investigación de piscina, en corte: ejemplo de BrainHUD hecho con el kit de anatomy
// (lo que sale al pedir «explícame en 3D cómo funciona el núcleo de un reactor»). node build.mjs [--light]
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import * as k from "../../kit/iso-kit.mjs";
import { kitScript } from "../../scripts/inline-kit.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const theme = process.argv.includes("--light") ? "light" : "dark";

const WIDTH = 640;
const HEIGHT = 430;

// ── El mundo (1 unidad ≈ 1 px) ─────────────────────────────────────────────
const POOL = { x: -100, y: -80, w: 200, d: 160, r: 2 }; // hueco de la piscina
const WALL = 14;
const BACK_H = 186; // paredes del fondo (enteras)
const CUT_H = 34; // paredes cercanas, cortadas para ver adentro
const WATER = 168;
const FLOOR_T = 16;

const PITCH = 24;
const CELL = 19;
const PLATE = { x: -52, y: -52, w: 104, d: 104, r: 2 };
const PLATE_Z = 18;
const PLATE_H = 6;
const EL_Z = PLATE_Z + PLATE_H; // 24
const EL_H = 80;
const EL_TOP = EL_Z + EL_H; // 104

// Barras de control en 4 posiciones del núcleo (fila, columna), en molinete.
const RODS = [
  [0, 1],
  [1, 3],
  [2, 0],
  [3, 2],
];
const ROD = 11;
const ROD_H = 86;
const ROD_IN = EL_Z + 3; // base de la barra metida del todo
const TRAVEL = 72; // recorrido de 0 % a 100 % fuera
const DECK_Z = 214;
const DECK_T = 8;
const HOUSING_H = 92;
const SHAFT_UP = DECK_Z + DECK_T + 6 - (ROD_IN + ROD_H + 3); // largo del eje: llega al mecanismo con la barra adentro

const cellCenter = (row, col) => [-36 + col * PITCH, -36 + row * PITCH];

const P = k.fitProjection(
  [
    ...k.boxCorners(k.insetPlan(POOL, -WALL), -FLOOR_T, BACK_H),
    [-114, -66, DECK_Z + DECK_T + HOUSING_H],
    [40, 66, DECK_Z + DECK_T + HOUSING_H],
    [-114, 66, DECK_Z + DECK_T + HOUSING_H],
  ],
  WIDTH,
  HEIGHT,
  { pad: 14, azimuth: 38, elevation: 34 },
);

const at = (p) => k.iso(p, P);
const S = (paths, style) => k.solidSvg(paths, style);
const L = (d, style) => k.lineSvg(d, style);
const D = (points, style) => k.dotsSvg(points, style);
const depth2 = ([x, y]) => k.depthOf([x, y, 0], P);

// ── Piscina ────────────────────────────────────────────────────────────────
const OUT = k.insetPlan(POOL, -WALL);
const wallsBack = [
  { x: OUT.x, y: OUT.y, w: WALL, d: OUT.d, r: 1 }, // x = -114 (izquierda-fondo)
  { x: OUT.x + WALL, y: OUT.y, w: OUT.w - WALL, d: WALL, r: 1 }, // y = -94 (derecha-fondo)
];
const wallsNear = [
  { x: OUT.x + WALL, y: POOL.y + POOL.d, w: OUT.w - WALL, d: WALL, r: 1 }, // y = +80..94
  { x: POOL.x + POOL.w, y: OUT.y + WALL, w: WALL, d: POOL.d, r: 1 }, // x = +100..114
];

function base() {
  const out = [`<path class="iso-halo" d="${k.haloOf(OUT, -FLOOR_T, FLOOR_T, P)}"/>`];
  out.push(S(k.slabOf(k.insetPlan(OUT, -6), -FLOOR_T, FLOOR_T, P, 4, 1.2), { tone: "lo" }));
  // placa de identificación en el zócalo
  const tag = { x: OUT.x + OUT.w + 6 - 2, y: 20, w: 1.4, d: 40, r: 0.4 };
  out.push(S(k.slabOf(tag, -FLOOR_T + 4, 8, P, 2), { tone: "mid", crease: "none" }));
  return out.join("");
}

function backWalls() {
  const out = [];
  for (const w of wallsBack) out.push(S(k.slabOf(w, 0, BACK_H, P, 2, 1.2), { tone: "mid" }));
  // revestimiento: juntas horizontales en la cara interior y la línea del agua
  const inner = [];
  for (let z = 30; z < BACK_H - 10; z += 30) {
    inner.push(k.segment([POOL.x, POOL.y, z], [POOL.x, POOL.y + POOL.d, z], P));
    inner.push(k.segment([POOL.x, POOL.y, z], [POOL.x + POOL.w, POOL.y, z], P));
  }
  out.push(L(inner.join(""), { tone: "faint" }));
  // escalera de mano en la pared del fondo
  const lx = -40;
  const rails = [k.segment([lx - 6, POOL.y + 0.5, 20], [lx - 6, POOL.y + 0.5, BACK_H], P), k.segment([lx + 6, POOL.y + 0.5, 20], [lx + 6, POOL.y + 0.5, BACK_H], P)];
  const rungs = [];
  for (let z = 30; z < BACK_H; z += 14) rungs.push(k.segment([lx - 6, POOL.y + 0.5, z], [lx + 6, POOL.y + 0.5, z], P));
  out.push(L(rails.join(""), { tone: "mid" }), L(rungs.join(""), { tone: "lo" }));
  out.push(D([at([lx - 6, POOL.y + 0.5, 20]), at([lx + 6, POOL.y + 0.5, 20])], { size: 0.5 }));
  // piso de la piscina con la grilla de baldosas
  const tiles = [];
  for (let x = POOL.x + 20; x < POOL.x + POOL.w; x += 20) tiles.push(k.lineOnTop([x, POOL.y], [x, POOL.y + POOL.d], 0, P));
  for (let y = POOL.y + 20; y < POOL.y + POOL.d; y += 20) tiles.push(k.lineOnTop([POOL.x, y], [POOL.x + POOL.w, y], 0, P));
  out.push(L(tiles.join(""), { tone: "faint" }));
  return out.join("");
}

function water() {
  // la superficie del agua: un contorno en las paredes y ondas suaves
  const out = [L(k.planOutline(POOL, WATER, P, 2), { tone: "lo" })];
  return out.join("");
}

// ── Núcleo ─────────────────────────────────────────────────────────────────
function plate() {
  const out = [];
  const legs = k.corners(PLATE, 8).sort((a, b) => depth2(a) - depth2(b));
  for (const [x, y] of legs) {
    out.push(S(k.cylinder(x, y, 5, 0, 2, P, 20), { tone: "lo" }));
    out.push(S(k.cylinder(x, y, 3, 2, PLATE_Z - 2, P, 20), { tone: "mid" }));
  }
  out.push(S(k.slabOf(PLATE, PLATE_Z, PLATE_H, P, 3, 0.8), { tone: "mid" }));
  out.push(D(k.corners(PLATE, 4).map(([x, y]) => at([x, y, EL_Z])), { size: 0.5 }));
  return out.join("");
}

function element(cx, cy) {
  const plan = { x: cx - CELL / 2, y: cy - CELL / 2, w: CELL, d: CELL, r: 1 };
  const out = [S(k.slabOf(plan, EL_Z, EL_H, P, 2, 0.6), { tone: "mid" })];
  // placas combustibles vistas desde arriba
  const lines = [];
  for (let i = 1; i < 6; i++) {
    const y = plan.y + 2.5 + i * ((CELL - 5) / 6);
    lines.push(k.lineOnTop([plan.x + 2.5, y], [plan.x + CELL - 2.5, y], EL_TOP, P));
  }
  out.push(L(lines.join(""), { tone: "lo" }));
  out.push(L(k.planOutline(k.insetPlan(plan, 2.5), EL_TOP, P, 2), { tone: "faint" }));
  // manija de izado
  out.push(S(k.slabOf({ x: cx - 1, y: cy - 6, w: 2, d: 12, r: 0.6 }, EL_TOP, 5, P, 2), { tone: "mid", crease: "none" }));
  // franja de identificación en la cara
  out.push(L(k.sideSeam(plan, EL_Z + 10, P, 2), { tone: "faint" }));
  return out.join("");
}

function guidePaths(cx, cy) {
  const plan = { x: cx - CELL / 2, y: cy - CELL / 2, w: CELL, d: CELL, r: 1 };
  return { plan, paths: k.slabOf(plan, EL_Z, EL_H + 2, P, 2, 0.6) };
}

function guideBack(cx, cy) {
  const { plan, paths } = guidePaths(cx, cy);
  return S(paths, { tone: "mid" }) + L(k.planOutline(k.insetPlan(plan, 2.2), EL_TOP + 2, P, 2), { tone: "lo" });
}

// Las caras visibles del tubo guía, otra vez, encima de la barra: tapan la parte que está adentro.
function guideFront(cx, cy) {
  const { paths } = guidePaths(cx, cy);
  const sh = paths.shades.map((d, i) => (d ? `<path class="iso-shade" data-shade="${i}" d="${d}"/>` : "")).join("");
  return `<g class="iso-solid">${sh}<path class="iso-line iso-crease" data-tone="faint" d="${paths.crease}"/></g>`;
}

function rodGroup(cx, cy, i) {
  const plan = { x: cx - ROD / 2, y: cy - ROD / 2, w: ROD, d: ROD, r: 1 };
  const out = [];
  out.push(S(k.slabOf(plan, ROD_IN, ROD_H, P, 2, 0.4), { tone: "hi", lit: true }));
  out.push(L(k.sideSeam(plan, ROD_IN + ROD_H - 8, P, 2), { tone: "lo" }));
  // araña (cabezal) y eje de mando
  const top = ROD_IN + ROD_H;
  out.push(S(k.cylinder(cx, cy, 3.4, top, 3, P, 18), { tone: "hi", crease: "lo" }));
  out.push(S(k.cylinder(cx, cy, 1.5, top + 3, SHAFT_UP, P, 14), { tone: "mid", crease: "none" }));
  return `<g data-rod="${i}">${out.join("")}</g>`;
}

function core() {
  const items = [];
  for (let row = 0; row < 4; row++) {
    for (let col = 0; col < 4; col++) {
      const [cx, cy] = cellCenter(row, col);
      const r = RODS.findIndex(([a, b]) => a === row && b === col);
      items.push({ d: depth2([cx, cy]), svg: r < 0 ? element(cx, cy) : guideBack(cx, cy) + rodGroup(cx, cy, r) + guideFront(cx, cy) });
    }
  }
  return items.sort((a, b) => a.d - b.d).map((x) => x.svg).join("");
}

// ── Brillo Cherenkov (el color es el tema: el agua brilla azul con el núcleo encendido) ──
function glow() {
  const floor = k.haloOf(k.insetPlan(PLATE, -26), 0.2, 0.1, P);
  const wash = k.haloOf(k.insetPlan(PLATE, -10), EL_TOP - 30, 60, P);
  return `<g data-part="glow" opacity="0">
    <path d="${floor}" style="fill:#4cc3ff;opacity:.45;filter:blur(10px)"/>
    <path d="${wash}" style="fill:#5fd0ff;opacity:.28;filter:blur(14px);mix-blend-mode:screen"/>
  </g>`;
}

// ── Puente de mando sobre la piscina ───────────────────────────────────────
const DECK = { x: -114, y: -66, w: 154, d: 132, r: 3 };
const housings = RODS.map(([row, col]) => cellCenter(row, col));

function deck() {
  const out = [];
  // ménsulas sobre la pared del fondo
  for (const y of [-56, 0, 56]) {
    out.push(S(k.slabOf({ x: -114, y: y - 5, w: 12, d: 10, r: 1 }, BACK_H, DECK_Z - BACK_H, P, 2, 0.4), { tone: "mid" }));
  }
  out.push(`<path class="iso-halo" d="${k.haloOf(k.insetPlan(DECK, 4), DECK_Z - 2, 0.1, P)}" style="filter:blur(5px)"/>`);
  out.push(S(k.slabOf(DECK, DECK_Z, DECK_T, P, 4, 1.2), { tone: "mid" }));
  out.push(L(k.planOutline(k.insetPlan(DECK, 5), DECK_Z + DECK_T, P, 4), { tone: "faint" }));
  out.push(D(k.corners(DECK, 4).map(([x, y]) => at([x, y, DECK_Z + DECK_T])), { size: 0.5 }));
  // baranda en el borde del puente
  const rail = [];
  for (const x of [DECK.x + 8, DECK.x + DECK.w - 6]) rail.push(k.rise([x, DECK.y + DECK.d - 3], DECK_Z + DECK_T, DECK_Z + DECK_T + 22, P));
  rail.push(k.segment([DECK.x + 8, DECK.y + DECK.d - 3, DECK_Z + DECK_T + 22], [DECK.x + DECK.w - 6, DECK.y + DECK.d - 3, DECK_Z + DECK_T + 22], P));
  rail.push(k.segment([DECK.x + 8, DECK.y + DECK.d - 3, DECK_Z + DECK_T + 11], [DECK.x + DECK.w - 6, DECK.y + DECK.d - 3, DECK_Z + DECK_T + 11], P));
  out.push(L(rail.join(""), { tone: "lo" }));
  out.push(D([at([DECK.x + 8, DECK.y + DECK.d - 3, DECK_Z + DECK_T]), at([DECK.x + DECK.w - 6, DECK.y + DECK.d - 3, DECK_Z + DECK_T])], { size: 0.5 }));
  return out.join("");
}

// Regla de posición: una tira con marcas y un cursor (en el live code) que dice cuánto salieron las barras.
const SCALE = { x: -100, y: 40, w: 8, d: 0, r: 0 };
const SCALE_X0 = -104;
const SCALE_X1 = 20;
function scale() {
  const strip = { x: SCALE_X0 - 4, y: 44, w: SCALE_X1 - SCALE_X0 + 8, d: 9, r: 1 };
  const out = [S(k.slabOf(strip, DECK_Z + DECK_T, 0.8, P, 2), { tone: "lo", crease: "none" })];
  const t = k.topTicks(SCALE_X0, SCALE_X1, (SCALE_X1 - SCALE_X0) / 20, 5, strip.y + 0.8, DECK_Z + DECK_T + 0.8, [2.2, 4.2], P);
  out.push(L(t.minor, { tone: "lo" }), L(t.major, { tone: "mid" }));
  out.push(k.faceTextSvg(k.topMatrix([SCALE_X0 + 4, strip.y + 7.4], DECK_Z + DECK_T + 0.8, P, "x"), "0 %", { size: 2.4, tone: "lo" }));
  out.push(k.faceTextSvg(k.topMatrix([SCALE_X1 - 12, strip.y + 7.4], DECK_Z + DECK_T + 0.8, P, "x"), "100 %", { size: 2.4, tone: "lo" }));
  return out.join("");
}

// Caja de control con cables a cada mecanismo.
const BOX = { x: -104, y: -60, w: 30, d: 22, r: 2 };
function controlBox() {
  const z = DECK_Z + DECK_T;
  const out = [S(k.slabOf(BOX, z, 18, P, 3, 0.6), { tone: "mid" })];
  out.push(L(k.planOutline(k.insetPlan(BOX, 3), z + 18, P, 3), { tone: "faint" }));
  out.push(D([at([BOX.x + 8, BOX.y + 7, z + 18]), at([BOX.x + 14, BOX.y + 7, z + 18])], { size: 0.7, tone: "hi" }));
  out.push(S(k.cylinder(BOX.x + 22, BOX.y + 13, 3.2, z + 18, 2.4, P, 20), { tone: "mid" }));
  out.push(L(k.knurl(BOX.x + 22, BOX.y + 13, 3.2, z + 18, z + 20.4, 18, P), { tone: "lo" }));
  return out.join("");
}

function mechanisms() {
  const z = DECK_Z + DECK_T;
  const order = housings.map((h, i) => ({ h, i, d: depth2(h) })).sort((a, b) => a.d - b.d);
  const out = [];
  for (const { h: [x, y] } of order) {
    // cable desde la caja de control hasta el motor, apoyado en el puente
    out.push(k.wireSvg(at([BOX.x + BOX.w, BOX.y + 11, z + 6]), at([x - 6, y, z + HOUSING_H - 18]), { via: [at([x - 6, BOX.y + 11, z + 0.5]), at([x - 6, y, z + 0.5])], tone: "lo" }));
    out.push(S(k.cylinder(x, y, 7.5, z, 4, P, 28), { tone: "mid" }));
    const tuercas = [0, 1, 2, 3].map((n) => {
      const a = (n / 4) * Math.PI * 2 + 0.6;
      return at([x + Math.cos(a) * 6, y + Math.sin(a) * 6, z + 4]);
    });
    out.push(D(tuercas, { size: 0.45 }));
    out.push(S(k.cylinder(x, y, 4.6, z + 4, HOUSING_H - 26, P, 24), { tone: "mid", crease: "none" }));
    out.push(L([30, 50].map((dz) => k.sideArc(x, y, 4.6, z + dz, P, 16)).join(""), { tone: "faint" }));
    // motor paso a paso arriba
    out.push(S(k.cylinder(x, y, 7, z + HOUSING_H - 22, 18, P, 28, 0.5), { tone: "mid" }));
    out.push(L(k.knurl(x, y, 7, z + HOUSING_H - 18, z + HOUSING_H - 8, 30, P), { tone: "lo" }));
    out.push(S(k.cylinder(x, y, 4, z + HOUSING_H - 4, 4, P, 20), { tone: "hi", crease: "lo" }));
  }
  return out.join("");
}

function nearWalls() {
  const out = [];
  for (const w of wallsNear) {
    out.push(S(k.slabOf(w, 0, CUT_H, P, 2, 1.2), { tone: "mid" }));
    // cara de corte: hormigón con armadura (puntos)
    const pts = [];
    for (let i = 0; i < 18; i++) {
      const u = (i + 0.5) / 18;
      const px = w.w > w.d ? w.x + u * w.w : w.x + w.w / 2;
      const py = w.w > w.d ? w.y + w.d / 2 : w.y + u * w.d;
      pts.push(at([px, py, CUT_H]));
    }
    out.push(D(pts, { size: 0.45, tone: "lo" }));
  }
  return out.join("");
}

// ── Modelo (simplificado pero con números de reactores de investigación) ───
// Valor integral de las barras en S: S(w) = w − sin(2πw)/(2π). Valor total 7000 pcm, exceso de reactividad
// 3500 pcm: crítico con las barras a mitad. Realimentación por temperatura: 150 pcm por MW, tope 10 MW.
const MODEL = { worth: 7000, excess: 3500, alpha: 150, pmax: 10 };

const svg = k.figureSvg({
  width: WIDTH,
  height: HEIGHT,
  label:
    "Corte de un reactor de investigación de piscina. En el fondo del agua hay un núcleo de 16 posiciones: doce elementos combustibles de placas y cuatro tubos guía con barras de control absorbentes. Las barras cuelgan de ejes que suben a mecanismos con motor en un puente sobre la piscina. Al sacar las barras el núcleo pasa a crítico, sube la potencia y el agua brilla azul por efecto Cherenkov.",
  body: [base(), backWalls(), glow(), plate(), core(), water(), deck(), scale(), controlBox(), mechanisms(), `<path data-part="cursor" class="iso-line" data-tone="lit" d="" style="stroke-width:1.4"/>`, nearWalls()],
});

const live = `
const P = ${JSON.stringify(P)};
const M = ${JSON.stringify(MODEL)};
const TRAVEL = ${TRAVEL}, X0 = ${SCALE_X0}, X1 = ${SCALE_X1}, SZ = ${DECK_Z + DECK_T + 0.8}, SY = 44;
const stage = document.querySelector(".iso-stage");
const svg = stage.querySelector("svg");
const rods = [...svg.querySelectorAll("[data-rod]")];
const glow = svg.querySelector('[data-part="glow"]');
const cursor = svg.querySelector('[data-part="cursor"]');
const readout = document.querySelector("[data-readout]");
const still = matchMedia("(prefers-reduced-motion: reduce)");
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const S = (w) => w - Math.sin(2 * Math.PI * w) / (2 * Math.PI);
const rhoRods = (w) => M.excess - M.worth * (1 - S(w)); // pcm, sin realimentación
const tour = [0.15, 0.62, 0.62, 0.4, 0.75, 0.3];
let w = 0.15, target = w, power = 0.0005, clock = 0, touring = !still.matches, last = 0, frame = 0, visible = false, idle = 0;
function equilibrium(r) { return r <= 0 ? 0.0005 : Math.min(M.pmax * 1.1, r / M.alpha); }
function draw() {
  const dz = w * TRAVEL;
  const tr = translateAlong(P, [0, 0, dz]);
  for (const g of rods) g.setAttribute("transform", tr);
  const x = X0 + w * (X1 - X0);
  cursor.setAttribute("d", lineOnTop([x, SY - 2], [x, SY + 11], SZ, P));
  const share = clamp(power / M.pmax, 0, 1.1);
  glow.setAttribute("opacity", (power < 0.01 ? 0 : 0.15 + 0.85 * Math.sqrt(share)).toFixed(3));
  const rho = rhoRods(w) - M.alpha * power; // reactividad neta
  const keff = 1 / (1 - rho * 1e-5);
  const p = power < 0.01 ? (power * 1000).toFixed(1) + " kW" : power.toFixed(power < 1 ? 2 : 1) + " MW";
  const text = "barras " + Math.round(w * 100) + " % fuera · k " + keff.toFixed(4) + " · " + p;
  if (readout.textContent !== text) readout.textContent = text;
  stage.setAttribute("aria-valuenow", String(Math.round(w * 100)));
  stage.setAttribute("aria-valuetext", text);
}
function tick(now) {
  const dt = last ? Math.min((now - last) / 1000, 1 / 30) : 1 / 60;
  last = now;
  if (touring) { clock += dt; target = tour[Math.floor(clock / 3.2) % tour.length]; }
  // las barras se mueven a velocidad de mecanismo (unos 12 %/s)
  const step = 0.12 * dt;
  w = still.matches ? target : (Math.abs(target - w) <= step ? target : w + Math.sign(target - w) * step);
  // la potencia sigue a su equilibrio: sube con el período del reactor, baja más lento
  const want = equilibrium(rhoRods(w));
  const tau = want > power ? 0.9 : 1.6;
  power = still.matches ? want : power * Math.exp(Math.log(Math.max(want, 1e-4) / Math.max(power, 1e-4)) * (1 - Math.exp(-dt / tau)));
  draw();
  const settled = !touring && w === target && Math.abs(want - power) < 1e-4;
  frame = visible && !settled ? requestAnimationFrame(tick) : 0;
}
const run = () => { if (!frame && visible) { last = 0; frame = requestAnimationFrame(tick); } };
const steer = (to) => { touring = false; target = clamp(to, 0, 1); clearTimeout(idle); idle = setTimeout(() => { touring = !still.matches; clock = 0; run(); }, 6000); run(); };
new IntersectionObserver((es) => { visible = es[es.length - 1].isIntersecting; if (visible) run(); }, { rootMargin: "120px 0px" }).observe(stage);
stage.addEventListener("pointermove", (e) => {
  const b = svg.getBoundingClientRect();
  steer(clamp(1 - ((e.clientY - b.top) / b.height - 0.15) / 0.6, 0, 1));
});
stage.addEventListener("keydown", (e) => {
  const map = { ArrowUp: 0.05, ArrowRight: 0.05, ArrowDown: -0.05, ArrowLeft: -0.05 };
  if (e.key in map) { e.preventDefault(); steer(target + map[e.key]); }
  if (e.key === "Home") { e.preventDefault(); steer(0); }
  if (e.key === "End") { e.preventDefault(); steer(1); }
});
power = equilibrium(rhoRods(w));
draw();
`;

const body = k.plateHtml({
  fig: "Fig 1",
  title: "Núcleo de un reactor",
  hint: "Sube y baja el puntero: saca o mete las barras",
  readout: "barras 15 % fuera · k 0.9700 · 0.5 kW",
  keys: [
    { mark: "lit", label: "Barras de control: absorben neutrones; lo que se mueve" },
    { mark: "raised", label: "Elementos combustibles de placas, en una placa reticulada" },
    { mark: "blue", label: "Brillo Cherenkov del agua, proporcional a la potencia" },
  ],
  caption:
    "Modelo simplificado de un reactor de investigación de piscina. El agua frena (modera) los neutrones y enfría el núcleo. Las barras valen 7000 pcm en total con una curva en S y el núcleo tiene 3500 pcm de exceso: con las barras a mitad la reacción en cadena se sostiene sola (k = 1). Más afuera, k pasa de 1, la potencia sube hasta que la temperatura la frena (150 pcm por MW) y el agua brilla más; adentro, k < 1 y la potencia cae.",
  body: `<div class="iso-stage" tabindex="0" role="slider" aria-label="Barras de control: flechas para sacarlas o meterlas" aria-valuemin="0" aria-valuemax="100" aria-valuenow="15">${svg}</div>`,
});

const nombre = theme === "light" ? "reactor-nucleo-light.html" : "reactor-nucleo.html";
writeFileSync(join(HERE, nombre), k.pageHtml({ title: "Núcleo de un reactor", theme, body, script: kitScript() + live }));
console.log("wrote", nombre);
