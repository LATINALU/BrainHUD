---
name: proyectos
description: Lista los proyectos del usuario que BrainHUD conoce (lenguajes, tamaño, notas) o muestra la ficha de uno con sus notas y piezas principales. Úsalo cuando el usuario pregunte qué proyectos tiene, en cuál hizo algo, o para orientarse en un proyecto antes de trabajar.
argument-hint: "[nombre del proyecto, opcional]"
allowed-tools:
  - mcp__plugin_brainhud_brainhud__proyectos
  - Bash("${CLAUDE_PLUGIN_ROOT}/bin/brainhud" proyectos*)
---

Usa la herramienta MCP `proyectos` (con `nombre` = "$ARGUMENTS" si se dio uno), o corre
`"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" proyectos $ARGUMENTS`.

Resume en pocas líneas: qué es, en qué lenguaje, sus piezas principales con `archivo:línea` y las notas que conviene
leer. No inventes nada que no esté en la ficha.
