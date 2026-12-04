# Código de terceros

## 100x-engineer-skill (skills `100x`, `100x-*` y `prove-it`)

- Origen: https://github.com/DeadInternetStudios/100x-engineer-skill
- Commit copiado: `b147169877c1f0036d773163e085feeeb9616174` (versión 0.1.5)
- Licencia: MIT, Copyright (c) 2026 Dead Internet Studios. Texto completo en `skills/100x/LICENSE`;
  lo que ellos tomaron de pstack (MIT, Lauren Tan) está en `skills/100x/NOTICE.md`.
- Copiado sin cambios en `skills/`. Las skills llaman al CLI `100x` (Node 22+), que NO viene con BrainHUD:
  instálalo desde su repositorio. Sin él, las skills se ven en el cerebelo pero no pueden correr.
- No se copió `vendor/unslop-text` (otro proyecto empaquetado aparte).

## ECC (Everything Claude Code) — no se copia nada

- Origen: https://github.com/affaan-m/ECC (MIT). Plugin aparte: BrainHUD no trae su código.
- BrainHUD solo **lee** lo que ECC deja en disco si está instalado: instintos (`ecc-homunculus/…/instincts`) y
  costos (`~/.claude/metrics/costs.jsonl`). El formato se interpreta en `crates/dominio/src/ecc.rs`.

## CLI-Anything — no se copia nada

- Origen: https://github.com/HKUDS/CLI-Anything (Apache-2.0). Plugin aparte (`cli-anything@cli-anything`).
- BrainHUD solo comprueba que esté instalado y ofrece instalarlo (`brainhud dependencias`).

