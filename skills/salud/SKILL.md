---
name: salud
description: Revisa la memoria de Claude Code — enlaces a notas que no existen, memorias que MEMORY.md no lista, encabezados incompletos, índice demasiado largo, memorias casi iguales — y propone arreglos.
allowed-tools:
  - Bash("${CLAUDE_PLUGIN_ROOT}/bin/brainhud" salud*)
  - Bash("${CLAUDE_PLUGIN_ROOT}/bin/brainhud" parecidas*)
---

Corre `"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" salud` y explica los problemas en pocas líneas, de más grave a menos.

Qué puedes arreglar tú sin preguntar:
- Agregar a `MEMORY.md` una línea `- [Título](archivo.md) — gancho` para una memoria que no lista.
- Completar `name`, `description` y `metadata.type` en el encabezado de una memoria.

Qué tienes que preguntar antes:
- Borrar notas o enlaces (puede que la nota nombrada se haya renombrado).
- Recortar `MEMORY.md`: propón qué detalle pasar a su nota y espera el OK.
- Juntar dos memorias casi iguales (`casi_igual`): mira las dos con `"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" parecidas <nota>`,
  propón cuál queda y qué se le suma de la otra, y espera el OK. Para `partes_sueltas` basta con que una nombre a la
  otra (`[[otra]]`), eso sí puedes hacerlo.

Después de arreglar, corre `"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" indexar --silencioso` para que la búsqueda lo vea.
