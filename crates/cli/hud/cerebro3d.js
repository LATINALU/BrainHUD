// BrainHUD · cerebro holográfico en WebGL2, sin dependencias (la CSP solo deja correr scripts propios).
//
// Lo que se usa de los juegos:
//  - Render HDR a una textura half-float con MSAA (se resuelve con blitFramebuffer).
//  - Bloom de doble filtro Kawase (bajar 6 niveles y volver a subir sumando), con umbral suave.
//  - Tonemapping ACES, aberración cromática hacia los bordes, viñeta, líneas de barrido y grano.
//  - Sprites de punto con la forma dibujada en el shader y mezcla aditiva (como las partículas).
//  - Fresnel en la corteza: brillan los bordes, como un holograma; niebla por profundidad.
//  - Circunvoluciones hechas con líneas de flujo sobre un campo de ruido (isolíneas en la superficie).
//  - Cámara orbital con inercia y transiciones amortiguadas (1 - e^-kt), independientes de los FPS.
'use strict';

const Cerebro3D = (() => {
  // ---------- forma del cerebro ----------
  // La calcula el servidor (Rust, `dominio/anatomia.rs`) según cuántos nodos hay y llega en /forma.js;
  // la geometría fija (corteza, cerebelo, mesa) llega ya armada en /geometria.bin.
  const { BX, BY, BZ, SEP, RX } = BRAINHUD_FORMA;
  const CEREBELO = { color: [1.0, 0.62, 0.24], lobulos: BRAINHUD_FORMA.cerebelo };
  const centroHemi = (s) => [s * (RX + SEP), 0, 0];

  /** Punto sobre la superficie del lóbulo `lado` (-1/1) para el elemento i de n (repartidos en espiral). */
  function puntoCerebelo(lado, i, n) {
    const lob = CEREBELO.lobulos.find((l) => l.lado === lado);
    const oro = Math.PI * (3 - Math.sqrt(5));
    const t = (i + 0.5) / Math.max(1, n);
    // Sobre la cara de afuera y de abajo: latitud de -55° a +35°, acimut por fuera.
    const lat = (-0.95 + t * 1.55);
    const az = lado * (0.35 + ((i * oro) % 1) * 1.7) + (lado < 0 ? -0.15 : 0.15);
    const d = [Math.cos(lat) * Math.sin(az), Math.sin(lat), Math.cos(lat) * Math.cos(az) - 0.25];
    const m = Math.hypot(d[0], d[1], d[2]);
    return [lob.c[0] + (d[0] / m) * lob.r[0] * 1.06, lob.c[1] + (d[1] / m) * lob.r[1] * 1.06, lob.c[2] + (d[2] / m) * lob.r[2] * 1.06];
  }

  // Azar reproducible (para el polvo que flota).
  let semilla = 1234567;
  const azar = () => { semilla = (Math.imul(semilla, 1664525) + 1013904223) >>> 0; return semilla / 4294967296; };
  const norm = (v) => { const l = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l]; };
  const cruz = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

  // ---------- matrices (columnas, como GL) ----------
  function perspectiva(fovy, asp, cerca, lejos) {
    const f = 1 / Math.tan(fovy / 2), o = new Float32Array(16);
    o[0] = f / asp; o[5] = f; o[10] = (lejos + cerca) / (cerca - lejos); o[11] = -1; o[14] = (2 * lejos * cerca) / (cerca - lejos);
    return o;
  }
  function mirar(ojo, obj, arr) {
    const z = norm([ojo[0] - obj[0], ojo[1] - obj[1], ojo[2] - obj[2]]);
    const x = norm(cruz(arr, z));
    const y = cruz(z, x);
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, ojo), -dot(y, ojo), -dot(z, ojo), 1]);
  }
  function mult(a, b) {
    const o = new Float32Array(16);
    for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
      let s = 0;
      for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k];
      o[c * 4 + r] = s;
    }
    return o;
  }
  function rotY(a) {
    const c = Math.cos(a), s = Math.sin(a);
    return new Float32Array([c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1]);
  }
  const IDENT = new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);

  // ---------- color ----------
  const cacheColor = new Map();
  const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  /** '#rrggbb' o 'hsl(h, s%, l%)' → rgb lineal. */
  function color(txt) {
    let c = cacheColor.get(txt);
    if (c) return c;
    let r = 1, g = 1, b = 1;
    const m = /^hsl\(\s*([\d.]+),\s*([\d.]+)%,\s*([\d.]+)%\s*\)$/.exec(txt);
    if (m) {
      const h = +m[1] / 360, s = +m[2] / 100, l = +m[3] / 100;
      const q = l < 0.5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q;
      const f = (t) => { t = (t + 1) % 1; return t < 1 / 6 ? p + (q - p) * 6 * t : t < 0.5 ? q : t < 2 / 3 ? p + (q - p) * (2 / 3 - t) * 6 : p; };
      r = f(h + 1 / 3); g = f(h); b = f(h - 1 / 3);
    } else if (/^#[0-9a-f]{6}$/i.test(txt)) {
      r = parseInt(txt.slice(1, 3), 16) / 255; g = parseInt(txt.slice(3, 5), 16) / 255; b = parseInt(txt.slice(5, 7), 16) / 255;
    }
    c = [lin(r), lin(g), lin(b)];
    cacheColor.set(txt, c);
    return c;
  }

  // ---------- shaders ----------
  const VS_LINEA = `#version 300 es
  layout(location=0) in vec3 aPos; layout(location=1) in vec4 aCol; layout(location=2) in vec3 aNrm;
  uniform mat4 uVP; uniform mat4 uModelo; uniform vec3 uOjo; uniform vec2 uNiebla; uniform float uEscaneo; uniform float uFresnel;
  uniform float uBrillo; uniform vec3 uNucleo; uniform vec4 uOndas[4]; uniform vec3 uOndaCol[4];
  out vec3 vCol;
  void main(){
    vec4 w = uModelo * vec4(aPos, 1.0);
    gl_Position = uVP * w;
    vec3 v = normalize(uOjo - w.xyz);
    float a = aCol.a;
    if (dot(aNrm, aNrm) > 0.25) {
      float fr = 1.0 - abs(dot(normalize(mat3(uModelo) * aNrm), v));
      a *= mix(1.0, 0.05 + 1.6 * fr * fr * fr, uFresnel);
    }
    float niebla = 1.0 - 0.75 * smoothstep(uNiebla.x, uNiebla.y, distance(uOjo, w.xyz));
    float barrido = exp(-pow((w.y - uEscaneo) / 26.0, 2.0)) * uFresnel;
    // Ondas que salen del núcleo cuando Claude piensa o consulta la memoria: un frente que recorre la corteza.
    vec3 onda = vec3(0.0);
    float dn = distance(w.xyz, uNucleo);
    for (int i = 0; i < 4; i++) {
      float dd = (dn - uOndas[i].x) / uOndas[i].z;
      onda += uOndaCol[i] * exp(-dd * dd) * uOndas[i].y;
    }
    vCol = aCol.rgb * a * niebla * uBrillo + vec3(0.35, 0.9, 1.0) * barrido * 0.3 * niebla * uBrillo + onda * uFresnel * niebla * (0.12 + a * 2.2);
  }`;
  const FS_LINEA = `#version 300 es
  precision highp float; in vec3 vCol; out vec4 o;
  void main(){ o = vec4(vCol, 0.0); }`;

  const VS_SPRITE = `#version 300 es
  layout(location=0) in vec3 aPos; layout(location=1) in vec4 aCol; layout(location=2) in vec2 aTamForma;
  uniform mat4 uVP; uniform float uEscala; uniform vec3 uOjo; uniform vec2 uNiebla;
  out vec4 vCol; flat out int vForma; out float vPx;
  void main(){
    vec4 c = uVP * vec4(aPos, 1.0);
    gl_Position = c;
    float px = aTamForma.x * uEscala / max(c.w, 1.0);
    gl_PointSize = clamp(px, 2.0, 400.0);
    vPx = px;
    vForma = int(aTamForma.y + 0.5);
    float niebla = 1.0 - 0.6 * smoothstep(uNiebla.x, uNiebla.y, distance(uOjo, aPos));
    vCol = vec4(aCol.rgb, aCol.a * niebla);
    if (c.w <= 0.0) vCol.a = 0.0;
  }`;
  const FS_SPRITE = `#version 300 es
  precision highp float;
  in vec4 vCol; flat in int vForma; in float vPx; uniform float uTiempo; out vec4 o;
  void main(){
    vec2 p = gl_PointCoord * 2.0 - 1.0;
    float d = length(p);
    float aa = 2.0 / max(vPx, 2.0);
    float a = 0.0;
    if (vForma == 0) {            // nota: núcleo brillante y halo
      a = smoothstep(0.3 + aa, 0.3 - aa, d) * 1.0 + exp(-d * d * 10.0) * 0.5;
    } else if (vForma == 1) {     // proyecto: hexágono con centro
      vec2 q = abs(p);
      float h = max(q.x * 0.866 + q.y * 0.5, q.y);
      a = smoothstep(0.045 + aa, 0.0, abs(h - 0.4)) * 1.1 + smoothstep(0.15 + aa, 0.15 - aa, d) * 1.3 + exp(-d * d * 7.0) * 0.3;
    } else if (vForma == 2) {     // archivo: rombo
      float r = abs(p.x) + abs(p.y);
      a = smoothstep(0.34 + aa, 0.34 - aa, r) + exp(-d * d * 10.0) * 0.35;
    } else if (vForma == 3) {     // anillo (pulso, índice, resultado)
      a = smoothstep(0.06 + aa, 0.0, abs(d - 0.86));
    } else if (vForma == 4) {     // retícula de selección que gira
      float ang = atan(p.y, p.x) + uTiempo * 0.9;
      float s = fract(ang / 1.5707963);
      float tramo = step(0.14, s) * step(s, 0.86);
      a = smoothstep(0.05 + aa, 0.0, abs(d - 0.88)) * tramo + smoothstep(0.03 + aa, 0.0, abs(d - 0.66)) * 0.4;
      float marcas = step(0.97, 1.0 - abs(fract(ang / 0.3926991) - 0.5) * 2.0);
      a += marcas * step(0.92, d) * step(d, 1.0) * 0.8;
    } else if (vForma == 5) {     // chispa
      a = exp(-d * d * 9.0) * 1.6;
    } else {                      // polvo
      a = exp(-d * d * 6.0) * 0.7;
    }
    if (a < 0.003) discard;
    o = vec4(vCol.rgb * a * vCol.a, 0.0);
  }`;

  const VS_PANTALLA = `#version 300 es
  out vec2 vUV;
  void main(){ vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2); vUV = p; gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0); }`;
  const FS_PRE = `#version 300 es
  precision highp float; in vec2 vUV; uniform sampler2D uTex; uniform vec2 uTexel; uniform float uUmbral; out vec4 o;
  void main(){
    vec3 c = (texture(uTex, vUV + uTexel * vec2(-0.5, -0.5)).rgb + texture(uTex, vUV + uTexel * vec2(0.5, -0.5)).rgb +
              texture(uTex, vUV + uTexel * vec2(-0.5, 0.5)).rgb + texture(uTex, vUV + uTexel * vec2(0.5, 0.5)).rgb) * 0.25;
    float br = max(c.r, max(c.g, c.b));
    float rodilla = uUmbral * 0.6;
    float suave = clamp(br - uUmbral + rodilla, 0.0, 2.0 * rodilla);
    suave = suave * suave / (4.0 * rodilla + 1e-4);
    o = vec4(c * max(suave, br - uUmbral) / max(br, 1e-4), 1.0);
  }`;
  const FS_BAJAR = `#version 300 es
  precision highp float; in vec2 vUV; uniform sampler2D uTex; uniform vec2 uTexel; out vec4 o;
  void main(){
    vec2 h = uTexel;
    vec3 s = texture(uTex, vUV).rgb * 4.0 + texture(uTex, vUV - h).rgb + texture(uTex, vUV + h).rgb +
             texture(uTex, vUV + vec2(h.x, -h.y)).rgb + texture(uTex, vUV - vec2(h.x, -h.y)).rgb;
    o = vec4(s / 8.0, 1.0);
  }`;
  const FS_SUBIR = `#version 300 es
  precision highp float; in vec2 vUV; uniform sampler2D uTex; uniform vec2 uTexel; out vec4 o;
  void main(){
    vec2 h = uTexel;
    vec3 s = texture(uTex, vUV + vec2(-2.0 * h.x, 0.0)).rgb + texture(uTex, vUV + vec2(2.0 * h.x, 0.0)).rgb +
             texture(uTex, vUV + vec2(0.0, 2.0 * h.y)).rgb + texture(uTex, vUV + vec2(0.0, -2.0 * h.y)).rgb +
             (texture(uTex, vUV + vec2(-h.x, h.y)).rgb + texture(uTex, vUV + h).rgb +
              texture(uTex, vUV + vec2(h.x, -h.y)).rgb + texture(uTex, vUV - h).rgb) * 2.0;
    o = vec4(s / 12.0, 1.0);
  }`;
  const FS_FINAL = `#version 300 es
  precision highp float; in vec2 vUV; uniform sampler2D uEscena; uniform sampler2D uBloom; uniform vec2 uRes; uniform float uTiempo; uniform float uBloomK; out vec4 o;
  vec3 aces(vec3 x){ return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0); }
  float hash(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
  void main(){
    vec2 uv = vUV;
    vec2 c = uv - 0.5;
    float r2 = dot(c, c);
    vec2 ca = c * r2 * 0.018;
    vec3 esc = vec3(texture(uEscena, uv + ca).r, texture(uEscena, uv).g, texture(uEscena, uv - ca).b);
    vec3 bl = texture(uBloom, uv).rgb;
    float centro = smoothstep(0.75, 0.0, length(c * vec2(1.0, 1.35)));
    vec3 fondo = mix(vec3(0.0015, 0.003, 0.007), vec3(0.006, 0.02, 0.04), centro);
    vec2 g = fract(gl_FragCoord.xy / 32.0) - 0.5;
    fondo += vec3(0.01, 0.04, 0.06) * smoothstep(0.07, 0.0, length(g)) * (0.25 + centro * 0.5);
    vec3 col = fondo + esc + bl * uBloomK;
    col = aces(col * 1.0);
    col *= 1.0 - smoothstep(0.12, 0.55, r2) * 0.6;
    col *= 0.975 + 0.025 * sin(gl_FragCoord.y * 3.14159);
    col = pow(col, vec3(1.0 / 2.2));
    col += (hash(gl_FragCoord.xy + fract(uTiempo) * 97.0) - 0.5) * 0.018;
    o = vec4(col, 1.0);
  }`;

  // ---------- la escena ----------
  function crear(canvas) {
    const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, depth: false, stencil: false, premultipliedAlpha: false, powerPreference: 'high-performance' });
    if (!gl) return { ok: false, error: 'Este navegador no tiene WebGL2.' };
    const flotante = !!gl.getExtension('EXT_color_buffer_float');
    const FORMATO = flotante ? gl.RGBA16F : gl.RGBA8;

    function compilar(vs, fs) {
      const p = gl.createProgram();
      for (const [tipo, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
        const s = gl.createShader(tipo);
        gl.shaderSource(s, src);
        gl.compileShader(s);
        if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
        gl.attachShader(p, s);
      }
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
      const u = {};
      const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
      for (let i = 0; i < n; i++) { const info = gl.getActiveUniform(p, i); u[info.name] = gl.getUniformLocation(p, info.name); }
      return { p, u };
    }

    let P;
    try {
      P = {
        linea: compilar(VS_LINEA, FS_LINEA), sprite: compilar(VS_SPRITE, FS_SPRITE),
        pre: compilar(VS_PANTALLA, FS_PRE), bajar: compilar(VS_PANTALLA, FS_BAJAR),
        subir: compilar(VS_PANTALLA, FS_SUBIR), final: compilar(VS_PANTALLA, FS_FINAL),
      };
    } catch (e) {
      return { ok: false, error: 'No compilaron los shaders: ' + e.message };
    }

    function vaoLineas(datos, dinamico) {
      const vao = gl.createVertexArray(), buf = gl.createBuffer();
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(gl.ARRAY_BUFFER, datos || 4, dinamico ? gl.DYNAMIC_DRAW : gl.STATIC_DRAW);
      const paso = 40;
      gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, paso, 0);
      gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 4, gl.FLOAT, false, paso, 12);
      gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 3, gl.FLOAT, false, paso, 28);
      gl.bindVertexArray(null);
      return { vao, buf, n: datos ? datos.length / 10 : 0 };
    }
    /** Sube datos nuevos a un VAO de líneas fijo. */
    function llenar(v, datos) {
      gl.bindBuffer(gl.ARRAY_BUFFER, v.buf);
      gl.bufferData(gl.ARRAY_BUFFER, datos, gl.STATIC_DRAW);
      v.n = datos.length / 10;
    }
    function vaoSprites() {
      const vao = gl.createVertexArray(), buf = gl.createBuffer();
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      const paso = 36;
      gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, paso, 0);
      gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 4, gl.FLOAT, false, paso, 12);
      gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 2, gl.FLOAT, false, paso, 28);
      gl.bindVertexArray(null);
      return { vao, buf };
    }

    // Vacíos hasta que llega la geometría del servidor (ver `geometria`).
    const corteza = vaoLineas(null);
    const mesa = { fija: vaoLineas(null), arcos: vaoLineas(null), guiones: vaoLineas(null), giro: vaoLineas(null) };
    const dinLineas = vaoLineas(null, true);
    const dinSprites = vaoSprites();
    const vaoVacio = gl.createVertexArray();

    // Polvo que flota dentro del volumen.
    const polvo = [];
    for (let i = 0; i < 420; i++) {
      const a = azar() * Math.PI * 2, r = Math.sqrt(azar()) * BZ * 1.3;
      polvo.push({ x: Math.cos(a) * r, z: Math.sin(a) * r, y0: azar(), v: 0.006 + azar() * 0.012, b: 0.1 + azar() * 0.25, t: 10 + azar() * 22 });
    }

    // Blancos de render.
    let W = 1, H = 1, msaa = null, escena = null, mips = [];
    function textura(w, h) {
      const t = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texStorage2D(gl.TEXTURE_2D, 1, FORMATO, w, h);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      const f = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, f);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
      return { t, f, w, h };
    }
    function liberar(rt) { if (rt) { gl.deleteTexture(rt.t); gl.deleteFramebuffer(rt.f); } }
    function rehacer(w, h) {
      liberar(escena); mips.forEach(liberar); mips = [];
      if (msaa) { gl.deleteRenderbuffer(msaa.rb); gl.deleteFramebuffer(msaa.f); msaa = null; }
      escena = textura(w, h);
      const muestras = Math.min(4, gl.getParameter(gl.MAX_SAMPLES));
      if (muestras > 1) {
        const rb = gl.createRenderbuffer();
        gl.bindRenderbuffer(gl.RENDERBUFFER, rb);
        gl.renderbufferStorageMultisample(gl.RENDERBUFFER, muestras, FORMATO, w, h);
        const f = gl.createFramebuffer();
        gl.bindFramebuffer(gl.FRAMEBUFFER, f);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, rb);
        if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE) msaa = { rb, f };
        else { gl.deleteRenderbuffer(rb); gl.deleteFramebuffer(f); }
      }
      let mw = w >> 1, mh = h >> 1;
      for (let i = 0; i < 6 && mw >= 2 && mh >= 2; i++) { mips.push(textura(mw, mh)); mw >>= 1; mh >>= 1; }
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    }

    // Cámara orbital.
    const cam = { yaw: -1.0, pitch: 0.34, dist: 2050 * BRAINHUD_FORMA.escala, obj: [0, -40, 0], fov: (42 * Math.PI) / 180 };
    let VP = IDENT, ojo = [0, 0, 1], der = [1, 0, 0], arr = [0, 1, 0], escalaProy = 1, cssW = 1, cssH = 1;

    function actualizarCamara() {
      const cp = Math.cos(cam.pitch);
      ojo = [cam.obj[0] + cam.dist * cp * Math.sin(cam.yaw), cam.obj[1] + cam.dist * Math.sin(cam.pitch), cam.obj[2] + cam.dist * cp * Math.cos(cam.yaw)];
      const V = mirar(ojo, cam.obj, [0, 1, 0]);
      der = [V[0], V[4], V[8]];
      arr = [V[1], V[5], V[9]];
      const Pm = perspectiva(cam.fov, cssW / cssH, 20, cam.dist * 4 + 6000);
      VP = mult(Pm, V);
      escalaProy = (cssH / 2) / Math.tan(cam.fov / 2);
    }

    /** Mundo → píxeles CSS del lienzo; w = profundidad (≤ 0: detrás de la cámara). */
    function proyectar(x, y, z) {
      const cx = VP[0] * x + VP[4] * y + VP[8] * z + VP[12];
      const cy = VP[1] * x + VP[5] * y + VP[9] * z + VP[13];
      const cw = VP[3] * x + VP[7] * y + VP[11] * z + VP[15];
      if (cw <= 1) return { x: -1e5, y: -1e5, w: cw, px: 0 };
      return { x: (cx / cw * 0.5 + 0.5) * cssW, y: (1 - (cy / cw * 0.5 + 0.5)) * cssH, w: cw, px: escalaProy / cw };
    }

    // Buffers dinámicos que se llenan cada cuadro.
    let lv = new Float32Array(10 * 4096), ln = 0;
    let sv = new Float32Array(9 * 4096), sn = 0;
    function linea(a, b, col, alfaA, alfaB = alfaA) {
      if ((ln + 2) * 10 > lv.length) { const n = new Float32Array(lv.length * 2); n.set(lv); lv = n; }
      let o = ln * 10;
      lv[o] = a[0]; lv[o + 1] = a[1]; lv[o + 2] = a[2]; lv[o + 3] = col[0]; lv[o + 4] = col[1]; lv[o + 5] = col[2]; lv[o + 6] = alfaA; lv[o + 7] = 0; lv[o + 8] = 0; lv[o + 9] = 0;
      o += 10;
      lv[o] = b[0]; lv[o + 1] = b[1]; lv[o + 2] = b[2]; lv[o + 3] = col[0]; lv[o + 4] = col[1]; lv[o + 5] = col[2]; lv[o + 6] = alfaB; lv[o + 7] = 0; lv[o + 8] = 0; lv[o + 9] = 0;
      ln += 2;
    }
    function sprite(p, col, alfa, tam, forma) {
      if ((sn + 1) * 9 > sv.length) { const n = new Float32Array(sv.length * 2); n.set(sv); sv = n; }
      const o = sn * 9;
      sv[o] = p[0]; sv[o + 1] = p[1]; sv[o + 2] = p[2]; sv[o + 3] = col[0]; sv[o + 4] = col[1]; sv[o + 5] = col[2]; sv[o + 6] = alfa; sv[o + 7] = tam; sv[o + 8] = forma;
      sn++;
    }

    function pantalla(prog) { gl.useProgram(prog.p); gl.bindVertexArray(vaoVacio); }
    function pasada(prog, origen, destino, extra) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, destino.f);
      gl.viewport(0, 0, destino.w, destino.h);
      gl.useProgram(prog.p);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, origen.t);
      gl.uniform1i(prog.u.uTex, 0);
      gl.uniform2f(prog.u.uTexel, 1 / origen.w, 1 / origen.h);
      if (extra) extra(prog);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }

    const escenaApi = {
      ok: true, cam, color, linea, sprite, proyectar, forma: { BX, BY, BZ, RX, SEP, centroHemi, CEREBELO, puntoCerebelo },
      /** Recibe /geometria.bin: «BHG1», cantidad de secciones, sus largos y los números (f32). */
      geometria(buffer) {
        const dv = new DataView(buffer);
        if (dv.getUint32(0, true) !== 0x31474842) throw new Error('geometría con formato desconocido');
        const n = dv.getUint32(4, true);
        let desde = 8 + n * 4;
        const destinos = [corteza, mesa.fija, mesa.arcos, mesa.guiones, mesa.giro];
        for (let i = 0; i < n && i < destinos.length; i++) {
          const largo = dv.getUint32(8 + i * 4, true);
          llenar(destinos[i], new Float32Array(buffer, desde, largo));
          desde += largo * 4;
        }
      },
      get ojo() { return ojo; }, get der() { return der; }, get arr() { return arr; }, get escalaProy() { return escalaProy; },
      tamano(w, h, dpr) {
        cssW = Math.max(1, w); cssH = Math.max(1, h);
        const esc = Math.min(dpr || 1, 2);
        const pw = Math.max(2, Math.round(cssW * esc)), ph = Math.max(2, Math.round(cssH * esc));
        if (pw === W && ph === H) return;
        W = pw; H = ph;
        canvas.width = W; canvas.height = H;
        rehacer(W, H);
      },
      /** Empieza un cuadro: vacía los buffers dinámicos y deja lista la cámara. */
      empezar() { ln = 0; sn = 0; actualizarCamara(); },
      /** Dibuja todo lo acumulado con linea()/sprite() más la corteza, la mesa y el polvo. */
      dibujar(t, opciones = {}) {
        // Polvo.
        const polvoCol = [0.25, 0.75, 1.0];
        for (const q of polvo) {
          const y = -BY * 1.35 + ((q.y0 + t * q.v) % 1) * BY * 2.9;
          sprite([q.x + Math.sin(t / q.t + q.y0 * 6) * 30, y, q.z], polvoCol, q.b * Math.sin(((q.y0 + t * q.v) % 1) * Math.PI), 9, 6);
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER, msaa ? msaa.f : escena.f);
        gl.viewport(0, 0, W, H);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.enable(gl.BLEND);
        gl.blendFunc(gl.ONE, gl.ONE);

        const niebla = [cam.dist - BZ * 0.9, cam.dist + BZ * 1.4];
        const escaneo = BY * 1.05 - ((t * 0.07) % 1) * BY * 2.6;
        const L = P.linea;
        gl.useProgram(L.p);
        gl.uniformMatrix4fv(L.u.uVP, false, VP);
        gl.uniform3fv(L.u.uOjo, ojo);
        gl.uniform2fv(L.u.uNiebla, niebla);
        gl.uniform1f(L.u.uEscaneo, escaneo);
        // Ondas: [radio, fuerza, ancho, -] y su color; las que sobran quedan en cero.
        const ondas = new Float32Array(16), ondaCol = new Float32Array(12);
        (opciones.ondas || []).slice(0, 4).forEach((o, i) => {
          ondas.set([o.radio, o.fuerza, o.ancho || 55, 0], i * 4);
          ondaCol.set(o.color, i * 3);
        });
        for (let i = 0; i < 4; i++) if (!ondas[i * 4 + 2]) ondas[i * 4 + 2] = 1;
        gl.uniform4fv(L.u['uOndas[0]'], ondas);
        gl.uniform3fv(L.u['uOndaCol[0]'], ondaCol);
        gl.uniform3fv(L.u.uNucleo, opciones.nucleo || [0, 0, 0]);
        const lineas = (vao, modelo, fresnel, brillo = 1) => {
          if (!vao.n) return;
          gl.uniformMatrix4fv(L.u.uModelo, false, modelo);
          gl.uniform1f(L.u.uFresnel, fresnel);
          gl.uniform1f(L.u.uBrillo, brillo);
          gl.bindVertexArray(vao.vao);
          gl.drawArrays(gl.LINES, 0, vao.n);
        };
        const k = opciones.cortezaK ?? 1;
        if (k > 0) lineas(corteza, IDENT, 1, k);
        // La mesa gira más rápido cuando Claude trabaja (fase acumulada afuera).
        const fase = opciones.fase ?? t;
        const mk = opciones.mesaK ?? 1;
        lineas(mesa.fija, IDENT, 0, mk);
        lineas(mesa.arcos, rotY(fase * 0.12), 0, mk);
        lineas(mesa.guiones, rotY(-fase * 0.05), 0, mk);
        lineas(mesa.giro, rotY(fase * 0.08), 0, mk);
        if (ln) {
          gl.bindBuffer(gl.ARRAY_BUFFER, dinLineas.buf);
          gl.bufferData(gl.ARRAY_BUFFER, lv.subarray(0, ln * 10), gl.STREAM_DRAW);
          dinLineas.n = ln;
          lineas(dinLineas, IDENT, 0);
        }
        if (sn) {
          const S = P.sprite;
          gl.useProgram(S.p);
          gl.uniformMatrix4fv(S.u.uVP, false, VP);
          gl.uniform1f(S.u.uEscala, escalaProy * (H / cssH));
          gl.uniform3fv(S.u.uOjo, ojo);
          gl.uniform2fv(S.u.uNiebla, niebla);
          gl.uniform1f(S.u.uTiempo, t);
          gl.bindVertexArray(dinSprites.vao);
          gl.bindBuffer(gl.ARRAY_BUFFER, dinSprites.buf);
          gl.bufferData(gl.ARRAY_BUFFER, sv.subarray(0, sn * 9), gl.STREAM_DRAW);
          gl.drawArrays(gl.POINTS, 0, sn);
        }
        gl.disable(gl.BLEND);
        if (msaa) {
          gl.bindFramebuffer(gl.READ_FRAMEBUFFER, msaa.f);
          gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, escena.f);
          gl.blitFramebuffer(0, 0, W, H, 0, 0, W, H, gl.COLOR_BUFFER_BIT, gl.NEAREST);
        }

        // Bloom.
        gl.bindVertexArray(vaoVacio);
        if (mips.length) {
          pasada(P.pre, escena, mips[0], (p) => gl.uniform1f(p.u.uUmbral, flotante ? 1.0 : 0.6));
          for (let i = 1; i < mips.length; i++) pasada(P.bajar, mips[i - 1], mips[i]);
          gl.enable(gl.BLEND);
          gl.blendFunc(gl.ONE, gl.ONE);
          for (let i = mips.length - 1; i > 0; i--) pasada(P.subir, mips[i], mips[i - 1]);
          gl.disable(gl.BLEND);
        }

        // Composición final.
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.viewport(0, 0, W, H);
        const F = P.final;
        pantalla(F);
        gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, escena.t); gl.uniform1i(F.u.uEscena, 0);
        gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, (mips[0] || escena).t); gl.uniform1i(F.u.uBloom, 1);
        gl.uniform2f(F.u.uRes, W, H);
        gl.uniform1f(F.u.uTiempo, t);
        gl.uniform1f(F.u.uBloomK, mips.length ? 0.6 : 0);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.activeTexture(gl.TEXTURE0);
      },
    };
    return escenaApi;
  }

  return { crear, color, forma: { BX, BY, BZ, RX, SEP, centroHemi, CEREBELO, puntoCerebelo } };
})();
