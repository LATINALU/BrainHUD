# BrainHUD

**Una memoria universal para tus agentes de IA, en Rust.** BrainHUD junta lo que tus agentes aprendieron de ti (las
memorias e instrucciones de Claude Code, Codex, Gemini CLI, Antigravity, OpenCode, Devin/Windsurf, Cline…), las
reglas de cada proyecto (`AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.cursor/rules`, `.github/copilot-instructions.md`…) y
**el código de todos tus proyectos**, y se lo da a cualquier agente por MCP justo cuando lo necesita: para que
reutilice lo que ya hiciste, respete lo que decidiste y no vuelva a averiguar lo que ya está anotado. Lo que un agente
aprende (`recordar`) lo saben todos los demás.

- **Local y con permiso.** Recién instalado no lee nada tuyo: te pregunta qué carpetas y qué memorias puede usar
  (`brainhud iniciar`, la pantalla de bienvenida del HUD o tu propio agente en la charla). Todo queda en
  `~/.brainhud`; nada se sube a ningún lado. `brainhud permiso --revocar` borra el índice.
- **Cualquier agente.** `brainhud instalar` lo conecta con Codex, Gemini CLI, Antigravity, Cursor, Devin Local,
  GitHub Copilot, Cline, Roo Code, OpenCode, Kilo Code, NodeCode y Zed (y con Claude Code como plugin, con hooks).
- **También desde otra máquina.** `brainhud serve` comparte, en solo lectura y por tu red privada (Tailscale), solo los
  proyectos que elijas con un agente que vive en otra computadora o VM. Ver [Acceso remoto](#acceso-remoto-un-agente-en-otra-máquina).

| Recién instalado: no lee nada hasta que tú eliges | Con uso real: 20 proyectos, 250 mil símbolos y agentes trabajando |
|---|---|
| ![El HUD con el cerebro vacío: pantalla «Crea tu cerebro» con las carpetas y memorias que se pueden permitir](docs/img/cerebro-vacio.jpg) | ![El HUD de un cerebro muy usado: proyectos como hexágonos, el núcleo pensando, archivos de la sesión a la izquierda y el flujo de acciones del agente a la derecha](docs/img/cerebro-en-uso.jpg) |

*La segunda captura usa un cerebro de demostración armado con 20 repositorios públicos de herramientas para agentes y
sesiones simuladas; tu cerebro se ve igual, con tus proyectos.*

## Novedades de la 0.7.8

- **Bóveda de contexto con varias PCs: ya no se pisan entre ellas.** Cada PC recuerda cómo dejó cada archivo la última
  vez que subió o bajó, y al subir decide archivo por archivo:
  - si solo cambió en esta PC, se sube;
  - si solo cambió en otra, no se pisa: se queda en el repo y se trae a esta PC;
  - si cambió en las dos, los índices `MEMORY.md` se combinan sin perder ninguna entrada, y en el resto gana la
    versión más nueva. Lo de esta PC que se reemplaza queda respaldado en `~/.brainhud/contexto-respaldo`.

  Los cambios de saltos de línea o de espacios al final ya no cuentan como cambio. Lo que en esta PC tiene secretos
  tapados o líneas excluidas no se trae, para no borrarlos aquí.

## Novedades de la 0.7.7

- **Lanzador de terminal: acceso «BrainHUD» en el escritorio.** Al instalar las dependencias (`brainhud dependencias --instalar`) se crea un
  acceso directo que abre **Windows Terminal** con el perfil de BrainHUD: `cmd` con la Nerd Font, la paleta One Half
  Dark y 150 columnas, para que la consola se vea completa (la consola clásica de `cmd` no dibuja el estilo
  powerline).
  - Si Windows Terminal ya está instalado, solo se le agrega el perfil, sin tocar tu configuración.
  - Si no está (Windows LTSC, servidores), se baja la versión portable 1.25.3131.0 de Microsoft a
    `~/.brainhud/terminal`, sin administrador. Antes de abrirla se comprueba su SHA-256: si no coincide, no se usa.
- **Bóveda de contexto: tu contexto en un repo privado de GitHub** (`brainhud contexto`), para una PC nueva sin copiar el código ni el
  índice. Sube:
  - tus notas de memoria (de BrainHUD y de Claude Code);
  - las fichas de tus proyectos y de los de terceros;
  - tus skills propias.

  La primera vez solo te muestra la lista exacta de lo que subiría y de lo que queda fuera. Desde que la aceptas, se
  sube sola al cerrar cada sesión. Ver [Bóveda de contexto](#bóveda-de-contexto-otra-pc).

## Novedades de la 0.7.6

- **Tareas en segundo plano, a la derecha de la consola.** Cada comando, agente, monitor o flujo que sigue corriendo
  aparece en su propio tramo, con el color de su tipo y el tiempo que lleva:
  - comandos, amarillo;
  - agentes, azul;
  - monitores, cian;
  - flujos, magenta.

  Entra cuando la herramienta pasa a segundo plano y sale en cuanto llega su aviso de fin o se detiene. Se ven las 3
  más recientes; el resto se cuenta como «+N». Como toda la consola, no gasta tokens.
- **Primeras pruebas del plugin.** `claude plugin test .` comprueba qué llamadas dejan una tarea, el aviso de fin, el
  tope de la lista y el tiempo que se muestra.

  ![La consola de BrainHUD en estilo powerline: arriba el cerebro, las neuronas de colores, la leyenda, el proyecto y la rama; abajo la mente al 41 %, los límites de 5 h y 7 días, la caché caliente, el costo y la acción en curso, y a la derecha tres tareas en segundo plano con su tiempo](docs/img/consola-powerline.png)

  ![La misma consola en estilo simple, para la consola clásica: texto con color y emojis en lugar de tramos, con dos tareas en segundo plano a la derecha](docs/img/consola-simple.png)

  *Reproducción de la consola con datos de demostración, dibujada con la fuente que trae BrainHUD y la paleta One
  Half Dark; en tu terminal se ve con tus colores y tus datos.*

## Novedades de la 0.7.5

- **Gran mejora: BrainHUD instalado directamente en Muse.** Además de conectarse a tu PC por la red, ahora puedes
  instalar BrainHUD en la misma máquina donde trabaja Muse (o cualquier agente en una VM o servidor). Ya funciona así
  con Muse, instalado en su PC interna. Es aún más eficiente:
  - **Responde en local, en milisegundos.** El servidor MCP corre al lado del agente (`brainhud mcp`, por stdio), sin
    viajes por la red.
  - **No depende de tu PC.** Ni de que esté encendida ni de Tailscale: Muse tiene su propio cerebro con sus proyectos.
  - **Todas las herramientas.** También `recordar` directo, sin pasar por la bandeja de revisión del acceso remoto.
  - **Sin Rust.** Se baja el `.zip` de Linux, macOS o Windows de [Releases](https://github.com/TheosKek/BrainHUD/releases);
    la instalación limpia en Linux se prueba en cada versión.

  Paso a paso en [Instalarlo directamente en la máquina del agente](#instalarlo-directamente-en-la-máquina-del-agente-muse-una-vm-un-servidor).
- **Conexión con Muse y con cualquier agente en otra máquina.** `brainhud serve` publica tu cerebro por MCP sobre HTTP
  para un agente que vive en otra computadora o VM, como Muse, por tu red privada (Tailscale). Solo comparte los
  proyectos que elijas, en solo lectura, con claves revocables al instante y los secretos tapados. Lo que el agente
  remoto quiere `recordar` llega a tu bandeja para que lo apruebes. Paso a paso en [docs/REMOTO.md](docs/REMOTO.md) y
  en [Acceso remoto](#acceso-remoto-un-agente-en-otra-máquina).
- **La consola de Claude Code, con los colores de BrainHUD.** El plugin trae su propia barra de estado, dibujada en la
  terminal y **sin gastar un solo token**:
  - **Proyecto y rama de git.**
  - **Mente:** cuánto contexto queda. Cuando se llena, te sugiere un `/compact`.
  - **Límites:** de 5 horas y semanal.
  - **Caché del prompt:** caliente, con los minutos que le quedan, o fría.
  - **Costo estimado y agentes trabajando.**
  - **Qué se está haciendo ahora mismo.**
  - **Las neuronas:** cada acción enciende una con el color de su tipo:
    - memoria, magenta;
    - leer, cian;
    - editar, verde;
    - shell, amarillo;
    - agentes, azul;
    - fallos, rojo.
  - **El indicador de trabajo** lleva el cerebro 🧠 y dice si está pensando, escribiendo o trabajando.
  - **`/cerebro`** resume la sesión: acciones, consultas a la memoria, recuerdos guardados y archivos editados.
  - **Estilo powerline** de tramos de color en terminales modernas con Nerd Font; estilo simple en la consola clásica.
    `BRAINHUD_CONSOLA=powerline|simple` lo fuerza.
- **Nerd Font incluida.** JetBrains Mono Nerd Font (licencia OFL) viene dentro del binario. Si falta, BrainHUD la
  instala para tu usuario, sin administrador ni internet, y en Windows queda lista sin reiniciar.
- **Catálogo de arquitecturas.** Trae las 17 arquitecturas más usadas y te recomienda la adecuada para tu proyecto.
  `aplicar` crea las capas, las reglas del guardián y `ARQUITECTURA.md` sin pisar nunca un archivo que ya exista. Ver
  [Catálogo de arquitecturas](#catálogo-de-arquitecturas).
- **Respaldos de tu cerebro.** `brainhud respaldo crear | lista | verificar | restaurar | podar` respalda la memoria, la
  config y lo aprendido. Cada archivo lleva su huella SHA-256 y restaurar ensaya antes de tocar nada. El respaldo es
  automático una vez al día: se guardan 7 diarios y 4 semanales, y los manuales no se borran nunca.
- **Dependencias a la vista.** Al iniciar, revisa también Git, Node.js y Python, y lo que falta te lo muestra en
  pantalla, no solo al agente.
- **Sin revisiones caras a escondidas.** La regla del núcleo pide al agente que no lance revisores de código por su
  cuenta. Verifica él mismo y te pregunta una vez, antes del commit, si quieres una revisión experta.
- **Más estable.** Más pila para los hilos de indexado, lo que evita caídas de `serve` en repositorios grandes.
  Permisos correctos con configs viejas y escritura atómica de la configuración.

## Novedades de la 0.7.1

- **Acceso remoto (`brainhud serve`).** El MCP de siempre, ahora por HTTP para un agente en otra máquina: índice
  aparte solo con los proyectos que compartes (lo demás ni existe para el servidor), claves con huella SHA-256
  revocables al instante, secretos fuera (archivos `.env`/llaves y tokens tapados en el texto), límite de pedidos y
  auditoría sin contenido. Guía paso a paso en [docs/REMOTO.md](docs/REMOTO.md).
- **Notas desde agentes remotos con tu visto bueno.** Lo que un agente remoto quiere `recordar` llega a una bandeja
  (`brainhud bandeja`): tú lo apruebas o lo rechazas, ves si ya tenías algo parecido y queda firmado con su origen.
- **Binarios listos para Windows, macOS (Apple Silicon e Intel) y Linux** en
  [Releases](https://github.com/TheosKek/BrainHUD/releases), con `SHA256SUMS.txt`. Cada release se prueba instalándola
  en un Linux limpio, sin Rust: bajar, iniciar, indexar y buscar en español.
- **Menos ruido en el contexto.** Las fichas que BrainHUD escribe solo de cada proyecto ya no salen como «parecidas» a
  todo y en `sobre` piden de verdad hablar del tema.
- **Lenguaje correcto de cada proyecto.** Sale de sus archivos de código reales: un `package.json` de herramientas ya
  no hace pasar por JavaScript a un proyecto Python.
- **Arranque más claro.** `brainhud estado` dice qué hacer si el índice sigue vacío tras `iniciar`.

## Empezar

**Sin Rust:** baja el `.zip` de tu sistema desde [Releases](https://github.com/TheosKek/BrainHUD/releases), ábrelo y
usa `bin/brainhud` (en Windows, `bin\brainhud.exe`). **Con Claude Code:** instálalo como plugin (ver [Instalar](#instalar)).

```
brainhud iniciar          # elige qué carpetas de proyectos y qué memorias de agentes puede leer
brainhud iniciar --carpeta ~/code   # lo mismo sin preguntas (scripts e instalaciones automáticas)
brainhud instalar         # lista tus agentes; `brainhud instalar --todos` los conecta (con respaldo de cada archivo)
brainhud hud              # el cerebro en vivo en el navegador
```

El HUD se abre solo al iniciar cualquier editor de IA conectado (Claude, Windsurf, Devin, NodeCode, OpenCode, Codex…),
sin abrir otra pestaña si ya hay una. Se apaga con `brainhud abrir-hud off` o con la casilla «Opciones» del HUD.

### Agentes

| Agente | Qué escribe `brainhud instalar <id>` | Instrucciones globales |
|---|---|---|
| Claude Code (`claude`) | plugin: MCP + hooks + skills (`claude plugin install`) | — |
| OpenAI Codex (`codex`) | `[mcp_servers.brainhud]` en `~/.codex/config.toml` | `~/.codex/AGENTS.md` |
| Gemini CLI (`gemini`) | `mcpServers` en `~/.gemini/settings.json` | `~/.gemini/GEMINI.md` |
| Google Antigravity (`antigravity`) | `mcpServers` en `~/.gemini/config/mcp_config.json` | `~/.gemini/GEMINI.md` |
| Cursor / Grok Build (`cursor`) | `mcpServers` en `~/.cursor/mcp.json` | `AGENTS.md` de cada proyecto |
| Devin Local / Windsurf (`devin`) | `mcpServers` en `%APPDATA%\devin\mcp_config.json` (`~/.config/devin/` en macOS/Linux) | `~/.devin/global_rules.md` |
| GitHub Copilot (`copilot`) | `mcpServers` (stdio) en `~/.copilot/mcp-config.json` | `AGENTS.md` / `.github/copilot-instructions.md` |
| Cline (`cline`) | `cline_mcp_settings.json` | `Documents/Cline/Rules` |
| Roo Code (`roo`) | `mcp_settings.json` | `~/.roo/rules` |
| OpenCode (`opencode`) | `mcp` (local) en `~/.config/opencode/opencode.json` | `~/.config/opencode/AGENTS.md` |
| Kilo Code (`kilo`) | `mcp` (local) en `~/.config/kilo/kilo.json` | `~/.config/kilo/AGENTS.md` |
| NodeCode (`nodecode`) | `mcp.servers` en `~/.nodecode/config.jsonc` | las instrucciones del propio servidor MCP |
| Zed (`zed`) | `context_servers` en su `settings.json` | `AGENTS.md` de Zed |
| Continue (`continue`) | muestra el bloque YAML para pegar | — |

Nunca reemplaza un archivo: lee lo que hay, agrega solo la entrada `brainhud`, guarda un `.brainhud-respaldo` del
original la primera vez y escribe de forma atómica (archivo temporal + renombrar: un corte nunca deja una
configuración a medias). Si el archivo tiene comentarios (JSONC) no lo toca y te muestra el bloque para pegarlo. Lo
que deja en las instrucciones va entre marcas `<!-- brainhud -->`. `brainhud desinstalar` lo quita de todos los
agentes a la vez (`brainhud instalar <id> --quitar`, de uno): devuelve tu archivo original byte a byte y borra los
que solo tenían lo de BrainHUD. El binario se copia a
`~/.brainhud/bin` para que las configuraciones no dependan de dónde esté el repositorio. **Devin en la nube** no puede
lanzar un programa de tu PC: usa Devin Local.

**Hooks en los agentes que los tienen** (Codex, Gemini CLI, Antigravity, Cursor, Devin Local, Copilot CLI):
`brainhud instalar` también registra sus hooks, como en Claude Code: al empezar la sesión, en cada pedido (contexto
automático), al editar un archivo (quién lo usa, qué pruebas correr, guardián de arquitectura) y al terminar. Archivos:
`~/.codex/hooks.json` (confíalos con `/hooks`), `hooks` en `~/.gemini/settings.json`, `~/.gemini/config/hooks.json`,
`~/.cursor/hooks.json`, `hooks` en la `config.json` de Devin y `~/.copilot/hooks/brainhud.json`. Cursor y Copilot no
dejan agregar contexto al pedido desde un hook: ahí solo se anota la actividad y el contexto va por MCP.

### La memoria universal

`recordar` (herramienta MCP) guarda una nota en `~/.brainhud/memory/` con el mismo formato que la memoria de Claude Code
(`name`, `description`, `metadata.type`: `feedback` para reglas, `project`, `user`, `reference`), firmada con el agente
que la escribió, y la indexa al momento: la próxima consulta de cualquier agente ya la ve. Si ya existe una nota con ese
nombre, le agrega una sección fechada.

## Qué hace

- **Indexa tus proyectos.** Cada carpeta de tus carpetas de código (o donde usaste Claude Code) con `Cargo.toml`, `package.json`, `pubspec.yaml`,
  `project.godot`, `pyproject.toml`, `.csproj`, `go.mod`… es un proyecto. De su código saca funciones, métodos, clases,
  structs, traits, interfaces, componentes, señales y constantes, con firma, comentario de documentación y
  `archivo:línea-línea`. Lenguajes: Rust, TypeScript, JavaScript, Dart, GDScript, Python, C#, Go, Java, Kotlin, C, C++
  y Lua, con **tree-sitter** (el árbol sintáctico real): final exacto de cada bloque, firmas de varias líneas, el
  comentario de documentación correcto, el contenedor (clase, `impl`, el `class_name` de un script de Godot) y sin las
  funciones locales que no son símbolos del archivo. Donde la gramática no entiende algo (sintaxis muy nueva), en esa
  zona completa con expresiones regulares. Respeta `.gitignore` y salta `node_modules`, `target`, `build`, `.godot`, `addons`, generados (`*.g.dart`,
  `*.min.js`…) y minificados.
- **Busca código para reutilizar** en español o en inglés: «guardar partida» encuentra `save_game`, «cobro» encuentra
  `payment` (diccionario de ~100 grupos de términos de programación). Parte `camelCase` y `snake_case`.
- **«Sobre» un tema:** qué notas leer primero (con el tramo de líneas), las decisiones anotadas que lo tocan, el código
  que esas notas citan, el código propio reutilizable y las skills que aplican. Un `MEMORY.md` que nombra una nota en
  una línea que coincide la trae (motivo «índice»).
- **Aprende de tu uso:** los hooks registran qué archivos lee y edita Claude en cada charla; lo que se usa junto queda
  unido y la nota que se suele leer con la primera aparece sola (motivo «aprendido»).
- **Notas parecidas:** cada nota es un vector TF-IDF de sus raíces (nombre y descripción pesan triple) y se comparan
  por coseno. `brainhud parecidas <nota>` dice de qué otras está cerca y qué palabras comparten; sin nota, lista los
  pares de memorias más parecidos. Cuando Claude crea una memoria que se parece a otra (≥ 35 %), el hook le avisa
  para que sume a la que ya existe en vez de duplicarla; el médico marca las memorias casi iguales (≥ 70 %) y las
  «partes de lo mismo» (`historial` y `historial_2`) que no se nombran. Dos `README.md` de proyectos distintos se
  parecen a propósito (misma plantilla) y no cuentan.
- **Contexto automático:** en cada pedido con al menos dos palabras de contenido, si la memoria conoce el tema
  (relevancia ≥ `umbral_contexto`), le pasa a Claude un resumen. Va con **presupuesto**: hasta 2 500 caracteres por
  pedido y 40 000 por sesión (`presupuesto` en `config.json`). Si no cabe, se quitan notas **enteras** (nunca a mitad
  de frase) y se avisa cuántas quedaron fuera; con la sesión llena, solo van las reglas del usuario.
- **Antes de leer o buscar:** si Claude va a leer **entero** un archivo de más de 32 KB que el índice conoce, recibe
  antes su mapa de símbolos con líneas para leer solo el tramo que necesita (una vez por archivo y sesión). A la
  **tercera** lectura o búsqueda seguida sin editar ni ejecutar nada, el índice responde con lo que ya sabe del patrón
  buscado (una vez por racha). El camino común no abre la base: solo un JSON de rachas en `~/.brainhud/rachas.json`.
- **HUD visual:** `brainhud hud` (o `/brainhud:hud`) abre en el navegador el mapa en vivo: la memoria en el
  hemisferio izquierdo y los proyectos y su código en el derecho. Cada archivo que Claude lee o edita late en el mapa,
  el salto de uno a otro deja el camino de la charla y abajo corre el «río» de los últimos 10 minutos por sesión. Busca
  temas o código y los resultados se iluminan con rayos del color de su motivo; un clic abre la nota (leída o con
  números de línea, y con sus parecidas), la ficha del proyecto o el archivo con sus símbolos y su código. Las notas
  parecidas que no se nombran se unen con un hilo rosa punteado.
- **Médico de la memoria:** enlaces rotos, memorias que `MEMORY.md` no lista, encabezados incompletos, índice que no
  entra en las 200 líneas que Claude lee al arrancar, memorias casi iguales. **Contra git y el código:** commits citados
  que no están en ningún repositorio, archivos de código que ya no existen, `archivo:línea` fuera del archivo y anclas
  corridas (el símbolo que la nota nombra hoy está en otra línea). `brainhud salud` (`--rapido` sin git).

## Arquitectura (DDD)

```
crates/
  dominio/          entidades (Nota, Proyecto, Simbolo, Habilidad), texto (raíces, sinónimos, cobertura),
                    búsqueda (puntaje, tramo, decisiones, código citado), aprendizaje, salud y puertos (traits)
  aplicacion/       casos de uso: Indexar (incremental y en paralelo), Sobre, BuscarCodigo, Proyectos, ArmarMapa,
                    RevisarSalud, RegistrarToque
  infraestructura/  config, fuente en disco, extractores (tree-sitter + regex), git, SQLite + FTS5
  cli/              binario `brainhud`: consola, servidor MCP (stdio), hooks y HUD web (hud/ + src/hud/)
```

El dominio no conoce SQLite ni el disco: la aplicación usa los puertos (`Almacen`, `FuenteConocimiento`,
`ExtractorSimbolos`) y la infraestructura los implementa. El texto se guarda en FTS5 ya normalizado por el dominio, así
que la misma regla parte y raíza al indexar y al buscar.

## Instalar

Con Claude Code se instala como plugin (abajo); con cualquier otro agente, baja o compila el binario y corre `brainhud iniciar` y `brainhud instalar`.

**Con una versión publicada (sin Rust).** Baja de [Releases](https://github.com/TheosKek/BrainHUD/releases) el `.zip`
de tu sistema (`windows-x64`, `macos-arm64`, `macos-x64`, `linux-x64`; las versiones con binarios empiezan en la 0.7.1),
comprueba su huella con `sha256sum -c SHA256SUMS.txt` (en Windows: `Get-FileHash`), descomprímelo donde quieras dejarlo
y regístralo:

```
claude plugin marketplace add /ruta/a/brainhud
claude plugin install brainhud@brainhud
```

**Desde el código (con Rust).** Clona el repositorio, regístralo igual y abre Claude Code: en la primera sesión el
plugin ve que falta el programa y lo compila solo en segundo plano (un par de minutos; el registro queda en
`bin/compilar.log`). Si prefieres compilarlo antes: `sh herramientas/construir.sh` (o
`powershell -File herramientas\construir.ps1`). Requisitos: [Rust](https://rustup.rs) estable y un compilador de C
(en Windows, las *Build Tools* de Visual Studio; en macOS, `xcode-select --install`), porque SQLite se compila adentro.

Cierra y vuelve a abrir Claude Code después de instalar.

### La primera vez

Recién instalado, BrainHUD no lee nada: el agente te ofrece crear tu cerebro (o corres `brainhud iniciar`, o usas la
pantalla de bienvenida del HUD) y eliges qué carpetas y qué memorias. Con eso indexa en segundo plano. Busca proyectos (carpetas con
`Cargo.toml`, `package.json`, `pubspec.yaml`, `project.godot`, `pyproject.toml`, `go.mod`, `.csproj`… o con `.git`) en:

- las carpetas habituales que existan en tu equipo: Escritorio (también dentro de OneDrive y el de Linux en otro
  idioma), `~/code`, `~/dev`, `~/Developer`, `~/projects`, `~/src`, `~/repos`, `~/git`, `~/workspace`,
  `~/source/repos`, `~/Documents/GitHub`…;
- cada carpeta donde ya usaste Claude Code (sale de tus charlas guardadas) y cada una donde abras una sesión nueva:
  se suma sola y se indexa en ese momento.

Las notas salen de la memoria de Claude Code (`~/.claude/projects/*/memory`), de tu `~/.claude/CLAUDE.md` y de los
`README`, `CLAUDE.md` y `docs/` de cada proyecto. Si todavía no tienes memorias, el cerebro empieza solo con código y
se llena a medida que Claude anota cosas (o con `/brainhud:recordar`).

Para ver qué encontró y qué falta: `brainhud estado` (dónde mira, cuántos proyectos salieron de cada carpeta, si hay
memoria y una lista «Qué falta»). El HUD (`/brainhud:hud`) también lo explica si el cerebro está vacío.

### Qué trae el plugin

| Qué | Cómo |
|---|---|
| Buscar código para reutilizar | `/brainhud:reusar guardar partida en json` o la herramienta MCP `buscar_codigo` |
| Qué se sabe de un tema | `/brainhud:sobre autenticación` o la herramienta MCP `sobre` |
| Proyectos y su ficha (con git en vivo) | `/brainhud:proyectos`, `/brainhud:proyectos mi-app` |
| Orientarse en un proyecto | herramienta MCP `mapa_repo`, `brainhud mapa <proyecto>`: los archivos centrales y lo que exponen en ~1 500 tokens |
| Quién se entera si cambio algo | herramienta MCP `impacto`, `brainhud impacto <símbolo>` |
| Cuánto cuesta y cuánto aporta | `brainhud metricas`, panel **Rendimiento** del HUD (con el gasto en US$ si ECC lo mide) |
| Guardián de arquitectura | herramienta MCP `arquitectura`, `brainhud arquitectura <proyecto> [--proponer]`; al editar avisa solo si la edición rompe una regla |
| Catálogo de arquitecturas | herramienta MCP `arquitecturas`, `brainhud arquitecturas` (ver, recomendar, aplicar, registrar): 17 de fábrica más las tuyas |
| Qué pruebas correr tras un cambio | herramienta MCP `pruebas`, `brainhud pruebas <proyecto> [archivos]` (sin archivos: lo que git tiene sin commit) |
| Anotar algo reutilizable | `/brainhud:recordar …` |
| Revisar la memoria | `/brainhud:salud` |
| Notas que hablan de lo mismo | herramienta MCP `parecidas`, `brainhud parecidas <nota>` |
| Ver el mapa en vivo | `/brainhud:hud` o `brainhud hud` |
| Reindexar | `/brainhud:indexar` (además se reindexa solo, en segundo plano, al abrir una sesión si pasaron 10 min) |

### La regla del núcleo

BrainHUD es el **núcleo** por el que pasa todo el conocimiento, y va **por encima de las skills**:

- Al empezar cada sesión, Claude recibe la regla: antes de cargar o seguir una skill (y antes de una tarea no trivial)
  consulta el núcleo (`sobre`, `buscar_codigo`); si lo anotado en la memoria choca con una skill, manda la memoria
  (la skill es el procedimiento, el núcleo es el criterio); lo reutilizable vuelve al núcleo con `/brainhud:recordar`.
- Un hook `PreToolUse` sobre la herramienta `Skill` corre **antes de cada skill**: le recuerda la regla a Claude y le
  pasa lo que la memoria sabe del tema de esa skill (notas y decisiones).
- La misma regla va, corta, en las instrucciones del servidor MCP.

Se apaga con `"regla_nucleo": false` en `config.json`.

### Desinstalar

```
brainhud desinstalar                      # de todos los demás agentes (MCP, instrucciones, comandos y hooks)
claude plugin uninstall brainhud@brainhud
claude plugin marketplace remove brainhud
```

Lo indexado y lo aprendido quedan en `~/.brainhud/` (para no perderlo al reinstalar); bórrala para empezar de cero.

## Consola

```
brainhud indexar [--proyecto X]       solo lo que cambió (incremental por fecha y tamaño)
brainhud codigo <consulta> [-p proyecto] [-l lenguaje] [-t tipo] [-n 10] [--json]
brainhud sobre <tema> [--json]
brainhud simbolo <NombreExacto>
brainhud ver <ruta[:desde-hasta]>     solo archivos indexados; nunca .env, claves ni .ssh
brainhud proyectos [nombre]
brainhud habilidades [consulta]
brainhud salud
brainhud parecidas [nota] [--minimo 0.3] [-n 10] [--todas] [--json]
brainhud aprendido [ruta] · brainhud olvidar <ruta> [--con otra]
brainhud mapa <proyecto> [--archivos 40]
brainhud impacto <símbolo> [--proyecto X]
brainhud pruebas <proyecto> [archivos…]
brainhud estado · brainhud config [--iniciar]
brainhud hud [--fondo] [--sin-navegador] [--puerto N] [--quedarse]
brainhud arquitecturas [ver|recomendar|aplicar|registrar]
brainhud respaldo crear [--con-indice] [--a <carpeta>] · lista · verificar · restaurar <nombre> · podar
brainhud dependencias [--instalar]
```

### El HUD

Un servidor web local dentro del mismo binario, sin dependencias nuevas: escucha solo en `127.0.0.1` (puertos
8780-8789), pide una clave aleatoria que va en la dirección la primera vez y queda en una galleta `HttpOnly`, rechaza
otros `Host` (contra el *DNS rebinding*) y los POST de otro origen, y sirve la página con una CSP estricta (sin scripts
de terceros ni CDN). Es de solo lectura salvo el botón «Reindexar». Se apaga solo cuando no queda ninguna pestaña abierta
por 10 minutos (`--quedarse` lo evita). La página está en `crates/cli/hud/` y se embebe al compilar.

En el centro del cerebro está el **núcleo**: late y manda ondas por la corteza mientras Claude trabaja. Los hooks
anotan la actividad de cada charla (pensar al llegar un pedido, recordar las notas que le pasó la memoria, cada
herramienta, cada skill que entra en órbita y cae al núcleo, el fin de la respuesta) y el HUD la recibe en vivo:
estado arriba, electro de actividad, registro de lo último y rayos del núcleo a cada nota o archivo que se toca.
Elegir un **proyecto** (en el mapa o en la lista del lateral) lo abre: su constelación se despliega alrededor, con su
memoria y sus archivos en el anillo de adentro y lo conectado a eso (notas enlazadas o parecidas, proyectos
hermanos) afuera; el panel lista lo mismo por grupos junto con las decisiones y skills que la memoria le asocia.
Clic afuera o Esc lo cierra; F lo vuelve a encuadrar.

**El cerebro se calcula en Rust; el navegador solo dibuja.** La forma (`dominio/anatomia.rs`) crece por escalones
con la cantidad de nodos, para que con más proyectos nada quede encimado, y su geometría llega ya armada: corteza con
relieve y circunvoluciones, las cisuras central y de Silvio, lóbulo temporal, cuerpo calloso, fibras del núcleo a la
corteza, cerebelo y tronco. El lugar de cada nodo (`dominio/disposicion.rs`) también: cada proyecto tiene su sitio en
el hemisferio del código con sus notas y archivos alrededor, y la memoria general se agrupa por carpeta en el otro. Es
determinista: el mismo mapa da siempre las mismas posiciones, así que la memoria visual no se baraja al recargar.
Antes lo resolvía el navegador con una simulación de fuerzas cuadro a cuadro que comparaba todos los nodos contra
todos (0,7 ms por cuadro con 400 nodos, 28 ms con 2 500); ahora es una pasada por nodo (0,005 ms).

El panel **Archivos de la sesión** es un historial: lo último que se tocó arriba y, por archivo, su carpeta, las
líneas agregadas y quitadas desde el último commit, cuántas veces se editó y se leyó, su tamaño y su capa de
arquitectura. Los archivos tocados fuera del proyecto en curso aparecen aparte, con su ruta.

**Pensado para muchos proyectos.** Todos los proyectos llevan su etiqueta, los enlaces se atenúan en reposo según
cuántos hay y se encienden al pasar el puntero, y la memoria que habla de un proyecto queda enfrente de él, al otro
lado de la cisura. Lo que la IA toca de verdad se marca con un anillo (azul leyó, naranja editó, verde creó) que se
apaga solo, el recorrido de la sesión se dibuja de archivo en archivo y el proyecto en curso lleva un anillo blanco
fijo. Arriba hay botones para esconder cada apartado (teclas 1 a 5, y 0 para dejar solo el cerebro) y una leyenda
explica cada forma, color y línea; lo elegido se recuerda entre visitas.

## Configuración

Todo vive en `~/.brainhud/` (o en `BRAINHUD_DATOS`): `brainhud.db` y `config.json`. No se usa la carpeta de datos del
plugin porque Claude Code la borra al desinstalar. Sin `config.json` se usan los valores de fábrica (se recalculan en
cada arranque, así que una carpeta de código nueva se ve sola); `brainhud config --iniciar` lo escribe para editarlo:

| Campo | De fábrica | Para qué |
|---|---|---|
| `raices_proyectos` | las habituales que existan (ver arriba) | Carpetas cuyas subcarpetas con código son proyectos |
| `proyectos_extra` | `[]` | Carpetas sueltas que también son proyectos |
| `excluir_proyectos` | `[]` | Nombres de carpeta o rutas que no se indexan (clones de terceros) |
| `excluir_rutas` | `[]` | Partes de ruta que se saltan dentro de un proyecto (`mi-app/terceros`) |
| `documentos_extra` | `[]` | Markdown extra (archivos o carpetas) |
| `carpetas_skills` | `[]` | Más carpetas con `*/SKILL.md` |
| `max_kb_archivo` | `512` | Archivos de código más grandes no se leen |
| `max_archivos_proyecto` | `25000` | Tope de archivos de código por proyecto |
| `contexto_automatico` | `true` | Contexto en cada pedido (hook `UserPromptSubmit`) |
| `umbral_contexto` | `0.6` | Relevancia mínima (0..1) para que hable |
| `aprender` | `true` | Registrar lo que Claude lee y edita |
| `carpetas_de_claude` | `true` | Sumar como proyectos las carpetas donde se usó Claude Code |
| `regla_nucleo` | `true` | La regla del núcleo: BrainHUD antes que las skills (hooks de inicio y antes de cada skill) |
| `presupuesto` | `{"por_pedido": 2500, "por_sesion": 40000}` | Topes del contexto automático, en caracteres |
| `pedir_dependencias` | `true` | Al iniciar sesión, pedir que se instalen ECC y CLI-Anything si faltan |

## Acceso remoto (un agente en otra máquina)

`brainhud serve` sirve el mismo MCP por HTTP (Streamable HTTP, `POST /mcp`) para que un agente en otra computadora
consulte tu cerebro en vivo. **Solo lectura** por defecto y **solo con los proyectos que elijas**.

```
brainhud clave crear --nombre mi-agente          # muestra la clave UNA vez; en disco queda solo su huella SHA-256
brainhud serve --proyectos tienda,brainhud  # o config.json → "remoto": { "proyectos": [...] }
tailscale serve --bg --https=443 http://127.0.0.1:8790   # HTTPS con certificado en tu nombre MagicDNS
```

El agente remoto se conecta a `https://<tu-pc>.<tailnet>.ts.net/mcp` con `Authorization: Bearer <clave>`.

Qué garantiza:

- **Lo no compartido no existe.** `serve` arma un índice aparte (`<datos>/remoto`) solo con esos proyectos: lo demás no
  aparece en ninguna respuesta ni en conteos. Las notas generales de memoria entran solo si nombran un proyecto
  compartido y ninguno oculto (`--sin-memoria` las deja fuera).
- **Secretos fuera.** `.env*`, llaves (`*.pem`, `*.key`, `id_rsa`…), `credentials*` y `.ssh/` nunca se indexan ni se
  sirven, y lo que sale pasa por un filtro que tapa tokens reconocibles (GitHub, AWS, Stripe, OpenAI/Anthropic, JWT,
  bloques de llave privada, `PASSWORD=…`).
- **Herramientas por alcance.** Lectura: `sobre`, `buscar_codigo`, `ver_codigo`, `proyectos`, `mapa_repo`, `impacto`,
  `parecidas`. `recordar` necesita una clave creada con `--recordar`. El resto (permisos, instalar…) nunca se sirve.
- **Escritura con revisión.** Con una clave `--recordar`, lo que el agente remoto quiere guardar no entra a tu memoria:
  queda en una bandeja (`brainhud bandeja` → `ver`, `aprobar`, `rechazar`) con su origen (`remoto:<clave>`) y, si se
  parece a una nota que ya tienes, con el enlace a ella; si es casi igual, ni se encola. Al iniciar sesión, tu agente te
  avisa si hay propuestas. Para un proyecto de confianza: `remoto.auto_aprobar`.
- **Revocable al instante.** `brainhud clave revocar mi-agente`: desde el siguiente pedido, 401. También basta cortar `serve`.
- **Solo esta máquina** salvo `--escuchar <ip> --permitir-red` (con aviso). Se revisa `Origin` contra DNS rebinding,
  hay límite de pedidos por minuto y clave (`remoto.por_minuto`), y cada pedido queda en `<datos>/remoto/auditoria.jsonl`
  sin el contenido de la consulta (`brainhud clave auditoria`).
- `GET /salud` responde sin clave y sin datos sensibles: versión, cuántos proyectos se comparten y la última indexación.

### Instalarlo directamente en la máquina del agente (Muse, una VM, un servidor)

Si el agente trabaja con sus propios proyectos en su máquina, lo más eficiente es instalar BrainHUD ahí mismo. Responde
en local, sin red, y el agente tiene su propio cerebro aunque tu PC esté apagada. El acceso remoto de arriba queda para
cuando quieres compartir **tus** proyectos con él.

```
# en la máquina del agente (ejemplo Linux; usa el .zip de tu sistema)
curl -LO https://github.com/TheosKek/BrainHUD/releases/latest/download/brainhud-linux-x64.zip
curl -LO https://github.com/TheosKek/BrainHUD/releases/latest/download/SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt --ignore-missing
unzip brainhud-linux-x64.zip
./brainhud/bin/brainhud iniciar --carpeta ~/proyectos   # qué puede leer, sin preguntas
./brainhud/bin/brainhud instalar                      # lista los agentes que encuentra y los conecta
```

- **Si el agente corre en un editor de la lista** (Cursor, Codex, Gemini CLI, Cline, OpenCode…), `brainhud instalar`
  lo conecta solo y deja un respaldo del archivo que toca.
- **Si no está en la lista,** agrega en su configuración de MCP un servidor por comando (stdio) con
  `/ruta/a/brainhud/bin/brainhud mcp`.

## Privacidad

Nada sale de tu computadora: no hay red, ni telemetría. La única excepción es el [repo de contexto](#bóveda-de-contexto-otra-pc),
y solo si tú lo creas y aceptas la lista de lo que sube. La base guarda rutas, firmas, comentarios de documentación y el
texto de tus notas; los hooks guardan rutas tocadas y la hora, nunca el texto de tus mensajes. `ver_codigo` solo abre
archivos que ya están indexados y se niega con `.env`, claves y `.ssh`. Lo que Claude lee de BrainHUD va a Anthropic
como cualquier archivo que Claude abre.

## Bóveda de contexto (otra PC)

Un repo **privado** de GitHub con lo que BrainHUD sabe: notas de memoria, fichas de proyectos (propios y de terceros)
y tus skills propias. Solo viaja texto: ni código, ni el índice, ni archivos de más de 1 MB.

```
brainhud contexto crear TU-USUARIO/brainhud-context-vault   # crea el repo privado (con gh) y lo anota
brainhud contexto ver                                   # la lista exacta: qué sube y qué queda fuera
brainhud contexto subir --si                            # la aceptas y sube; desde ahí, sola al cerrar cada sesión
brainhud contexto bajar TU-USUARIO/brainhud-context-vault    # en la PC nueva (no pisa lo que ya exista; --pisar sí)
```

- **Qué queda fuera.** Los archivos de secretos (`.env`, llaves, credenciales) y lo que coincida con la lista de
  exclusión, en el nombre o en el texto. A lo que sube se le tapan los secretos reconocibles (tokens, claves).
  - De fábrica, la lista excluye las notas y mensajes de voz (grabaciones de personas). Se compara sin acentos,
    mayúsculas, guiones ni markdown: «Notas_de-Vóz» también cuenta.
  - Tus palabras se suman en `config.json` → `"contexto": { "excluir": [...] }`.
  - En un índice (`MEMORY.md`) se quitan solo las líneas que coinciden o que enlazan a una nota que quedó fuera; el
    resto viaja.
- **Solo repos privados.** `subir` y `bajar` se niegan si el repo no es privado.
- **Orígenes nuevos.** Si aparece una carpeta de memoria o una skill que no estaba cuando aceptaste la lista, la subida
  automática se detiene hasta que la revises (`brainhud contexto ver` y `subir --si`).
- **De varias PC al mismo repo.** Cada subida agrega y actualiza, no borra lo que otra PC aportó. Lo que pase a estar
  excluido sí se quita del repo en la siguiente subida, pero **sigue en el historial de git**. Para borrarlo del todo
  hay que reescribir el historial (`git filter-repo`) o crear la bóveda de nuevo.
  - Cada PC anota en `~/.brainhud/contexto_base.json` cómo dejó cada archivo al subir o bajar. Así no pisa lo que
    otra PC cambió después: lo deja en el repo y lo trae. Si cambió en las dos, los `MEMORY.md` se combinan y en el
    resto gana el más nuevo; lo de esta PC que se reemplaza queda en `~/.brainhud/contexto-respaldo`.
- **Errores de la subida automática:** se muestran arriba en `brainhud contexto ver`.
- **Sin subida automática:** `"contexto": { "automatico": false }`. La memoria de Claude Code solo se lee si la
  diste en el permiso de BrainHUD.

## Pruebas

```
cargo test
```

Más de 150 pruebas: reglas de texto, puntaje, tramos y decisiones, salud, notas parecidas, aprendizaje, extractores por
lenguaje, grafo de referencias, guardián de arquitectura, instalador y una de punta a punta (memoria y proyectos
inventados → indexar → buscar código y temas → aprender → borrar). Corren en Windows, macOS y Linux en cada cambio.

## Cómo se paga solo

El contexto automático cuesta tokens en cada pedido, así que se mide: `python herramientas/banco_contexto.py`
corre un banco de pedidos (charla que debe callar y temas que deben traer su nota) sobre una copia de la base.
Lo que hace que no sea una carga:

- **Charla fuera**: «sigue», «listo, haz commit» no reciben nada.
- **Palabras pesadas por rareza (IDF)**: «proyecto» o «error» no alcanzan para creer que algo es relevante.
- **Reglas en una línea**: las notas `feedback` del usuario salen cuando el pedido o la carpeta son de su proyecto.
- **Git en vivo**: lo que git ya sabe (último commit, sin push) no se anota en la memoria; se lee al iniciar.
- **Grafo de referencias**: al editar un archivo por primera vez en la sesión, una línea dice quién depende de él y
  qué pruebas correr (solo esas). Se calla si no hay nada que decir.
- **Usos reales, no menciones**: los usos de cada archivo salen del árbol sintáctico (tree-sitter, 13 lenguajes)
  y se saltan comentarios y textos: `// revisar GuardarPartida` o `"GuardarPartida falló"` no cuentan como uso,
  pero el código incrustado en un texto sí (`${calcularTotal()}`, `f"{total()}"`). Medido sobre 200 tipos de 8
  proyectos: `impacto` pasó de 439 a 345 archivos usuarios (−21 %; −49 % en un juego en GDScript, −62 % en una
  librería en TypeScript), sin perder ninguno real. Las líneas que muestra `impacto` también son solo las de código.

## Métricas: ¿se paga solo?

Cada cosa que BrainHUD le entrega a Claude (contexto de un pedido, reglas, inicio de sesión, aviso al editar, aviso
del guardián, respuesta de una herramienta MCP) se anota con su tamaño; un pedido de charla que se calla también.
`brainhud metricas [--dias 7]` y el panel **Rendimiento** del HUD muestran:

- **tokens entregados** (total, por tipo y por día);
- **acierto**: de las notas y archivos entregados, cuántos leyó o editó Claude después en la misma sesión;
- **pedidos sin costo**: los que no recibieron nada;
- **avisos** al editar y del guardián, y **consultas MCP** con lo que costó cada una;
- **entregadas y nunca usadas**: candidatas a ruido, para ajustar la memoria o el umbral.

Se guarda 30 días en la misma base (tabla `aportes`). Con [ECC](https://github.com/affaan-m/ECC) instalado, también
el **gasto** que mide su `cost-tracker` (`~/.claude/metrics/costs.jsonl`): dólares, sesiones, modelo y cuánto de la
entrada salió de la caché (lo que BrainHUD inyecta no debería bajarla).

## Catálogo de arquitecturas

Para proyectos nuevos, BrainHUD trae las 17 arquitecturas más usadas, cada una con cuándo usarla y cuándo no,
sus capas y reglas de dependencia, su estructura de carpetas, su complejidad y escalabilidad (1-5) y hacia
dónde suele crecer:

capas (N-tier) · MVC · MVVM/MVI · hexagonal · limpia (clean/onion) · DDD · vertical slice · monolito modular ·
microservicios · orientada a eventos · CQRS/event sourcing · microkernel (plugins) · tuberías y filtros ·
serverless · feature-sliced (frontend) · ECS (juegos) · actores.

```text
brainhud arquitecturas                                   # el catálogo
brainhud arquitecturas ver hexagonal                     # la guía (también por nombre o alias: "ports and adapters")
brainhud arquitecturas recomendar --tipo backend --equipo 3 --crecimiento 4 --dominio-complejo
brainhud arquitecturas aplicar limpia ./mi-proyecto      # capas + reglas del guardián + ARQUITECTURA.md
brainhud arquitecturas registrar mi-arquitectura.json    # una propia (mismo formato que las de fábrica)
```

La recomendación premia lo simple mientras alcance: a un prototipo de una persona no le propone
microservicios. `aplicar` nunca pisa nada: lo que ya existe se respeta y se informa. Las reglas quedan en
`.brainhud/arquitectura.json` con el id de la arquitectura, así el guardián las hace cumplir desde el primer
archivo. Las propias viven en `~/.brainhud/arquitecturas/*.json`; una con el id de una de fábrica la reemplaza.
Los agentes la usan con la herramienta MCP `arquitecturas` al crear un proyecto.

## Guardián de arquitectura

Reglas de dependencia entre capas, en `<proyecto>/.brainhud/arquitectura.json`
(`brainhud arquitectura <proyecto> --proponer` imprime uno para empezar). Sin archivo, si el proyecto tiene carpetas
de capas DDD (`dominio`/`domain`, `aplicacion`/`application`, `infraestructura`/`infrastructure`,
`presentacion`/`presentation`/`ui`, a cualquier profundidad), se aplica la regla de siempre: el dominio no depende de
nadie, la aplicación no depende de adaptadores ni de la UI, la infraestructura no depende de la UI.

```json
{
  "capas": [{"nombre": "dominio", "carpetas": ["dominio"]}, {"nombre": "io", "carpetas": ["src/io/**"]}],
  "prohibido": [{"desde": "dominio", "hacia": ["io"], "por": "el dominio es puro"}],
  "textos": [{"en": "dominio", "texto": "package:supabase", "por": "nada de Supabase en el dominio"}],
  "ignorar": ["**/test/**", "**/generated/**"],
  "raiz_composicion": ["lib/src/infrastructure/config/*_di.dart"]
}
```

`raiz_composicion` es el lugar que arma la aplicación registrando piezas de todas las capas (inyección de
dependencias): ahí mezclar capas es su trabajo y no se revisa. El guardián nunca lo decide solo: si un archivo con
violaciones parece uno (por el nombre, `*_di.*`, `injection.*`, `container.*`…, o porque registra varias piezas en un
contenedor), la auditoría lo señala y `--proponer` lo incluye para que tú decidas.

Cuenta como dependencia un import cuya ruta nombra la carpeta de una capa prohibida, o usar en código (no en
comentarios ni textos) un **tipo** que solo esa capa define. Al editar, el hook avisa únicamente de lo que la edición
agregó: una violación vieja no se repite en cada cambio.

## Licencia

MIT. Autor: TheosKEK.

## Dependencias

BrainHUD es un proyecto propio en Rust: el binario corre solo. Para funcionar **al 100 %** se apoya en dos plugins de
Claude Code, y al iniciar cada sesión revisa si están: si falta algo, **te lo muestra en pantalla** y le pide al agente
que te ofrezca instalarlo.

| Dependencia | Para qué | Plugin | Requisitos que también se revisan |
|---|---|---|---|
| [ECC (Everything Claude Code)](https://github.com/affaan-m/ECC) | skills y agentes de calidad, hooks de seguridad, costo real por sesión e instintos aprendidos | `ecc@ecc` | Git 2+, Node.js 18+ y sus paquetes npm (Claude Code no los instala por los `overrides` de su `package.json`) |
| [CLI-Anything](https://github.com/HKUDS/CLI-Anything) | convertir programas con interfaz gráfica en CLIs que los agentes pueden usar | `cli-anything@cli-anything` | Git 2+, Python 3.10+ con `click`, `pytest`, `prompt_toolkit` |
| [Windows Terminal](https://github.com/microsoft/terminal) (solo Windows) | el acceso «BrainHUD» del escritorio, con la consola completa | — | si no está, la versión portable 1.25.3131.0 de Microsoft, comprobada con su SHA-256 |

```
brainhud dependencias              # qué falta
brainhud dependencias --instalar   # instala plugins, paquetes npm y módulos de Python (pregunta antes; --si no)
```

Git, Node.js y Python se revisan aunque el plugin todavía no esté (sin Git no se puede bajar el plugin de su
marketplace); como son programas de la máquina, se indican para instalarlos a mano (con el comando de `winget` en
Windows). Después de instalar, `/reload-plugins`. Los programas y Python se revisan una vez al día
(`~/.brainhud/dependencias.json`); el
aviso al iniciar se apaga con `"pedir_dependencias": false`.

Qué aprovecha BrainHUD de ECC: sus **instintos** con confianza ≥ 0,5 entran a la memoria como notas de referencia
(fuente `ecc` del permiso; nunca como reglas, porque no los escribió la persona), sus **skills** aparecen en el
cerebelo y su **gasto medido** va a las métricas.

Además vienen incluidas las skills de [100x-engineer-skill](https://github.com/DeadInternetStudios/100x-engineer-skill)
(`100x`, `100x-mockup`, `100x-judge`, `100x-grind`… y `prove-it`; ver [THIRD_PARTY.md](THIRD_PARTY.md)). Necesitan
su CLI `100x` (Node 22+), que se instala aparte desde ese repositorio.
