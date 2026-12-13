# Investigación — Terminales modernas (para Kuntur)

Fecha: 2026-12-13. Fuentes: web oficial, release notes / changelog de cada producto, README/docs y los issues abiertos
con más reacciones en GitHub (consultados por la API de búsqueda, orden por reacciones). Donde una fecha o un dato
viene de un tercero o no se pudo confirmar, se indica.

Punto de partida (lo que Kuntur ya tiene y por eso NO se propone): pestañas reordenables con íconos por shell, barra
lateral tipo Finder (Sesiones / Agentes / Carpetas / Conexiones SSH), paleta Spotlight, vista general de sesiones,
terminal acoplada, panel Archivos + Quick Look, búsqueda en la salida, vista previa web/markdown/diff, servidor web de
prueba, lanzador y estado exacto de agentes (hooks + OSC 7501), uso/límites, autocompletado en gris, bloques de
comandos plegables con cabecera fija y acciones al pasar el mouse, "pedir ayuda al agente", OSC 8/9;4/52/133,
protocolo de teclado kitty, Mica, temas automáticos, worktrees, MCP, bandeja de atención, toasts, pantalla de
bienvenida, configuración con buscador.

---

## 1. Warp (incluye Warp 2.0, Agent Mode, Warp Drive, Oz)

**Qué es hoy.** Desde Warp 2.0 (24-jun-2025) se presenta como "Agentic Development Environment": terminal + agente
propio + gestión de varios agentes + Warp Drive (workflows, notebooks, prompts, variables, reglas y MCP compartidos con
el equipo). En 2026 sumó Oz (agentes en la nube, 10-feb-2026) y "Universal Agent Support" (14-abr-2026), que trata a
Claude Code, Codex, OpenCode, Gemini CLI, Amp, Copilot CLI, etc. como ciudadanos de primera. Publica cada jueves.

**Lo que destaca (UI y función)**
- **Pestañas verticales** (2026-04-08) — la referencia más cercana a la barra de Kuntur. Cada fila: ícono + título
  (último comando, título de la conversación o nombre de sesión del CLI), carpeta, **rama git**, **worktree**,
  **insignia de estado del agente** sobre el ícono (en curso = reloj magenta, listo = ✓ verde, error = triángulo rojo,
  cancelado = gris, **bloqueado esperando aprobación = stop amarillo**), ícono de marca del agente, **punto de no
  leído** que se borra al enfocar, **chip de PR** (con `gh`) y **+/− líneas** del diff. Densidad compacta/expandida,
  vista por paneles o por pestañas, modo **Resumen** (hasta 3 líneas por pestaña con "+N más"), **tarjeta flotante al
  pasar el mouse** con la ruta y rama completas (no roba el foco), buscador que filtra por título, carpeta, rama, PR o
  diff, doble clic en vacío = pestaña nueva, doble clic en fila = renombrar en línea.
  https://docs.warp.dev/terminal/windows/vertical-tabs/
- **Rich input para agentes de terceros** (2026-04-08; Ctrl+G): editor multilínea con ratón, portapapeles normal,
  voz, `/prompts` guardados, `/skills`, `@contexto`, adjuntar imágenes (pegar 2026-04-22, arrastrar 2026-05-06),
  explorador de archivos y "ver cambios" desde la barra del agente. Ajuste para que Ctrl+Enter envíe y Enter haga
  salto de línea (2026-06-10). Barra de herramientas ("toolbelt") del agente reordenable por arrastre (2026-03-25).
  https://docs.warp.dev/agent-platform/cli-agents/overview/
- **Revisión de código**: panel que muestra los cambios del agente; se dejan **comentarios en línea** y se **envían
  al agente que corre** (Claude Code/Codex) (2026-03-25 / 2026-04-01); Ctrl+Enter envía el comentario (2026-07-03);
  operaciones git dentro del panel (2026-05-27); comentarios a cualquier terminal ociosa de la pestaña (2026-04-15).
- **Notificaciones de agentes** con centro unificado (in-app + sistema). Para Claude Code/OpenCode usan un plugin
  (hooks); para Codex un cambio de config.
- **Tab Configs** (2026-04-08): esquema por pestaña (carpeta, comandos de arranque, tema, worktree con rama
  autogenerada) que se abre en un clic; enlace profundo `warp://tab_config/<nombre>` (2026-05-18).
- **Grupos de pestañas** con nombre, color, plegables y atajos (2026-07-03); **fijar pestañas y grupos** (2026-07-23);
  **color de pestaña por carpeta** (2026-05-14); `/set-tab-color` (2026-05-06); acción para ciclar color (2026-08-13).
- **Cola de prompts** (`/queue`, chip, "Enviar ahora") (2026-06-03) y **cola de comandos** (2026-06-10).
- **Saltar al último mensaje del agente** (2026-06-10); atajos para recorrer orquestador y subagentes (2026-06-10);
  íconos de estado de subagentes en las pestañas verticales (2026-06-03).
- **Ctrl+Tab "más reciente"** (2026-05-14); **atajos de cambio de pestaña visibles mientras se mantiene el
  modificador** (2026-08-27); doble clic en un divisor reparte los paneles por igual (2026-05-20).
- **Banner de desconexión SSH** (2026-05-27); chips git y operaciones git en sesiones remotas (2026-06).
- **Visor Markdown** con alternar Renderizado/Crudo (Ctrl+E, 2026-10-15) que conserva el scroll (2026-08-27); tablas
  Markdown (2026-04-08).
- **Popover de uso/costo** en el pie del agente (2026-09-23) y desglose por categoría en dólares (2026-08-27).
- **Remote Control**: publicar una sesión de CLI para verla/dirigirla desde el móvil (QR, 2026-05-27).
- fzf/atuin desde Ctrl+R/Ctrl+T (2026-09-16), completions nativas del shell junto a las de Warp (2026-09-16), fondo
  "Windows Materials" (2026-09-16), "Último visto por el agente" en comandos largos (2026-04-15), comandos que ejecuta
  el agente ocultos del historial del shell (2026-03-25).
- Fuentes: https://docs.warp.dev/changelog/2026/ · https://www.warp.dev/blog/universal-agent-support-level-up-coding-agent-warp
  · https://www.warp.dev/blog/reimagining-coding-agentic-development-environment

**Quejas frecuentes (issues con más reacciones, warpdotdev/Warp)**: modelos locales/Ollama #4339 (1453), embeber en
VS Code #257 (584), poder **desactivar sus menús de completado** y usar el del shell #1811 (373), NuShell #2038,
bindkeys #537, **i18n/idiomas** #1194 (274), desactivar ajuste de línea / scroll horizontal #4008, soporte cmd.exe en
Windows #5882. Medición propia de Kuntur: ~903 MB de RAM. Críticas habituales: cuenta/login, telemetría, peso.
→ Oportunidad: Kuntur ya es liviano, en español y con IA local; no debe "secuestrar" el completado del shell.

---

## 2. Wave Terminal (waveterm)

**Qué es.** Terminal Electron con "bloques" en mosaico (terminal, vista previa de archivos, web, sistema, editor) y
Wave AI. Mismo producto que "Waveterm".

**Novedades recientes**
- v0.12.0 (16-oct-2025): panel lateral de **Wave AI** con adjuntos; v0.12.1 (20-oct-2025): seguimiento OSC 7 y
  contexto del shell (carpeta, historial, códigos de salida) para la IA; v0.12.2 (4-nov-2025): herramienta de escritura
  de archivos con **vista previa del diff y revertir**; v0.12.3 (17-nov-2025): almacén de secretos (`wsh secret`) y
  pegar imágenes en la terminal.
- v0.13.0 (8-dic-2025): IA local/BYOK (OpenAI-compatible, Gemini), presets, widget de configuración unificado,
  contraseñas SSH en el almacén de secretos. v0.13.1: BYOK sin telemetría, Git Bash autodetectado en Windows.
- v0.14.0 (10-feb-2026): **Durable Sessions** para SSH (la sesión remota sobrevive a cortes), **monitor de
  conexión**, OSC 52, imágenes en la IA.
- v0.14.2 (12-mar-2026): **insignias de bloque y pestaña** con íconos de color y prioridad que suben a la barra de
  pestañas; **indicador de campana** activado por defecto; comando **`wsh badge`** (ícono, color, prioridad, pitido y
  **insignias ligadas a un PID** que se borran cuando el proceso termina), documentado para hooks de Claude Code;
  "marcar" pestañas.
- v0.14.4 (26-mar-2026): **barra de pestañas vertical**; ícono de Claude en la cabecera mientras corre Claude Code;
  errores de configuración movidos al visor de configuración con aviso de cambios sin guardar.
- v0.14.5 (16-abr-2026): **Visor de procesos** (CPU/RAM, ordenar, enviar señales, local y remoto), **modo Quake**
  (`app:globalhotkey`), arrastrar archivos = ruta citada, botones de división opcionales, F2 renombra pestaña, botones
  3/4 del ratón = atrás/adelante en la web, copia que recorta espacios finales.
- v0.14.6 (4-dic-2026): se quita el proveedor de IA alojado por Wave (solo claves propias o modelos locales);
  `wsh tab list/move`.
- Fuentes: https://docs.waveterm.dev/releasenotes · https://github.com/wavetermdev/waveterm/releases

**Quejas/pedidos**: Flatpak #1093, "Wave Agent Mode" #2168, **recordar la última carpeta** al reabrir #2057/#1662,
editar atajos por defecto #1943, opción para **ocultar barra de pestañas y lateral** #1022, widget de GPU #2824,
pegar imágenes #2261, movimientos vim entre bloques #1526.

---

## 3. Tabby (ex Terminus)

**Qué es.** Terminal + cliente SSH/serie/Telnet multiplataforma (Electron), con bóveda cifrada de credenciales,
SFTP integrado, perfiles y plugins.

**Novedades recientes** (v1.0.230 → v1.0.238; el sitio solo muestra día/mes)
- v1.0.231 (3-may): esquema `tabby://`, conexiones rápidas por plugin, **contraseña de la bóveda precargada para MFA**,
  descarga SFTP con clic derecho. v1.0.232: **aviso antes de abrir enlaces de aplicación** (seguridad).
- v1.0.233: botón de refrescar SFTP y atajo para abrir el panel SFTP.
- v1.0.234: **"Exportar a archivo"** en el menú contextual de la terminal; auto-sudo en más idiomas.
- v1.0.235 (22-jul): **pestañas fijadas**, **carpetas de perfiles anidadas en árbol**, atajos con rueda del ratón,
  botones conectar/desconectar/reconectar para serie.
- v1.0.236 (23-sep): **bóveda de conexiones con buscador**, **cambio de pestaña MRU**, atajo para insertar nueva
  línea, `$TERM` por perfil SSH.
- v1.0.237 (25-sep): fondo **Acrylic** de Windows 11 y **etiquetas personalizadas para paneles divididos**.
- Fuente: https://github.com/Eugeny/tabby/releases

**Quejas**: arrastrar pestañas a otra ventana #581 (55), Mosh #593 (50), **resaltado de palabras clave** en la salida
#632 (42), RDP #5854, `tmux -CC` #5030, gráficos kitty #9819, **SFTP lento** #8972, SFTP con zlib falla en russh
#10780 (relevante: Kuntur también usa `russh`).

---

## 4. WezTerm

**Qué es.** Terminal en Rust (GPU, multiplexor, dominios SSH/WSL, config en Lua). Último estable 20240203; desde
entonces solo nightly (paquetes "0-unstable-2026-03-31").

**Lo distintivo / nightly**: **Quick Select** (seleccionar con letras URLs, rutas, hashes; `quick_select_remove_styling`
para verlos mejor), **Pane Select** con etiquetas, **Launcher** con alfabeto configurable, `PromptInputLine` y
`Confirmation` para diálogos desde Lua, **spinner animado en la pestaña para progreso OSC 9 indeterminado**,
`text_min_contrast_ratio` (contraste mínimo automático del texto), botón de cerrar en pestañas, `is_last_active`
para marcar la pestaña anterior, reenvío de ssh-agent en dominios mux.
Fuente: https://wezterm.org/changelog.html

**Quejas (wezterm/wezterm)**: **terminal desplegable/Quake** #1751 (265, la más votada), tmux control mode #336,
**rastro del cursor** #7387 (148) y #6492 (116) ("lo único que me retiene en Kitty"), **reordenar pestañas y paneles
arrastrando** #549 (133), gráficos kitty #986, cambiar disposición de paneles #3516, **menú, menú contextual y paleta**
#1485. Ritmo de publicación lento es crítica recurrente.

---

## 5. Windows Terminal

**Novedades recientes**
- 1.24 estable (5-mar-2026; preview de ago-2025): paleta que entiende palabras clave en inglés en cualquier idioma,
  página de **Extensiones** (qué perfiles/temas/acciones agregó cada extensión), modo de salida sincronizada.
- 1.25 Preview (5-mar-2026): **buscador en Configuración** (incluye esquemas, perfiles, acciones), **editor visual de
  acciones y atajos**, **protocolo de teclado kitty** (Shift+Enter para agentes), ancho de caracteres ambiguos,
  **persistencia solo del diseño** (sin contenido), +10–20 % de E/S por PGO. Correcciones de pulido: la vista no salta
  durante una búsqueda mientras llega salida; "Mover pestaña" dice izquierda/derecha.
  https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-25-release/
- 1.26 Preview (2-oct-2026): configuración rediseñada (Perfiles agrupados, "Dropdown"), **Workspaces con nombre**
  (ventanas que recuerdan lo abierto; ícono a la izquierda de las pestañas), **notificaciones OSC 777** y
  `bellStyle: notification`, duplicar pestaña la abre a la derecha, **al cerrar una pestaña se va a la usada más
  recientemente**, **Tab Search con vista previa** de la pestaña destino, confirmación al cerrar varias cosas,
  **superposición con el tamaño en celdas al redimensionar**, `dragDropDelimiter`, menos memoria de DWM, se eliminó la
  animación de pestaña nueva. **OSC 7 se anunció en 1.25 y se retiró en 1.26.** 1.26.3133 (nov-2026): desactivar
  arrastrar pestañas. https://github.com/microsoft/terminal/releases/tag/v1.26.2734.0

**Quejas (microsoft/terminal)**: tmux control mode #3656 (336), transferencia XYZMODEM #1999 (270), **scroll
horizontal** #1860 (266), refresco con G-Sync #649, **imágenes en la terminal** #5746 (208), **globalSummon/Quake sin
Terminal abierto** #9996 (189), reordenar perfiles en la UI #8914, **configuración itinerante** #2933, scrollback
infinito #1410, **atajos de ratón** (pegar con botón central, etc.) #1553, Ctrl+C/V distinto por perfil (WSL) #5790.

---

## 6. Ghostty

**Novedades recientes**
- 1.3.0 (9-mar-2026): **búsqueda en el scrollback** (barra arrastrable a cualquiera de las 4 esquinas; hilo propio
  que no consume nada cerrado), **scrollbars nativas superpuestas** (sin canal reservado), **clic para mover el cursor
  dentro del prompt**, superposición de depuración de zonas OSC 133, **notificación al terminar comandos largos**
  (`notify-on-command-finish` = nunca/sin foco/siempre, acción campana o notificación, umbral por defecto 5 s),
  **key tables** modales (estilo tmux) con indicador en pantalla, keybinds encadenados, **copia enriquecida (texto +
  HTML con colores)**, **paleta que salta a cualquier terminal por título o carpeta**, doble clic para renombrar
  pestaña y clic derecho para color, **aviso de actualización como píldora discreta** en la ventana.
  https://ghostty.org/docs/install/release-notes/1-3-0
- 1.4.0 (27-oct-2026): animación de gráficos kitty, **portapapeles kitty (OSC 5522) con imágenes/HTML y diálogo de
  permiso que muestra una vista previa del contenido** (incluidas imágenes), **barra nativa al terminar un proceso
  (fallos rápidos en rojo)**, **"Revisar ventanas…" con procesos en marcha al salir**, notificaciones que se retiran
  al enfocar la terminal y que se reemplazan si repiten texto, paleta con resaltado de coincidencias, iniciales y
  ranking, **arrastrar splits a otras pestañas/ventanas** con overlay del lado de destino, pestañas ocultas liberan GPU,
  `ghostty +ssh` (instala terminfo remoto y reenvía variables), scrollback comprimido (50 MB), modo 2033 (avisar al
  programa que está oculto). Parsea **OSC 7501** (estado de programa) en libghostty pero la GUI aún lo ignora.
  **La GUI ya no tiene hoja de ruta para Windows** (solo libghostty).
  https://ghostty.org/docs/install/release-notes/1-4-0
- Quejas: no hay versión Windows (deja espacio a Kuntur), ausencia de tmux control mode.

---

## 7. iTerm2 (macOS)

**Novedades recientes**
- 3.6.x (2025 – feb-2026): **AI Chat** enlazado a una sesión de terminal o de navegador; **navegador integrado** en
  la jerarquía de pestañas. https://iterm2.com/documentation-ai-chat.html
- **3.7 (8-sep-2026)**: **integración con Claude Code** (estado de cada instancia en la pestaña; sigue "trabajando"
  mientras hay tareas en segundo plano para evitar falsos "inactivo"; comentarios de revisión enviados de vuelta a
  Claude Code), **grupos de pestañas** estilo Chrome (cabecera con nombre y color, plegables a un chip con contador,
  persisten), **app compañera iOS** (pareo por QR, cifrado extremo a extremo, push cuando un agente pide algo),
  **chats de orquestación** que ven todas las sesiones y actúan con control de seguridad (lo riesgoso espera
  aprobación), **Watches** (avísame cuando la sesión llegue a tal estado/condición), **Session Status** (puntos y
  subtítulos en pestañas, por escape codes, `it2` o triggers; posponible), **Cockpit** (ventana con el estado de todas
  las sesiones), **Workgroups**, **Session Notes** (notas flotantes por sesión que persisten), **Session Archives**
  (guardar/restaurar, automático al cerrar), barra de pestañas con scroll, pestañas fijadas, Lock Size/Layout, selector
  de color con cuentagotas, conmutador ordenado por uso reciente, modelo "economy" para tareas baratas.
  https://iterm2.com/downloads/stable/iTerm2-3_7_0.changelog · https://alternativeto.net/news/2026/9/iterm2-3-7-released-with-ios-companion-app-claude-code-integration-tab-groups-and-more/

---

## 8. Hyper

Electron/React con plugins npm. Último canary 4.0.0-canary.5 (jul-2023); repositorio prácticamente inactivo desde
abr-2024; fork comunitario "Hyperia" (issue #8203). Lo que se rescata: ecosistema de plugins y temas por CSS.
**Quejas** (vercel/hyper): **no se pueden reordenar pestañas arrastrando** #911 (132) y #39 (127), `clear` roto con
Git Bash en Windows #1559, **autocompletado de línea de comandos** #1780, **guardar grupos de ventanas** #311, tmux
#2406, cambio de tema fácil #2942, **abrir archivos con Cmd+clic** #413, lentitud/animaciones en 3.1.
https://github.com/vercel/hyper/releases · https://github.com/vercel/hyper/issues/8203

---

## 9. Rio

Rust + WebGPU; frontend macOS "Canario". 2026 muy activo (0.5.9 → 0.5.32):
- 0.5.11–0.5.18 (ago-2026, Canario): **Spaces** con ⌘1–9, barra ⌘K, terminal rápida, paleta difusa con resaltado,
  **selector de temas con vista previa en vivo**, **"watchers" que marcan cuando un texto elegido aparece en la
  salida**, **paneles que se sacan a un panel flotante**, progreso OSC 9;4 en la pestaña lateral y el Dock, gráficos
  kitty con **lightbox** de imágenes.
- 0.5.20 (12-ago): en Windows la ventana queda oculta hasta su primer frame (**sin destello en blanco**).
- 0.5.25 (15-ago): **al pasar sobre un enlace se ve su destino en una píldora de estado**.
- 0.5.28 (17-sep): **campana en una pestaña de fondo la marca con un punto**; integración de shell inyectada sola
  (zsh, fish, PowerShell).
- 0.5.29–0.5.32 (nov-2026): progreso OSC 9;4 animado; en Windows instalador y zip portable con ConPTY reciente
  (sixel, imágenes, IME que sigue al cursor); **aviso/campana al terminar comandos largos** (apagado por defecto).
- https://rioterm.com/changelog · https://github.com/raphamorim/rio/releases
- Pedidos: foco que sigue al ratón #1215, atajos por defecto que chocan en Windows #914, **perfiles de configuración
  con selector** #622, **restaurar sesión al iniciar** #322, integración SSH #1156, **confirmar al salir solo si hay
  apps corriendo** #1635, menús contextuales #630.

---

## 10. Alacritty y Kitty (lo distintivo)

**Alacritty** (núcleo que usa Kuntur): modo vi, **hints por regex** (abrir/copiar URLs y rutas con teclado), IPC
`alacritty msg`. 0.16.0 (oct-2025): más movimientos vi, `msg get-config`, Unicode 17. 0.17.0 (6-abr-2026): rueda
del ratón asignable, TOML 1.1, glifos de bloque integrados. https://alacritty.org/changelog_0_17_0.html
Quejas eternas: **ligaduras** #50 (1456), sixel #910 (687), **scrollbar** #775, scroll suave #2053, **emoji a color en
Windows** #3082, RTL, scrollback ilimitado, **atenuar fondo según foco** #1982, pasar texto visible a programas
externos #1615.

**Kitty** (2025–2026, muy activo): sesiones guardables y conmutables (0.43, sep-2025), **kitten "Choose Files"** con
vista previa (0.45, dic-2025), **scroll suave con inercia y arrastrar pestañas para reordenar/separar** (0.46,
mar-2026), **protocolo y kitten de arrastrar y soltar para TUIs, también por SSH** (0.47, may-2026), **pestañas
verticales** (0.48, jul-2026), shaders personalizados (0.49), `detect_url_regex` para hacer clicables referencias
como `archivo:línea` de compiladores (0.49.2, oct-2026), **docks de ventana/pestaña**, restaurar sesión tras cerrar
sesión de usuario y **Program Status Protocol OSC 7501** (0.50, 3-nov-2026), acción `clear_bell_indicators` (0.51.1).
https://sw.kovidgoyal.net/kitty/changelog/

---

## 11. Contour

Terminal C++/Qt. 0.6.0 (26-dic): pestañas, **capturas de pantalla de la terminal** (`SaveScreenshot`/`CopyScreenshot`),
protección contra pegar entradas enormes. 0.6.2 (7-ene): OSC 133, nombrar y mover pestañas. 0.6.3 (9-abr): **hint
mode** (URLs, rutas, hashes git, IPs → copiar/abrir/pegar/seleccionar), scroll suave con inercia. 0.7.0 (17-ago):
pestañas nativas en la barra de título (arrastrar, sacar a otra ventana, doble clic renombra), splits con zoom,
**layouts guardados** (`--layout`, `SaveLayout` a `layouts.yml`), paleta Ctrl+Shift+P con usados recientemente arriba.
0.8.0 (23-oct): **bloques de comandos** con marca de salida (OSC 133 u **OSC 3008** de systemd sin configurar),
plegado, **gutter con números de línea y marcas de tiempo**, cabecera fija, notificación al terminar, barra de
búsqueda nativa, rutas/URLs subrayadas con `]x`/`[x` para saltar entre enlaces. (El año de cada release no aparece en
la página; por la secuencia, 0.6.x = dic-2025/abr-2026 y 0.7–0.8 = 2026.)
https://github.com/contour-terminal/contour/releases

---

## 12. Termius

Cliente SSH comercial multiplataforma. Rediseño "Termius X" (beta): **pestañas horizontales** en lugar de la barra
lateral, todos los datos en **Vaults**, **paleta Ctrl+J/Cmd+J** para saltar entre pestañas y Ctrl+T para nueva
conexión con búsqueda difusa por host (post fechado jun-2024). IA: generación de comandos dentro del autocompletado,
generación de snippets, **AI Agent (beta)** "chatea con tu infraestructura"; en móvil 6.3.0 (25-ago-2025) un widget de
IA sobre el teclado con historial. Changelog de escritorio 2026 (10.3–10.4.1) solo seguridad/estabilidad (no se pudo
confirmar ninguna función de IA nueva en 2026). Lo destacable para Kuntur: snippets compartidos, port forwarding
visual, sincronización cifrada, llaves FIDO2 (según terceros).
https://termius.com/blog/termius-x · https://docs.termius.com/changelog · https://termius.com/blog/ai-agent

---

## Patrones que se repiten (2026)

1. **Barra vertical de sesiones enriquecida** (Warp, Wave, kitty, iTerm2): rama, worktree, diff, PR, estado del agente.
2. **Integración explícita con Claude Code/Codex** y **OSC 7501** (kitty 0.50, Ghostty 1.4 parsea, Zellij 0.46, Warp
   con plugin, iTerm2 3.7, Wave `wsh badge`). Kuntur ya va adelante en estado exacto.
3. **Revisión de código humano → agente** con comentarios en línea (Warp, iTerm2 3.7).
4. **Grupos y fijado de pestañas, MRU** (Warp, iTerm2, Tabby, WT 1.26).
5. **Notificaciones con umbral y sin ruido** (Ghostty, WT 1.26, Rio, Contour).
6. **Plantillas/espacios de trabajo** (Warp Tab Configs, WT Workspaces, Contour layouts, kitty sessions).
7. **Control desde el móvil** (Warp Remote Control, iTerm2 Buddy).
8. **Terminal desplegable global** sigue siendo de lo más pedido (WezTerm, WT, Wave la agregó).

---

## Ideas concretas para Kuntur (no las tiene hoy)

| # | Idea | Esfuerzo | Impacto | Origen |
|---|---|---|---|---|
| 1 | **Rama, worktree y +/− líneas en cada sesión de la barra lateral**, chip de PR opcional (si hay `gh`), y que el buscador filtre también por rama. Lectura barata con `git` al cambiar OSC 7 / al terminar un comando, nunca en bucle. | Bajo–medio | Alto: con varios agentes en worktrees es lo primero que se busca | Warp vertical tabs — https://docs.warp.dev/terminal/windows/vertical-tabs/ |
| 2 | **Revisar los cambios del agente con comentarios en línea**: en la vista de diff, clic en una línea → comentario; "Enviar N comentarios al agente" los pega como Markdown (archivo:línea + texto) en la sesión del agente, sin Enter (igual que "Enviar a terminal"). | Medio | Alto: cierra el ciclo agente → revisión → corrección dentro de Kuntur | Warp code review (2026-03-25/04-01) — https://docs.warp.dev/changelog/2026/ · iTerm2 3.7 — https://iterm2.com/downloads/stable/iTerm2-3_7_0.changelog |
| 3 | **Editor de prompt enriquecido para agentes (Ctrl+G)**: caja multilínea sobre la sesión con ratón, selección normal, `@archivo` con el autocompletado de rutas de Kuntur, pegar/arrastrar imágenes, historial de prompts; envía con bracketed paste a Claude Code/Codex/OpenCode. Ajuste "Ctrl+Enter envía". | Medio–alto | Alto: escribir prompts largos en un TUI es la queja diaria | Warp Rich Input — https://docs.warp.dev/agent-platform/cli-agents/overview/ |
| 4 | **Cola de prompts**: encolar el siguiente mensaje mientras el agente trabaja; Kuntur lo envía solo cuando el estado (hooks/OSC 7501) pasa a "esperando/listo". Chip "1 en cola · Enviar ahora · Quitar". | Medio | Alto (ahorra esperar mirando) | Warp `/queue` (2026-06-03) — https://docs.warp.dev/changelog/2026/ |
| 5 | **Grupos de pestañas** con nombre y color, plegables a un chip con contador; **fijar pestañas**; **color automático por carpeta** (regla en config). | Medio | Medio–alto con 8+ sesiones | Warp (2026-07-03, 07-23, 05-14) · iTerm2 3.7 · Tabby 1.0.235 — https://github.com/Eugeny/tabby/releases |
| 6 | **Ctrl+Tab por uso reciente (MRU)** con vista previa, y **mostrar el número de atajo (1–9) sobre cada pestaña mientras se mantiene Ctrl/Alt**; al cerrar una pestaña volver a la usada antes. | Bajo | Medio (pulido diario) | Warp (2026-05-14, 2026-08-27) · Tabby 1.0.236 · WT 1.26 — https://github.com/microsoft/terminal/releases/tag/v1.26.2734.0 |
| 7 | **Plantillas de sesión** ("Tab Configs"): carpeta + shell + agente + argumentos + comandos de arranque + worktree con rama autogenerada + perfil MCP, en un clic desde "+", paleta o bienvenida; enlace `kuntur://plantilla/<nombre>`; "Guardar sesión actual como plantilla". | Medio | Alto (arranque repetible de proyectos) | Warp Tab Configs · Contour layouts · WT Workspaces — https://www.warp.dev/blog/universal-agent-support-level-up-coding-agent-warp |
| 8 | **Terminal desplegable global (modo Quake)**: atajo del sistema (`RegisterHotKey`) que muestra/oculta una ventana de Kuntur arriba de la pantalla, aunque Kuntur esté minimizado. | Medio | Medio–alto (WezTerm #1751 es el pedido más votado; WT #9996) | Wave 0.14.5 · WezTerm #1751 — https://github.com/wezterm/wezterm/issues/1751 |
| 9 | **Vigilantes de texto y resaltado de palabras**: reglas "si aparece `error`/`Listening on`/`password:` → resaltar, insignia en la pestaña o toast"; también "avísame cuando esta sesión termine/aparezca X" desde el menú del bloque. | Medio | Medio–alto | iTerm2 3.7 Watches/Triggers · Rio watchers (0.5.17) · Tabby #632 — https://rioterm.com/changelog |
| 10 | **Modo pistas con teclado** (Ctrl+Shift+Espacio): etiqueta con letras cada URL, ruta, `archivo:línea`, hash git o IP visible; la letra abre/copia/pega/envía al agente. Usa los hints de `alacritty_terminal` que Kuntur ya tiene como núcleo. | Bajo–medio | Medio (flujo sin ratón) | WezTerm Quick Select · Contour 0.6.3 · Alacritty hints · kitty `detect_url_regex` — https://github.com/contour-terminal/contour/releases |
| 11 | **Avisar antes de cerrar** una pestaña/ventana con un agente trabajando o un proceso en marcha, con lista "Revisar sesiones activas…" (ir a cada una o cerrar todas). | Bajo | Medio (evita perder trabajo del agente) | Ghostty 1.4 "Review Windows" · WT 1.26 · Rio #1635 — https://ghostty.org/docs/install/release-notes/1-4-0 |
| 12 | **Insignias programables** desde cualquier CLI: `kuntur badge --icon x --color y --pid N` (y su OSC) por el pipe de `kuntur-hook`, que se borran solas cuando muere el PID; sirve para agentes sin integración (OpenCode, Qwen, scripts). | Bajo–medio | Medio | Wave `wsh badge` (0.14.2) — https://docs.waveterm.dev/releasenotes · iTerm2 `it2` Session Status |
| 13 | **Notas de sesión**: nota flotante/plegable por sesión ("qué le pedí al agente, qué falta") que persiste y se ve en la tarjeta de la vista general. | Bajo | Medio | iTerm2 3.7 Session Notes — https://iterm2.com/downloads/stable/iTerm2-3_7_0.changelog |
| 14 | **Detalles de pulido**: (a) superposición "120×34" al redimensionar; (b) píldora con el destino del enlace al pasar el mouse; (c) **copiar con colores (HTML)** además de texto; (d) marca de hora de inicio en la cabecera del bloque (al pasar el mouse); (e) aviso de actualización como píldora discreta + "Actualizar y reiniciar" en la paleta; (f) ventana oculta hasta el primer frame (sin destello). | Bajo (cada uno) | Medio en conjunto | WT 1.26 · Rio 0.5.25/0.5.20 · Ghostty 1.3 · Contour 0.8 — https://ghostty.org/docs/install/release-notes/1-3-0 |
| 15 | **Control remoto desde el móvil**: publicar el estado de las sesiones (y responder "Permitir/Denegar" o un texto corto) por un enlace con QR, con push cuando un agente espera. Empezar solo en LAN/Tailscale y solo lectura + permisos. | Alto | Alto para quien deja agentes corriendo | Warp Remote Control (2026-05-27) · iTerm2 Buddy (3.7) — https://alternativeto.net/news/2026/9/iterm2-3-7-released-with-ios-companion-app-claude-code-integration-tab-groups-and-more/ |

**Prioridad sugerida (impacto/esfuerzo):** 1, 6, 11, 2, 4, 7, 5, 10, 12, 14 → luego 3, 8, 9, 13 → 15.

**Lecciones de las quejas**: no forzar un completado propio (Warp #1811), permitir ocultar barras (Wave #1022),
recordar la carpeta al reabrir (Wave #2057), configuración itinerante/exportable (WT #2933), reordenar pestañas y
paneles arrastrando (Hyper, WezTerm), SFTP rápido y robusto con `russh` (Tabby #8972, #10780), y mantener la RAM baja
(la crítica nº 1 a Warp y a las terminales Electron).
