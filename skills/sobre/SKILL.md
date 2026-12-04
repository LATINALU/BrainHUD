---
name: sobre
description: Junta todo lo que la memoria sabe de un tema — notas a leer primero (con líneas), decisiones anotadas, código citado, código propio reutilizable y skills que aplican. Úsalo antes de empezar una tarea sobre algo que puede estar anotado y cuando el usuario pregunte qué se sabía o decidió de un tema o proyecto.
argument-hint: "[tema]"
allowed-tools:
  - mcp__plugin_brainhud_brainhud__sobre
  - Bash("${CLAUDE_PLUGIN_ROOT}/bin/brainhud" sobre*)
---

Busca en la memoria: **$ARGUMENTS**

Usa la herramienta MCP `sobre` con `tema` = el tema y `carpeta` = la carpeta de trabajo actual (o corre
`"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" sobre $ARGUMENTS`).

Cómo usar lo que devuelve:

- **Para leer primero:** abre esas notas con Read en el tramo `:desde-hasta` antes de tocar nada.
- **Decisiones anotadas:** son reglas o preferencias del usuario; respétalas salvo que el usuario diga otra cosa.
- **Código que citan esas notas:** compruébalo en el archivo antes de afirmar algo; las notas pueden estar viejas.
- **Código propio que se podría reutilizar:** si la tarea es implementar algo, sigue con `/brainhud:reusar`.
- **Skills que aplican:** cárgalas si vienen al caso.
- Si no encontró nada, dilo en una línea y sigue con la tarea.
