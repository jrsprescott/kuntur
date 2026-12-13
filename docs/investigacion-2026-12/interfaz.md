# Investigación: pantallas de inicio, proyectos recientes y experiencia de interfaz

Fecha: 2026-12-13. Para Kuntur 0.3.2 (rama `main`, con cambios sin confirmar en la bienvenida y la barra lateral).

**Punto de partida (lo que Kuntur ya tiene).** Pestañas cápsula; barra lateral tipo Finder con Sesiones, Agentes
(con estado exacto), Carpetas (favoritas y recientes) y Conexiones SSH, un buscador que filtra las cuatro y el chip
"N esperando"; paleta Spotlight (Ctrl+Shift+P) con los comandos recientes primero; vista general de sesiones
(Ctrl+Shift+Space); avisos dentro de la ventana; tarjeta de bienvenida en cada sesión nueva con favoritas,
recientes (hasta 10, con rama de git), agentes instalados y atajos. La tarjeta no toma el teclado y se cierra al
escribir o con Esc. Hay tema automático, color de acento de Windows y "reducir movimiento".

**Cómo leer las fuentes.** Marco con (oficial) lo que viene de la documentación o del changelog del fabricante y con
(secundaria) lo que viene de agregadores o reseñas. Algunas fechas y versiones de terceros no coinciden con las
oficiales; cuando hubo conflicto me quedé con la oficial. Algunas páginas de JetBrains y GitHub Desktop no se dejaron
leer (403 o contenido dinámico); ahí cito la ayuda o el changelog de GitHub.

---

## 1. Zed

**Patrones destacados**
- **Bienvenida mínima.** Sin carpeta abierta, la página de bienvenida ocupa el editor con tres acciones: abrir
  carpeta, clonar repositorio y ver documentación. Desaparece al abrir algo y se recupera escribiendo "Welcome" en la
  paleta. En el primer arranque, el onboarding ofrece elegir el keymap (VS Code, JetBrains, Vim/Helix) e importar
  ajustes de VS Code; si se salta, la importación sigue disponible desde la paleta. (oficial)
  https://zed.dev/docs/getting-started · https://zed.dev/docs/migrate/vs-code
- **Open Recent (`ctrl-r`).** Selector difuso. Enter abre en la ventana actual; **Ctrl+Enter o Ctrl+clic abre en una
  ventana nueva**. Cada fila trae un botón "Add Folder to this Project". Desde 2026 el proyecto se agrega a la barra
  de hilos de la ventana actual en vez de reemplazarla. (oficial) https://zed.dev/docs/windows-and-projects
- **Proyectos como pestañas de navegador.** Cada proyecto conserva su árbol, estado de git, alcance de búsqueda y
  disposición de paneles. Los ajustes `default_open_behavior` y `cli_default_open_behavior` deciden entre
  `existing_window` y `new_window`. La CLI tiene `-n`, `-a` y `-r`.
- **Barra de hilos (Threads Sidebar, Parallel Agents, 22-abr-2026).** (oficial)
  https://zed.dev/blog/parallel-agents · https://zed.dev/docs/ai/parallel-agents
  - Agrupa los hilos **por proyecto**: un encabezado plegable por proyecto, con un **`+` al pasar el ratón** para
    crear un hilo en ese grupo. Cada fila lleva título, indicador de estado y agente.
  - Los hilos de *worktrees* enlazados se cuelgan del proyecto principal. Al archivar un hilo cuyo worktree ya no
    usa nadie, Zed guarda el estado de git y borra el worktree del disco; al restaurarlo, lo recrea.
  - Teclas: `ctrl-alt-j` muestra u oculta la barra; `ctrl-alt-;` la enfoca; **`ctrl-f` dentro de la barra busca
    hilos**; `ctrl-g` abre el historial; **`shift-backspace` archiva**; **`ctrl-tab` cambia al hilo reciente
    anterior** (con Shift, hacia atrás). Un hilo que sigue corriendo no se puede archivar.
  - El historial busca títulos con coincidencia difusa e **importa hilos de agentes externos ya instalados**.
  - En la barra inferior: "Add Project" abre una lista de proyectos recientes (locales o remotos).
  - Dos disposiciones, **Agentic** (hilos y agente a la izquierda; Proyecto y Git a la derecha) y **Classic**. La
    nueva es opcional para quien ya usaba Zed.
  - El divisor se arrastra para cambiar el ancho; doble clic lo devuelve al ancho configurado.
- **Terminal Threads (20-may-2026).** `claude`, `codex` o `amp` corren en una terminal que aparece como hilo, con
  ícono de terminal. **El título se actualiza solo con el programa que corre** y la terminal usa las mismas
  notificaciones que los hilos de agente (con Amp, `AMP_FORCE_BEL=1`). (oficial) https://zed.dev/blog/terminal-threads
- **Selector de worktree** en la barra de título, junto al de proyecto: cambia de worktree o crea uno nuevo.
- **Discusión de diseño.** Ante el pedido de pestañas de hilos, el equipo eligió la barra lateral
  (https://github.com/zed-industries/zed/discussions/42381).

**Para Kuntur.** Kuntur ya agrupa las sesiones, pero le faltan el `+` por grupo, la búsqueda con Ctrl+F dentro de la
barra, el archivado con historial difuso y el Ctrl+Tab por uso reciente. También le falta el "título que sigue al
programa": Kuntur detecta el agente, pero el nombre de la fila podría seguir al proceso en primer plano.

---

## 2. Visual Studio Code (2025-2026)

**Bienvenida clásica (Get Started).** Columna "Start" (nuevo archivo, abrir, clonar), lista "Recent" corta con
"More…" que abre el selector de recientes (Ctrl+R), y **walkthroughs**: tarjetas con lista de pasos, barra de
progreso y una acción por paso (abrir un ajuste, ejecutar un comando). Una casilla "Show welcome page on startup"
la apaga. Open Recent no permite fijar entradas; para limpiar la lista hay extensiones de terceros
(https://github.com/jeusto/vscode-clean-recently-opened).

**Novedades con fecha (oficial)**
- **1.109 (enero 2026)**: página de bienvenida experimental de **Agent Sessions**
  (`workbench.startupEditor = agentSessionsWelcomePage`) con sesiones recientes, acciones rápidas y un chat
  incrustado. **Indicador de estado de agentes en el Command Center** (`chat.agentsControl.enabled`) con sesiones en
  curso, sin leer y que requieren atención; al hacer clic abre la lista ya filtrada. La lista admite multiselección
  para acciones en lote. En la terminal del chat, la salida de los comandos largos se expande sola y la de los
  cortos queda plegada; el título muestra la carpeta de trabajo y el objetivo del comando aparece al pasar el
  ratón. `terminal.integrated.stickyScroll.ignoredCommands` incluye `claude`, `codex`, `copilot` y `gemini`.
  https://code.visualstudio.com/updates/v1_109
- **1.116 (abril 2026)**: entrada en la bienvenida para probar la app Agents y una bienvenida propia para el diálogo
  de personalizaciones. https://code.visualstudio.com/updates/v1_116
- **1.123 (junio 2026)**: vistas de sesión **fijables**: una vista fijada nunca se reemplaza al elegir otra sesión.
  1.124: al recargar se conservan las sesiones fijadas y su estado leído/no leído.
  https://code.visualstudio.com/updates/v1_123
- **1.127 (1-jul-2026)**: **arrastrar a la sección "Pinned" para fijar**, reordenar con arrastre, grupos
  personalizados plegables con acciones "nueva sesión aquí" y "marcar todo como hecho", y arrastrar varias sesiones
  como bloque. Llega la **ventana Agents (Preview)**: el resaltado con teclado en la lista no roba el foco hasta abrir
  la sesión. https://code.visualstudio.com/updates/v1_127
- **1.141 y 1.150 (oct-dic 2026)**: no leído por chat anidado; **modo Inbox** (`sessions.list.inboxEnabled`) con
  las categorías Pinned / Inbox (requiere atención) / Working / On hold / Acknowledged / Done; acciones de triaje
  *Acknowledge*, *Put on Hold*, *Snooze* (hasta una hora o "hasta nueva actividad") y *Mark as High Priority*
  (bandera). `sessions.list.needsYou.enabled` usa un modelo para marcar sesiones terminadas cuya última línea es una
  pregunta. Mover chats no pide confirmación y ofrece **Deshacer durante 10 s**.
  https://code.visualstudio.com/docs/agents/run/sessions/organize-sessions ·
  https://code.visualstudio.com/docs/agents/run/sessions/manage-sessions
- **Criterios de "atención" documentados**: resultados sin leer de una sesión que ya no corre, espera de entrada o CI
  fallido en un PR abierto. **Lo sin leer que sigue en curso no cuenta.**
- **Modernización de la interfaz (blog, 15-oct-2026)**: temas Dark/Light 2026 con menos superficies, sin
  etiquetas en MAYÚSCULAS, pestañas "conectadas" al editor y densidad **Compact** (`window.density.layout`), que se
  añadió porque el espaciado nuevo quitaba de 12 a 18 px de alto y unos 20 px de ancho. Tokens comunes de espaciado,
  tamaño y color. https://code.visualstudio.com/blogs/2026/10/15/modern-ui

**Para Kuntur.** Las reglas de atención de VS Code (qué cuenta como "esperando") encajan con los hooks que Kuntur ya
lee. Fijar arrastrando, el Snooze y el Deshacer de 10 s son baratos de copiar. La lección de densidad: si se gana
aire, ofrecer un modo compacto.

---

## 3. Cursor

- **Cursor 3.0 (2-abr-2026)**: "Agents Window", una interfaz rehecha alrededor de los agentes. Agentes en paralelo
  locales, en worktree, en la nube o por SSH; la barra lateral lista todos, incluso los lanzados desde el móvil, la
  web, Slack, GitHub o Linear, y se oculta con un botón junto a la lupa. En el editor, **Agent Tabs** muestra varios
  chats lado a lado o en rejilla; `/worktree` y `/best-of-n` aíslan el trabajo y comparan modelos. (oficial)
  https://cursor.com/changelog/3-0 · https://forum.cursor.com/t/cursor-3-agents-window/156509
- **Cursor 3.1 (13-abr-2026)**: **disposición en mosaico**: se arrastran agentes a mosaicos, un panel se expande para
  enfocarse y la disposición persiste. **Cmd-K muestra menos resultados, más relevantes, limitados a coincidencias
  recientes.** En el estado vacío se busca y elige la rama antes de lanzar, y la sesión nueva arranca en el proyecto
  preferido. El dictado muestra onda, temporizador y botones de cancelar y confirmar. (oficial)
  https://cursor.com/changelog/3-1
- Aviso: Wikipedia menciona un cambio de nombre a "Grok Build" (30-nov-2026) que no pude confirmar en fuentes
  oficiales. https://en.wikipedia.org/wiki/Cursor_(code_editor)

**Para Kuntur.** La paleta prioriza lo reciente y recorta el ruido. La pantalla de "nuevo agente" pide antes la
carpeta o rama de destino, y Kuntur podría añadir la rama.

---

## 4. Windsurf → Devin Desktop

Windsurf pasó a llamarse Devin Desktop (v3.0.12, 2-jun-2026); Cascade se retiró en la v3.9.19 (8-sep-2026). El
changelog oficial es rico en detalles de la lista de sesiones: https://docs.devin.ai/desktop/changelog
- v3.6.21 (29-jul): **menús de clic derecho, renombrar con doble clic, filtros y agrupación por espacio de trabajo**, y
  un ajuste único de notificaciones del sistema para "terminó" y "necesita entrada".
- v3.8.20 (21-ago): la vista "Current Workspace" excluye las conversaciones de otros proyectos; "Copy Session URL" en
  pestañas y paleta; la bienvenida avisa si el workspace no es de confianza.
- v3.9.19 (8-sep): la barra muestra las sesiones de los **últimos 30 días**; **casillas para archivar en lote** en
  el inbox; flechas atrás/adelante en la barra de título entre el inbox y las sesiones.
- v3.10.23 (10-sep): hosts de agentes remotos en la barra con **puntos de estado**; el explorador de archivos sigue
  la carpeta de trabajo de la sesión activa.
- v3.10.48 (29-sep): la lista consulta con menos frecuencia cuando la ventana no tiene foco.
- v3.11.212 (23-oct): la **paleta ⌘K busca dentro del contenido** de las sesiones locales.
- v3.12.43 (9-nov): "**Marcar como no leído**" en el menú de la fila.
- v3.15.14 / v3.16.11 (nov-dic): la búsqueda de conversaciones pasadas cubre el texto de los mensajes; la carpeta
  "Done" ordena por tiempo.
- v3.17.16 (9-dic): **abrir una sesión terminada borra su notificación del sistema**; cambiar de pestaña conserva el
  scroll de la barra.

**Para Kuntur.** Kuntur puede copiar casi todo esto: "Marcar como no leído", ventana de 30 días, la notificación de
Windows que se borra al atender y la consulta más lenta sin foco (que ahorra CPU).

---

## 5. JetBrains (IDE, Toolbox, Fleet, Junie, Air)

- **Home window (2026.3)**: reemplaza a la Welcome screen en IntelliJ IDEA, PyCharm, Rider, PhpStorm y GoLand. Deja
  **editar archivos, correr comandos y usar git sin cargar un proyecto**. A la izquierda, los recientes y las
  acciones para abrir o crear proyectos. Un ajuste avanzado vuelve a la pantalla antigua.
  https://www.jetbrains.com/ides/whatsnew/ · https://www.jetbrains.com/help/idea/advanced-settings.html ·
  https://platform.jetbrains.com/t/no-more-welcome-screen/5083
- **Recientes (ayuda oficial)**:
  - Buscador.
  - **Grupos de proyectos**: clic derecho → New Project Group → Move to Group; al pasar el ratón por un grupo,
    "abrir todos los proyectos del grupo".
  - Quitar de recientes en lote.
  - **Ícono SVG propio por proyecto**.
  - **Nombre de la rama en la lista de recientes** por defecto; se puede restringir a los proyectos con nombres
    repetidos.
  - "Open in Terminal" para un reciente aparece como tarea en la 2026.3.1 Preview (sin confirmar que se publicó).
  https://www.jetbrains.com/help/idea/open-close-and-move-projects.html
- **Project widget** (nueva UI): muestra proyecto y rama en la barra superior, cambia de rama, hace
  update/commit/push y cambia entre proyectos recientes. Desde 2023 la barra principal puede teñirse con el
  **color del proyecto**. https://www.jetbrains.com/help/idea/2026.3/new-ui.html
- **Air (EAP oct-2026, GA con 2026.3 / nov-2026)**: capa de agentes.
  - **Prompt global con doble Ctrl**: presets, sugerencias de acción, contexto adjunto y un campo de texto.
  - **Widget de agente** en la barra con un chevron para elegir agente o preset.
  - Ventana *Agent Sessions* con "New Session" arriba y la lista debajo.
  - Cada sesión usa chat estructurado o **la interfaz de terminal del agente**.
  - **No trae agentes: detecta los instalados** (Claude Agent, Codex, Gemini, Copilot, Junie, cualquier ACP).
  - Aislamiento local, worktree o Docker; indicador de uso del contexto; arrastrar una sesión de Claude entre
    proyectos (Release 19).
  https://www.jetbrains.com/help/idea/air-in-jetbrains-ides.html · https://plugins.jetbrains.com/plugin/33314-air ·
  https://blog.jetbrains.com/ai/2026/10/air-in-ides-eap/
- **Toolbox App 3.x**: pestañas Tools/Projects con **Ctrl+1 y Ctrl+2** (3.8, sep-2026) y navegación de lista con
  teclado; selector de entorno con "Recents". https://blog.jetbrains.com/toolbox-app/2026/09/toolbox-app-3-8-improves-ide-update-handling-on-macos-and-fixes-keyboard-navigation/
- **Fleet** se discontinuó a fines de 2025 y su papel de "editor ligero con agentes" pasó a Air. **Junie** es ahora
  un agente más dentro de Air.

**Para Kuntur.** Hay tres patrones que encajan directo: (1) **ícono o color por carpeta**, (2) **grupos de carpetas
con "abrir todas"** (abrir un grupo como varias pestañas) y (3) **la rama solo cuando hace falta desambiguar**. El
doble Ctrl de Air es un buen modelo de prompt global para el agente.

---

## 6. Sublime Text / Sublime Merge

- La paleta de comandos (Ctrl+Shift+P) es la referencia de búsqueda difusa con las letras coincidentes resaltadas
  y el atajo alineado a la derecha.
- **Sublime Merge**: la "Locations bar" lista repos, ramas y worktrees. Build 2121 (18-dic-2025): **Open in Terminal
  en la paleta y el menú**. Build 2130 (14-sep-2026): **gestión de worktrees en la barra de ubicaciones**. Build 2136
  (9-nov-2026): mejores nombres de worktree en la barra y en la paleta. Build 2110: se arregló la pérdida de foco al
  filtrar la barra.
  https://www.sublimemerge.com/download
- Sublime Text 4.213 (sep-2026): Python 3.14 para plugins y git más rápido.
  https://www.omgubuntu.co.uk/2026/09/sublime-text-python-3-14-update/amp

**Para Kuntur.** Hay que nombrar los worktrees de forma legible en barra y paleta (carpeta y rama cuando difieren) y
no perder el foco al filtrar.

---

## 7. GitHub Desktop

- **Lista de repositorios (Ctrl+T)**: menú desplegable con filtro de texto, un grupo **"Recent"** arriba con los
  últimos repos usados y luego grupos por propietario u organización. Cada fila muestra un **punto si hay cambios sin
  confirmar** y **flechas ↑↓ con commits adelante/atrás**. Clic derecho: abrir en el editor, la terminal o el
  Explorador, o quitar de la lista.
- 3.6.0 (26-jun-2026): worktrees. 3.7.0 (19-nov-2026): **agrupa repos por cuenta** cuando hay varias en el mismo
  host y arregla el indicador de cambios sin confirmar para que siga sincronizado. 4.0.0 (9/10-dic-2026): commits
  agrupados por Copilot e identidad por cuenta.
  https://github.blog/changelog/2026-06-26-github-desktop-3-6-worktrees-and-deeper-copilot-integration/ ·
  https://github.blog/changelog/2026-11-19-github-desktop-now-supports-multiple-accounts-per-host/ ·
  https://blog.github.com/changelog/2026-12-10-github-desktop-4-0-account-aware-authorship-and-copilot-assisted-commits-ga-ga/
- Pedidos abiertos durante años: **fijar repos** y agrupar por temas. El fork "GitHub Desktop Plus" añade "Change
  group name". https://github.com/ignatremizov/github-desktop-plus

**Para Kuntur.** El punto de "sucio" y las flechas ↑↓ por carpeta en la bienvenida y la barra dan contexto
instantáneo. Se pueden leer sin ejecutar git en cada pintado, con caché y `notify`.

---

## 8. Fork (Windows)

Novedades oficiales (https://fork.dev/releasenoteswin):
- 2.19 (24-abr-2026): "Copy Repository Path" en el menú del repo.
- 2.20 (5-jun-2026): **Ctrl+Shift+T reabre la última pestaña cerrada**; Tab y Shift+Tab recorren barra lateral →
  lista de commits → detalle; el estado plegado se recuerda por repo.
- 2.21 (16-jul-2026): **"Open in Terminal" y "Open in File Explorer" en el menú de pestaña**.
- 2.22 (28-ago-2026): **pestañas verticales**. 2.24 (6-nov-2026): cerrar con el botón central del ratón en las
  pestañas verticales.
- 2.23 (25-sep-2026): ajustes compartidos entre un repo y sus worktrees.

El Repository Manager de Fork, una lista de repos con categorías por carpeta y búsqueda, sigue siendo la pantalla de
inicio. Según un agregador, la 2.62 muestra adelante/atrás en la barra de pull/push
(https://releasebot.io/updates/git-fork).

**Para Kuntur.** Ctrl+Shift+T para reabrir la última sesión cerrada (con su carpeta y su agente), Tab para pasar de
una región a otra y recordar qué secciones están plegadas.

---

## 9. GitKraken Desktop 12.x (2026)

Changelog oficial: https://help.gitkraken.com/gitkraken-desktop/current/
- 12.0.0 (14-abr): **Agent Sessions View** en el panel izquierdo, con **una tarjeta por worktree**: rama, cambios sin
  confirmar y adelante/atrás. La paleta (Ctrl+P) ofrece "Open in…" para cada IDE detectado.
- 12.1.0 (5-may): estado "Running" en la tarjeta, selector de rama base con búsqueda y "iniciar sesión" desde el
  menú del worktree. 12.1.2: ordenar y filtrar la lista.
- 12.2.0 (2-jun): **"New Agent Session" arranca de inmediato con valores por defecto generados** (sin formulario).
- 12.3.0 (7-jul): búsqueda de texto por rama o carpeta; el grafo muestra un nodo WIP por worktree con cambios o con
  un agente activo.
- 12.3.1 (21-jul): **el botón Agents muestra el estado de mayor prioridad entre las sesiones del repo**.
- 12.4.0 (5-ago): **permisos de Claude Code respondidos dentro del panel**; "Start an Agent Session" desde una issue
  del Launchpad.
- 12.4.1 (2-sep): los worktrees del mismo repo se agrupan en la barra de pestañas.
- 12.6.x (oct): modal para elegir rama, base y agente; el nombre de la carpeta aparece bajo la rama cuando no
  coinciden.

**Launchpad**: bandeja unificada de PRs e issues con vistas personalizadas y filtros por etiqueta, hito y usuario
(v10). **Workspaces**: grupos de repos que se abren y consultan juntos.

**Para Kuntur.** El **estado agregado** (el ícono del grupo toma el peor estado de sus hijos), el **"nuevo" sin
formulario** y **responder el permiso desde la lista** encajan con lo que Kuntur ya hace con los hooks.

---

## 10. Raycast (Windows) y PowerToys Command Palette

**Raycast Windows (oficial: https://www.raycast.com/changelog/windows)**
- Patrón base: buscador raíz; la **barra inferior dice qué hace Enter** y muestra el atajo del panel de acciones
  (Ctrl+K), que lista todas las acciones con su tecla. También favoritos, alias por comando y hotkeys.
- v2.2: las apps se encuentran por el **nombre del ejecutable o un alias** ("devenv" encuentra Visual Studio).
- v2.7 (9-oct-2026): hotkeys para los favoritos.
- v2.12 (13-nov): un valor vacío **sacude la ventana**; los argumentos de búsqueda muestran el nombre del comando como
  marcador; los errores aparecen solo al enviar.
- v2.14 (27-nov): **"Suggested Hotkeys"** propone atajos para los comandos más usados (añadir todos o descartar).
  Además, gestión de *fallbacks* desde el panel de acciones y **ranking difuso más estricto**: no empareja letras
  sueltas del path, y "obsi" encuentra Obsidian antes que la app que el usuario suele abrir con "obs".
- v2.16 (11-dic): **Widgets** encima de los resultados (hasta 4, redimensionables); **mantener Ctrl muestra números
  sobre los favoritos**; en la ventana compacta, una actualización o la próxima reunión aparecen como tarjeta que
  **dice qué hace Enter**.

**PowerToys Command Palette (Win+Alt+Espacio)** (https://powertoy.net/changelogs/ ·
https://github.com/microsoft/PowerToys/releases)
- Patrones: lista con ícono, título y subtítulo; **panel de detalles** a la derecha; Ctrl+K abre el menú de más
  comandos del elemento; **filtros desplegables**; extensiones; *fallbacks* (si no hay resultado, buscar en la web o
  en archivos).
- 0.97 (20-ene-2026): personalización (fondo, tinte) y orden de *fallbacks* configurable.
- 0.98 (17-mar): **Dock** anclable a cualquier borde y persistencia del texto de búsqueda.
- 0.99 (28-abr): Dock compacto y siempre visible.
- 0.100 (10-jun): galería de extensiones y un Dock por monitor.
- 0.101 (25-ago): búsqueda compacta y Dock que se oculta solo.
- 0.102 (21-oct): **estante de comandos fijados bajo la caja compacta, Alt+1…9 los lanza**, búsqueda en ajustes,
  Win+Alt+J para navegar el Dock con teclado y enlaces de comando compartibles.

**Para Kuntur.** La paleta Spotlight de Kuntur ganaría con un pie que diga qué hace Enter, Ctrl+Enter y Ctrl+K, un
panel de acciones por elemento, números al mantener Alt y atajos sugeridos.

---

## 11. Arc / Zen (barras laterales y espacios)

- **Arc**:
  - Barra lateral vertical **organizada por contexto, no por antigüedad**: arriba los favoritos (íconos), luego las
    pestañas fijadas del espacio y abajo las de "hoy", que **se archivan solas tras 12 h** (configurable).
  - **Spaces** con color y fondo propios; se cambia con Ctrl+1…9 o deslizando.
  - **Command Bar** (Ctrl+T) que mezcla URL, pestañas abiertas y comandos.
  - **Little Arc** abre los enlaces externos en una mini-ventana y Ctrl+O la pasa a la principal.
  - **Peek**: vista previa al pasar el ratón.
  - Estado: The Browser Company se centró en Dia y Atlassian la compró en 2025; Arc está en mantenimiento.
  https://blakecrosley.com/guides/design/arc · https://tidbits.com/2023/05/01/arc-will-change-the-way-you-work-on-the-web/ ·
  https://resources.arc.net/hc/en-us/articles/20498463803799
- **Zen (Firefox)**:
  - Espacios de trabajo con **Essentials** (íconos fijos arriba), pestañas fijadas por espacio que se pliegan
    haciendo clic en el nombre del espacio, y carpetas (ago-2025).
  - **Modo compacto**: la barra se oculta y aparece al acercarse al borde. Las correcciones de 2026 la mantienen
    abierta mientras el cursor ronda el borde y evitan bloqueos con muchas pestañas (1.25b, 27-nov-2026).
  https://zen-browser.app/release-notes · https://alternativeto.net/news/2025/8/zen-web-browser-finally-gets-folders-simplifying-tab-grouping-in-the-sidebar

**Para Kuntur.** Hay tres ideas aplicables: (1) separar las sesiones **fijadas** (persisten y se restauran) de las
**efímeras**, que se archivan solas tras X horas sin uso; (2) **espacios** con color (Trabajo / Personal / Servidor)
que filtran la barra con Ctrl+1…9; (3) un **modo compacto** con barra que aparece al acercarse al borde.

---

## 12. Linear (atajos y pulido)

- **UI refresh (12-mar-2026)**: "una interfaz más calmada y consistente". La **barra de navegación se atenúa para
  que destaque el contenido**. Los principios son "Don't compete for attention you haven't earned" y "**Structure
  should be felt not seen**": menos separadores, bordes suaves, grises más cálidos y menos saturados, íconos más
  pequeños y menos numerosos, y pestañas compactas. Los atajos de encabezado se alinearon con los de los editores.
  https://linear.app/changelog/2026-03-12-ui-refresh · https://linear.app/blog/behind-the-latest-design-refresh
- **Sistema de temas en LCH**: tres variables (base, acento, contraste) en lugar de 98; temas de **alto contraste
  generados solos**. https://linear.app/blog/how-we-redesigned-the-linear-ui
- **Atajos que se pueden descubrir**: los menús muestran el atajo de cada acción, así que el ratón enseña el teclado.
  `?` abre la lista de atajos. Desde enero de 2026, **la ayuda de atajos resalta la tecla que se está pulsando**.
  Hay secuencias tipo "G luego I" y "O luego V". La paleta (Ctrl+K) es contextual a la selección.
  https://linear.app/changelog/page/8

**Para Kuntur.** El tema de Kuntur ya respeta WCAG. Faltan una **hoja de atajos (`?` o Ctrl+/)** que resalte la
tecla pulsada, atenuar un poco la barra lateral frente a la terminal y mostrar el atajo en cada menú si todavía no
está en todos.

---

## 13. Nova (Panic)

- **Launcher / ventana de proyectos**: cuadrícula o lista de proyectos con **ícono o color por proyecto**, ordenable
  y con búsqueda; un proyecto se crea arrastrando una carpeta.
- **Nova 13 (9-jul-2025)**: **"Open Quickly in Projects"** busca todos los proyectos, guardados en el Launcher o en
  carpetas configuradas.
- Nova 13.4 (17-feb-2026): OSC 10/11 y colores medio brillo en la terminal.
- Nova 14 (20-jul-2026) y 14.1 (6-ago-2026): el Launcher respeta el tema elegido; las pestañas del File Browser se
  restauran al reabrir.
- Ningún release menciona IA.
https://nova.app/releases/ · https://help.panic.com/keyterms/nova

**Para Kuntur.** Kuntur puede **descubrir proyectos en carpetas raíz configuradas** (por ejemplo `D:\DESARROLLO_IA`)
además de los visitados: la bienvenida y la paleta mostrarían también carpetas que todavía no se abrieron en Kuntur.

---

## Patrones transversales (resumen)

| Patrón | Dónde | ¿Kuntur lo tiene? |
|---|---|---|
| Bienvenida que desaparece al empezar a trabajar | Zed, VS Code, Kuntur | Sí |
| Recientes con búsqueda difusa | Todos | Parcial (paleta y filtro de la barra) |
| Fijar/anclar arrastrando | VS Code 1.127, Arc, Zen | Favoritas con estrella, sin arrastre |
| Grupos personalizados con "abrir todos" | JetBrains, VS Code, GitKraken Workspaces | No |
| Ícono o color por proyecto | JetBrains, Nova, Arc Spaces | Ícono por tipo (plan 5.5), sin color propio |
| Rama + sucio + ↑↓ por proyecto | GitHub Desktop, GitKraken, JetBrains | Solo la rama en la bienvenida |
| Bandeja de atención / triaje | VS Code Inbox, Devin, Zellij | Chip "N esperando" |
| Archivado con historial y Deshacer | Zed, VS Code, Devin | No |
| Ctrl+Tab por uso reciente | Zed | No consta |
| Pie de paleta con Enter/Ctrl+K | Raycast, PowerToys | Parcial (Enter/Ctrl+Enter) |
| Hoja de atajos que se puede descubrir | Linear, Zed | No consta |
| Densidad compacta | VS Code 2026, Linear | No consta |

---

## Ideas concretas para Kuntur (priorizadas)

Esfuerzo: S (≤1 día), M (2-4 días), L (≥1 semana). Impacto: alto, medio o bajo.

1. **Estado de git por carpeta en la bienvenida y la barra.** Hoy solo se muestra la rama. Añadir un punto de
   cambios sin confirmar y ↑N ↓M, leídos con caché y refrescados con `notify` sobre `.git/index` y `HEAD`, nunca en
   el pintado. Mostrar la rama solo si difiere de main/master o si hay dos carpetas con el mismo nombre (como
   JetBrains). **Esfuerzo M · Impacto alto.** Origen: GitHub Desktop
   (https://github.blog/changelog/2026-11-19-github-desktop-now-supports-multiple-accounts-per-host/), GitKraken 12.0
   (https://help.gitkraken.com/gitkraken-desktop/current/), JetBrains
   (https://www.jetbrains.com/help/idea/advanced-settings.html).

2. **Abrir una carpeta reciente "en pestaña nueva" con Ctrl+Enter y Ctrl+clic.** En la bienvenida, Enter o clic hace
   `cd` en la sesión, como hoy; Ctrl+Enter o Ctrl+clic abre una sesión nueva en esa carpeta. La misma regla vale en
   la paleta y en la barra, y el pie lo dice. **S · alto.** Origen: Zed Open Recent
   (https://zed.dev/docs/windows-and-projects).

3. **Bienvenida navegable con teclado sin robar la terminal.** Teclas 1-9 (o Alt+1…9) para abrir las primeras
   carpetas, con los números visibles mientras se mantiene Alt, y Tab para entrar a la tarjeta y moverse con
   flechas. Si el usuario escribe texto normal, la tarjeta se cierra, como ahora. **S-M · alto.** Origen: Raycast
   v2.16, números al mantener Ctrl (https://www.raycast.com/changelog/windows); PowerToys 0.102, Alt+1…9
   (https://powertoy.net/changelogs/).

4. **Pie de la paleta y panel de acciones (Ctrl+K).** Una línea fija abajo: "↵ Ejecutar · Ctrl+↵ Pegar · Ctrl+K
   Acciones". Ctrl+K sobre un elemento (comando reciente, carpeta, sesión) abre sus acciones, cada una con su
   atajo: copiar, abrir en el Explorador, fijar, abrir en pestaña nueva. **M · alto.** Origen: Raycast
   (https://www.raycast.com/changelog/windows), PowerToys Command Palette (https://github.com/microsoft/PowerToys/releases).

5. **Bandeja de atención.** El chip "N esperando" abriría una vista Inbox con las secciones Fijadas / Te necesita /
   Trabajando / En pausa / Listas, y las acciones **Atendido**, **Posponer** (hasta nueva actividad) y **Marcar como no
   leído**. Usar la regla de VS Code: lo sin leer que sigue corriendo no cuenta como atención. **M · alto.** Origen:
   VS Code Inbox (https://code.visualstudio.com/docs/agents/run/sessions/organize-sessions), Devin Desktop v3.12.43
   (https://docs.devin.ai/desktop/changelog).

6. **Ctrl+Tab por uso reciente entre sesiones**, con una ventanita mientras Ctrl sigue pulsado (Shift para volver).
   Las sesiones que esperan aparecen primero o marcadas. **S-M · alto.** Origen: Zed thread switcher
   (https://zed.dev/docs/ai/parallel-agents).

7. **Grupos de carpetas con "Abrir todas".** En Carpetas, clic derecho → "Nuevo grupo" (por ejemplo "Kuntur": repo,
   docs, servidor SSH). "Abrir grupo" crea una pestaña por carpeta, cada una con su agente o shell preferido. El
   grupo tiene `+` al pasar el ratón para "nueva sesión aquí". **M · medio-alto.** Origen: JetBrains Project Groups
   (https://www.jetbrains.com/help/idea/open-close-and-move-projects.html), VS Code 1.127
   (https://code.visualstudio.com/updates/v1_127), Zed `+` por proyecto (https://zed.dev/docs/ai/parallel-agents).

8. **Color e ícono propios por carpeta o sesión.** Por defecto, un color derivado del nombre de la carpeta, editable;
   se usa en la cápsula de la pestaña, la fila de la barra y la bienvenida. Debe respetar el contraste 3:1 que ya
   calcula el acento. **S-M · medio.** Origen: JetBrains Set Custom Project Icon y colores de proyecto
   (https://www.jetbrains.com/help/idea/open-close-and-move-projects.html), Nova Launcher (https://nova.app/releases/),
   Arc Spaces (https://tidbits.com/2023/05/01/arc-will-change-the-way-you-work-on-the-web/).

9. **Archivar sesiones con historial y Deshacer.** Shift+Supr archiva una sesión terminada. Un aviso ofrece
   "Deshacer" durante 10 s. Un historial con búsqueda difusa (Ctrl+H en la barra) la restaura con su carpeta, su
   agente y su `--resume` si era Claude Code. Archivo automático opcional de las sesiones sin uso tras 12 h, como las
   pestañas de "hoy" de Arc. **M · medio-alto.** Origen: Zed Thread History (https://zed.dev/docs/ai/parallel-agents),
   VS Code Deshacer de 10 s (https://code.visualstudio.com/docs/agents/run/sessions/organize-sessions), Arc
   (https://resources.arc.net/hc/en-us/articles/20498463803799).

10. **Raíces de proyectos: descubrir carpetas que nunca se abrieron.** En Configuración, "carpetas raíz" (por ejemplo
    `D:\DESARROLLO_IA`). La paleta y el filtro de la barra incluyen sus subcarpetas con `.git` aunque no figuren en
    la base de visitadas, en una sección aparte "Proyectos". **S-M · medio.** Origen: Nova 13 "Open Quickly in
    Projects" (https://nova.app/releases/).

11. **Hoja de atajos que se puede descubrir (Ctrl+/ o `?` en la barra).** Una superposición con todos los atajos por
    grupo, con búsqueda y la tecla pulsada resaltada en vivo. La lista de atajos de la bienvenida enlaza ahí ("Ver
    todos"). Más adelante, "Atajos sugeridos": si alguien usa una acción de la paleta muchas veces, proponerle su
    atajo. **S-M · medio.** Origen: Linear (https://linear.app/changelog/page/8), Raycast v2.14 Suggested Hotkeys
    (https://www.raycast.com/changelog/windows).

12. **Título de sesión que sigue al programa, con estado agregado por grupo.** El nombre de la fila pasa al proceso en
    primer plano (`claude`, `cargo build`, `npm run dev`) si el usuario no lo renombró. El encabezado de un grupo
    plegado muestra el estado más urgente de sus sesiones (esperando > error > trabajando > listo). **S · medio.**
    Origen: Zed Terminal Threads (https://zed.dev/blog/terminal-threads), GitKraken 12.3.1
    (https://help.gitkraken.com/gitkraken-desktop/current/).

13. **Responder permisos desde la barra.** El plan 5.1 ya prevé un ✓ en la fila. Ampliarlo con un mini panel al
    pasar el ratón: herramienta y comando pedidos, y Permitir / Denegar / Ir. La notificación de Windows se borra
    cuando se atiende. **M · alto.** Origen: GitKraken 12.4.0 (https://help.gitkraken.com/gitkraken-desktop/current/),
    Devin v3.17.16 (https://docs.devin.ai/desktop/changelog).

14. **Densidad compacta y barra atenuada.** Un ajuste "Densidad: cómoda / compacta" que baja el alto de fila (por
    ejemplo de 28 a 22 px) y los márgenes de la tarjeta, y atenúa un poco el fondo de la barra frente a la terminal.
    También conviene quitar separadores que sobran ("la estructura se siente, no se ve"). **S · medio.** Origen: VS
    Code Compact density (https://code.visualstudio.com/blogs/2026/10/15/modern-ui), Linear UI refresh
    (https://linear.app/blog/behind-the-latest-design-refresh).

15. **Reabrir la última sesión cerrada (Ctrl+Shift+T)** con su carpeta, shell, agente y título, más "Abrir en el
    Explorador" y "Abrir en terminal acoplada" en el menú de pestaña. **S · medio.** Origen: Fork 2.20/2.21
    (https://fork.dev/releasenoteswin).

**Por dónde empezar.** Con poco esfuerzo y mucho impacto conviene hacer primero 2, 3, 6 y 12, y después 1, 4, 5 y 13,
que son las que más acercan a Kuntur a la "bandeja de agentes" que hoy ofrecen VS Code, Zed y GitKraken.
