---
name: hud
description: Abre el HUD de BrainHUD en el navegador — el mapa en vivo de la memoria (hemisferio izquierdo) y los proyectos (derecho), con búsqueda, salud, lo aprendido y lo que Claude va tocando en cada charla. Úsalo cuando el usuario quiera ver o explorar su memoria o su código de forma visual.
disable-model-invocation: true
allowed-tools:
  - Bash("${CLAUDE_PLUGIN_ROOT}/bin/brainhud" hud*)
---

Abre el HUD:

```
"${CLAUDE_PLUGIN_ROOT}/bin/brainhud" hud --fondo
```

El servidor queda en segundo plano (solo en 127.0.0.1) y abre el navegador; se apaga solo cuando no queda ninguna pestaña
abierta por 10 minutos. Si ya estaba abierto, vuelve a abrir la pestaña. Dile al usuario la dirección que imprimió, sin
la clave (`?t=…`), y que el mapa se mueve en vivo mientras trabajas: cada archivo que lees o editas late en el mapa y
aparece en el río de abajo.
