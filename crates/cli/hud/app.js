// BrainHUD: el mapa en vivo de la memoria y el código.
// Hemisferio izquierdo = memoria (notas de Claude); derecho = código (proyectos y archivos).
'use strict';

// ---------- utilidades ----------
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const recortar = (s, n) => { s = String(s ?? ''); return s.length > n ? s.slice(0, n - 1) + '…' : s; };
const base = (r) => String(r).split('/').pop();
const clave = (s) => String(s).toLowerCase().replace(/\.md$/, '').replace(/[-\s]/g, '_');

async function api(ruta, params, metodo = 'GET') {
  const u = new URL(ruta, location.origin);
  for (const [k, v] of Object.entries(params || {})) if (v !== undefined && v !== null && v !== '') u.searchParams.set(k, v);
  const r = await fetch(u, { method: metodo, credentials: 'same-origin' });
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(j.error || `error ${r.status}`);
  return j;
}

function el(tag, attrs, ...hijos) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === 'class') e.className = v;
    else if (k === 'html') e.innerHTML = v;
    else if (k === 'style') e.style.cssText = v; // por CSSOM: la CSP no deja atributos style
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (v !== undefined && v !== null && v !== false) e.setAttribute(k, v);
  }
  for (const h of hijos.flat()) if (h !== null && h !== undefined && h !== false) e.append(h.nodeType ? h : document.createTextNode(h));
  return e;
}

function aviso(texto, ms = 2600) {
  const a = $('#aviso');
  a.textContent = texto;
  a.hidden = false;
  clearTimeout(aviso.t);
  aviso.t = setTimeout(() => (a.hidden = true), ms);
}

function haceCuanto(seg) {
  if (seg == null) return 'nunca';
  if (seg < 60) return 'recién';
  if (seg < 3600) return `hace ${Math.round(seg / 60)} min`;
  if (seg < 86400) return `hace ${Math.round(seg / 3600)} h`;
  return `hace ${Math.round(seg / 86400)} días`;
}

// ---------- colores ----------
const COLOR_NOTA = {
  usuario: '#f59f00', feedback: '#f06595', proyecto: '#9775fa', referencia: '#22b8cf',
  indice: '#ffd43b', claude_md: '#51cf66', documento: '#868e96', otro: '#adb5bd',
};
const NOMBRE_NOTA = {
  usuario: 'Usuario', feedback: 'Feedback', proyecto: 'Proyecto', referencia: 'Referencia',
  indice: 'Índice (MEMORY.md)', claude_md: 'CLAUDE.md', documento: 'Documento', otro: 'Otra',
};
const COLOR_ACCION = { leer: '#4dabf7', editar: '#ff922b', crear: '#51cf66' };
const COLOR_MOTIVO = { palabras: '#4dabf7', indice: '#ffd43b', aprendido: '#22d3ee', proyecto_actual: '#69db7c' };
const NOMBRE_MOTIVO = { palabras: 'palabras', indice: 'índice', aprendido: 'aprendido', proyecto_actual: 'este proyecto' };
const NOMBRE_TIPO_SIMBOLO = {
  funcion: 'función', metodo: 'método', clase: 'clase', estructura: 'struct', enumeracion: 'enum', rasgo: 'trait',
  interfaz: 'interfaz', tipo: 'tipo', modulo: 'módulo', constante: 'constante', senal: 'señal', componente: 'componente',
};
const NOMBRE_LENGUAJE = {
  rust: 'Rust', type_script: 'TypeScript', java_script: 'JavaScript', dart: 'Dart', gd_script: 'GDScript', python: 'Python',
  c_sharp: 'C#', go: 'Go', java: 'Java', kotlin: 'Kotlin', c: 'C', cpp: 'C++', lua: 'Lua',
};
const COLOR_ACT = { pensar: '#7fe9ff', recordar: '#ffd43b', nucleo: '#b197fc', skill: '#ff922b', herramienta: '#4dabf7', fin: '#69db7c' };
const NOMBRE_ACT = { pensar: 'PENSANDO', recordar: 'RECORDANDO', nucleo: 'CONSULTANDO EL NÚCLEO', skill: 'SKILL', herramienta: 'TRABAJANDO', fin: 'EN REPOSO', reposo: 'EN REPOSO' };
const NOMBRE_GRUPO = { memoria: 'MEMORIA', archivos: 'ARCHIVOS', enlazadas: 'CONECTADO', hermanos: 'PROYECTOS HERMANOS' };
const COLOR_GRUPO = { memoria: '#b197fc', archivos: '#4dabf7', enlazadas: '#7fe9ff', hermanos: '#ff922b' };
const COLOR_ARISTA = { enlace: '#8a93ad', pertenece: '#5c6680', habla: '#b197fc', aprendido: '#22d3ee', parecida: '#f783ac' };
const NOMBRE_PARENTESCO = { serie: 'misma plantilla', partes: 'partes de lo mismo' };

function hue(s) {
  let h = 0;
  for (const c of String(s)) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return h % 360;
}
const colorProyecto = (id) => `hsl(${hue(id)}, 65%, 62%)`;

function colorNodo(n) {
  if (n.clase === 'nota') return COLOR_NOTA[n.tipo] || COLOR_NOTA.otro;
  return colorProyecto(n.proyecto || n.id);
}

// ---------- estado ----------
const E = {
  nodos: [],
  porId: new Map(),
  aristas: [],
  alfa: 1,
  sel: null,
  sobre: null,
  arrastre: null,
  capas: { nota: true, proyecto: true, archivo: true, enlace: true, pertenece: true, habla: true, aprendido: true, parecida: true },
  resalte: null, // Map id -> {color, orden}
  pulsos: [], // {id, t0, color}
  chispas: [], // {a, b, t0, color}
  caminos: [], // {a, b, t0, color}
  rio: [], // toques
  sesiones: new Map(), // sesion -> {ultimo, color, n}
  modo: 'sobre',
  proyectos: [],
  oscuro: true,
  tiempo: 0,
  // Claude en vivo: nivel suavizado (0 reposo … 1 a fondo) hacia la meta que fijan los eventos.
  claude: { nivel: 0, meta: 0, estado: 'reposo', detalle: '', ultimo: 0, sesion: null },
  ondas: [], // {t0, color, fuerza, vel}
  rayos: [], // {id, t0, color}: del núcleo a una nota o archivo
  destellos: [], // {dir, t0, color}: herramientas
  skills: [], // nodos de skills sobre el cerebelo
  usosSkill: [], // {n, t0}: una skill que se usó y viaja al núcleo
  eventos: [], // lo último que hizo Claude (para el registro)
  traza: new Float32Array(160), // historia del nivel (electro)
  trazaI: 0,
  fase: 0,
  despliegue: null, // el proyecto abierto: su constelación
};

// ---------- mapa ----------
function lado(n) {
  if (n.clase !== 'nota') return 1;
  return n.proyecto ? 1 : -1;
}

function radio(n) {
  if (n.clase === 'proyecto') return 7 + n.peso * 2.2;
  if (n.clase === 'archivo') return 3.5;
  return 3 + n.peso * 2.2;
}

/** Tamaño del sprite en unidades del mundo (el núcleo ocupa ~30 %). */
function tamNodo(n) {
  if (n.clase === 'proyecto') return 64 + n.peso * 13;
  if (n.clase === 'archivo') return 30;
  return 30 + n.peso * 11;
}

const FORMA = Cerebro3D.forma;

// El núcleo: entre los dos hemisferios, donde estaría el tálamo. Todo el conocimiento pasa por aquí.
const NUCLEO = { id: 'nucleo', clase: 'nucleo', etiqueta: 'NÚCLEO', detalle: 'Por aquí pasa todo: memoria, código y skills.', x: 0, y: -FORMA.BY * 0.1, z: -FORMA.BZ * 0.05, peso: 3 };
const PNUCLEO = [NUCLEO.x, NUCLEO.y, NUCLEO.z];

function dentroDelHemisferio(s) {
  const c = FORMA.centroHemi(s);
  for (;;) {
    const x = Math.random() * 2 - 1, y = Math.random() * 2 - 1, z = Math.random() * 2 - 1;
    if (x * x + y * y + z * z <= 1) return [c[0] + x * FORMA.RX * 0.75, y * FORMA.BY * 0.65, z * FORMA.BZ * 0.78];
  }
}

function posicionInicial(n) {
  const vecino = n._cerca && E.porId.get(n._cerca);
  if (vecino) return [vecino.x + (Math.random() - 0.5) * 80, vecino.y + (Math.random() - 0.5) * 80, vecino.z + (Math.random() - 0.5) * 80];
  return dentroDelHemisferio(lado(n));
}

async function cargarMapa() {
  const m = await api('/api/mapa');
  const previos = E.porId;
  const porId = new Map();
  for (const n of m.nodos) {
    const v = previos.get(n.id);
    if (v) Object.assign(n, { x: v.x, y: v.y, z: v.z, vx: v.vx, vy: v.vy, vz: v.vz, fijo: v.fijo });
    porId.set(n.id, n);
  }
  // Los nuevos nacen cerca de algo con lo que se conectan.
  for (const a of m.aristas) {
    const na = porId.get(a.a), nb = porId.get(a.b);
    if (na && nb) {
      if (na.x === undefined && nb.x !== undefined) na._cerca = nb.id;
      if (nb.x === undefined && na.x !== undefined) nb._cerca = na.id;
      if (a.clase === 'pertenece' && na.x === undefined) na._cerca = nb.id;
    }
  }
  E.porId = porId;
  // Primero los proyectos (para que sus archivos nazcan a su lado).
  const orden = [...m.nodos].sort((a, b) => (a.clase === 'proyecto' ? -1 : 0) - (b.clase === 'proyecto' ? -1 : 0));
  for (const n of orden) {
    if (n.x === undefined) {
      [n.x, n.y, n.z] = posicionInicial(n);
      n.vx = 0; n.vy = 0; n.vz = 0;
    }
  }
  // Los nodos vivos que no están en el mapa (archivos tocados recién) se conservan.
  for (const v of previos.values()) {
    if (!porId.has(v.id) && v._vivo) { porId.set(v.id, v); m.nodos.push(v); }
  }
  E.nodos = m.nodos;
  E.aristas = m.aristas.filter((a) => porId.has(a.a) && porId.has(a.b));
  for (const v of previos.values()) if (v._vivo && porId.has(v.id) && v.proyecto && porId.has('p:' + v.proyecto) && !E.aristas.some((a) => a.a === v.id)) {
    E.aristas.push({ a: v.id, b: 'p:' + v.proyecto, clase: 'pertenece', peso: 0.5 });
  }
  E._vecinos = null;
  if (E.proyectos.length) pintarProyectos();
  E.alfa = Math.max(E.alfa, previos.size ? 0.35 : 1);
  if (!previos.size) setTimeout(encuadrar, 1400);
}

// ---------- simulación (fuerzas en 3D, dentro de cada hemisferio) ----------
function paso() {
  if (E.alfa < 0.015 && !E.arrastre) return;
  const nodos = E.nodos.filter(visible);
  const k = E.alfa;
  // Repulsión entre todos (n² está bien hasta ~1000 nodos).
  for (let i = 0; i < nodos.length; i++) {
    const a = nodos[i];
    for (let j = i + 1; j < nodos.length; j++) {
      const b = nodos[j];
      let dx = a.x - b.x, dy = a.y - b.y, dz = a.z - b.z;
      let d2 = dx * dx + dy * dy + dz * dz;
      if (d2 > 90000) continue;
      if (d2 < 1) { dx = Math.random() - 0.5; dy = Math.random() - 0.5; dz = Math.random() - 0.5; d2 = 1; }
      const f = (k * 620 * (radio(a) + radio(b)) * 0.12) / d2;
      a.vx += dx * f; a.vy += dy * f; a.vz += dz * f;
      b.vx -= dx * f; b.vy -= dy * f; b.vz -= dz * f;
    }
  }
  // Resortes.
  for (const ar of E.aristas) {
    if (!E.capas[ar.clase]) continue;
    const a = E.porId.get(ar.a), b = E.porId.get(ar.b);
    if (!a || !b || !visible(a) || !visible(b)) continue;
    const largo = { enlace: 60, pertenece: a.clase === 'archivo' ? 38 : 75, habla: 130, aprendido: 65, parecida: 85 }[ar.clase];
    const fuerza = { enlace: 0.03, pertenece: 0.04, habla: 0.006, aprendido: 0.012 * Math.min(ar.peso, 3), parecida: 0.01 * ar.peso }[ar.clase];
    const dx = b.x - a.x, dy = b.y - a.y, dz = b.z - a.z;
    const d = Math.sqrt(dx * dx + dy * dy + dz * dz) || 1;
    const f = ((d - largo) / d) * fuerza * k;
    a.vx += dx * f; a.vy += dy * f; a.vz += dz * f;
    b.vx -= dx * f; b.vy -= dy * f; b.vz -= dz * f;
  }
  // Cada nodo a su hemisferio y dentro de la corteza.
  for (const n of nodos) {
    const s = lado(n);
    const c = FORMA.centroHemi(s);
    n.vx += (c[0] - n.x) * 0.0012 * k;
    n.vy += -n.y * 0.0012 * k;
    n.vz += -n.z * 0.0006 * k;
    const ox = n.x - c[0];
    const ex = ox / (FORMA.RX * 0.82), ey = n.y / (FORMA.BY * (n.y < 0 ? 0.58 : 0.82)), ez = n.z / (FORMA.BZ * 0.84);
    const fuera = ex * ex + ey * ey + ez * ez;
    if (fuera > 1) {
      const f = 0.03 * (fuera - 1);
      n.vx -= ox * f; n.vy -= n.y * f; n.vz -= n.z * f;
    }
  }
  for (const n of nodos) {
    if (n.fijo || n === E.arrastre) { n.vx = 0; n.vy = 0; n.vz = 0; continue; }
    n.vx *= 0.82; n.vy *= 0.82; n.vz *= 0.82;
    n.x += Math.max(-30, Math.min(30, n.vx));
    n.y += Math.max(-30, Math.min(30, n.vy));
    n.z += Math.max(-30, Math.min(30, n.vz));
    // La cisura: lo de un hemisferio no cruza al otro.
    const s = lado(n);
    const borde = FORMA.SEP + 26;
    if (s * n.x < borde) { n.x += s * (borde - s * n.x) * 0.2; n.vx = 0; }
  }
  E.alfa *= 0.994;
}

function visible(n) {
  return E.capas[n.clase] !== false;
}

// ---------- escena 3D ----------
const lienzo = $('#lienzo');
const ctx = lienzo.getContext('2d');
const R = Cerebro3D.crear($('#escena'));
let dpr = 1;
let anchoCss = 1, altoCss = 1;
const reducirMovimiento = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

$('#escena').addEventListener('webglcontextlost', (ev) => { ev.preventDefault(); aviso('Se perdió el contexto de la GPU: recarga la página.', 10000); });

function medir() {
  dpr = window.devicePixelRatio || 1;
  const r = lienzo.getBoundingClientRect();
  anchoCss = Math.max(1, r.width); altoCss = Math.max(1, r.height);
  lienzo.width = Math.max(1, Math.round(r.width * dpr));
  lienzo.height = Math.max(1, Math.round(r.height * dpr));
  if (R.ok) R.tamano(r.width, r.height, dpr);
  const rr = $('#rio').getBoundingClientRect();
  $('#rio').width = Math.max(1, rr.width * dpr);
  $('#rio').height = Math.max(1, rr.height * dpr);
  medirLados();
}

// Cámara: órbita con inercia, transiciones amortiguadas y giro lento cuando nadie la usa.
const CAM = { meta: null, vel: { yaw: 0, pitch: 0 }, ultimoUso: -1e9 };
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

function moverCamara(dt) {
  if (!R.ok) return;
  const c = R.cam;
  if (!puntero) {
    c.yaw += CAM.vel.yaw; c.pitch += CAM.vel.pitch;
    const f = Math.exp(-dt * 5);
    CAM.vel.yaw *= f; CAM.vel.pitch *= f;
  }
  c.pitch = clamp(c.pitch, -0.3, 1.3);
  if (!reducirMovimiento && !puntero && !E.sel && performance.now() - CAM.ultimoUso > 7000) c.yaw += dt * 0.05;
  if (CAM.meta) {
    const a = 1 - Math.exp(-dt * 4.5);
    let resto = 0;
    for (let i = 0; i < 3; i++) { c.obj[i] += (CAM.meta.obj[i] - c.obj[i]) * a; resto += Math.abs(CAM.meta.obj[i] - c.obj[i]); }
    c.dist += (CAM.meta.dist - c.dist) * a;
    if (resto < 0.5 && Math.abs(CAM.meta.dist - c.dist) < 0.5) CAM.meta = null;
  }
}

function encuadrar() {
  if (!R.ok) return;
  const ns = E.nodos.filter(visible);
  let obj = [0, -60, 0], rad = 950;
  if (ns.length) {
    let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity;
    for (const n of ns) {
      x0 = Math.min(x0, n.x); y0 = Math.min(y0, n.y); z0 = Math.min(z0, n.z);
      x1 = Math.max(x1, n.x); y1 = Math.max(y1, n.y); z1 = Math.max(z1, n.z);
    }
    obj = [(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2];
    rad = Math.max(320, Math.hypot(x1 - x0, y1 - y0, z1 - z0) / 2 + 40);
  }
  const asp = anchoCss / altoCss;
  const fov = asp < 1 ? 2 * Math.atan(Math.tan(R.cam.fov / 2) * asp) : R.cam.fov;
  CAM.meta = { obj, dist: clamp((rad / Math.sin(fov / 2)) * 0.82, 600, 9000) };
}

function centrarEn(n) {
  if (!n || !R.ok) return;
  if (E.despliegue && E.despliegue.objetivos.has(n.id)) return; // la constelación ya está encuadrada
  CAM.meta = { obj: pos(n), dist: Math.min(R.cam.dist, 1250) };
  CAM.ultimoUso = performance.now();
}

function atenuado(n) {
  if (E.despliegue) return !E.despliegue.objetivos.has(n.id);
  if (!E.resalte) return false;
  return !E.resalte.has(n.id) && n !== E.sel && !(E.sel && vecinoDeSel(n));
}

function vecinoDeSel(n) {
  if (!E.sel) return false;
  if (!E._vecinos || E._vecinos.sel !== E.sel) {
    const s = new Set();
    for (const a of E.aristas) {
      if (a.a === E.sel.id) s.add(a.b);
      if (a.b === E.sel.id) s.add(a.a);
    }
    E._vecinos = { sel: E.sel, s };
  }
  return E._vecinos.s.has(n.id);
}

/** Posición dibujada: la de la simulación, o camino a su lugar en la constelación abierta. */
const pos = (n) => n._r3 || [n.x, n.y, n.z];
const mezclar = (a, b, f) => [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
const HOLO = [0.12, 0.85, 1.0];
const BLANCO = [0.85, 0.97, 1.0];

/** Línea rayada (para «habla»): en GL las líneas no tienen guiones, se parten. */
function lineaRayada(a, b, col, alfa, tramos) {
  for (let i = 0; i < tramos; i++) R.linea(mezclar(a, b, i / tramos), mezclar(a, b, (i + 0.55) / tramos), col, alfa);
}

// ---------- Claude en vivo: el núcleo late, piensa y reparte ----------
const suave = (x) => x * x * (3 - 2 * x);
const rebote = (x) => { const c = 1.5; x -= 1; return 1 + x * x * ((c + 1) * x + c); }; // easeOutBack
const clamp01 = (x) => (x < 0 ? 0 : x > 1 ? 1 : x);

/** Latido doble (lub-dub) a ~66 ppm; 0..1. */
function latido(t) {
  const p = (t * 1.1) % 1;
  return Math.exp(-((p - 0.02) ** 2) / 0.0012) + 0.55 * Math.exp(-((p - 0.2) ** 2) / 0.0016);
}

function onda(color, fuerza = 1, vel = 1, ancho = 55) {
  E.ondas.push({ t0: performance.now(), color, fuerza, vel, ancho });
  if (E.ondas.length > 4) E.ondas.shift();
}

function recibirActividad(a, animar = true) {
  flujoDeActividad(a, animar);
  const C = E.claude;
  E.eventos.push(a);
  if (E.eventos.length > 60) E.eventos.shift();
  const s = sesion(a.sesion);
  const edadMs = Math.max(0, Date.now() - a.cuando * 1000);
  if (a.tipo === 'fin') {
    C.meta = 0; C.estado = 'reposo'; C.detalle = ''; C.ultimo = performance.now() - edadMs;
    if (animar) onda(COLOR_ACT.fin, 0.45, 0.6, 90);
    return;
  }
  C.meta = a.tipo === 'herramienta' ? Math.max(C.meta, 0.8) : 1;
  if (a.tipo !== 'herramienta' || C.estado === 'reposo' || C.estado === 'fin') C.estado = a.tipo;
  if (a.tipo === 'herramienta') C.herramienta = a.detalle;
  else C.detalle = a.detalle;
  C.ultimo = performance.now() - edadMs;
  C.sesion = a.sesion;
  if (!animar) return;
  const ahora = performance.now();
  const col = COLOR_ACT[a.tipo] || '#ffffff';
  if (a.tipo === 'pensar') { onda(col, 1.6, 1.1, 70); onda(col, 0.7, 0.7, 40); }
  else if (a.tipo === 'recordar') onda(col, 1.1, 0.9);
  else if (a.tipo === 'nucleo') { onda(col, 1.3, 1.4, 45); E.destellos.push({ anillo: true, t0: ahora, color: col }); }
  else if (a.tipo === 'skill') {
    const n = skillPorNombre(a.detalle);
    if (n) E.usosSkill.push({ n, t0: ahora });
    if (E.usosSkill.length > 8) E.usosSkill.shift();
  }
  else {
    const z = Math.random() * 2 - 1, ang = Math.random() * Math.PI * 2, r = Math.sqrt(1 - z * z);
    E.destellos.push({ dir: [r * Math.cos(ang), z * 0.6, r * Math.sin(ang)], t0: ahora, color: s.color });
    if (E.destellos.length > 40) E.destellos.shift();
  }
  (a.rutas || []).forEach((r, i) => {
    if (!E.porId.has(r)) return;
    E.rayos.push({ id: r, t0: ahora + 260 + i * 140, color: col });
  });
  if (E.rayos.length > 60) E.rayos.splice(0, E.rayos.length - 60);
}

function actualizarClaude(dt) {
  const C = E.claude;
  // Sin noticias por 45 s: se da por terminado (por si el hook de fin no llegó).
  if (C.meta > 0 && performance.now() - C.ultimo > 45000) { C.meta = 0; C.estado = 'reposo'; }
  // Entre herramientas baja un poco: así se nota cada ráfaga.
  if (C.estado === 'herramienta' && performance.now() - C.ultimo > 4000) C.meta = Math.max(0.45, C.meta - dt * 0.15);
  const subir = C.meta > C.nivel ? 3.5 : 0.8;
  C.nivel += (C.meta - C.nivel) * (1 - Math.exp(-dt * subir));
  E.fase += dt * (1 + C.nivel * 3.5);
}

// ---------- el proyecto abierto: su constelación ----------
/** Lo conectado a un proyecto: en el anillo de adentro su memoria y sus archivos; afuera lo que se conecta con eso. */
function constelacion(p) {
  const grupos = { memoria: [], archivos: [], enlazadas: [], hermanos: [] };
  const visto = new Set([p.id]);
  const desde = new Map();
  for (const a of E.aristas) {
    const otro = a.a === p.id ? a.b : a.b === p.id ? a.a : null;
    if (!otro || visto.has(otro)) continue;
    const n = E.porId.get(otro);
    if (!n) continue;
    visto.add(otro);
    desde.set(otro, p.id);
    (n.clase === 'archivo' ? grupos.archivos : n.clase === 'proyecto' ? grupos.hermanos : grupos.memoria).push(n);
  }
  const primer = new Set([...grupos.memoria, ...grupos.archivos].map((n) => n.id));
  for (const a of E.aristas) {
    for (const [x, y] of [[a.a, a.b], [a.b, a.a]]) {
      if (!primer.has(x) || visto.has(y)) continue;
      const n = E.porId.get(y);
      if (!n || (a.clase === 'pertenece' && n.clase !== 'proyecto')) continue;
      visto.add(y);
      desde.set(y, x);
      (n.clase === 'proyecto' ? grupos.hermanos : grupos.enlazadas).push(n);
    }
  }
  const tope = { memoria: 36, archivos: 44, enlazadas: 40, hermanos: 14 };
  for (const k of Object.keys(grupos)) grupos[k] = grupos[k].sort((a, b) => b.peso - a.peso).slice(0, tope[k]);
  return { grupos, desde };
}

const suma = (a, b, k = 1) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];

function abrirDespliegue(p) {
  if (!R.ok) return;
  if (E.despliegue && E.despliegue.p === p && !E.despliegue.cerrando) return;
  const { grupos, desde } = constelacion(p);
  const C = [p.x, p.y, p.z];
  const d = R.der.slice(), u = R.arr.slice();
  const f = [d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]];
  const nIn = grupos.memoria.length + grupos.archivos.length;
  const nOut = grupos.enlazadas.length + grupos.hermanos.length;
  const r1 = clamp(150 + nIn * 5.5, 190, 420);
  const r2 = r1 + clamp(150 + nOut * 3, 180, 300);
  const objetivos = new Map([[p.id, { p: C, anillo: 0, i: 0, grupo: 'centro' }]]);
  const sectores = [];
  const punto = (ang, r, prof) => suma(suma(suma(C, d, Math.cos(ang) * r), u, Math.sin(ang) * r), f, prof);
  const colocar = (grupo, lista, r, a0, a1, anillo) => {
    if (!lista.length) return;
    sectores.push({ grupo, r, a0, a1, n: lista.length });
    const k = lista.length;
    lista.forEach((n, i) => {
      const ang = k === 1 ? (a0 + a1) / 2 : a0 + ((a1 - a0) * i) / (k - 1);
      const rr = r + (k > 16 ? (i % 2) * 52 - 26 : 0);
      objetivos.set(n.id, { p: punto(ang, rr, Math.sin(ang * 3 + i * 0.7) * 38), anillo, i, grupo, ang });
    });
  };
  const PI = Math.PI;
  // Adentro: memoria arriba, archivos abajo (si hay uno solo, se lleva casi toda la vuelta).
  const [m, ar] = [grupos.memoria, grupos.archivos];
  if (m.length && ar.length) { colocar('memoria', m, r1, PI * 0.08, PI * 0.92, 1); colocar('archivos', ar, r1, PI * 1.08, PI * 1.92, 1); }
  else if (m.length) colocar('memoria', m, r1, PI * 0.06, PI * (0.06 + 1.88 * (m.length - 1) / Math.max(1, m.length)), 1);
  else if (ar.length) colocar('archivos', ar, r1, PI * 1.04, PI * (1.04 + 1.88 * (ar.length - 1) / Math.max(1, ar.length)), 1);
  // Afuera: lo conectado arriba, los proyectos hermanos abajo.
  const [en, he] = [grupos.enlazadas, grupos.hermanos];
  if (en.length && he.length) { colocar('enlazadas', en, r2, PI * 0.04, PI * 0.96, 2); colocar('hermanos', he, r2, PI * 1.2, PI * 1.8, 2); }
  else if (en.length) colocar('enlazadas', en, r2, PI * 0.02, PI * (0.02 + 1.9 * (en.length - 1) / Math.max(1, en.length)), 2);
  else if (he.length) colocar('hermanos', he, r2, PI * 1.1, PI * 1.9, 2);
  E.despliegue = { p, C, d, u, r1, r2, objetivos, grupos, desde, sectores, t0: performance.now(), cerrando: false, f: 0, k: 0 };
  const asp = anchoCss / altoCss;
  const fov = asp < 1 ? 2 * Math.atan(Math.tan(R.cam.fov / 2) * asp) : R.cam.fov;
  CAM.meta = { obj: C, dist: clamp(((r2 + 150) / Math.tan(fov / 2)) * 1.05, 700, 5000) };
  CAM.ultimoUso = performance.now();
  onda(colorProyecto(p.proyecto || p.id), 0.8, 1.3, 40);
  setTimeout(pintarProyectos, 0);
}

function cerrarDespliegue() {
  const D = E.despliegue;
  if (!D || D.cerrando) return;
  D.cerrando = true;
  D.tc = performance.now();
  D.fc = D.f;
  setTimeout(pintarProyectos, 0);
}

/** Avanza la animación de abrir/cerrar y deja en cada nodo su posición dibujada (_r3). */
function moverDespliegue() {
  for (const n of E.nodos) n._r3 = null;
  const D = E.despliegue;
  if (!D) return;
  const ahora = performance.now();
  if (D.cerrando) {
    D.f = Math.min(D.fc, 1.4) * (1 - (ahora - D.tc) / 650);
    if (D.f <= 0) { E.despliegue = null; return; }
  } else D.f = (ahora - D.t0) / 950;
  D.k = suave(clamp01(D.f));
  for (const [id, o] of D.objetivos) {
    const n = E.porId.get(id);
    if (!n) continue;
    const local = clamp01(D.f * 1.5 - (o.anillo - 1) * 0.22 - o.i * 0.008);
    const e = o.anillo === 0 ? 1 : D.cerrando ? suave(local) : rebote(local);
    n._r3 = mezclar([n.x, n.y, n.z], o.p, e);
  }
}

/** Arco de la guía de un anillo (en el plano de la constelación). */
function arcoGuia(D, r, a0, a1, col, alfa, pasos = 64) {
  let prev = null;
  for (let i = 0; i <= pasos; i++) {
    const a = a0 + ((a1 - a0) * i) / pasos;
    const q = suma(suma(D.C, D.d, Math.cos(a) * r), D.u, Math.sin(a) * r);
    if (prev) R.linea(prev, q, col, alfa);
    prev = q;
  }
}


function dibujar(dt) {
  if (!R.ok) return;
  R.empezar();
  const t = E.tiempo;
  const ahora = performance.now();
  const D = E.despliegue;
  const hayFoco = !!(E.resalte || E.sel || D);
  const vivo = E.claude.nivel;
  const hb = vivo > 0.02 ? latido(t) : 0;

  for (const n of E.nodos) {
    if (!visible(n)) { n._p = null; continue; }
    const q = pos(n);
    const p = R.proyectar(q[0], q[1], q[2]);
    n._p = p;
    n._r = Math.max(3, tamNodo(n) * 0.3 * p.px);
  }
  NUCLEO._p = R.proyectar(NUCLEO.x, NUCLEO.y, NUCLEO.z);
  NUCLEO._r = Math.max(6, 70 * 0.3 * NUCLEO._p.px);

  // Aristas.
  for (const a of E.aristas) {
    if (!E.capas[a.clase]) continue;
    const na = E.porId.get(a.a), nb = E.porId.get(a.b);
    if (!na || !nb || !visible(na) || !visible(nb)) continue;
    const delSel = E.sel && (na === E.sel || nb === E.sel);
    let alfa = { enlace: 0.13, pertenece: 0.08, habla: 0.14, aprendido: 0.35 + Math.min(a.peso, 3) * 0.15, parecida: 0.06 + a.peso * 0.18 }[a.clase];
    if (D) {
      const dentro = D.objetivos.has(na.id) && D.objetivos.has(nb.id);
      alfa = delSel ? 0.9 : dentro ? 0.18 + 0.4 * D.k : alfa * (1 - D.k * 0.92);
    } else if (hayFoco) alfa = delSel || (E.resalte && E.resalte.has(na.id) && E.resalte.has(nb.id)) ? 0.9 : alfa * 0.2;
    const col = R.color(a.clase === 'pertenece' ? colorProyecto(nb.proyecto || na.proyecto || '') : COLOR_ARISTA[a.clase]);
    if (a.clase === 'habla') lineaRayada(pos(na), pos(nb), col, alfa, 9);
    else R.linea(pos(na), pos(nb), col, alfa);
  }

  // El núcleo y sus raíces: hilos finos a cada proyecto y a cada índice (quietos: lo que viaja son los eventos reales).
  const holo = R.color('#7fe9ff');
  const atenuarRaices = D ? 1 - D.k * 0.9 : 1;
  let raiz = 0;
  for (const n of E.nodos) {
    if (!n._p || !(n.clase === 'proyecto' || n.tipo === 'indice')) continue;
    raiz++;
    const q = pos(n);
    const base = (0.035 + vivo * 0.09) * atenuarRaices * (hayFoco && !D ? 0.5 : 1);
    R.linea(PNUCLEO, q, holo, base * 2.2, base * 0.4);
  }


  // Caminos de las charlas en vivo (se apagan en 40 s).
  for (const c of E.caminos) {
    const na = E.porId.get(c.a), nb = E.porId.get(c.b);
    if (!na || !nb) continue;
    const edad = (ahora - c.t0) / 1000;
    R.linea(pos(na), pos(nb), R.color(c.color), Math.max(0, 1.2 - edad / 35));
  }

  // Rayos de la búsqueda: salen de la consulta (un foco sobre el cerebro) hacia cada resultado.
  const origen = [0, FORMA.BY * 1.6, 0];
  if (E.resalte && E.resalte.size) {
    R.sprite(origen, HOLO, 1.6, 90, 4);
    R.sprite(origen, HOLO, 1.2, 26, 5);
    for (const [id, r] of E.resalte) {
      const n = E.porId.get(id);
      if (!n || !visible(n)) continue;
      R.linea(origen, pos(n), R.color(r.color), 0, r.orden < 4 ? 1.6 : 0.7);
    }
  }

  // Rayos del núcleo: lo que la memoria le pasó a Claude (o lo que tocó) sale del centro hacia su nota.
  E.rayos = E.rayos.filter((r) => ahora - r.t0 < 3200);
  for (const r of E.rayos) {
    const n = E.porId.get(r.id);
    if (!n || ahora < r.t0) continue;
    const f = (ahora - r.t0) / 3200;
    const viaje = clamp01(f / 0.18);
    const col = R.color(r.color);
    const punta = mezclar(PNUCLEO, pos(n), suave(viaje));
    R.linea(PNUCLEO, punta, col, 0.15 * (1 - f), 1.4 * (1 - f));
    if (viaje < 1) R.sprite(punta, col, 1.8, 40, 5);
    else {
      const g = (f - 0.18) / 0.82;
      R.sprite(pos(n), col, (1 - g) * 1.8, tamNodo(n) * (1.4 + g * 3), 3);
    }
  }

  // Herramientas: un destello corto que sale del núcleo; el núcleo MCP, un anillo que se abre.
  E.destellos = E.destellos.filter((x) => ahora - x.t0 < 900);
  for (const x of E.destellos) {
    const f = (ahora - x.t0) / 900;
    const col = R.color(x.color);
    if (x.anillo) {
      R.sprite(PNUCLEO, col, (1 - f) * 2, 120 + f * 900, 3);
      continue;
    }
    const cab = suma(PNUCLEO, x.dir, 60 + suave(f) * 520);
    const cola = suma(PNUCLEO, x.dir, 60 + suave(Math.max(0, f - 0.25)) * 520);
    R.linea(cola, cab, col, 0, 1.3 * (1 - f));
    R.sprite(cab, col, 1.4 * (1 - f), 26, 5);
  }

  // Cerebelo: cada skill es un nodo quieto sobre su superficie. Solo cuando una se usa de verdad,
  // se enciende y su señal sube al núcleo (la regla: toda skill pasa primero por la memoria).
  const ambar = R.color('#ffb35c');
  for (const n of E.skills) {
    n._p = R.proyectar(n._q[0], n._q[1], n._q[2]);
    n._r = Math.max(3, 16 * 0.3 * n._p.px);
    const marcado = n === E.sobre || n === E.selSkill;
    R.sprite(n._q, ambar, hayFoco && !marcado ? 0.15 : marcado ? 1.3 : 0.7, marcado ? 26 : 18, 0);
    if (marcado) R.sprite(n._q, ambar, 1.0, 60, 4);
  }
  E.usosSkill = E.usosSkill.filter((u) => ahora - u.t0 < 2600);
  for (const u of E.usosSkill) {
    const f = (ahora - u.t0) / 2600;
    const viaje = clamp01(f / 0.4);
    const col = R.color(COLOR_ACT.skill);
    R.sprite(u.n._q, col, 2 * (1 - f), 30 + f * 120, 3);
    R.sprite(u.n._q, BLANCO, 1.4 * (1 - f), 22, 0);
    const punta = mezclar(u.n._q, PNUCLEO, suave(viaje));
    R.linea(u.n._q, punta, col, 0.2 * (1 - f), 1.4 * (1 - f));
    if (viaje < 1) R.sprite(punta, col, 1.8, 38, 5);
    else if (f < 0.6) R.sprite(PNUCLEO, col, (0.6 - f) * 6, 170, 3);
  }

  // El núcleo: corazón de luz, con anillos que giran y un latido cuando Claude trabaja.
  {
    const colN = R.color(vivo > 0.05 ? COLOR_ACT[E.claude.estado] || '#7fe9ff' : '#7fe9ff');
    const apagado = D ? 1 - D.k * 0.7 : 1;
    const tam = 46 * (1 + vivo * (0.35 + 0.45 * hb));
    R.sprite(PNUCLEO, BLANCO, (0.9 + vivo * 0.8) * apagado, tam, 0);
    R.sprite(PNUCLEO, colN, (0.6 + vivo * 0.9 + hb * vivo * 0.8) * apagado, tam * 2.2, 0);
    R.sprite(PNUCLEO, colN, (0.5 + vivo * 0.6) * apagado, 120 + Math.sin(t * 1.3) * 6, 3);
    R.sprite(PNUCLEO, HOLO, (0.35 + vivo * 0.9) * apagado, 175, 4);
    if (vivo > 0.05) R.sprite(PNUCLEO, colN, hb * vivo * 1.2 * apagado, 150 + hb * 120, 3);
    if (E.sel === NUCLEO) R.sprite(PNUCLEO, BLANCO, 1.6, 230, 4);
    else if (E.sobre === NUCLEO) R.sprite(PNUCLEO, HOLO, 1.0, 220, 4);
  }

  // La constelación del proyecto abierto: anillos guía y la energía que sale del centro.
  if (D) {
    const anillo = clamp01(D.f * 1.2);
    for (const sct of D.sectores) {
      const col = R.color(COLOR_GRUPO[sct.grupo]);
      const a1 = sct.a0 - 0.06 + (sct.a1 - sct.a0 + 0.12) * anillo;
      arcoGuia(D, sct.r, sct.a0 - 0.06, a1, col, 0.35 * D.k);
      arcoGuia(D, sct.r + 34, sct.a0, sct.a0 + (sct.a1 - sct.a0) * anillo, col, 0.1 * D.k, 32);
    }
    const colP = R.color(colorProyecto(D.p.proyecto || D.p.id));
    arcoGuia(D, 70, 0, Math.PI * 2 * anillo, colP, 0.5 * D.k, 40);
  }

  // Nodos.
  for (const n of E.nodos) {
    if (!n._p || n._p.w <= 1) continue;
    const apagado = hayFoco && atenuado(n) && !(E.sel && (n === E.sel || vecinoDeSel(n)));
    const col = R.color(colorNodo(n));
    const tam = tamNodo(n) * (D && n === D.p ? 1 + 0.4 * D.k : 1);
    const forma = n.clase === 'proyecto' ? 1 : n.clase === 'archivo' ? 2 : 0;
    const brillo = apagado ? (D ? 0.1 * (1 - D.k) + 0.03 : 0.1) : n.clase === 'proyecto' ? 1.15 : 1.05;
    R.sprite(pos(n), col, brillo, tam, forma);
    if (n.tipo === 'indice') R.sprite(pos(n), col, apagado ? 0.1 : 0.8, tam * 1.25, 3);
    const res = E.resalte && E.resalte.get(n.id);
    if (res) R.sprite(pos(n), R.color(res.color), 1.5, tam * (1.45 + Math.sin(t * 4) * 0.08), 3);
    if (n === E.sel) R.sprite(pos(n), BLANCO, D && n === D.p ? 0.9 : 1.6, D && n === D.p ? tamNodo(n) * 1.15 : Math.max(tam * 2.1, 70), 4);
    else if (n === E.sobre) R.sprite(pos(n), HOLO, 1.0, Math.max(tam * 1.9, 60), 4);
  }

  // Pulsos de lo tocado en vivo.
  E.pulsos = E.pulsos.filter((p) => ahora - p.t0 < 2200);
  for (const p of E.pulsos) {
    const n = E.porId.get(p.id);
    if (!n) continue;
    const f = (ahora - p.t0) / 2200;
    R.sprite(pos(n), R.color(p.color), (1 - f) * 2.2, tamNodo(n) * (1.2 + f * 5), 3);
    R.sprite(pos(n), R.color(p.color), (1 - f) * 1.5, tamNodo(n) * 1.3, 5);
  }
  // Chispas: el salto de un archivo a otro dentro de la misma charla (y las sinapsis).
  E.chispas = E.chispas.filter((c) => ahora - c.t0 < (c.dur || 900));
  for (const c of E.chispas) {
    const na = E.porId.get(c.a), nb = E.porId.get(c.b);
    if (!na || !nb || !visible(na) || !visible(nb)) continue;
    if (D && !(D.objetivos.has(na.id) && D.objetivos.has(nb.id)) && c.suave) continue;
    const f = (ahora - c.t0) / (c.dur || 900);
    const e = f * f * (3 - 2 * f);
    const col = R.color(c.color);
    const cabeza = mezclar(pos(na), pos(nb), e);
    const cola = mezclar(pos(na), pos(nb), Math.max(0, e - 0.18));
    const k = c.suave ? Math.sin(f * Math.PI) * (0.6 + vivo * 0.5) : 1.6;
    R.linea(cola, cabeza, col, 0, k);
    R.sprite(cabeza, col, k, c.suave ? 22 : 42, 5);
  }

  // Ondas del núcleo para el shader de la corteza.
  E.ondas = E.ondas.filter((o) => (ahora - o.t0) / 1000 * 620 * o.vel < 1500);
  const ondas = E.ondas.map((o) => {
    const radio = ((ahora - o.t0) / 1000) * 620 * o.vel;
    return { radio, fuerza: o.fuerza * (1 - radio / 1500), ancho: o.ancho, color: R.color(o.color) };
  });
  const respira = 1 + vivo * (0.28 + 0.22 * Math.sin(t * 2.2) + 0.25 * hb);
  R.dibujar(t, {
    cortezaK: D ? 1 - D.k * 0.78 : respira,
    mesaK: 1 + vivo * 0.6,
    fase: E.fase,
    nucleo: PNUCLEO,
    ondas,
  });
  dibujarSuperpuesto();
}

// ---------- capa 2D encima: etiquetas con línea guía y marco del HUD ----------
const FUENTE_HUD = '600 10.5px "JetBrains Mono", "Cascadia Code", Consolas, ui-monospace, monospace';
const FUENTE_HUD_CHICA = '500 9.5px "JetBrains Mono", "Cascadia Code", Consolas, ui-monospace, monospace';

function dibujarSuperpuesto() {
  const w = anchoCss, h = altoCss;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, lienzo.width, lienzo.height);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const D = E.despliegue;
  const hayFoco = !!(E.resalte || E.sel || D);

  // Marco: esquinas, rótulos y telemetría.
  ctx.strokeStyle = 'rgba(80, 220, 255, 0.45)';
  ctx.lineWidth = 1;
  const m = 14, l = 26;
  for (const [x, y, sx, sy] of [[m, m, 1, 1], [w - m, m, -1, 1], [m, h - m, 1, -1], [w - m, h - m, -1, -1]]) {
    ctx.beginPath(); ctx.moveTo(x + sx * l, y); ctx.lineTo(x, y); ctx.lineTo(x, y + sy * l); ctx.stroke();
  }
  ctx.font = FUENTE_HUD_CHICA;
  ctx.textBaseline = 'top';
  ctx.fillStyle = 'rgba(120, 230, 255, 0.75)';
  const notas = E.nodos.filter((n) => n.clase === 'nota').length;
  const proyectos = E.nodos.filter((n) => n.clase === 'proyecto').length;
  const telemetria = `NOTAS ${String(notas).padStart(3, '0')}  PROYECTOS ${String(proyectos).padStart(3, '0')}  ENLACES ${String(E.aristas.length).padStart(3, '0')}  ${E.alfa > 0.05 ? 'SIM · ACOMODANDO' : 'SIM · ESTABLE'}`;
  const grados = (r) => String(Math.round((((r * 180) / Math.PI) % 360 + 360) % 360)).padStart(3, '0');
  if (L.visible) {
    // Con los paneles a los lados, la telemetría va centrada arriba y abajo, entre ellos.
    ctx.textAlign = 'center';
    ctx.fillText('BRAINHUD // MAPA NEURAL', w / 2, m + 8);
    ctx.fillStyle = 'rgba(120, 230, 255, 0.45)';
    ctx.fillText(telemetria, w / 2, m + 22);
    if (R.ok) {
      ctx.textBaseline = 'bottom';
      ctx.fillText(`AZ ${grados(R.cam.yaw)}°  EL ${grados(R.cam.pitch)}°  DIST ${Math.round(R.cam.dist)}   ·   ARRASTRA: ORBITAR · RUEDA: ZOOM · F: ENCUADRAR`, w / 2, h - m - 6);
    }
    ctx.textAlign = 'left';
  } else {
    ctx.fillText('BRAINHUD // MAPA NEURAL', m + 10, m + 8);
    ctx.fillStyle = 'rgba(120, 230, 255, 0.45)';
    ctx.fillText(telemetria, m + 10, m + 22);
    if (R.ok) {
      ctx.textBaseline = 'bottom';
      ctx.fillText(`AZ ${grados(R.cam.yaw)}°  EL ${grados(R.cam.pitch)}°  DIST ${Math.round(R.cam.dist)}`, m + 10, h - m - 6);
      ctx.textAlign = 'right';
      ctx.fillText('ARRASTRA: ORBITAR · DER/SHIFT: MOVER · RUEDA: ZOOM · F: ENCUADRAR', w - m - 10, h - m - 6);
      ctx.textAlign = 'left';
    }
    dibujarClaude(w, h, m);
  }
  if (!R.ok) return;

  // Rótulos de los hemisferios, anclados al cerebro.
  ctx.textBaseline = 'alphabetic';
  for (const s of [-1, 1]) {
    const c = FORMA.centroHemi(s);
    const p = R.proyectar(c[0] * 1.05, FORMA.BY * 1.12, 0);
    if (p.w <= 1) continue;
    ctx.font = '600 11px "JetBrains Mono", Consolas, monospace';
    const txt = s < 0 ? 'MEMORIA' : 'CÓDIGO';
    const tw = ctx.measureText(txt).width;
    ctx.globalAlpha = D ? 0.8 * (1 - D.k) : hayFoco ? 0.35 : 0.8;
    ctx.fillStyle = s < 0 ? '#9fb0ff' : '#6fe7ff';
    ctx.fillText(txt, p.x - tw / 2, p.y);
    ctx.strokeStyle = ctx.fillStyle;
    ctx.beginPath(); ctx.moveTo(p.x - tw / 2 - 8, p.y + 5); ctx.lineTo(p.x + tw / 2 + 8, p.y + 5); ctx.stroke();
    ctx.globalAlpha = 1;
  }

  // Etiquetas: primero las importantes; las que chocan con otra ya puesta no se dibujan.
  const candidatos = [];
  for (const n of E.nodos) {
    if (!n._p || n._p.w <= 1) continue;
    if (n._p.x < -50 || n._p.y < -50 || n._p.x > w + 50 || n._p.y > h + 50) continue;
    const res = E.resalte && E.resalte.get(n.id);
    let prioridad = -1;
    const o = D && D.objetivos.get(n.id);
    if (n === E.sel) prioridad = 1000;
    else if (n === E.sobre) prioridad = 900;
    else if (o) prioridad = o.anillo === 0 ? 950 : o.anillo === 1 ? 650 + n.peso : 520 + n.peso;
    else if (D) prioridad = -1;
    else if (res) prioridad = 800 - res.orden;
    else if (E.sel && vecinoDeSel(n)) prioridad = 500;
    else if (!hayFoco && n.clase === 'proyecto') prioridad = 300 + n.peso;
    else if (!hayFoco && n.tipo === 'indice') prioridad = 280;
    else if (!hayFoco && n.clase === 'nota' && n._p.px > 0.75) prioridad = 100 + n.peso;
    else if (!hayFoco && n._p.px > 1.3) prioridad = 50;
    if (prioridad >= 0) candidatos.push([prioridad, n]);
  }
  candidatos.sort((a, b) => b[0] - a[0]);
  const puestas = [];
  ctx.font = FUENTE_HUD;
  ctx.textBaseline = 'alphabetic';
  let cuenta = 0;
  for (const [prioridad, n] of candidatos) {
    if (cuenta >= (D ? 95 : 45)) break;
    const { x, y } = n._p;
    const r = n._r;
    const texto = n.clase === 'proyecto' ? recortar(n.etiqueta, 28).toUpperCase() : recortar(n.etiqueta, 32);
    const tw = ctx.measureText(texto).width;
    const ex = x + r + 12, ey = y - r - 12;
    const caja = [ex - 2, ey - 14, tw + 10, 18];
    const forzada = prioridad >= 800;
    if (!forzada && puestas.some((b) => caja[0] < b[0] + b[2] && caja[0] + caja[2] > b[0] && caja[1] < b[1] + b[3] && caja[1] + caja[3] > b[1])) continue;
    puestas.push(caja);
    cuenta++;
    const atenuada = hayFoco && prioridad < 500;
    const og = D && D.objetivos.get(n.id);
    const color = n.clase === 'proyecto' ? colorNodo(n) : n === E.sel ? '#ffffff' : og && og.grupo !== 'centro' ? COLOR_GRUPO[og.grupo] : '#bfefff';
    ctx.globalAlpha = (atenuada ? 0.3 : 0.95) * (og && og.anillo > 0 ? clamp01(D.k * 1.3 - 0.2) : 1);
    ctx.strokeStyle = color;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(x + r * 0.75, y - r * 0.75);
    ctx.lineTo(ex, ey);
    ctx.lineTo(ex + tw + 6, ey);
    ctx.stroke();
    ctx.fillStyle = 'rgba(3, 10, 20, 0.6)';
    ctx.fillRect(ex, ey - 13, tw + 6, 12);
    ctx.fillStyle = color;
    ctx.fillText(texto, ex + 3, ey - 3);
  }
  ctx.globalAlpha = 1;
  dibujarRotulosNucleo(hayFoco);
  if (D) dibujarRotulosConstelacion(D);
  dibujarCables();
}

/** Rótulo del núcleo y de las skills que entran en él. */
function dibujarRotulosNucleo(hayFoco) {
  const p = NUCLEO._p;
  if (!p || p.w <= 1) return;
  const C = E.claude;
  const D = E.despliegue;
  ctx.globalAlpha = D ? 0.35 * (1 - D.k) + 0.15 : hayFoco && E.sel !== NUCLEO ? 0.45 : 0.95;
  const col = C.nivel > 0.05 ? COLOR_ACT[C.estado] || '#7fe9ff' : '#7fe9ff';
  const x = p.x, y = p.y, r = Math.max(14, NUCLEO._r);
  ctx.strokeStyle = col;
  ctx.fillStyle = col;
  ctx.lineWidth = 1;
  ctx.beginPath(); ctx.moveTo(x - r * 0.7, y + r * 0.7); ctx.lineTo(x - r - 26, y + r + 26); ctx.lineTo(x - r - 130, y + r + 26); ctx.stroke();
  ctx.font = '600 11px "JetBrains Mono", Consolas, monospace';
  ctx.textBaseline = 'alphabetic';
  ctx.fillText('NÚCLEO', x - r - 128, y + r + 21);
  ctx.font = FUENTE_HUD_CHICA;
  ctx.globalAlpha *= 0.75;
  ctx.fillText(C.nivel > 0.05 ? NOMBRE_ACT[C.estado] || 'ACTIVO' : 'MEMORIA · CÓDIGO · SKILLS', x - r - 128, y + r + 38);
  ctx.globalAlpha = 1;
  for (const u of E.usosSkill) {
    const q = u.n._p;
    if (!q || q.w <= 1) continue;
    const f = (performance.now() - u.t0) / 2600;
    ctx.globalAlpha = Math.min(1, (1 - f) * 2);
    ctx.fillStyle = COLOR_ACT.skill;
    ctx.font = FUENTE_HUD;
    ctx.fillText('SKILL · ' + recortar(u.n.etiqueta, 26) + ' → NÚCLEO', q.x + 12, q.y + 4);
  }
  // Rótulo del cerebelo.
  const cc = FORMA.CEREBELO.lobulos.find((l) => l.vermis).c;
  const pc = R.proyectar(cc[0], cc[1] - FORMA.BY * 0.34, cc[2] + FORMA.BZ * 0.3);
  if (pc.w > 1) {
    ctx.globalAlpha = E.despliegue ? 0.25 : 0.75;
    ctx.font = '600 11px "JetBrains Mono", Consolas, monospace';
    ctx.fillStyle = '#ffb35c';
    const txt = `CEREBELO · ${E.skills.length} SKILLS`;
    const tw = ctx.measureText(txt).width;
    ctx.fillText(txt, pc.x - tw / 2, pc.y);
    ctx.strokeStyle = '#ffb35c';
    ctx.beginPath(); ctx.moveTo(pc.x - tw / 2 - 8, pc.y + 5); ctx.lineTo(pc.x + tw / 2 + 8, pc.y + 5); ctx.stroke();
  }
  ctx.globalAlpha = 1;
}

/** Nombre y cuenta de cada grupo de la constelación, sobre su arco. */
function dibujarRotulosConstelacion(D) {
  ctx.font = '600 10.5px "JetBrains Mono", Consolas, monospace';
  ctx.textBaseline = 'middle';
  for (const sct of D.sectores) {
    const a = (sct.a0 + sct.a1) / 2;
    const r = sct.r + (sct.n > 16 ? 96 : 64);
    const q3 = suma(suma(D.C, D.d, Math.cos(a) * r), D.u, Math.sin(a) * r);
    const q = R.proyectar(q3[0], q3[1], q3[2]);
    if (q.w <= 1) continue;
    const txt = `${NOMBRE_GRUPO[sct.grupo]} · ${sct.n}`;
    const tw = ctx.measureText(txt).width;
    ctx.globalAlpha = clamp01(D.k * 1.4 - 0.3);
    ctx.fillStyle = 'rgba(3, 10, 20, 0.7)';
    ctx.fillRect(q.x - tw / 2 - 8, q.y - 10, tw + 16, 20);
    ctx.strokeStyle = COLOR_GRUPO[sct.grupo];
    ctx.strokeRect(q.x - tw / 2 - 8 + 0.5, q.y - 9.5, tw + 15, 19);
    ctx.fillStyle = COLOR_GRUPO[sct.grupo];
    ctx.fillText(txt, q.x - tw / 2, q.y + 0.5);
  }
  if (!D.sectores.length) {
    const q = R.proyectar(D.C[0], D.C[1], D.C[2]);
    ctx.globalAlpha = D.k;
    ctx.fillStyle = '#9fb0c8';
    ctx.font = FUENTE_HUD;
    ctx.fillText('Sin conexiones todavía: ninguna nota lo nombra y Claude no tocó sus archivos.', q.x - 220, q.y + 70);
  }
  ctx.globalAlpha = 1;
  ctx.textBaseline = 'alphabetic';
}

/** Arriba al centro: qué hace Claude; a la derecha, su electro; abajo, lo último que hizo. */
function dibujarClaude(w, h, m) {
  const C = E.claude;
  const activo = C.nivel > 0.05;
  const col = activo ? COLOR_ACT[C.estado] || '#7fe9ff' : 'rgba(120, 230, 255, 0.5)';
  ctx.font = '600 11px "JetBrains Mono", Consolas, monospace';
  ctx.textBaseline = 'top';
  const puntos = activo ? '.'.repeat(1 + (Math.floor(E.tiempo * 3) % 3)) : '';
  const titulo = `CLAUDE · ${NOMBRE_ACT[C.estado] || 'ACTIVO'}${puntos}`;
  const extra = activo ? (C.estado === 'herramienta' ? C.herramienta : C.detalle) : '';
  const sub = extra ? `«${recortar(extra, 70)}»` : activo ? '' : 'esperando un pedido';
  ctx.font = '600 11px "JetBrains Mono", Consolas, monospace';
  const tw = Math.max(ctx.measureText(titulo + '...').width, (ctx.font = FUENTE_HUD_CHICA, ctx.measureText(sub).width));
  const bx = w / 2 - tw / 2 - 16, by = m + 6, bw = tw + 32, bh = sub ? 38 : 24;
  ctx.fillStyle = 'rgba(3, 10, 20, 0.55)';
  ctx.fillRect(bx, by, bw, bh);
  ctx.strokeStyle = col;
  ctx.globalAlpha = activo ? 0.5 + 0.5 * C.nivel : 0.5;
  ctx.strokeRect(bx + 0.5, by + 0.5, bw - 1, bh - 1);
  ctx.globalAlpha = 1;
  // Punto que late.
  const hb = activo ? latido(E.tiempo) : 0;
  ctx.fillStyle = col;
  ctx.beginPath(); ctx.arc(bx + 11, by + 12, 3 + hb * 2 * C.nivel, 0, Math.PI * 2); ctx.fill();
  ctx.font = '600 11px "JetBrains Mono", Consolas, monospace';
  ctx.fillText(titulo, bx + 20, by + 6);
  if (sub) {
    ctx.font = FUENTE_HUD_CHICA;
    ctx.fillStyle = 'rgba(190, 235, 255, 0.7)';
    ctx.fillText(sub, bx + 20, by + 22);
  }

  // Electro: la historia del nivel, con el latido encima.
  const ew = 170, eh = 34, ex = w - m - 10 - ew, ey = m + 8;
  ctx.strokeStyle = 'rgba(80, 220, 255, 0.25)';
  ctx.strokeRect(ex + 0.5, ey + 0.5, ew, eh);
  ctx.beginPath();
  const T = E.traza;
  for (let i = 0; i < T.length; i++) {
    const xx = ex + (i / (T.length - 1)) * ew;
    const yy = ey + eh - 3 - T[(E.trazaI + i) % T.length] * (eh - 6);
    if (i) ctx.lineTo(xx, yy); else ctx.moveTo(xx, yy);
  }
  ctx.strokeStyle = col;
  ctx.globalAlpha = 0.9;
  ctx.stroke();
  ctx.globalAlpha = 0.55;
  ctx.fillStyle = 'rgba(120, 230, 255, 0.8)';
  ctx.font = FUENTE_HUD_CHICA;
  ctx.textAlign = 'right';
  ctx.fillText(`ACTIVIDAD ${String(Math.round(C.nivel * 100)).padStart(3, '0')}%`, ex + ew, ey + eh + 4);
  ctx.textAlign = 'left';
  ctx.globalAlpha = 1;

  // Registro: las últimas 5 cosas que hizo Claude.
  ctx.textBaseline = 'bottom';
  ctx.font = FUENTE_HUD_CHICA;
  const ultimos = E.eventos.slice(-5);
  const ahora = Date.now() / 1000;
  ultimos.forEach((ev, i) => {
    const edad = ahora - ev.cuando;
    const yy = h - m - 24 - (ultimos.length - 1 - i) * 14;
    ctx.globalAlpha = clamp01(1 - edad / 120) * 0.85;
    if (ctx.globalAlpha <= 0) return;
    const hora = new Date(ev.cuando * 1000).toLocaleTimeString('es', { hour12: false });
    ctx.fillStyle = COLOR_ACT[ev.tipo] || '#aaa';
    const nombre = ev.tipo === 'herramienta' ? ev.detalle : (NOMBRE_ACT[ev.tipo] || ev.tipo) + (ev.detalle && ev.tipo !== 'pensar' ? ' · ' + ev.detalle : '');
    ctx.fillText(`${hora}  ${recortar(nombre, 46).toUpperCase()}${ev.rutas && ev.rutas.length ? `  → ${ev.rutas.length} NOTAS` : ''}`, m + 10, yy);
  });
  ctx.globalAlpha = 1;
}

// ---------- interacción con el lienzo ----------
function nodoEn(px, py) {
  let mejor = null, md = Infinity;
  for (const n of [NUCLEO, ...E.nodos, ...E.skills]) {
    if (!n._p || n._p.w <= 1) continue;
    const r = Math.max(8, n._r + 4);
    const d = (n._p.x - px) ** 2 + (n._p.y - py) ** 2;
    // A igual distancia en pantalla gana el que está más cerca de la cámara.
    const puntaje = d + n._p.w * 0.002;
    if (d < r * r && puntaje < md) { mejor = n; md = puntaje; }
  }
  return mejor;
}

let puntero = null;
lienzo.addEventListener('contextmenu', (ev) => ev.preventDefault());
lienzo.addEventListener('pointerdown', (ev) => {
  const n = nodoEn(ev.offsetX, ev.offsetY);
  const mover = ev.button === 1 || ev.button === 2 || ev.shiftKey;
  // El núcleo y lo que está en la constelación abierta no se arrastran: arrastrar ahí orbita.
  const quieto = n && (n === NUCLEO || (E.despliegue && E.despliegue.objetivos.has(n.id)));
  const modo = n && !quieto && ev.button === 0 && !ev.shiftKey ? 'nodo' : mover ? 'mover' : 'orbitar';
  puntero = { x: ev.offsetX, y: ev.offsetY, lx: ev.offsetX, ly: ev.offsetY, nodo: modo === 'nodo' ? n : null, n0: n, modo, movido: false };
  if (modo === 'nodo') { E.arrastre = n; E.alfa = Math.max(E.alfa, 0.2); }
  CAM.vel = { yaw: 0, pitch: 0 };
  CAM.ultimoUso = performance.now();
  lienzo.setPointerCapture(ev.pointerId);
  lienzo.classList.add('arrastrando');
});
lienzo.addEventListener('pointermove', (ev) => {
  if (puntero) {
    const dx = ev.offsetX - puntero.lx, dy = ev.offsetY - puntero.ly;
    puntero.lx = ev.offsetX; puntero.ly = ev.offsetY;
    if (Math.abs(ev.offsetX - puntero.x) + Math.abs(ev.offsetY - puntero.y) > 3) puntero.movido = true;
    CAM.ultimoUso = performance.now();
    if (!R.ok) return;
    if (puntero.modo === 'nodo' && puntero.movido) {
      // El nodo se mueve en el plano de la pantalla, a su misma profundidad.
      const n = puntero.nodo;
      const f = (n._p ? n._p.w : R.cam.dist) / R.escalaProy;
      const d = R.der, a = R.arr;
      n.x += (d[0] * dx - a[0] * dy) * f;
      n.y += (d[1] * dx - a[1] * dy) * f;
      n.z += (d[2] * dx - a[2] * dy) * f;
      E.alfa = Math.max(E.alfa, 0.15);
    } else if (puntero.modo === 'orbitar') {
      CAM.vel = { yaw: -dx * 0.006, pitch: dy * 0.005 };
      R.cam.yaw += CAM.vel.yaw;
      R.cam.pitch = clamp(R.cam.pitch + CAM.vel.pitch, -0.3, 1.3);
    } else if (puntero.modo === 'mover') {
      CAM.meta = null;
      const f = R.cam.dist / R.escalaProy;
      const d = R.der, a = R.arr;
      for (let i = 0; i < 3; i++) R.cam.obj[i] += (-d[i] * dx + a[i] * dy) * f;
    }
    return;
  }
  const n = nodoEn(ev.offsetX, ev.offsetY);
  E.sobre = n;
  lienzo.classList.toggle('sobre-nodo', !!n);
  mostrarInfo(n, ev.offsetX, ev.offsetY);
});
lienzo.addEventListener('pointerup', (ev) => {
  lienzo.classList.remove('arrastrando');
  if (!puntero) return;
  const p = puntero;
  puntero = null;
  E.arrastre = null;
  if (p.modo === 'nodo' && p.movido) { p.nodo.fijo = true; return; }
  if (!p.movido && ev.button === 0) {
    if (p.n0) seleccionar(p.n0);
    else { E.sel = null; cerrarPanel(); }
  }
});
lienzo.addEventListener('dblclick', (ev) => {
  const n = nodoEn(ev.offsetX, ev.offsetY);
  if (n && n !== NUCLEO) { n.fijo = false; centrarEn(n); }
  else if (n === NUCLEO) CAM.meta = { obj: PNUCLEO.slice(), dist: 1400 };
  E.alfa = Math.max(E.alfa, 0.3);
});
lienzo.addEventListener('pointerleave', () => { E.sobre = null; mostrarInfo(null); });
lienzo.addEventListener('wheel', (ev) => {
  ev.preventDefault();
  if (!R.ok) return;
  CAM.ultimoUso = performance.now();
  const f = Math.exp(ev.deltaY * 0.0012);
  if (CAM.meta) CAM.meta.dist = clamp(CAM.meta.dist * f, 350, 9000);
  else R.cam.dist = clamp(R.cam.dist * f, 350, 9000);
}, { passive: false });

function cssVar(n) {
  return getComputedStyle(document.documentElement).getPropertyValue(n).trim();
}

function mostrarInfo(n, x, y) {
  const info = $('#info');
  if (!n) { info.hidden = true; return; }
  if (n === NUCLEO) {
    const C = E.claude;
    info.innerHTML = `<b>Núcleo</b><small>${esc(C.nivel > 0.05 ? 'Claude · ' + (NOMBRE_ACT[C.estado] || '').toLowerCase() : 'Claude en reposo')}</small><div>${esc('Todo el conocimiento pasa por aquí: antes de cualquier skill, Claude consulta la memoria. Clic para ver la regla y la actividad.')}</div>`;
    info.hidden = false;
    const caja = $('#centro').getBoundingClientRect();
    info.style.left = Math.min(x + 16, caja.width - 350) + 'px';
    info.style.top = Math.min(y + 12, caja.height - 160) + 'px';
    return;
  }
  const que = n.clase === 'skill' ? `Skill · ${n.origen} · cerebelo` : n.clase === 'nota' ? NOMBRE_NOTA[n.tipo] || 'Nota' : n.clase === 'proyecto' ? `Proyecto · ${n.tipo || 'sin marcadores'}` : `Archivo · ${n.proyecto}`;
  info.innerHTML = `<b>${esc(n.etiqueta)}</b><small>${esc(que)}</small>${n.detalle && n.clase !== 'archivo' ? `<div>${esc(recortar(n.detalle, 220))}</div>` : ''}`;
  if (n.clase === 'skill') E.sobre = n;
  info.hidden = false;
  const caja = $('#centro').getBoundingClientRect();
  info.style.left = Math.min(x + 16, caja.width - 350) + 'px';
  info.style.top = Math.min(y + 12, caja.height - 160) + 'px';
}

// ---------- panel de detalle ----------
const panel = $('#panel');
function abrirPanel() { panel.classList.add('abierto'); panel.setAttribute('aria-hidden', 'false'); setTimeout(medir, 220); }
function cerrarPanel() { cerrarDespliegue(); panel.classList.remove('abierto'); panel.setAttribute('aria-hidden', 'true'); setTimeout(medir, 220); }
$('#cerrar-panel').addEventListener('click', () => { E.sel = null; cerrarPanel(); });

function seleccionar(n, opciones = {}) {
  if (n && n.clase === 'skill') { verSkill(n); return; }
  E.selSkill = null;
  E.sel = n;
  if (!n) return cerrarPanel();
  // Elegir un proyecto lo abre: su constelación se despliega alrededor. Elegir algo de afuera la cierra.
  if (n.clase === 'proyecto') abrirDespliegue(n);
  else if (E.despliegue && !E.despliegue.objetivos.has(n.id)) cerrarDespliegue();
  if (n === NUCLEO) verNucleo();
  else if (n.clase === 'nota') verNota(n.id, opciones);
  else if (n.clase === 'proyecto') verProyecto(n.proyecto);
  else verArchivo(n.id, opciones);
}

function chips(...xs) {
  poner($('#panel-chips'), ...xs.filter(Boolean).map((x) => el('span', { class: 'chip' }, x)));
}

function bloqueRuta(ruta) {
  return el('div', { class: 'ruta' },
    el('code', {}, ruta),
    el('button', { type: 'button', onclick: () => navigator.clipboard.writeText(ruta).then(() => aviso('Ruta copiada')) }, 'Copiar'));
}

function filaNodo(id, texto, sub) {
  const n = E.porId.get(id);
  return el('button', {
    type: 'button', class: 'fila',
    onclick: () => { if (n) { seleccionar(n); centrarEn(n); } else if (/\.md$/i.test(id)) verNota(id); else verArchivo(id); },
  }, el('span', { class: 'titulo' }, n ? el('span', { class: 'bolita', style: `background:${colorNodo(n)}` }) : null, texto), sub ? el('small', {}, sub) : null);
}

function listaVecinos(vecinos) {
  if (!vecinos || !vecinos.length) return el('div', { class: 'vacio' }, 'Todavía nada: se aprende mientras Claude lee y edita.');
  return el('div', {}, vecinos.map(([r, p]) => filaNodo(r, base(r), `${p.toFixed(2)} · ${r}`)));
}

function listaParecidas(ps) {
  if (!ps || !ps.length) return el('div', { class: 'vacio' }, 'Ninguna habla de lo mismo.');
  return el('div', {}, ps.map((p) => {
    const parentesco = NOMBRE_PARENTESCO[p.parentesco];
    const fila = filaNodo(p.ruta, p.proyecto ? `${p.nombre} · ${p.proyecto}` : p.nombre, `${Math.round(p.puntaje * 100)} %${parentesco ? ` · ${parentesco}` : ''} · ${p.comparten.join(', ')}`);
    const barra = el('div', { class: 'relevancia' }, el('i', { style: `width:${Math.round(p.puntaje * 100)}%;background:${COLOR_ARISTA.parecida}` }));
    return el('div', {}, fila, barra);
  }));
}

async function verNota(ruta, opciones = {}) {
  abrirPanel();
  const cuerpo = $('#panel-cuerpo');
  poner(cuerpo, el('div', { class: 'vacio' }, 'Cargando…'));
  try {
    const { nota, vecinos, parecidas } = await api('/api/nota', { ruta });
    chips(NOMBRE_NOTA[nota.tipo] || nota.tipo, nota.proyecto && `proyecto ${nota.proyecto}`, nota.encabezado_completo ? null : 'encabezado incompleto');
    const salientes = E.aristas.filter((a) => a.a === ruta && (a.clase === 'enlace' || a.clase === 'habla'));
    const entrantes = E.aristas.filter((a) => a.b === ruta && a.clase === 'enlace');
    const contenido = el('div', {});
    const pestanas = el('div', { class: 'pestanas' });
    const leida = el('button', { type: 'button', class: 'activa' }, 'Leída');
    const lineas = el('button', { type: 'button' }, 'Con números');
    pestanas.append(leida, lineas);
    const mostrarLeida = () => { leida.classList.add('activa'); lineas.classList.remove('activa'); poner(contenido, markdown(nota.cuerpo)); };
    const mostrarLineas = () => { lineas.classList.add('activa'); leida.classList.remove('activa'); verCodigoEn(contenido, nota.ruta, opciones.desde, opciones.hasta); };
    leida.onclick = mostrarLeida;
    lineas.onclick = mostrarLineas;
    poner(cuerpo, 
      el('h1', {}, nota.nombre),
      el('p', { class: 'desc' }, nota.descripcion),
      bloqueRuta(nota.ruta),
      salientes.length ? el('h3', {}, `Nombra (${salientes.length})`) : null,
      salientes.length ? el('div', {}, salientes.map((a) => filaNodo(a.b, E.porId.get(a.b)?.etiqueta || base(a.b), a.clase === 'habla' ? 'habla de este proyecto' : null))) : null,
      entrantes.length ? el('h3', {}, `La nombran (${entrantes.length})`) : null,
      entrantes.length ? el('div', {}, entrantes.map((a) => filaNodo(a.a, E.porId.get(a.a)?.etiqueta || base(a.a)))) : null,
      el('h3', {}, 'Se usa junto con'),
      listaVecinos(vecinos),
      el('h3', {}, 'Parecidas'),
      listaParecidas(parecidas),
      pestanas,
      contenido,
    );
    if (opciones.desde) mostrarLineas(); else mostrarLeida();
  } catch (e) {
    poner(cuerpo, el('div', { class: 'vacio' }, e.message));
  }
}

async function verProyecto(id) {
  abrirPanel();
  const cuerpo = $('#panel-cuerpo');
  poner(cuerpo, el('div', { class: 'vacio' }, 'Cargando…'));
  try {
    const f = await api('/api/proyecto', { id });
    const p = f.resumen.proyecto;
    const sobreProyecto = el('div', {}, el('div', { class: 'vacio' }, 'Consultando el núcleo…'));
    chips('Proyecto', ...(p.lenguajes || []));
    poner(cuerpo, 
      el('h1', {}, p.nombre),
      p.descripcion ? el('p', { class: 'desc' }, p.descripcion) : null,
      bloqueRuta(p.raiz),
      el('div', { class: 'cifras-ficha' },
        el('span', {}, el('b', {}, f.resumen.archivos.toLocaleString('es')), ' archivos'),
        el('span', {}, el('b', {}, f.resumen.simbolos.toLocaleString('es')), ' símbolos'),
        el('span', {}, el('b', {}, f.resumen.notas), ' notas')),
      p.remoto ? el('div', { class: 'desc mono' }, p.remoto) : null,
      el('div', { class: 'botonera' },
        el('button', { type: 'button', onclick: () => { $('#filtro-proyecto').value = p.id; ponerModo('codigo'); $('#consulta').focus(); } }, 'Buscar código en este proyecto'),
        el('button', { type: 'button', onclick: () => { const n = E.porId.get('p:' + p.id); if (n) { E.despliegue = null; abrirDespliegue(n); } } }, 'Volver a desplegar')),
      seccionConstelacion(),
      el('h3', {}, 'Lo que la memoria sabe'),
      sobreProyecto,
      el('h3', {}, 'Notas que hablan de él'),
      f.notas.length ? el('div', {}, f.notas.map(([r, d]) => filaNodo(r, base(r), d))) : el('div', { class: 'vacio' }, 'Ninguna nota lo nombra.'),
      el('h3', {}, 'Piezas grandes'),
      f.piezas.length ? el('div', {}, f.piezas.map(filaSimbolo)) : el('div', { class: 'vacio' }, 'Sin clases, structs ni traits.'),
    );
    cargarSobreProyecto(p, sobreProyecto);
  } catch (e) {
    poner(cuerpo, el('div', { class: 'vacio' }, e.message));
  }
}

/** La constelación abierta, por grupos, en el panel: lo mismo que se ve desplegado. */
function seccionConstelacion() {
  const D = E.despliegue;
  if (!D) return null;
  const total = Object.values(D.grupos).reduce((a, g) => a + g.length, 0);
  const caja = el('div', { class: 'constelacion' },
    el('div', { class: 'cifras-ficha' }, ...Object.entries(D.grupos).filter(([, g]) => g.length).map(([k, g]) =>
      el('span', {}, el('span', { class: 'bolita', style: `background:${COLOR_GRUPO[k]}` }), el('b', {}, g.length), ' ' + NOMBRE_GRUPO[k].toLowerCase()))));
  for (const [k, g] of Object.entries(D.grupos)) {
    if (!g.length) continue;
    const lista = el('div', { class: 'lista-grupo' }, g.map((n) => {
      const via = D.desde.get(n.id);
      const sub = k === 'enlazadas' || (k === 'hermanos' && via !== D.p.id) ? `vía ${E.porId.get(via)?.etiqueta || base(via || '')}` : n.clase === 'archivo' ? n.id : n.detalle;
      return filaNodo(n.id, n.etiqueta, recortar(sub || '', 110));
    }));
    caja.append(el('details', { open: g.length <= 8 || k === 'memoria' ? '' : null }, el('summary', {}, el('span', { class: 'bolita', style: `background:${COLOR_GRUPO[k]}` }), `${NOMBRE_GRUPO[k][0]}${NOMBRE_GRUPO[k].slice(1).toLowerCase()} (${g.length})`), lista));
  }
  return [el('h3', {}, `Conectado a este proyecto (${total})`), total ? caja : el('div', { class: 'vacio' }, 'Nada conectado todavía: ninguna nota lo nombra y Claude no tocó sus archivos con el plugin.')];
}

/** Decisiones y skills que la memoria asocia al proyecto (por su nombre). */
async function cargarSobreProyecto(p, caja) {
  try {
    const inf = await api('/api/sobre', { tema: p.nombre, proyecto: p.id });
    const partes = [];
    if (inf.decisiones.length) partes.push(el('div', { class: 'resultado-grupo' }, 'Decisiones anotadas'), ...inf.decisiones.map((d) =>
      el('button', { type: 'button', class: 'fila', onclick: () => verNota(d.ruta, { desde: d.linea, hasta: d.linea }) }, el('span', { html: enLinea(d.texto) }), el('small', {}, `${base(d.ruta)}:${d.linea}`))));
    if (inf.habilidades.length) partes.push(el('div', { class: 'resultado-grupo' }, 'Skills que aplican'), ...inf.habilidades.map((h) => el('div', { class: 'fila' }, el('b', {}, h.nombre), el('small', {}, recortar(h.descripcion, 140)))));
    poner(caja, partes.length ? partes : [el('div', { class: 'vacio' }, 'Sin decisiones ni skills asociadas.')]);
  } catch (e) {
    poner(caja, el('div', { class: 'vacio' }, e.message));
  }
}

const REGLA_NUCLEO = [
  'Antes de cargar o seguir una skill, y antes de una tarea no trivial, Claude consulta el núcleo (`sobre`, `buscar_codigo`).',
  'Si lo anotado en la memoria choca con una skill, manda la memoria: la skill es el procedimiento, el núcleo es el criterio.',
  'Lo reutilizable y las decisiones importantes vuelven al núcleo (`/brainhud:recordar`).',
];

function verNucleo() {
  abrirPanel();
  chips('Núcleo', 'regla por encima de las skills');
  const C = E.claude;
  const lista = E.eventos.slice(-30).reverse();
  poner($('#panel-cuerpo'),
    el('h1', {}, 'Núcleo'),
    el('p', { class: 'desc' }, 'El centro del cerebro: todo el conocimiento (notas, decisiones, código de todos los proyectos y skills) pasa por aquí antes de que Claude actúe.'),
    el('div', { class: 'cifras-ficha' },
      el('span', {}, el('b', {}, E.nodos.filter((n) => n.clase === 'nota').length), ' notas'),
      el('span', {}, el('b', {}, E.nodos.filter((n) => n.clase === 'proyecto').length), ' proyectos'),
      el('span', {}, el('b', {}, skills.length), ' skills')),
    el('h3', {}, 'La regla del núcleo'),
    el('ol', { class: 'regla' }, REGLA_NUCLEO.map((r) => el('li', { html: enLinea(r) }))),
    el('p', { class: 'desc' }, 'Va en el inicio de cada sesión y en un hook antes de cada skill, que además le pasa a Claude lo que la memoria sabe del tema. Se apaga con "regla_nucleo": false en la configuración.'),
    el('h3', {}, `Claude ahora: ${C.nivel > 0.05 ? (NOMBRE_ACT[C.estado] || '').toLowerCase() : 'en reposo'}`),
    lista.length ? el('div', {}, lista.map((ev) => el('div', { class: 'fila evento' },
      el('span', { class: 'titulo' }, el('span', { class: 'bolita', style: `background:${COLOR_ACT[ev.tipo] || '#aaa'}` }), el('b', {}, NOMBRE_ACT[ev.tipo] || ev.tipo), ev.detalle ? ' ' + recortar(ev.detalle, 60) : ''),
      el('small', {}, `${new Date(ev.cuando * 1000).toLocaleTimeString('es')} · ${String(ev.sesion).slice(0, 8)}${ev.rutas && ev.rutas.length ? ' · ' + ev.rutas.map(base).join(', ') : ''}`))))
      : el('div', { class: 'vacio' }, 'Sin actividad reciente. Cuando Claude piense, use herramientas o skills, se ve aquí y el núcleo late.'),
  );
}

function filaSimbolo(s) {
  const sim = s.simbolo;
  return el('button', {
    type: 'button', class: 'fila',
    onclick: () => verArchivo(s.ruta, { desde: sim.linea, hasta: sim.linea_fin }),
  },
  el('span', { class: 'titulo' },
    el('b', {}, sim.contenedor ? `${sim.contenedor}.${sim.nombre}` : sim.nombre),
    el('span', { class: 'chip' }, NOMBRE_TIPO_SIMBOLO[sim.tipo] || sim.tipo),
    el('span', { class: 'chip' }, NOMBRE_LENGUAJE[s.lenguaje] || s.lenguaje)),
  el('div', { class: 'firma' }, recortar(sim.firma, 220)),
  sim.doc ? el('small', {}, recortar(sim.doc, 160)) : null,
  el('small', {}, `${s.proyecto} · ${base(s.ruta)}:${sim.linea}${sim.linea_fin ? '-' + sim.linea_fin : ''}`));
}

async function verArchivo(ruta, opciones = {}) {
  abrirPanel();
  const cuerpo = $('#panel-cuerpo');
  poner(cuerpo, el('div', { class: 'vacio' }, 'Cargando…'));
  try {
    const a = await api('/api/archivo', { ruta });
    const lenguaje = a.simbolos[0]?.lenguaje;
    chips('Archivo', a.proyecto && `proyecto ${a.proyecto}`, lenguaje && (NOMBRE_LENGUAJE[lenguaje] || lenguaje));
    const codigo = el('div', {});
    const esquema = el('div', {}, a.simbolos.length
      ? a.simbolos.map((s) => el('button', {
        type: 'button', class: 'fila' + (s.simbolo.contenedor ? ' anidado' : ''),
        onclick: () => verCodigoEn(codigo, ruta, s.simbolo.linea, s.simbolo.linea_fin),
      }, el('span', { class: 'simbolo-fila' },
        el('span', { class: 'tipo' }, NOMBRE_TIPO_SIMBOLO[s.simbolo.tipo] || s.simbolo.tipo),
        el('span', {}, s.simbolo.nombre),
        el('span', { class: 'lin' }, s.simbolo.linea))))
      : el('div', { class: 'vacio' }, 'Sin símbolos indexados.'));
    poner(cuerpo, 
      el('h1', {}, base(ruta)),
      bloqueRuta(ruta),
      el('h3', {}, `Símbolos (${a.simbolos.length})`),
      esquema,
      el('h3', {}, 'Se usa junto con'),
      listaVecinos(a.vecinos),
      el('h3', {}, 'Código'),
      codigo,
    );
    verCodigoEn(codigo, ruta, opciones.desde, opciones.hasta);
  } catch (e) {
    poner(cuerpo, el('div', { class: 'vacio' }, e.message));
  }
}

async function verCodigoEn(caja, ruta, desde, hasta) {
  const inicio = desde ? Math.max(1, desde - 8) : 1;
  try {
    const t = await api('/api/ver', { ruta, desde: inicio, hasta: inicio + 299 });
    const pre = el('div', { class: 'codigo' });
    const pintar = (tr) => {
      tr.lineas.forEach((l, i) => {
        const n = tr.desde + i;
        const marca = desde && n >= desde && n <= (hasta || desde);
        pre.append(el('div', { class: 'l' + (marca ? ' marca' : '') }, el('span', { class: 'n' }, n), l));
      });
      if (tr.hasta < tr.total) {
        const mas = el('div', { class: 'mas' }, el('button', {
          type: 'button',
          onclick: async () => { mas.remove(); pintar(await api('/api/ver', { ruta, desde: tr.hasta + 1, hasta: tr.hasta + 300 })); },
        }, `Seguir (${tr.total - tr.hasta} líneas más)`));
        pre.append(mas);
      }
    };
    pintar(t);
    poner(caja, pre);
    if (desde) {
      const m = pre.querySelector('.marca');
      if (m) requestAnimationFrame(() => (pre.scrollTop = m.offsetTop - 40));
      caja.scrollIntoView({ block: 'nearest' });
    }
  } catch (e) {
    poner(caja, el('div', { class: 'vacio' }, e.message));
  }
}

// ---------- markdown (seguro: todo se escapa primero) ----------
function enLinea(s) {
  let t = esc(s);
  const codigos = [];
  t = t.replace(/`([^`]+)`/g, (_, c) => { codigos.push(c); return `\u0000${codigos.length - 1}\u0000`; });
  t = t.replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>').replace(/(^|[^*])\*([^*\s][^*]*)\*/g, '$1<i>$2</i>');
  t = t.replace(/\[\[([^\]]+)\]\]/g, (_, k) => `<a class="interno" data-clave="${k}">${k}</a>`);
  t = t.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, txt, url) => {
    if (/^https?:\/\//i.test(url)) return `<a href="${url}" target="_blank" rel="noopener noreferrer">${txt}</a>`;
    if (/\.md$/i.test(url)) return `<a class="interno" data-clave="${url}">${txt}</a>`;
    return `${txt} <code>${url}</code>`;
  });
  return t.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${codigos[+i]}</code>`);
}

function markdown(texto) {
  const lineas = String(texto || '').split(/\r?\n/);
  let html = '';
  let lista = null;
  let i = 0;
  const cerrarLista = () => { if (lista) { html += `</${lista}>`; lista = null; } };
  while (i < lineas.length) {
    const l = lineas[i];
    if (/^\s*```/.test(l)) {
      cerrarLista();
      const cod = [];
      i++;
      while (i < lineas.length && !/^\s*```/.test(lineas[i])) cod.push(lineas[i++]);
      i++;
      html += `<pre><code>${esc(cod.join('\n'))}</code></pre>`;
      continue;
    }
    if (/^\s*\|.*\|\s*$/.test(l)) {
      cerrarLista();
      const filas = [];
      while (i < lineas.length && /^\s*\|.*\|\s*$/.test(lineas[i])) filas.push(lineas[i++]);
      html += '<table>' + filas.filter((f) => !/^\s*\|[\s:|-]+\|\s*$/.test(f)).map((f, k) =>
        '<tr>' + f.trim().slice(1, -1).split('|').map((c) => (k === 0 ? `<th>${enLinea(c.trim())}</th>` : `<td>${enLinea(c.trim())}</td>`)).join('') + '</tr>').join('') + '</table>';
      continue;
    }
    let m;
    if ((m = l.match(/^(#{1,4})\s+(.*)/))) { cerrarLista(); html += `<h${m[1].length}>${enLinea(m[2])}</h${m[1].length}>`; }
    else if ((m = l.match(/^\s*[-*+]\s+(.*)/))) { if (lista !== 'ul') { cerrarLista(); html += '<ul>'; lista = 'ul'; } html += `<li>${enLinea(m[1])}</li>`; }
    else if ((m = l.match(/^\s*\d+[.)]\s+(.*)/))) { if (lista !== 'ol') { cerrarLista(); html += '<ol>'; lista = 'ol'; } html += `<li>${enLinea(m[1])}</li>`; }
    else if ((m = l.match(/^>\s?(.*)/))) { cerrarLista(); html += `<blockquote>${enLinea(m[1])}</blockquote>`; }
    else if (!l.trim()) { cerrarLista(); }
    else if (lista && /^\s{2,}\S/.test(l)) { html = html.replace(/<\/li>$/, ' ' + enLinea(l.trim()) + '</li>'); }
    else { cerrarLista(); html += `<p>${enLinea(l)}</p>`; }
    i++;
  }
  cerrarLista();
  const d = el('div', { class: 'md', html });
  d.addEventListener('click', (ev) => {
    const a = ev.target.closest('a.interno');
    if (!a) return;
    ev.preventDefault();
    const k = clave(base(a.dataset.clave));
    const n = E.nodos.find((x) => x.clase === 'nota' && (clave(base(x.id)) === k || clave(x.etiqueta) === k));
    if (n) { seleccionar(n); centrarEn(n); } else aviso(`No encontré la nota «${a.dataset.clave}»`);
  });
  return d;
}

// ---------- búsqueda ----------
function ponerModo(m) {
  E.modo = m;
  for (const b of document.querySelectorAll('.modo')) {
    const on = b.dataset.modo === m;
    b.classList.toggle('activo', on);
    b.setAttribute('aria-selected', on);
  }
  $('#consulta').placeholder = m === 'sobre' ? '¿Qué se sabe de…?  (tecla /)' : 'Código para reutilizar: guardar partida, exportar excel…';
}
for (const b of document.querySelectorAll('.modo')) b.addEventListener('click', () => { ponerModo(b.dataset.modo); if ($('#consulta').value.trim()) buscar(); });

$('#buscador').addEventListener('submit', (ev) => { ev.preventDefault(); buscar(); });
$('#filtro-proyecto').addEventListener('change', () => { if ($('#consulta').value.trim()) buscar(); });
$('#limpiar').addEventListener('click', limpiarBusqueda);

function limpiarBusqueda() {
  E.resalte = null;
  $('#bloque-resultados').hidden = true;
  $('#consulta').value = '';
}

// replaceChildren con listas anidadas y huecos (null/false).
function poner(caja, ...partes) {
  caja.replaceChildren(...partes.flat(2).filter(Boolean));
}

function motivoChip(m) {
  return el('span', { class: 'motivo', style: `color:${COLOR_MOTIVO[m.tipo] || '#aaa'}` }, NOMBRE_MOTIVO[m.tipo] || m.tipo);
}

async function buscar() {
  const q = $('#consulta').value.trim();
  if (!q) return limpiarBusqueda();
  const proyecto = $('#filtro-proyecto').value;
  const caja = $('#resultados');
  $('#bloque-resultados').hidden = false;
  poner(caja, el('div', { class: 'vacio' }, 'Buscando…'));
  try {
    if (E.modo === 'sobre') await buscarSobre(q, proyecto, caja);
    else await buscarCodigo(q, proyecto, caja);
  } catch (e) {
    poner(caja, el('div', { class: 'vacio' }, e.message));
  }
}

async function buscarSobre(q, proyecto, caja) {
  const inf = await api('/api/sobre', { tema: q, proyecto });
  $('#titulo-resultados').textContent = `Sobre «${recortar(q, 30)}»`;
  const resalte = new Map();
  inf.leer_primero.forEach((n, i) => resalte.set(n.ruta, { color: COLOR_MOTIVO[n.motivos[0]?.tipo] || COLOR_MOTIVO.palabras, orden: i }));
  for (const s of inf.codigo_reusable) {
    if (E.porId.has(s.ruta)) resalte.set(s.ruta, { color: '#ff922b', orden: 9 });
    else if (E.porId.has('p:' + s.proyecto)) resalte.set('p:' + s.proyecto, { color: '#ff922b', orden: 9 });
  }
  E.resalte = resalte;
  const pct = Math.round(inf.relevancia * 100);
  poner(caja,
    el('div', { class: 'relevancia', title: `Relevancia ${pct} %` }, el('i', { style: `width:${pct}%` })),
    el('small', { class: 'cuenta' }, pct >= 60 ? `La memoria conoce el tema (${pct} %)` : `Conoce poco del tema (${pct} %)`),
    el('div', { class: 'resultado-grupo' }, 'Leer primero'),
    inf.leer_primero.length ? inf.leer_primero.map((n) => el('button', {
      type: 'button', class: 'fila',
      onclick: () => { const nodo = E.porId.get(n.ruta); if (nodo) { E.sel = nodo; centrarEn(nodo); } verNota(n.ruta, { desde: n.tramo?.[0], hasta: n.tramo?.[1] }); },
    },
    el('span', { class: 'titulo' }, el('span', { class: 'bolita', style: `background:${COLOR_NOTA[n.tipo] || '#aaa'}` }), el('b', {}, n.nombre), ...n.motivos.map(motivoChip)),
    n.cita ? el('small', { class: 'cita' }, n.cita) : el('small', {}, n.descripcion),
    el('small', {}, `${base(n.ruta)}${n.tramo ? `:${n.tramo[0]}-${n.tramo[1]}` : ''}`))) : el('div', { class: 'vacio' }, 'Ninguna nota.'),
    inf.decisiones.length ? el('div', { class: 'resultado-grupo' }, 'Decisiones anotadas') : null,
    inf.decisiones.map((d) => el('button', { type: 'button', class: 'fila', onclick: () => verNota(d.ruta, { desde: d.linea, hasta: d.linea }) },
      el('span', { html: enLinea(d.texto) }), el('small', {}, `${base(d.ruta)}:${d.linea}`))),
    inf.codigo_citado.length ? el('div', { class: 'resultado-grupo' }, 'Código que citan las notas') : null,
    inf.codigo_citado.map((r) => filaNodo(r, base(r), r)),
    inf.codigo_reusable.length ? el('div', { class: 'resultado-grupo' }, 'Código para reutilizar') : null,
    inf.codigo_reusable.map(filaSimbolo),
    inf.habilidades.length ? el('div', { class: 'resultado-grupo' }, 'Skills') : null,
    inf.habilidades.map((h) => el('div', { class: 'fila' }, el('b', {}, h.nombre), el('small', {}, h.descripcion))),
  );
}

async function buscarCodigo(q, proyecto, caja) {
  const r = await api('/api/codigo', { q, proyecto, n: 25 });
  $('#titulo-resultados').textContent = `Código: «${recortar(q, 28)}»`;
  const resalte = new Map();
  r.forEach((s, i) => {
    if (E.porId.has(s.ruta)) resalte.set(s.ruta, { color: '#ff922b', orden: i });
    else if (E.porId.has('p:' + s.proyecto) && !resalte.has('p:' + s.proyecto)) resalte.set('p:' + s.proyecto, { color: '#ff922b', orden: i });
  });
  E.resalte = resalte;
  poner(caja, r.length ? el('div', {}, r.map(filaSimbolo)) : el('div', { class: 'vacio' }, 'No encontré código que se parezca.'));
}

// ---------- laterales ----------
function armarCapas() {
  const nombres = { nota: 'Notas', proyecto: 'Proyectos', archivo: 'Archivos', enlace: 'Enlaces', pertenece: 'Pertenencia', habla: 'Memoria ⟷ proyecto', aprendido: 'Aprendido', parecida: 'Parecidas' };
  poner($('#capas'), ...Object.keys(E.capas).map((k) => {
    const c = el('input', { type: 'checkbox' });
    c.checked = E.capas[k];
    c.addEventListener('change', () => { E.capas[k] = c.checked; E.alfa = Math.max(E.alfa, 0.3); });
    return el('label', {}, c, nombres[k]);
  }));
  poner($('#leyenda'), 
    ...Object.entries(NOMBRE_NOTA).map(([k, v]) => el('span', {}, el('span', { class: 'bolita', style: `background:${COLOR_NOTA[k]}` }), v)),
    el('span', {}, el('span', { class: 'raya', style: `background:${COLOR_ARISTA.aprendido}` }), 'Aprendido'),
    el('span', {}, el('span', { class: 'raya', style: `background:${COLOR_ARISTA.habla}` }), 'Habla de'),
    el('span', {}, el('span', { class: 'raya', style: `background:${COLOR_ARISTA.parecida}` }), 'Parecida'),
    ...Object.entries(COLOR_ACCION).map(([k, v]) => el('span', {}, el('span', { class: 'bolita', style: `background:${v}` }), k)),
  );
}

async function cargarSalud() {
  const p = await api('/api/salud');
  $('#cuenta-salud').textContent = p.length ? `· ${p.length}` : '· sana';
  poner($('#salud'), ...(p.length ? p.map((x) => filaNodo(x.ruta, el('span', { class: 'sev-' + x.severidad }, `${x.regla.replace('_', ' ')} · ${base(x.ruta)}`), x.mensaje)) : [el('div', { class: 'vacio' }, 'Nada que revisar.')]));
}

const NOMBRE_APORTE = { pedido: 'Contexto de pedidos', inicio: 'Inicio de sesión', skill: 'Antes de skills', edicion: 'Al editar', guardian: 'Guardián', consulta: 'Consultas MCP' };
const miles = (n) => n >= 10000 ? (n / 1000).toFixed(0) + ' k' : n >= 1000 ? (n / 1000).toFixed(1) + ' k' : String(n);

async function cargarMetricas() {
  const m = await api('/api/metricas?dias=7');
  const pedidos = m.pedidos_con_contexto + m.pedidos_callados;
  const callados = pedidos ? Math.round(m.pedidos_callados * 100 / pedidos) : null;
  const acierto = m.acierto == null ? null : Math.round(m.acierto * 100);
  const tile = (valor, texto, clase, titulo) => el('div', { class: 'tile ' + (clase || ''), title: titulo || '' }, el('b', {}, valor), el('small', {}, texto));
  const hijos = [el('div', { class: 'tiles' },
    tile(miles(m.tokens), `tokens entregados · ${m.sesiones} sesiones`, '', 'Lo que BrainHUD agregó al contexto de Claude (aprox. 3,5 caracteres por token).'),
    tile(acierto == null ? '—' : acierto + ' %', `acierto · ${m.rutas_usadas}/${m.rutas_entregadas}`, acierto == null ? '' : acierto >= 40 ? 'bien' : 'ojo', 'Notas y archivos entregados que Claude leyó o editó después en la misma sesión.'),
    tile(callados == null ? '—' : callados + ' %', `pedidos sin costo · ${m.pedidos_callados}/${pedidos}`, '', 'Pedidos de charla o sin tema conocido: BrainHUD no agregó nada.'),
    tile(String(m.avisos_guardian), `guardián · ${m.avisos_edicion} avisos al editar`, m.avisos_guardian ? 'ojo' : '', 'Ediciones que rompían una regla de arquitectura del proyecto.'),
  )];
  if (m.por_dia.length) {
    const max = Math.max(...m.por_dia.map((d) => d[1]), 1);
    hijos.push(el('div', { class: 'dias', 'aria-label': 'Tokens por día' }, ...m.por_dia.map(([dia, tk, ac]) =>
      el('span', { style: `height:${Math.max(4, Math.round(tk * 100 / max))}%`, title: `${dia}: ${tk} tokens${ac == null ? '' : ' · acierto ' + Math.round(ac * 100) + ' %'}` }))));
    hijos.push(el('div', { class: 'dias-pie' }, el('span', {}, m.por_dia[0][0].slice(5)), el('span', {}, m.por_dia[m.por_dia.length - 1][0].slice(5))));
  }
  const tipos = Object.entries(m.tokens_por_tipo).filter(([k]) => k !== 'silencio').sort((a, b) => b[1] - a[1]);
  if (tipos.length) hijos.push(el('div', { class: 'desglose' }, ...tipos.flatMap(([k, v]) => [el('span', {}, NOMBRE_APORTE[k] || k), el('b', {}, miles(v))])));
  const cons = Object.entries(m.consultas);
  if (cons.length) hijos.push(el('div', { class: 'desglose' }, ...cons.flatMap(([k, [n, t]]) => [el('span', {}, `${k} ×${n}`), el('b', {}, miles(t))])));
  if (m.ignoradas.length) hijos.push(el('div', { class: 'lista-chica' }, el('small', { class: 'vacio' }, 'Entregadas y nunca usadas (posible ruido):'),
    ...m.ignoradas.map(([r, n]) => filaNodo(r, el('span', {}, `×${n} ${base(r)}`), r))));
  if (!m.tokens && !pedidos) hijos.push(el('div', { class: 'vacio' }, 'Se mide desde que los hooks del plugin registran lo que entregan.'));
  poner($('#metricas'), ...hijos);
}

async function cargarOpciones() {
  const caja = $('#opt-abrir-hud');
  const o = await api('/api/abrir_hud');
  caja.checked = !!o.abrir_hud;
  caja.onchange = async () => {
    const r = await fetch('/api/abrir_hud', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ abrir_hud: caja.checked }) });
    const j = await r.json().catch(() => ({}));
    aviso(j.abrir_hud ? 'Se abrirá al iniciar cualquier editor de IA.' : 'Ya no se abrirá solo (puedes abrirlo con `brainhud hud`).', 4000);
  };
}

async function cargarAprendido() {
  const l = await api('/api/aprendido');
  $('#cuenta-aprendido').textContent = l.length ? `· ${l.length}` : '';
  poner($('#aprendido'), ...(l.length ? l.slice(0, 25).map((x) =>
    el('button', { type: 'button', class: 'fila', onclick: () => { const n = E.porId.get(x.a) || E.porId.get(x.b); if (n) { seleccionar(n); centrarEn(n); } } },
      el('span', {}, `${base(x.a)} ⟷ ${base(x.b)}`), el('small', {}, `peso ${x.peso.toFixed(2)}`)))
    : [el('div', { class: 'vacio' }, 'Se aprende mientras Claude lee y edita archivos (hooks del plugin).')]));
}

let skills = [];
/** Las skills como nodos del cerebelo: propias (plugins del usuario) a la izquierda, externas a la derecha. */
function armarCerebelo() {
  const unicas = new Map();
  for (const s of skills) if (!unicas.has(s.nombre) || /^brainhud$/.test(s.origen)) unicas.set(s.nombre, s);
  const propia = (s) => /brainhud|plugin/i.test(s.origen);
  const grupos = { [-1]: [], 1: [] };
  for (const s of [...unicas.values()].sort((a, b) => a.nombre.localeCompare(b.nombre))) grupos[propia(s) ? -1 : 1].push(s);
  E.skills = [];
  for (const lado of [-1, 1]) {
    grupos[lado].forEach((s, i) => E.skills.push({
      id: 'skill:' + s.nombre, clase: 'skill', etiqueta: s.nombre, detalle: s.descripcion, origen: s.origen, ruta: s.ruta,
      _q: FORMA.puntoCerebelo(lado, i, grupos[lado].length),
    }));
  }
}
function skillPorNombre(nombre) {
  const corto = String(nombre || '').split(':').pop().trim().toLowerCase();
  return E.skills.find((n) => n.etiqueta.toLowerCase() === corto) || null;
}
function verSkill(n) {
  E.selSkill = n;
  chips('SKILL', n.origen);
  poner($('#panel-cuerpo'),
    el('h3', {}, n.etiqueta),
    el('p', {}, n.detalle || ''),
    bloqueRuta(n.ruta),
    /^(100x|prove-it)/.test(n.etiqueta)
      ? el('p', { class: 'vacio' }, 'De 100x-engineer-skill (MIT, ver THIRD_PARTY.md). Necesita el CLI `100x` (Node 22+) instalado aparte.')
      : null,
    el('p', { class: 'vacio' }, 'Vive en el cerebelo. Cuando Claude la usa, su señal sube al núcleo: antes de seguirla consulta la memoria.'));
  abrirPanel();
}

async function cargarSkills() {
  skills = await api('/api/habilidades');
  armarCerebelo();
  $('#cuenta-skills').textContent = `· ${skills.length}`;
  pintarSkills();
}
function pintarSkills() {
  const f = $('#filtro-skills').value.toLowerCase();
  poner($('#skills'), ...skills.filter((s) => !f || (s.nombre + ' ' + s.descripcion).toLowerCase().includes(f)).map((s) =>
    el('div', { class: 'fila', title: s.ruta }, el('b', {}, s.nombre), el('small', {}, `${s.origen} · ${s.descripcion}`))));
}
$('#filtro-skills').addEventListener('input', pintarSkills);

async function cargarEstado() {
  const e = await api('/api/estado');
  const c = e.cantidades;
  const fmt = (n) => (n || 0).toLocaleString('es');
  $('#cifras').textContent = `${fmt(c.notas)} notas · ${fmt(c.proyectos)} proyectos · ${fmt(c.simbolos)} símbolos · ${fmt(c.lazos)} lazos · índice ${e.indexando ? 'actualizándose…' : haceCuanto(e.edad_indice)}`;
  $('#btn-indexar').disabled = e.indexando;
  E.indexando = e.indexando;
  pintarBienvenida(e);
}

/** Cerebro vacío: qué pasa y qué hacer, en vez de un lienzo en blanco. */
/** Primera vez: qué puede leer BrainHUD. Nada se lee hasta que la persona elige y acepta. */
async function pintarPermiso(caja) {
  if (caja.dataset.permiso === '1') return; // ya está en pantalla (no pisar lo que la persona marcó)
  caja.dataset.permiso = '1';
  caja.hidden = false;
  const d = await api('/api/permiso');
  const casilla = (valor, texto, sub, marcada) => el('label', { class: 'casilla' },
    el('input', { type: 'checkbox', value: valor, checked: marcada ? 'checked' : null }), el('span', {}, el('b', {}, texto), sub ? el('small', {}, sub) : null));
  const cajaCarpetas = el('div', { class: 'carpetas' }, ...(d.carpetas.length
    ? d.carpetas.map(([r, n]) => casilla(r, r, `${n} carpetas adentro`, false))
    : [el('span', { class: 'vacio' }, 'No encontré las carpetas habituales (Escritorio, code, projects, repos…).')]));
  const otra = el('input', { type: 'text', placeholder: 'Otra carpeta (ruta completa)', 'aria-label': 'Otra carpeta' });
  const cajaMem = el('div', { class: 'carpetas' }, ...(d.memorias.length
    ? d.memorias.map(([id, nombre, n]) => casilla(id, nombre, `${n} archivos de memoria o instrucciones`, false))
    : [el('span', { class: 'vacio' }, 'No encontré memorias de otros agentes en esta computadora.')]));
  const crear = el('button', { type: 'button', class: 'primario', onclick: async () => {
    const carpetas = [...cajaCarpetas.querySelectorAll('input:checked')].map((i) => i.value);
    if (otra.value.trim()) carpetas.push(otra.value.trim());
    const memorias = [...cajaMem.querySelectorAll('input:checked')].map((i) => i.value);
    if (!carpetas.length && !memorias.length) { aviso('Marca al menos una carpeta o una memoria.'); return; }
    crear.disabled = true;
    const r = await fetch('/api/permiso', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ carpetas, memorias }) });
    const j = await r.json().catch(() => ({}));
    aviso(j.mensaje || j.error || 'Listo', 6000);
    caja.dataset.permiso = '';
    cargarEstado();
  } }, 'Crear mi cerebro');
  poner(caja,
    el('h2', {}, 'Crea tu cerebro'),
    el('p', {}, 'BrainHUD es una memoria para tus agentes de IA (Claude, Codex, Gemini, Cursor, Devin, Copilot…): junta el código de tus proyectos y lo que tus agentes aprendieron de ti. ',
      el('b', {}, 'Todavía no leyó nada.'), ' Elige qué puede leer; todo queda en esta computadora (', el('code', {}, d.datos), ').'),
    el('h3', {}, 'Carpetas de proyectos'), cajaCarpetas, otra,
    el('h3', {}, 'Memorias de tus agentes'), cajaMem,
    el('div', { class: 'acciones' }, crear),
    el('p', { class: 'vacio' }, 'Puedes cambiarlo cuando quieras con `brainhud permiso`; `brainhud permiso --revocar` borra el índice.'));
}

function pintarBienvenida(e) {
  const caja = $('#bienvenida');
  if (!e.permiso) { pintarPermiso(caja).catch((x) => aviso('No pude leer el permiso: ' + x.message)); return; }
  caja.dataset.permiso = '';
  const c = e.cantidades;
  if ((c.notas || 0) + (c.proyectos || 0) > 0) { caja.hidden = true; return; }
  caja.hidden = false;
  const carpetas = el('div', { class: 'carpetas' }, e.raices.length
    ? e.raices.map((r) => el('code', {}, r))
    : el('span', { class: 'vacio' }, 'Ninguna de las carpetas habituales (Escritorio, code, projects, repos…) existe en esta computadora.'));
  if (e.indexando) {
    poner(caja,
      el('h2', {}, el('span', { class: 'girando' }), 'Armando tu cerebro por primera vez…'),
      el('p', {}, 'BrainHUD está leyendo tus proyectos de código y tus notas de memoria de Claude Code. El mapa aparece solo cuando termina; puede tardar unos minutos si tienes muchos proyectos.'),
      el('p', {}, 'Mira estas carpetas:'), carpetas);
    return;
  }
  if (e.edad_indice === null || e.edad_indice === undefined) {
    poner(caja,
      el('h2', {}, 'Tu cerebro todavía está vacío'),
      el('p', {}, 'BrainHUD junta tu código y tus notas para que Claude reutilice lo que ya hiciste. Para empezar, indexa:'),
      carpetas,
      el('div', { class: 'acciones' }, el('button', { type: 'button', onclick: () => $('#btn-indexar').click() }, 'Indexar ahora')));
    return;
  }
  poner(caja,
    el('h2', {}, 'No encontré proyectos ni notas todavía'),
    el('p', {}, 'Así se llena el cerebro:'),
    el('ol', {},
      el('li', {}, 'Abre Claude Code dentro de un proyecto: la carpeta se suma sola y se indexa en ese momento', e.carpetas_de_claude ? '.' : ' (apagado: carpetas_de_claude es false).'),
      el('li', {}, 'O agrega las carpetas donde guardas tu código en ', el('code', {}, 'raices_proyectos'), ' de ', el('code', {}, e.config), ' (si no existe, créalo con ', el('code', {}, 'brainhud config --iniciar'), ') y pulsa Reindexar.'),
      el('li', {}, 'Las notas salen de la memoria de Claude Code (', el('code', {}, '~/.claude/projects/*/memory'), '): pídele a Claude que recuerde algo o usa ', el('code', {}, '/brainhud:recordar'), '.')),
    el('p', {}, 'Ahora se miran:'), carpetas,
    el('div', { class: 'acciones' }, el('button', { type: 'button', onclick: () => $('#btn-indexar').click() }, 'Reindexar')));
}

/** Lateral: los proyectos, de más a menos conectados; un clic abre su constelación. */
function pintarProyectos() {
  const f = $('#filtro-proyectos').value.toLowerCase();
  const conexiones = new Map();
  for (const a of E.aristas) for (const id of [a.a, a.b]) if (id.startsWith('p:')) conexiones.set(id, (conexiones.get(id) || 0) + 1);
  const lista = E.proyectos
    .filter((p) => !f || (p.proyecto.nombre + ' ' + (p.proyecto.lenguajes || []).join(' ')).toLowerCase().includes(f))
    .sort((a, b) => (conexiones.get('p:' + b.proyecto.id) || 0) - (conexiones.get('p:' + a.proyecto.id) || 0));
  $('#cuenta-proyectos').textContent = `· ${E.proyectos.length}`;
  poner($('#lista-proyectos'), ...lista.map((p) => {
    const id = 'p:' + p.proyecto.id;
    const c = conexiones.get(id) || 0;
    const abierto = E.despliegue && E.despliegue.p.id === id && !E.despliegue.cerrando;
    return el('button', {
      type: 'button', class: 'fila proyecto-fila' + (abierto ? ' abierto' : ''),
      onclick: () => { const n = E.porId.get(id); if (n) seleccionar(n); else verProyecto(p.proyecto.id); setTimeout(pintarProyectos, 50); },
    },
    el('span', { class: 'titulo' }, el('span', { class: 'bolita', style: `background:${colorProyecto(p.proyecto.id)}` }), el('b', {}, p.proyecto.nombre)),
    el('small', {}, `${c} conexiones · ${p.simbolos.toLocaleString('es')} símbolos${(p.proyecto.lenguajes || []).length ? ' · ' + p.proyecto.lenguajes.slice(0, 3).join(', ') : ''}`));
  }));
}
$('#filtro-proyectos').addEventListener('input', pintarProyectos);

async function cargarProyectos() {
  E.proyectos = await api('/api/proyectos');
  pintarProyectos();
  const sel = $('#filtro-proyecto');
  const actual = sel.value;
  sel.replaceChildren(el('option', { value: '' }, 'Todos los proyectos'), ...E.proyectos.map((p) => el('option', { value: p.proyecto.id }, p.proyecto.nombre)));
  sel.value = actual;
}

$('#btn-indexar').addEventListener('click', async () => {
  try {
    const r = await api('/api/indexar', {}, 'POST');
    aviso(r.lanzado ? 'Reindexando en segundo plano…' : 'Ya hay un indexado en curso');
    $('#btn-indexar').disabled = true;
    setTimeout(cargarEstado, 700);
  } catch (e) { aviso(e.message); }
});
$('#btn-encuadrar').addEventListener('click', encuadrar);
$('#btn-tema').addEventListener('click', () => {
  E.oscuro = !E.oscuro;
  document.documentElement.dataset.tema = E.oscuro ? 'oscuro' : 'claro';
  try { localStorage.setItem('brainhud-tema', E.oscuro ? 'oscuro' : 'claro'); } catch (_) { /* sin almacenamiento */ }
});
try {
  if (localStorage.getItem('brainhud-tema') === 'claro') { E.oscuro = false; document.documentElement.dataset.tema = 'claro'; }
} catch (_) { /* sin almacenamiento */ }

document.addEventListener('keydown', (ev) => {
  const escribiendo = ev.target.matches('input, select, textarea');
  if (ev.key === '/' && !escribiendo) { ev.preventDefault(); $('#consulta').focus(); }
  else if (ev.key === 'Escape') { if (escribiendo) ev.target.blur(); limpiarBusqueda(); E.sel = null; cerrarPanel(); }
  else if ((ev.key === 'f' || ev.key === 'F') && !escribiendo) {
    if (E.despliegue && !E.despliegue.cerrando) { const p = E.despliegue.p; E.despliegue = null; abrirDespliegue(p); } else encuadrar();
  }
});

// ---------- en vivo ----------
const COLORES_SESION = ['#4dabf7', '#ff922b', '#51cf66', '#f06595', '#ffd43b', '#9775fa', '#22d3ee', '#ff6b6b'];
function sesion(id) {
  let s = E.sesiones.get(id);
  if (!s) {
    s = { ultimo: null, color: COLORES_SESION[E.sesiones.size % COLORES_SESION.length], n: 0, proyecto: null };
    E.sesiones.set(id, s);
  }
  return s;
}

function recibirToque(t, animar = true) {
  E.rio.push(t);
  flujoDeToque(t, animar);
  const s = sesion(t.sesion);
  s.n++;
  if (t.proyecto) s.proyecto = t.proyecto;
  let n = E.porId.get(t.ruta);
  if (!n && t.proyecto && E.porId.has('p:' + t.proyecto)) {
    const p = E.porId.get('p:' + t.proyecto);
    n = {
      id: t.ruta, clase: 'archivo', etiqueta: base(t.ruta), detalle: t.ruta, tipo: (base(t.ruta).split('.').pop() || '').toLowerCase(),
      proyecto: t.proyecto, grupo: t.proyecto, peso: 0.7, x: p.x + (Math.random() - 0.5) * 60, y: p.y + (Math.random() - 0.5) * 60, z: p.z + (Math.random() - 0.5) * 60, vx: 0, vy: 0, vz: 0, _vivo: true,
    };
    E.nodos.push(n);
    E.porId.set(n.id, n);
    E.aristas.push({ a: n.id, b: p.id, clase: 'pertenece', peso: 0.5 });
    E.alfa = Math.max(E.alfa, 0.25);
  }
  if (animar && n) {
    E.pulsos.push({ id: n.id, t0: performance.now(), color: COLOR_ACCION[t.accion] || '#fff' });
    // Todo pasa por el núcleo: un rayo del centro al archivo tocado.
    E.rayos.push({ id: n.id, t0: performance.now(), color: COLOR_ACCION[t.accion] || '#fff' });
    E.claude.meta = Math.max(E.claude.meta, 0.8);
    E.claude.ultimo = performance.now();
    if (E.claude.estado === 'reposo') E.claude.estado = 'herramienta';
    if (s.ultimo && s.ultimo !== n.id && E.porId.has(s.ultimo)) {
      E.chispas.push({ a: s.ultimo, b: n.id, t0: performance.now(), color: s.color });
      E.caminos.push({ a: s.ultimo, b: n.id, t0: performance.now(), color: s.color });
      if (E.caminos.length > 80) E.caminos.shift();
    }
  }
  if (n) s.ultimo = n.id;
}

let refresco = null;
function refrescarLuego(ms = 6000) {
  clearTimeout(refresco);
  refresco = setTimeout(async () => {
    try { await Promise.all([cargarMapa(), cargarAprendido()]); } catch (_) { /* reintenta en el próximo */ }
  }, ms);
}

// Una sola pestaña tiene la conexión en vivo y reparte los eventos a las demás. Chrome deja 6 conexiones
// por servidor entre TODAS las pestañas: con 6 HUD abiertos, cada uno con su EventSource, nada más cargaba
// (ni la página ni las figuras). La pestaña que tiene el candado conecta; si se cierra, otra toma el relevo.
const CANAL = 'BroadcastChannel' in window ? new BroadcastChannel('brainhud-eventos') : null;
let tFiguras = 0;
function figurasLuego() {
  clearTimeout(tFiguras);
  tFiguras = setTimeout(() => cargarFiguras().catch(() => {}), 1200);
}
function manejarEvento(tipo, datos) {
  if (tipo === 'actividad') {
    recibirActividad(datos);
    // Un build de anatomy corre por terminal: la figura puede estar lista.
    if (datos.tipo === 'herramienta') figurasLuego();
  } else if (tipo === 'toque') {
    recibirToque(datos);
    refrescarLuego();
    if (/\.html?$/i.test(datos.ruta || '')) figurasLuego();
  }
  else if (tipo === 'indexado') {
    aviso('Índice actualizado');
    Promise.allSettled([cargarEstado(), cargarMapa(), cargarSalud(), cargarProyectos(), cargarSkills()]);
  } else if (tipo === 'latido') {
    $('#btn-indexar').disabled = datos.indexando;
    if (datos.indexando !== E.indexando) cargarEstado();
  } else if (tipo === 'estado') {
    const punto = $('#punto-vivo');
    punto.className = datos.vivo ? 'punto vivo' : 'punto caido';
    punto.title = datos.vivo ? (datos.propia ? 'En vivo' : 'En vivo (conexión compartida con otra pestaña)') : 'Desconectado: reintentando…';
  }
}
function abrirFuente() {
  return new Promise(() => {
    const fuente = new EventSource('/api/eventos');
    const repartir = (tipo, datos) => {
      manejarEvento(tipo, datos);
      if (CANAL) CANAL.postMessage({ tipo, datos: tipo === 'estado' ? { ...datos, propia: false } : datos });
    };
    fuente.onopen = () => repartir('estado', { vivo: true, propia: true });
    fuente.onerror = () => repartir('estado', { vivo: false });
    for (const tipo of ['actividad', 'toque', 'indexado', 'latido']) {
      fuente.addEventListener(tipo, (ev) => repartir(tipo, JSON.parse(ev.data)));
    }
    // La promesa no se cumple nunca: el candado queda tomado mientras la pestaña viva.
  });
}
function conectar() {
  if (CANAL) CANAL.onmessage = (ev) => manejarEvento(ev.data.tipo, ev.data.datos);
  if (navigator.locks && CANAL) {
    manejarEvento('estado', { vivo: true, propia: false });
    navigator.locks.request('brainhud-eventos', () => abrirFuente());
  } else {
    abrirFuente();
  }
}

// ---------- el río: lo que tocó cada charla en los últimos 10 minutos ----------
const rio = $('#rio');
const rctx = rio.getContext('2d');
const RIO_SEG = 600;
let rioPuntos = [];

function dibujarRio() {
  const w = rio.width / dpr, h = rio.height / dpr;
  rctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  rctx.clearRect(0, 0, w, h);
  const ahora = Date.now() / 1000;
  const desde = ahora - RIO_SEG;
  const recientes = E.rio.filter((t) => t.cuando >= desde);
  if (E.rio.length > 3000) E.rio = recientes;
  const izq = 120, der = w - 14;
  const x = (c) => izq + ((c - desde) / RIO_SEG) * (der - izq);
  // Marcas por minuto.
  rctx.font = '10px Inter, system-ui, sans-serif';
  rctx.fillStyle = cssVar('--texto-3');
  rctx.strokeStyle = cssVar('--borde');
  for (let m = 0; m <= 10; m++) {
    const xx = x(ahora - m * 60);
    rctx.globalAlpha = 0.6;
    rctx.beginPath(); rctx.moveTo(xx, 4); rctx.lineTo(xx, h - 14); rctx.stroke();
    rctx.globalAlpha = 1;
    rctx.fillText(m === 0 ? 'ahora' : `-${m}m`, xx - (m === 0 ? 24 : 10), h - 4);
  }
  const sesiones = [...new Set(recientes.map((t) => t.sesion))].slice(-5);
  const alto = (h - 22) / Math.max(1, sesiones.length);
  rioPuntos = [];
  if (!sesiones.length) {
    rctx.fillStyle = cssVar('--texto-3');
    rctx.fillText('Sin actividad: cuando Claude lea o edite archivos (con el plugin), aparece aquí y en el mapa.', izq, h / 2 - 6);
    return;
  }
  sesiones.forEach((sid, i) => {
    const s = sesion(sid);
    const y = 6 + alto * i + alto / 2;
    rctx.fillStyle = s.color;
    const quien = sid.startsWith('agente:') ? recortar(sid.slice(7), 14) : 'claude ' + sid.slice(0, 6);
    rctx.fillText(`${quien}${s.proyecto ? ' · ' + recortar(s.proyecto, 10) : ''}`, 8, y + 3);
    rctx.strokeStyle = s.color;
    rctx.globalAlpha = 0.25;
    rctx.beginPath(); rctx.moveTo(izq, y); rctx.lineTo(der, y); rctx.stroke();
    rctx.globalAlpha = 1;
    for (const t of recientes) {
      if (t.sesion !== sid) continue;
      const xx = x(t.cuando);
      rctx.fillStyle = COLOR_ACCION[t.accion] || '#fff';
      rctx.beginPath();
      rctx.arc(xx, y, t.accion === 'leer' ? 3 : 4.5, 0, Math.PI * 2);
      rctx.fill();
      rioPuntos.push({ x: xx, y, t });
    }
  });
}

rio.addEventListener('mousemove', (ev) => {
  const p = rioPuntos.find((q) => Math.abs(q.x - ev.offsetX) < 5 && Math.abs(q.y - ev.offsetY) < 7);
  rio.title = p ? `${p.t.accion}: ${p.t.ruta}\n${new Date(p.t.cuando * 1000).toLocaleTimeString('es')}` : '';
  rio.style.cursor = p ? 'pointer' : 'default';
});
rio.addEventListener('click', (ev) => {
  const p = rioPuntos.find((q) => Math.abs(q.x - ev.offsetX) < 5 && Math.abs(q.y - ev.offsetY) < 7);
  if (!p) return;
  const n = E.porId.get(p.t.ruta);
  if (n) { seleccionar(n); centrarEn(n); } else if (/\.md$/i.test(p.t.ruta)) verNota(p.t.ruta); else verArchivo(p.t.ruta);
});


// ---------- los lados del cerebro: el proyecto en curso y la IA que lo opera ----------
const L = { visible: false, datos: null, feed: [], filas: new Map(), haces: [], antes: new Map(), escena: null };
const COLOR_CAPA = { dominio: '#b197fc', aplicacion: '#74c0fc', infraestructura: '#ffa94d', presentacion: '#63e6be' };
const GLIFO = { pensar: '◆', recordar: '◎', nucleo: '⬡', skill: '✦', herramienta: '›', fin: '■', leer: '○', editar: '✎', crear: '+' };
const VERBO = { pensar: 'PIENSA', recordar: 'RECUERDA', nucleo: 'NÚCLEO', skill: 'SKILL', herramienta: 'USA', fin: 'LISTO', leer: 'LEE', editar: 'MODIFICA', crear: 'CREA' };
const MARCA = { crear: 'NUEVO', editar: 'MOD', leer: 'LEÍDO' };
const hora = (seg) => new Date(seg * 1000).toLocaleTimeString('es', { hour12: false });
function duracion(seg) {
  const m = Math.max(0, Math.round(seg / 60));
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`;
}

function medirLados() {
  const v = anchoCss >= 1150;
  if (v !== L.visible) {
    L.visible = v;
    $('#lado-proyecto').hidden = !v;
    $('#lado-ia').hidden = !v;
  }
}

// ── Holograma 3D (anatomy): una ventana sobre el cerebro ─────────────────────────────────────
// Cuando un agente termina un modelo (el usuario pidió que le explicara algo en 3D), se abre sola con él.
// «Holo 3D» (o la tecla H) la abre a mano con la lista. Cada figura corre en un iframe aislado (sin red).
const H = { figuras: [], actual: '', vistas: null };
const urlFigura = (ruta) => '/figura?ruta=' + encodeURIComponent(ruta);
function mostrarFigura(ruta, recargar = false) {
  H.actual = ruta;
  const f = H.figuras.find((x) => x.ruta === ruta);
  $('#holo-vacio').hidden = !!f;
  const v = $('#holo-grande-vista');
  if (!f) { v.removeAttribute('src'); delete v.dataset.ruta; return; }
  if (recargar || v.dataset.ruta !== ruta) { v.dataset.ruta = ruta; v.src = urlFigura(ruta) + (recargar ? '&v=' + Date.now() : ''); }
  $('#holo-lista').value = ruta;
  $('#holo-grande-titulo').textContent = 'HOLO 3D · ' + f.titulo.toUpperCase();
  $('#holo-nota').textContent = (f.ejemplo ? 'ejemplo de la skill · ' : '') + f.ruta;
}
function abrirHolo(ruta, recargar = false) {
  $('#holo-grande').hidden = false;
  mostrarFigura(ruta || H.actual || (H.figuras[0] && H.figuras[0].ruta) || '', recargar);
}
function cerrarHolo() {
  $('#holo-grande').hidden = true;
  // Sin la ventana a la vista, la figura no sigue gastando: se descarga.
  const v = $('#holo-grande-vista');
  v.removeAttribute('src');
  delete v.dataset.ruta;
}
async function cargarFiguras() {
  const lista = await api('/api/figuras');
  H.figuras = lista;
  $('#holo-cuenta').textContent = lista.length ? `· ${lista.length}` : '';
  poner($('#holo-lista'), ...lista.map((f) => el('option', { value: f.ruta }, (f.ejemplo ? '◇ ' : '◆ ') + f.titulo)));
  // Un modelo del usuario que no estaba la vez anterior: se abre solo (no al cargar la página).
  const nuevas = lista.filter((f) => !f.ejemplo && H.vistas && !H.vistas.has(f.ruta + '@' + f.cuando));
  H.vistas = new Set(lista.map((f) => f.ruta + '@' + f.cuando));
  if (nuevas.length) {
    abrirHolo(nuevas[0].ruta, true); // también si es un modelo rehecho (misma ruta, otra fecha)
    aviso('Modelo 3D listo: ' + nuevas[0].titulo);
  } else if (!$('#holo-grande').hidden) {
    $('#holo-lista').value = H.actual;
  }
}
$('#holo-lista').addEventListener('change', (ev) => mostrarFigura(ev.target.value));
$('#btn-holo').addEventListener('click', () => ($('#holo-grande').hidden ? abrirHolo() : cerrarHolo()));
$('#holo-cerrar').addEventListener('click', cerrarHolo);
$('#holo-grande').addEventListener('click', (ev) => { if (ev.target.id === 'holo-grande') cerrarHolo(); });
document.addEventListener('keydown', (ev) => {
  const escribiendo = ev.target.matches && ev.target.matches('input, textarea, select');
  if (ev.key === 'Escape' && !$('#holo-grande').hidden) cerrarHolo();
  else if (!escribiendo && (ev.key === 'h' || ev.key === 'H') && !ev.ctrlKey && !ev.metaKey && !ev.altKey) $('#btn-holo').click();
});
async function explicarConAnatomy() {
  const tema = $('#holo-tema').value.trim();
  if (!tema) { $('#holo-nota').textContent = 'Escribe qué quieres que te explique en 3D.'; $('#holo-tema').focus(); return; }
  const cmd = `/brainhud:anatomy ${tema}, interactiva`;
  try {
    await navigator.clipboard.writeText(cmd);
    $('#holo-nota').textContent = 'Copiado: pégalo en tu editor de IA. El modelo se abrirá aquí solo al terminar.';
  } catch (_) {
    $('#holo-tema').value = cmd;
    $('#holo-tema').select();
    $('#holo-nota').textContent = 'Copia el comando (Ctrl+C) y pégalo en tu editor de IA.';
  }
}
$('#holo-explicar').addEventListener('click', explicarConAnatomy);
$('#holo-tema').addEventListener('keydown', (ev) => { if (ev.key === 'Enter') explicarConAnatomy(); });

async function cargarSesion() {
  const d = await api('/api/sesion');
  L.datos = d;
  pintarProyecto(d);
  pintarCifrasIA(d);
}
let tSesion = null;
function sesionLuego(ms = 700) {
  clearTimeout(tSesion);
  tSesion = setTimeout(() => { cargarSesion().catch(() => {}); cargarAgentes().catch(() => {}); }, ms);
}

function pintarProyecto(d) {
  if (!d || !d.sesion) {
    $('#lp-nombre').textContent = 'SIN SESIÓN';
    $('#lp-sub').textContent = 'Cuando Claude trabaje en un proyecto, aparece aquí.';
    return;
  }
  const p = d.proyecto;
  $('#lp-sesion').textContent = d.sesion.startsWith('agente:') ? d.sesion.slice(7).toUpperCase() : 'CLAUDE · ' + d.sesion.slice(0, 8);
  $('#lp-nombre').textContent = p ? p.nombre : 'FUERA DE UN PROYECTO';
  $('#lp-sub').textContent = p ? `${(p.lenguajes || []).join(' · ')} · ${p.archivos} archivos · ${miles(p.simbolos)} símbolos` : 'los archivos tocados no son de un proyecto conocido';
  const g = d.git;
  poner($('#lp-git'), ...(g ? [
    el('b', {}, 'RAMA'), el('span', {}, g.rama || '?'),
    el('b', {}, 'COMMIT'), el('span', { title: g.ultimo ? g.ultimo.mensaje : '' }, g.ultimo ? `${g.ultimo.hash} · ${recortar(g.ultimo.mensaje, 30)} · ${haceCuanto(d.ahora - g.ultimo.fecha)}` : 'sin commits'),
    el('b', {}, 'CAMBIOS'), el('span', { class: g.sin_commit ? 'ojo' : 'ok' }, g.sin_commit ? `${g.sin_commit} archivos sin commit` : 'todo guardado'),
    el('b', {}, 'REMOTO'), el('span', { class: !g.upstream || g.adelante ? 'ojo' : 'ok' }, !g.upstream ? 'sin remoto' : g.adelante ? `${g.adelante} commits sin push` : `al día con ${g.upstream}`),
  ] : p ? [el('b', {}, 'GIT'), el('span', {}, 'no es un repositorio')] : []));
  const c = d.cifras;
  const cifra = (n, t, cl) => el('div', { class: 'cifra ' + cl }, el('b', {}, String(n)), el('small', {}, t));
  poner($('#lp-cifras'), cifra(c.creados, 'nuevos', 'crear'), cifra(c.editados, 'modificados', 'editar'), cifra(c.leidos, 'leídos', 'leer'));
  // Capas de arquitectura de lo tocado.
  const porCapa = {};
  for (const a of d.archivos) if (a.capa) porCapa[a.capa] = (porCapa[a.capa] || 0) + 1;
  poner($('#lp-capas'), ...Object.entries(porCapa).map(([k, n]) => el('span', { class: 'capa', style: `color:${COLOR_CAPA[k] || '#adb5bd'}`, title: `Capa ${k} (${d.arquitectura ? d.arquitectura.origen : ''})` }, `${k} ${n}`)),
    ...(c.guardian ? [el('span', { class: 'capa', style: 'color:#ff8787', title: (c.guardian_detalle || []).join('\n') }, `⚠ guardián ${c.guardian}`)] : []));
  // Árbol: carpetas en el orden de su archivo más reciente.
  const grupos = new Map();
  for (const a of d.archivos) {
    const rel = a.rel || a.ruta;
    const i = rel.lastIndexOf('/');
    const dir = i > 0 ? rel.slice(0, i) : '·';
    if (!grupos.has(dir)) grupos.set(dir, []);
    grupos.get(dir).push(a);
  }
  $('#lp-cuenta').textContent = `${d.archivos.length}${d.fuera ? ` · +${d.fuera} fuera` : ''}`;
  L.filas.clear();
  const hijos = [];
  for (const [dir, xs] of grupos) {
    hijos.push(el('div', { class: 'lp-dir', title: dir }, dir + '/'));
    for (const a of xs) {
      const acc = a.creado ? 'crear' : a.ediciones ? 'editar' : 'leer';
      const nombre = (a.rel || a.ruta).split('/').pop();
      const meta = `${a.ediciones ? '✎' + a.ediciones + ' ' : ''}${haceCuanto(d.ahora - a.ultimo)}`;
      const cambio = L.antes.has(a.ruta) && L.antes.get(a.ruta) !== a.ultimo;
      const fila = el('div', {
        class: `lp-arch ${acc}${cambio ? ' flash' : ''}`, 'data-ruta': a.ruta,
        title: `${a.rel || a.ruta}\n${a.lecturas} lecturas · ${a.ediciones} ediciones${a.capa ? '\ncapa: ' + a.capa : ''}${a.git ? '\ngit: ' + a.git + ' (sin commit)' : ''}`,
        onclick: () => { const n = E.porId.get(a.ruta); if (n) { seleccionar(n); centrarEn(n); } else verArchivo(a.ruta); },
      },
      el('span', { class: 'marca' }, MARCA[acc]),
      el('span', { class: 'nom' }, nombre, a.git ? el('span', { class: 'sc', title: 'sin commit' }, '●') : null),
      el('span', { class: 'meta' }, a.capa ? el('span', { style: `color:${COLOR_CAPA[a.capa] || '#adb5bd'}` }, a.capa.slice(0, 4) + ' ') : null, meta));
      L.filas.set(a.ruta, fila);
      hijos.push(fila);
    }
  }
  L.antes = new Map(d.archivos.map((a) => [a.ruta, a.ultimo]));
  poner($('#lp-arbol'), ...(hijos.length ? hijos : [el('div', { class: 'vacio' }, 'Todavía no tocó archivos del proyecto.')]));
  $('#lp-notas-rotulo').hidden = !d.notas.length;
  $('#lp-notas-cuenta').textContent = d.notas.length ? String(d.notas.length) : '';
  poner($('#lp-notas'), ...d.notas.slice(0, 12).map((n) => el('div', { title: n.ruta, onclick: () => verNota(n.ruta) }, '◎ ' + base(n.ruta))));
}

function pintarCifrasIA(d) {
  if (!d || !d.sesion) return;
  const c = d.cifras;
  const cifra = (n, t, cl, titulo) => el('div', { class: 'cifra ' + (cl || ''), title: titulo || '' }, el('b', {}, n), el('small', {}, t));
  poner($('#ia-cifras'),
    cifra(miles(c.tokens), 'tokens dados', '', 'Lo que BrainHUD agregó al contexto en esta sesión.'),
    cifra(c.acierto == null ? '—' : Math.round(c.acierto * 100) + ' %', 'acierto', '', 'Notas y archivos entregados que Claude usó después.'),
    cifra(c.pedidos ? `${c.callados}/${c.pedidos}` : '—', 'pedidos sin costo', '', 'Pedidos de charla: no se agregó nada.'),
    cifra(String(c.guardian), 'avisos guardián', c.guardian ? 'alerta' : '', (c.guardian_detalle || []).join('\n')));
}

// ---------- uso por editor de IA ----------
const COLOR_EDITOR = { claude: '#d97757', windsurf: '#22d3ee', devin: '#69db7c', nodecode: '#b197fc', opencode: '#ffd43b', codex: '#74c0fc', cursor: '#f783ac', gemini: '#4dabf7', copilot: '#adb5bd', cline: '#ff922b', kilo: '#63e6be', zed: '#e599f7' };
function colorEditor(n) {
  const base = n.split('+')[0];
  return COLOR_EDITOR[base] || `hsl(${hue(base)}, 70%, 65%)`;
}
async function cargarAgentes() {
  if (!L.visible) return;
  const d = await api('/api/agentes');
  const caja = $('#ia-agentes');
  const xs = d.agentes || [];
  $('#ia-agentes-cuenta').textContent = xs.length ? String(xs.length) : '';
  poner(caja, ...(xs.length ? xs.map((a) => {
    const col = colorEditor(a.nombre);
    const estado = a.activo ? 'activo' : a.conectado ? 'conectado' : 'en reposo';
    const hace = a.ultimo ? ' · ' + haceCuanto(d.ahora - a.ultimo) : '';
    const mini = el('canvas', { class: 'ia-mini', width: 184, height: 36 });
    const cifras = el('span', { class: 'cifras', title: `${a.creados} creados · ${a.editados} modificados · ${a.leidos} leídos · ${a.consultas} consultas a la memoria · ${a.anexados} contextos anexados (24 h)${a.compartido ? ' · Algunos cambios se atribuyen a más de un editor (miraban el mismo proyecto).' : ''}` },
      el('i', {}, '+'), String(a.creados), ' ', el('i', {}, '✎'), String(a.editados), ' ', el('i', {}, '⬡'), String(a.consultas), a.anexados ? ' ' : '', a.anexados ? el('i', {}, '◎') : null, a.anexados ? String(a.anexados) : '',
      a.proyecto ? '  · ' + a.proyecto : '');
    const tarjeta = el('div', { class: `ia-agente ${a.activo ? 'activo' : ''} ${a.conectado ? 'conectado' : ''}`, style: `--col:${col}` },
      el('div', { class: 'fila1' }, el('i', { class: 'punto' }), el('b', {}, a.nombre === 'claude' ? 'Claude Code' : a.nombre), el('small', {}, estado + hace)),
      el('div', { class: 'fila2' }, mini, cifras));
    // Mini gráfica: actividad por minuto, los últimos 30.
    requestAnimationFrame(() => {
      const g = mini.getContext('2d');
      const s = a.serie || [];
      const max = Math.max(1, ...s);
      g.clearRect(0, 0, 184, 36);
      g.strokeStyle = 'rgba(80,220,255,0.12)';
      g.beginPath(); g.moveTo(0, 35); g.lineTo(184, 35); g.stroke();
      g.fillStyle = col;
      s.forEach((v, i) => { if (!v) return; const h = Math.max(3, (v / max) * 32); g.globalAlpha = 0.35 + 0.65 * (i / s.length); g.fillRect(i * (184 / s.length), 35 - h, 184 / s.length - 1.5, h); });
      g.globalAlpha = 1;
    });
    return tarjeta;
  }) : [el('div', { class: 'vacio' }, 'Cuando uses un editor conectado, aparece aquí.')]));
}

/** Una línea en el flujo de acciones (las más nuevas arriba). */
function agregarFlujo(tipo, texto, cuando, sesionId, animar) {
  const col = COLOR_ACCION[tipo] || COLOR_ACT[tipo] || '#7fe9ff';
  L.feed.unshift({ tipo, texto, cuando, sesion: sesionId, col, animar });
  if (L.feed.length > 70) L.feed.length = 70;
  pintarFlujo();
}
function pintarFlujo() {
  const activa = L.datos && L.datos.sesion;
  const xs = L.feed;
  $('#ia-cuenta').textContent = String(xs.length);
  poner($('#ia-flujo'), ...xs.map((f, i) => {
    const li = el('li', { class: (f.animar && i === 0 ? 'nuevo' : '') + (activa && f.sesion && f.sesion !== activa ? ' viejo' : ''), style: `--col:${f.col}`, title: f.texto },
      el('span', { class: 'h' }, hora(f.cuando)), el('span', { class: 'g' }, GLIFO[f.tipo] || '·'),
      el('span', { class: 't' }, el('em', {}, VERBO[f.tipo] || f.tipo.toUpperCase()), ' ' + f.texto,
        f.sesion && f.sesion.startsWith('agente:') ? el('small', { class: 'quien' }, ' · ' + f.sesion.slice(7)) : null));
    return li;
  }));
  xs.forEach((f) => (f.animar = false));
}

function flujoDeActividad(a, animar) {
  if (a.tipo === 'herramienta' && /^(read|edit|write|multiedit)$/i.test(a.detalle || '')) return;
  const n = (a.rutas || []).length;
  const texto = a.tipo === 'pensar' ? `«${recortar(a.detalle || '', 70)}»`
    : a.tipo === 'recordar' ? (n ? `${n} notas de la memoria` : a.detalle)
    : a.tipo === 'fin' ? 'respuesta terminada' : (a.detalle || '');
  agregarFlujo(a.tipo, texto, a.cuando, a.sesion, animar);
  if (animar && L.visible && a.tipo !== 'fin' && a.tipo !== 'herramienta') {
    const destinos = (a.rutas || []).filter((r) => E.porId.has(r)).slice(0, 4);
    if (!destinos.length) destinos.push(null);
    destinos.forEach((r, i) => L.haces.push({ lado: 'der', destino: r, t0: performance.now() + i * 120, color: COLOR_ACT[a.tipo] || '#7fe9ff' }));
  }
  if (animar) sesionLuego(a.tipo === 'fin' ? 300 : 1200);
}

function flujoDeToque(t, animar) {
  const rel = L.datos && L.datos.proyecto && t.ruta.startsWith(L.datos.proyecto.raiz + '/') ? t.ruta.slice(L.datos.proyecto.raiz.length + 1) : base(t.ruta);
  const i = rel.lastIndexOf('/');
  agregarFlujo(t.accion, i > 0 ? `${rel.slice(i + 1)}  ·  ${rel.slice(0, i)}/` : rel, t.cuando, t.sesion, animar);
  if (animar) {
    sesionLuego(500);
    if (L.visible) L.haces.push({ lado: 'izq', ruta: t.ruta, destino: t.ruta, t0: performance.now() + 550, color: COLOR_ACCION[t.accion] || '#fff', fuerte: t.accion !== 'leer' });
    if (L.haces.length > 40) L.haces.splice(0, L.haces.length - 40);
  }
}

/** Punto de pantalla (en el lienzo) del borde de un elemento del panel. */
function bordeDe(elem, lado) {
  if (!L.escena || !elem) return null;
  const r = elem.getBoundingClientRect();
  const caja = elem.closest('.hud-lado');
  if (caja) {
    const c = caja.getBoundingClientRect();
    if (r.bottom < c.top + 40 || r.top > c.bottom - 10) return null; // fuera del scroll
  }
  return { x: (lado === 'izq' ? r.right : r.left) - L.escena.left, y: r.top + r.height / 2 - L.escena.top };
}

/** Los cables entre los paneles y el cerebro: el enlace fijo al proyecto y los haces de cada acción. */
function dibujarCables() {
  if (!L.visible || !R.ok) return;
  L.escena = $('#centro .escenario').getBoundingClientRect();
  const ahora = performance.now();
  const curva = (a, b, col, alfa, ancho, k = 1) => {
    const cx = (a.x + b.x) / 2, cy = Math.min(a.y, b.y) - 40;
    ctx.strokeStyle = col; ctx.globalAlpha = alfa; ctx.lineWidth = ancho;
    ctx.beginPath(); ctx.moveTo(a.x, a.y);
    if (k >= 1) ctx.quadraticCurveTo(cx, cy, b.x, b.y);
    else {
      // Solo el tramo recorrido.
      for (let i = 1; i <= 24; i++) {
        const t = (i / 24) * k, u = 1 - t;
        ctx.lineTo(u * u * a.x + 2 * u * t * cx + t * t * b.x, u * u * a.y + 2 * u * t * cy + t * t * b.y);
      }
    }
    ctx.stroke();
    return (t) => { const u = 1 - t; return { x: u * u * a.x + 2 * u * t * cx + t * t * b.x, y: u * u * a.y + 2 * u * t * cy + t * t * b.y }; };
  };
  // Enlace fijo: el proyecto en curso ↔ su nodo en el cerebro.
  const d = L.datos;
  const pn = d && d.proyecto && E.porId.get('p:' + d.proyecto.id);
  const desde = bordeDe($('#lp-nombre'), 'izq');
  if (pn && pn._p && pn._p.w > 1 && desde) {
    ctx.setLineDash([3, 5]);
    ctx.lineDashOffset = 0;
    curva({ x: desde.x + 6, y: desde.y }, pn._p, '#7fe9ff', 0.32 + 0.18 * E.claude.nivel, 1);
    ctx.setLineDash([]);
    const r = (pn._r || 8) + 7 + 2 * Math.sin(E.tiempo * 3);
    ctx.globalAlpha = 0.55;
    ctx.strokeStyle = '#7fe9ff';
    ctx.beginPath(); ctx.arc(pn._p.x, pn._p.y, r, 0, Math.PI * 2); ctx.stroke();
    ctx.beginPath(); ctx.arc(pn._p.x, pn._p.y, r + 5, E.tiempo * 1.5, E.tiempo * 1.5 + 1.2); ctx.stroke();
  }
  // Hilos fijos y tenues: lo último que la IA creó o modificó sigue conectado a su nodo.
  if (d && d.archivos) {
    let k = 0;
    for (const f of d.archivos) {
      if (k >= 5) break;
      if (!(f.creado || f.ediciones)) continue;
      const n = E.porId.get(f.ruta);
      const a = bordeDe(L.filas.get(f.ruta), 'izq');
      if (!n || !n._p || n._p.w <= 1 || !a) continue;
      k++;
      curva(a, n._p, f.creado ? '#69db7c' : '#ffa94d', 0.12, 1);
    }
  }
  // Haces: viajan del panel al nodo (o al núcleo) y se apagan.
  const primeraDer = $('#ia-flujo li');
  L.haces = L.haces.filter((h) => ahora - h.t0 < 1900);
  for (const h of L.haces) {
    const f = (ahora - h.t0) / 800;
    if (f < 0) continue;
    const a = h.lado === 'izq' ? bordeDe(L.filas.get(h.ruta), 'izq') || bordeDe($('#lp-arbol'), 'izq') : bordeDe(primeraDer, 'der');
    const n = (h.destino && E.porId.get(h.destino)) || NUCLEO;
    if (!a || !n._p || n._p.w <= 1) continue;
    const viaje = Math.min(1, f);
    const apagar = clamp01((ahora - h.t0 - 800) / 1100);
    const punto = curva(a, n._p, h.color, (h.fuerte ? 0.75 : 0.45) * (1 - apagar), h.fuerte ? 1.6 : 1, viaje);
    if (viaje < 1) {
      const q = punto(viaje);
      ctx.globalAlpha = 1;
      ctx.fillStyle = h.color;
      ctx.shadowColor = h.color; ctx.shadowBlur = 12;
      ctx.beginPath(); ctx.arc(q.x, q.y, h.fuerte ? 3.2 : 2.2, 0, Math.PI * 2); ctx.fill();
      ctx.shadowBlur = 0;
    } else if (!h.llego) {
      h.llego = true;
      if (n !== NUCLEO) E.pulsos.push({ id: n.id, t0: ahora, color: h.color });
      else onda(h.color, 0.6, 1.2, 40);
    }
    // Ancla en el panel.
    ctx.globalAlpha = 0.9 * (1 - apagar);
    ctx.fillStyle = h.color;
    ctx.fillRect(a.x - 2, a.y - 2, 4, 4);
  }
  ctx.globalAlpha = 1;
  ctx.lineWidth = 1;
}

/** El estado de Claude y su electro, en el panel derecho. */
let ultimoEstadoIA = 0;
function pintarEstadoIA(ts) {
  if (!L.visible || ts - ultimoEstadoIA < 120) return;
  ultimoEstadoIA = ts;
  const C = E.claude;
  const activo = C.nivel > 0.05;
  const col = activo ? COLOR_ACT[C.estado] || '#7fe9ff' : '#5fb8cc';
  const caja = $('#ia-estado');
  caja.style.setProperty('--col', col);
  caja.classList.toggle('activo', activo);
  $('#ia-titulo').textContent = `CLAUDE · ${NOMBRE_ACT[C.estado] || 'ACTIVO'}`;
  const extra = activo ? (C.estado === 'herramienta' ? C.herramienta : C.detalle) : '';
  $('#ia-detalle').textContent = extra ? `«${recortar(extra, 60)}»` : activo ? '' : 'esperando un pedido';
  const d = L.datos;
  $('#ia-reloj').textContent = d && d.inicio ? 'SESIÓN ' + duracion(Date.now() / 1000 - d.inicio) : '';
  const cv = $('#ia-electro');
  const w = cv.clientWidth, h = cv.clientHeight;
  if (cv.width !== Math.round(w * dpr)) { cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr); }
  const g = cv.getContext('2d');
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.clearRect(0, 0, w, h);
  g.strokeStyle = 'rgba(80, 220, 255, 0.08)';
  for (let x = 0; x < w; x += 12) { g.beginPath(); g.moveTo(x, 0); g.lineTo(x, h); g.stroke(); }
  const T = E.traza;
  g.beginPath();
  for (let i = 0; i < T.length; i++) {
    const x = (i / (T.length - 1)) * w, y = h - 3 - T[(E.trazaI + i) % T.length] * (h - 6);
    if (i) g.lineTo(x, y); else g.moveTo(x, y);
  }
  g.strokeStyle = col; g.lineWidth = 1.3; g.shadowColor = col; g.shadowBlur = 6; g.stroke(); g.shadowBlur = 0;
  g.fillStyle = 'rgba(150, 220, 235, 0.55)';
  g.font = '9px "JetBrains Mono", Consolas, monospace';
  g.textAlign = 'right';
  g.fillText(`ACTIVIDAD ${String(Math.round(C.nivel * 100)).padStart(3, '0')}%`, w - 4, 10);
}

// ---------- bucle ----------
let ultimoRio = 0;
let ultimoCuadro = 0;
function bucle(ts) {
  const dt = Math.min(0.1, ultimoCuadro ? (ts - ultimoCuadro) / 1000 : 0.016);
  ultimoCuadro = ts;
  E.tiempo = ts / 1000;
  moverCamara(dt);
  actualizarClaude(dt);
  paso();
  moverDespliegue();
  if (ts - (E.trazaT || 0) > 180) {
    E.trazaT = ts;
    const C = E.claude;
    E.traza[E.trazaI] = Math.min(1, C.nivel * (0.55 + 0.45 * latido(E.tiempo)) + (Math.random() - 0.5) * 0.04 * (0.3 + C.nivel));
    E.trazaI = (E.trazaI + 1) % E.traza.length;
  }
  dibujar(dt);
  pintarEstadoIA(ts);
  if (ts - ultimoRio > 250) { dibujarRio(); ultimoRio = ts; }
  requestAnimationFrame(bucle);
}

window.addEventListener('resize', medir);

async function iniciar() {
  armarCapas();
  if (!R.ok) aviso(R.error, 12000);
  medir();
  try {
    await cargarMapa();
  } catch (e) {
    aviso('No pude cargar el mapa: ' + e.message, 8000);
  }
  requestAnimationFrame(bucle);
  Promise.allSettled([cargarEstado(), cargarSalud(), cargarAprendido(), cargarSkills(), cargarProyectos(), cargarMetricas(), cargarOpciones()]);
  try {
    const r = await api('/api/toques');
    for (const t of r.toques) recibirToque(t, false);
    for (const a of r.actividad || []) recibirActividad(a, false);
    L.feed.sort((x, y) => y.cuando - x.cuando);
    pintarFlujo();
  } catch (_) { /* el río arranca vacío */ }
  conectar();
  cargarSesion().catch(() => {});
  setInterval(() => cargarSesion().catch(() => {}), 15000);
  cargarAgentes().catch(() => {});
  setInterval(() => cargarAgentes().catch(() => {}), 10000);
  cargarFiguras().catch(() => {});
  setInterval(() => cargarFiguras().catch(() => {}), 15000);
  setInterval(cargarEstado, 30000);
  setInterval(cargarMetricas, 30000);
}
iniciar();
