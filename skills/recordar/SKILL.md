---
name: recordar
description: Al terminar una pieza reutilizable o una decisión importante, la deja anotada en la memoria de Claude Code (nota + línea en MEMORY.md) para que BrainHUD la encuentre en otros proyectos. Úsalo cuando el usuario diga "recuerda esto", "anótalo" o al cerrar un sistema que se podría reusar.
argument-hint: "[qué recordar]"
allowed-tools:
  - mcp__plugin_brainhud_brainhud__sobre
  - Bash("${CLAUDE_PLUGIN_ROOT}/bin/brainhud" sobre*)
---

Quiere recordar: **$ARGUMENTS**

1. Antes de escribir, busca con `sobre` si ya hay una nota del tema: si existe, **actualízala** en vez de crear otra.
2. Escribe la nota en la carpeta de memoria de Claude Code, con este encabezado:

   ```markdown
   ---
   name: <slug-corto>
   description: <una línea que diga cuándo sirve>
   metadata:
     type: project | feedback | reference | user
   ---
   ```

   En el cuerpo: qué es, **dónde está el código** (`ruta/absoluta:línea` de las piezas clave), cómo se usa, y para
   decisiones, **Why:** y **How to apply:**. Enlaza notas relacionadas con `[[nombre]]`.
3. Agrega a `MEMORY.md` una línea corta: `- [Título](archivo.md) — gancho`.
4. No guardes secretos, contraseñas ni datos personales de terceros.

BrainHUD reindexa la nota al instante (hook) y la próxima búsqueda ya la encuentra.
