# Código de terceros

## 100x-engineer-skill (skills `100x`, `100x-*` y `prove-it`)

- Origen: https://github.com/DeadInternetStudios/100x-engineer-skill
- Commit copiado: `b147169877c1f0036d773163e085feeeb9616174` (versión 0.1.5)
- Licencia: MIT, Copyright (c) 2026 Dead Internet Studios. Texto completo en `skills/100x/LICENSE`;
  lo que ellos tomaron de pstack (MIT, Lauren Tan) está en `skills/100x/NOTICE.md`.
- Copiado sin cambios en `skills/`. Las skills llaman al CLI `100x` (Node 22+), que NO viene con BrainHUD:
  instálalo desde su repositorio. Sin él, las skills se ven en el cerebelo pero no pueden correr.
- No se copió `vendor/unslop-text` (otro proyecto empaquetado aparte).

## anatomy (skill `anatomy` y hologramas del HUD)

- Origen: https://github.com/wheresryan22/anatomy
- Commit copiado: `1482e8469b0a9e0d8cc18ea2740a01423d29ae80`
- Licencia: MIT, Copyright (c) 2026 Ryan. Texto completo en `skills/anatomy/LICENSE`.
- Copiado sin cambios: `SKILL.md`, `references/`, `kit/`, `scripts/` (sin sus pruebas `*.test.mjs`) y las fuentes de
  `examples/` (sin los PDF ni las páginas generadas, salvo `push-button`, `dial-indicator` y `desk-computer`, que el HUD
  muestra como hologramas de ejemplo). Necesita Node 20.10+ y, para sus verificaciones, Chrome o Chromium.
- `skills/anatomy/examples/reactor-nucleo/` NO viene de anatomy: es un ejemplo propio de BrainHUD hecho con su kit
  (el modelo que sale al pedir «explícame en 3D cómo funciona el núcleo de un reactor»).
