---
name: indexar
description: Vuelve a indexar la memoria, la documentación, el código de los proyectos y las skills (solo lo que cambió). Úsalo después de crear un proyecto nuevo o de cambios grandes, o si BrainHUD no encuentra algo que debería.
argument-hint: "[proyecto, opcional]"
disable-model-invocation: true
allowed-tools:
  - Bash("${CLAUDE_PLUGIN_ROOT}/bin/brainhud" indexar*)
  - Bash("${CLAUDE_PLUGIN_ROOT}/bin/brainhud" estado*)
---

Si se dio un proyecto ("$ARGUMENTS"), corre `"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" indexar --proyecto $ARGUMENTS`;
si no, `"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" indexar`. Luego `"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" estado` y
resume en una línea qué cambió.

Qué se indexa y qué no se configura en `~/.brainhud/config.json` (`brainhud config` lo muestra):
`raices_proyectos`, `proyectos_extra`, `excluir_proyectos`, `excluir_rutas`, `documentos_extra`, `carpetas_skills`.
