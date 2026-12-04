# BrainHUD desde cero

Objetivo: que cualquier persona instale BrainHUD y el cerebro funcione sin configurar nada, en Windows, macOS y
Linux, aunque no tenga memorias, ni proyectos en el Escritorio, ni Rust instalado de antemano.

Cada vuelta de trabajo audita una parte, arregla lo más importante y lo prueba con una carpeta de datos y un HOME
vacíos (`BRAINHUD_DATOS`, `HOME` y `USERPROFILE` temporales).

## Pendientes

(Ninguno.)

## Decisiones

- **Idioma:** la interfaz y los mensajes son en español; la búsqueda entiende español e inglés (diccionario de
  sinónimos y raíces de ambos). Traducir la interfaz queda fuera de este objetivo.

## Hecho

- **Dónde están los proyectos (vuelta 1).** `raices_proyectos` de fábrica ya no es `~/Desktop` fijo: son las carpetas
  que existan entre Desktop/Escritorio (también dentro de OneDrive y el `XDG_DESKTOP_DIR` de Linux), `~/code`,
  `~/dev`, `~/Developer`, `~/projects`, `~/src`, `~/repos`, `~/git`, `~/workspace`, `~/source/repos`,
  `~/Documents/GitHub`… Además (`carpetas_de_claude`, prendido de fábrica) se suman como proyectos las carpetas
  donde la persona ya usó Claude Code: la `cwd` de sus charlas guardadas en `~/.claude/projects/*/*.jsonl` y la de
  cada sesión nueva (el hook de inicio la anota y, si es nueva, indexa en ese momento). Sube de una subcarpeta a la
  que tiene `.git` o un marcador; nunca toma la carpeta personal ni una que solo agrupa proyectos. Probado con una
  casa vacía inventada: encontró `~/code/miapp`, `~/otros/app2` (por una charla) y `~/tercero` (por el hook).
  Prueba `encuentra_proyectos_sin_configurar`.
- **Instalar sin binario (vuelta 2).** `.mcp.json` y las skills llaman a `bin/brainhud` sin extensión: en Windows
  lo resuelven solos a `brainhud.exe` (Node y Git Bash, probado) y en macOS/Linux es el binario. Si falta, el hook de
  inicio (`bin/brainhud.sh`) lo compila en segundo plano con `cargo` y le avisa a Claude que estará listo en la
  próxima sesión; si no hay Rust, le dice qué instalar. Probado en un clon limpio: sin Rust da el aviso; con Rust
  compiló en 42 s y el MCP arrancó desde `bin/brainhud`. Para quien no quiere Rust, `.github/workflows/publicar.yml`
  arma con cada etiqueta `vX.Y.Z` un `.zip` por sistema (Windows, macOS arm64/x64, Linux) con el binario ya en `bin/`.
- **Primera sesión (vuelta 3).** Si nunca se indexó, el hook de inicio le dice a Claude que BrainHUD se acaba de
  instalar y está indexando en segundo plano (y que se lo cuente al usuario en una línea). Si ya indexó y no encontró
  ni proyectos ni notas, le explica cómo sumar carpetas y que cada sesión abierta en un proyecto lo suma sola. Las
  herramientas MCP anteponen «indexando por primera vez, resultados incompletos» o «todavía no indexó nada» para que
  un «no encontré nada» no se lea como «no existe». Probado con una casa vacía: los tres mensajes salen.
- **HUD con base vacía (vuelta 4).** Con el cerebro vacío el lienzo ya no queda en blanco: una tarjeta explica el
  caso. Si nunca se indexó, ofrece «Indexar ahora» y muestra qué carpetas se van a mirar. Mientras indexa por primera
  vez, muestra un indicador de progreso y las carpetas. Si se indexó y no hay nada, explica cómo llenarlo: abrir
  Claude Code en un proyecto, sumar carpetas en `raices_proyectos` (con la ruta real de `config.json`) o anotar
  memorias. `/api/estado` devuelve las raíces y la ruta de la config, y el latido del flujo en vivo refresca el
  estado cuando empieza o termina un indexado. Probado en Chrome con una casa vacía: los tres estados se ven y la
  tarjeta se va sola cuando aparece el primer proyecto.
- **macOS y Linux (vuelta 5).** El navegador se abre con `open` (macOS), `xdg-open` o, en WSL, `wslview`; si nada
  funciona, se imprime la dirección. El HUD en segundo plano y el indexado que lanzan los hooks corren en su propio
  grupo de procesos (`process_group(0)`), así no mueren cuando se cierra la terminal o el hook. Esta máquina no puede
  compilar para Unix (Docker sin motor Linux, sin WSL), así que `.github/workflows/pruebas.yml` corre en Windows,
  macOS y Linux las pruebas, clippy con `-D warnings` y un humo desde cero (casa vacía → hook de inicio → indexar →
  buscar código → HUD en segundo plano). El humo, corrido aquí en Windows, destapó un fallo real:
  `brainhud indexar` daba error si el indexado de la primera sesión seguía en curso; ahora espera a que termine.
- **`brainhud estado` como diagnóstico (vuelta 6).** Ahora dice versión, carpeta de datos, si existe `config.json`
  (y cómo crearlo), edad del índice o si está indexando, cada raíz con ✓/✗ y cuántos proyectos salieron de ella,
  cuántas carpetas de Claude Code se suman, si existe la carpeta de Claude y cuántas memorias tiene, y una lista
  «Qué falta» (nunca se indexó, raíz inexistente, sin proyectos, sin notas, sin aprendizaje porque faltan los hooks).
  Probado con una casa vacía, una con un proyecto y una memoria, y la base real.
- **Lenguajes sin marcador (vuelta 6).** Un proyecto sin marcadores (solo `.git`) toma sus lenguajes de los archivos
  que se indexaron: hasta 3, cada uno con al menos el 10 % de los archivos. Probado: una carpeta con `.git`, tres
  `.py` y un `.js` sale como `[python, javascript]`. Prueba `lenguajes_por_archivos`.
- **Instrucciones para otros (vuelta 7).** El README ya no asume que el lector es el autor: dos formas de instalar
  (`.zip` publicado sin Rust, o clon que se compila solo en la primera sesión), requisitos por sistema, qué se indexa
  la primera vez y de dónde, qué pasa si no hay memorias, `brainhud estado` para ver qué falta, cómo desinstalar y
  borrar los datos, la tabla de configuración con los valores de fábrica nuevos (`carpetas_de_claude`,
  `max_archivos_proyecto`) y ejemplos sin nombres de proyectos propios.

## Lo que no se pudo probar aquí

- macOS y Linux de verdad: esta máquina no tiene WSL ni un Docker con motor Linux. Lo cubre
  `.github/workflows/pruebas.yml` (pruebas, clippy y humo desde cero en los tres sistemas) en cuanto el repo esté en
  GitHub; las ramas `#[cfg(unix)]` (`process_group`, `open`/`xdg-open`/`wslview`) solo se compilan allí.
- La publicación de `.zip` (`publicar.yml`) no corrió nunca: necesita el repo en GitHub y una etiqueta `vX.Y.Z`.
