# Investigación: gestores y orquestadores de agentes de código (2026-12-13)

Para Kuntur (terminal Windows en Rust/GPUI para agentes de terminal). Grupo: gestores y orquestadores, abiertos y privados.

**Método.** Se revisaron los README y las notas de versión de GitHub con `gh api` (últimos 12 meses), los changelogs oficiales
(Conductor, Cursor, Codex, Devin, Jules, Amp, Nimbalyst, cmux) y la documentación oficial de Claude Code (Desktop y *agent view*).
Las críticas salen de los hilos de Hacker News (API de Algolia), de las issues de GitHub y de blogs.
Las capturas se describen a partir de sus textos alternativos y de la documentación; no se vieron las imágenes.
Si un dato viene de una sola fuente de terceros, se indica.

**Lo que Kuntur ya tiene y por eso no se propone:** pestañas, barra lateral (Sesiones, Agentes, Carpetas, SSH), paleta, vista general,
terminal acoplada, archivos, vista previa web/markdown/diff, lanzador y estado exacto por hooks (incluidos los subagentes),
uso y límites, *worktree* por agente (solo la creación: `kuntur/<agente>-<n>` en una carpeta hermana), MCP por sesión,
bandeja de atención y notificaciones, auditoría, reanudar un chat desde Uso y pantalla de bienvenida.

---

## Panorama en 3 líneas

1. **El mercado se consolidó y se cerraron productos.** Terragon cerró el 16-01-2026. Jules se apaga el 31-12-2026. Vibe Kanban
   anunció su cierre y quitó la nube el 29-11-2026. Crystal pasó a Nimbalyst (02-2026). Meta compró Conductor (04-11-2026),
   aunque sigue activo. Cursor pasó a llamarse "Grok Build". Superset pasó a llamarse **Paradev**. Emdash pasó a "Emdash Classic"
   (viene una 2.0).
2. **Todos convergen en el mismo flujo:** *worktree* por tarea → estado por agente (trabajando, espera, listo) → diff con comentarios
   que vuelven al agente → PR con CI → fusionar → archivar. Ahora suman uso y costo, automatizaciones programadas, control desde el
   móvil y agentes que lanzan agentes.
3. **Windows sigue mal cubierto.** Conductor, cmux, Paradev y Sculptor son solo para Mac (o Mac y Linux). Agent Deck y Claude Squad
   necesitan tmux o WSL. Funcionan en Windows nativo Emdash, Nimbalyst, Claude Code Desktop, la app de Codex, Factory Desktop,
   Cursor y Kiro, y casi todos son Electron o IDE. Para una terminal nativa y liviana en Windows, el hueco sigue abierto.

---

## Productos

### 1. Conductor (conductor.build) — privado, macOS (Windows y Linux "aún no")
- **Qué es:** app de Mac para correr agentes en paralelo (Claude Code, Codex, Cursor, OpenCode, Muse Code, Antigravity), cada
  uno en un *workspace* (worktree + rama) con nombre de ciudad.
- **Estado:** íconos por workspace en la barra lateral y en Home. Desde 0.101 cada caso tiene su ícono (plan listo, pregunta,
  permiso). Hay un indicador "matriz" de estado (0.85, experimental, luego también en locales). Secciones y agrupación por estado
  (Backlog, En curso, En revisión, Hecho), con arrastre para cambiarlo (0.95). Opción de orden manual (0.92).
- **Diff y revisión:** visor de diff (⌘⇧D) que desde 0.84 (02-09-2026) permite **editar archivos dentro del diff**. Los comentarios
  de PR de GitHub se pueden llevar al chat. Con ⌘L se cita texto del chat en el próximo mensaje.
- **PR/merge:** la pestaña Checks junta git status, CI, despliegues, comentarios y *todos*, con botones Crear PR → Fusionar →
  Archivar. Soporta PR apilados (*stacks*, 0.80) y abrir PR en Graphite o Linear.
- **Worktrees:** *setup scripts* al crear, "Files to copy" (`.env.local`…), *Actions* para el botón Run y `CONDUCTOR_PORT` con
  un rango de puertos por workspace. Desde 0.96 los archivados ocupan menos y se limpian los restos. Workspaces multi-repo
  (0.101, 25-11-2026, experimental).
- **Costo:** 0.96 "Know what you're spending" (18-11-2026): el círculo de contexto del compositor muestra el % de contexto,
  los límites y el costo estimado del chat. 0.98 (20-11-2026) agrega una página de Uso con chats, costo y tokens por modelo y
  por workspace en 7, 30 o 90 días. 0.99 muestra el 5 h y el 7 d "como la página de Claude". Hay un ícono experimental en la
  barra de menú con los límites de Claude y Codex.
- **Otros:** *checkpoints* de chat (más rápidos desde 0.95). Desde 0.99 (23-11-2026), **auto-reanudar** Claude Code o Codex cuando
  se libera el límite de uso. Desde 0.95 (16-11-2026), agentes que crean y manejan otros workspaces y chats. *Routines* programadas
  en la nube (0.85). *Loadouts* de modelos compartibles (0.86). Atajos configurables (0.92/0.95). App de iOS y control remoto del
  Mac (0.90/0.92). Artefactos HTML publicables con comentarios por elemento (0.97/0.100). Sonidos de fin personalizables (0.93).
- **Críticas:** solo Mac. Usuarios que se pasaron a Superset se quejan de que agrega mucha UI propia sobre las TUI nativas y de
  su renderizado de texto (HN 48236770). Cerró la nube al pasar a Meta y luego dio marcha atrás.
- Fuentes: https://www.conductor.build/changelog · https://www.conductor.build/changelog/0.96.0-know-what-you-re-spending ·
  https://www.conductor.build/changelog/0.99.0-auto-resume-for-claude-code-and-codex ·
  https://www.conductor.build/changelog/0.95.0-agents-that-manage-your-local-workspaces · https://www.conductor.build/llms-full.txt

### 2. Claude Squad (smtg-ai/claude-squad) — abierto AGPL-3.0, Go, macOS y Linux (tmux)
- TUI: cada tarea es una sesión tmux en segundo plano con su worktree. Pestañas de vista previa y diff (Tab), `s` para
  commit + push, `c` para checkout (commit y pausa), `r` para reanudar y `-y` en modo auto-sí (experimental).
- **Novedades:** v1.0.16 (01-03-2026) pestaña de terminal interactiva e indicador mientras se crea el worktree. v1.0.17
  (12-03-2026) elegir rama de origen y **perfiles predefinidos** de sesión. v1.0.18 (23-05-2026) reordenar con Shift+J/K y diff
  completo solo de la instancia seleccionada. v1.0.20 (20-08-2026) guarda el commit base y recupera instancias cuyo tmux murió.
- No crea PR ni muestra costos, y no anuncia notificaciones.
- **Críticas e issues:** piden escribir en una sesión desde la lista sin adjuntarse, un atajo para copiar la ruta del worktree y
  abrir otro repo sin reiniciar. Hay carreras de stdin entre Bubble Tea y tmux.
- Fuente: https://github.com/smtg-ai/claude-squad/releases

### 3. Crystal → Nimbalyst — Crystal abierto (MIT, congelado), Nimbalyst privado; Mac, Windows y Linux (Electron)
- **Crystal:** v0.3.4 (19-12-2025) agrega "**Merge and archive**" (fusionar y archivar en un clic), varios agentes por worktree y
  panel de cambios redimensionable. v0.3.5 (26-02-2026): deprecado a favor de Nimbalyst.
- **Nimbalyst:** cada sesión es una tarjeta de kanban con worktree opcional en un clic y una barra con los archivos que tocó.
  Novedades de noviembre de 2026:
  - Insignias de color en el riel: naranja si espera, verde si corre, azul si hay algo sin leer.
  - Popovers de uso de Claude y Codex con historial semanal y "ritmo" contra el reinicio.
  - **Commit con IA por *hunks***: cada sesión paralela que edita el mismo archivo commitea solo sus líneas.
  - Detecta archivos cambiados vía shell (`sed -i`) y marca los solapes entre sesiones como "retenidos".
  - Instrucciones editables para las sesiones nuevas.
  - Run Manager de procesos largos (alfa).
  - iOS: responder permisos desde el teléfono.
- Fuentes: https://github.com/stravu/crystal/releases · https://nimbalyst.com/blog/what-shipped-in-nimbalyst-november-2026/ ·
  https://www.nimbalyst.com/changelog/

### 4. Vibe Kanban (BloopAI) — abierto Apache-2.0, Rust + web (`npx vibe-kanban`), multiplataforma; **en cierre**
- Tablero kanban de issues → *workspaces* (rama, terminal y servidor de desarrollo). Diff con **comentarios en línea que van al
  agente**. PR con descripción generada por IA. Navegador integrado con devtools, modo inspección y emulación de dispositivos.
  Más de 10 agentes.
- **Novedades:** v0.1.44 (24-04-2026) cierre anunciado y proyectos solo exportables. v0.1.46 (15-11-2026) agentes desde el
  **registro ACP** y modelo, razonamiento y permisos vía ACP. v0.1.47 (29-11-2026) quitan la nube y corrigen DNS rebinding.
  v0.1.48 (05-12-2026) 5 vulnerabilidades (XSS, proxy de vista previa que exponía la API local, inyección AppleScript en
  notificaciones, inyección de opciones git por URL remota).
- **Críticas (HN 44533004):**
  - Pedía acceso total a GitHub.
  - Telemetría activada por defecto que recogía el email.
  - Al principio todos los agentes escribían en el mismo checkout.
  - "No ofrece nada que no den unas terminales y git worktree".
  - Muchos PR dependientes entre sí.
  - Duda de si el kanban es la UI correcta.
- **Lección para Kuntur:** su vista previa y su servidor local tuvieron fallos graves. El `kuntur-serve` de Kuntur ya limita a
  127.0.0.1, pero conviene revisar el Host header y el *rebinding*.
- Fuentes: https://github.com/BloopAI/vibe-kanban/releases · https://news.ycombinator.com/item?id=44533004

### 5. Sculptor (Imbue) — abierto MIT (sin aceptar contribuciones grandes), macOS y Linux
- Workspaces aislados (worktree; contenedor Docker o remoto experimental), chat con plan y esfuerzo, terminal por workspace,
  pestaña Changes para revisar y commitear, PR con seguimiento de estado y paleta ⌘K. Trae *skills* propias
  (`/sculptor-workflow:fix-bug`: entrevista → test que falla → arreglo). Soporta Claude Code y Pi.
- **Novedades:** 0.48 (21-09-2026) convenciones de nombres automáticos para workspaces, agentes y ramas, y "Night Mode".
  0.50 (16-11-2026) base para Jujutsu (jj), diffs por turno y Commit y PR desde la barra lateral.
- Fuentes: https://github.com/imbue-ai/sculptor/releases · https://news.ycombinator.com/item?id=45427697

### 6. Terragon (terragonlabs.com) — privado, nube; **cerrado el 16-01-2026**
- Orquestador remoto de agentes en segundo plano (Claude Code, Codex…) en la nube, con PR automáticos. Liberó un *snapshot*
  open source sin mantenimiento.
- Fuente: https://raw.githubusercontent.com/terragon-labs/terragon-oss/main/README.md

### 7. Cursor (Agents Window / agentes en la nube) — privado, Windows, Mac y Linux; ahora "Grok Build"
- 3.0 (02-04-2026): **Agents Window**, con muchos agentes en paralelo (local, worktree, nube, SSH), chats lado a lado o en grilla,
  Design Mode para anotar elementos del navegador, `/best-of-n` (la misma tarea con varios modelos, cada uno en su worktree) y
  de commit a PR fusionado.
- 3.2 (24-04-2026): `/multitask` (subagentes asíncronos que se reparten la cola), worktrees en el Agents Window, "traer una rama
  al primer plano local en un clic" y workspaces multi-raíz.
- 3.7–3.10 (06-2026): `/in-cloud`, sesiones que pasan de local a nube, app de iOS con **push cuando termina, necesita input o
  está lista para revisar**, página Customize (hooks, skills, MCP) y Automations con disparadores de GitHub. `/review` con
  Bugbot en 3.7+.
- 10-12/2026: Agent SDK, voz con agentes y agentes "multijugador" en Slack, Teams y PR.
- **Críticas:** foro: el soporte de worktrees en el Agents Window empeoró respecto a `/worktree`. Correr varios agentes dispara el
  gasto de tokens.
- Fuentes: https://cursor.com/changelog/3-0 · https://cursor.com/changelog/04-24-26 · https://cursor.com/changelog/page/5 ·
  https://forum.cursor.com/t/worktrees-in-agents-window/158956

### 8. Claude Code Desktop, *agent view* y claude.ai/code — privado (Anthropic); Desktop en Windows x64/ARM64, Mac y Linux beta
- **Desktop:**
  - Sesiones en paralelo, vista dividida (Alt+clic) e interruptor **Worktree** al iniciar (`.claude/worktrees/`, prefijo de
    rama).
  - Entornos Local, Cloud, SSH y **WSL**.
  - **Diff con comentarios por línea** (Ctrl+Enter envía todos), `/code-review` con tarjeta "Apply fixes".
  - **PR con CI**: *Auto-fix* de checks y comentarios, *Merge when ready* (auto-merge squash) y auto-archivar al fusionar.
  - Navegador con servidores de desarrollo desde `.claude/launch.json` (`autoPort`) y auto-verificación con capturas.
  - Notificación del SO al terminar fuera de foco, tarjeta de Contexto (%) y anillo de uso del plan.
  - *Side chat* con Ctrl+; (`/btw`), mensajes entre sesiones y sugerencias de tareas con "Start all".
  - Aviso: **archivar una sesión con cambios sin commitear en el worktree puede borrarlos a los ~30 días**.
- ***Agent view*** (`claude agents`, CLI ≥ 2.1.139, research preview desde el 11-05-2026):
  - Una pantalla con todas las sesiones en segundo plano, agrupadas en Fijadas, **Listas para revisar**, Necesitan input,
    Trabajando y Completadas.
  - Cada fila muestra una **línea de resumen o la pregunta** (generada por un modelo tipo Haiku) y la etiqueta `#N` del PR,
    coloreada según el estado de CI (amarillo, verde, morado o gris).
  - *Peek* (Espacio) **para responder sin adjuntarse**; *dispatch* de un prompt nuevo con un worktree automático.
  - **Interfaz estable para otras herramientas: `claude agents --json --all`**, con `id`, `state`
    (working/blocked/done/failed/stopped), `status`, `waitingFor`, `cwd` y `sessionId`.
  - Un *supervisor* mantiene las sesiones vivas sin terminal. El hook `Notification` dispara `agent_needs_input` y
    `agent_completed`.
- **Críticas:** "más visibilidad no arregla la confianza"; cada sesión gasta la cuota por separado.
- Fuentes: https://code.claude.com/docs/en/desktop · https://code.claude.com/docs/en/agent-view ·
  https://claude.com/changelog/claude-code-agent-view

### 9. OpenAI Codex app y Codex cloud — privado; Mac (02-02-2026), **Windows nativo (04-03-2026, v26.304, sandbox PowerShell, sin WSL)**, Linux
- Hilos por proyecto, cada uno con su worktree en HEAD separado bajo `$CODEX_HOME/worktrees`. Guarda los 15 más recientes y
  borra al archivar; los fijados y permanentes se conservan. Solo copia archivos versionados, así que pide un setup script para
  `.env` y `node_modules`.
- **Handoff Local ↔ Worktree** de un hilo, con las operaciones git automáticas.
- Panel de diff con comentarios en línea y **stage o revert por hunk o archivo**. Commit, push y PR.
- **Automations** (cron, webhook o manual) en worktrees de fondo, con su resultado en una **bandeja Triage**: los runs sin
  hallazgos se archivan solos; luego se aprueba, se revisa o se rechaza.
- **Diciembre 2026:**
  - 26.1204: sugerencias de reemplazo en comentarios de PR y el motivo de la última acción bloqueada.
  - 26.1209: "Recents" en Code Review, plegar los diffs de tests por defecto y aviso de checkout de worktree incompleto.
  - CLI 0.174–0.177: `codex --cloud`, Agent Command Center (local y nube juntos) y `/status` con límites en vivo.
- Fuentes: https://codex.danielvaughan.com/2026/04/08/codex-desktop-automations/ (tercero; fechas sin confirmar en otra fuente) ·
  https://learn.chatgpt.com/docs/changelog · https://developers.openai.com/codex/app/windows

### 10. Jules (Google) — privado, web y nube; **se apaga el 31-12-2026** (solo lectura desde el 11-11-2026)
- Tareas asíncronas en VM con plan que se aprueba → PR.
- 10-12-2025: tareas programadas y **Suggested Tasks** (busca `#TODO` y propone planes).
- 26-01-2026: **Planning Critic** (un segundo agente revisa el plan: −9,5 % de fallos) y edición y pausa de tareas programadas.
- 02-02-2026: MCP (Linear, Supabase, Neon…).
- 19-02-2026: **CI Fixer** (arregla los checks fallidos de sus propios PR) y autoría del commit configurable.
- Fuente: https://jules.google/docs/changelog

### 11. Devin (Cognition) — privado, web, Desktop/Local, CLI
- Últimos meses (registro diario):
  - 26-10: Activity (progreso + shell) y "Keep Devin awake".
  - 28-10: pestaña Progress con la lista de tareas en vivo.
  - 30-10: **Budgets** de gasto.
  - 09-11: "My Analytics" con uso y límites por persona.
  - 11-11: atajos de barra lateral configurables y **marcar como no leído**.
  - 13-11: `m` activa el auto-merge en Devin Review.
  - 16-11: "**Mark done**" reemplaza Archivar.
  - 18-11: Merge → "Update branch" si el PR está atrasado.
  - 23-11: Alt+clic abre lado a lado; búsqueda de sesiones en Ctrl+K.
  - 03-12: el padre plegado muestra los PR de sus hijos.
  - 08-12: pedir a Devin como *reviewer* en GitHub inicia Devin Review.
  - 09-12: acciones repetidas plegadas en una fila con contador y `git blame` en línea.
  - 10-12: los enlaces de PR se abren en el panel de Devin Review.
- *Playbooks* → *Skills* (23-10). Devin Bots (19-11).
- Fuente: https://docs.devin.ai/release-notes/2026

### 12. Factory (Droids) — privado; Desktop en Mac y **Windows** (08-04-2026), CLI
- Sesiones en la barra lateral con contexto, progreso e historial propios. *Missions* con panel lateral (v0.172, 14-07-2026),
  artefactos validados por esquema y misiones que sobreviven a reconexiones.
- Desde 08-2026: sesiones sin leer y archivar desde el chat.
- Fuentes: https://factory.com/news/factory-desktop · https://docs.factory.ai/changelog/release-notes

### 13. Amp (Amp Inc., separado de Sourcegraph) — privado; CLI/TUI, web, app macOS
- *Threads* con **Thread Map** (11-12-2025: mapa de hilos bifurcados, traspasados o referenciados), *Find Threads* por palabra o
  por archivo tocado (08-12-2025), *Handoff* (13-01-2026) y Agents Panel (09-01-2026).
- Diffs para revisar y hacer stage (16-06-2026). **Diffs ordenados con inteligencia**: primero los archivos que explican el
  cambio (01-09 y 12-10-2026).
- Agentes que lanzan agentes y se mandan mensajes (17-07). Al enviar un mensaje se **redirige** al agente en vez de encolarlo
  (08-09). *Explain Usage*: preguntar a dónde se fueron los tokens (21-08). Runners y orbs remotos compartibles (06–12/2026).
- Retiró la extensión del editor (19-02) y la barra lateral de la TUI (27-08).
- Fuente: https://ampcode.com/chronicle

### 14. Opcode (ex-Claudia, winfunc/opcode) — abierto AGPL-3.0, Tauri; Mac, Windows y Linux
- GUI para Claude Code: navegador de proyectos y sesiones de `~/.claude/projects`, *CC Agents* con system prompt propio en
  segundo plano y su historial, panel de costos y tokens, gestor MCP con "probar conexión", editor de CLAUDE.md y
  **Timeline y Checkpoints**: línea de tiempo ramificada, restaurar, bifurcar y diff entre checkpoints.
- Último release v0.2.0 (31-08-2025); solo commits sueltos en 11-2026.
- **Críticas (issues):** "¿sigue mantenido?", telemetría activa pese a decir "No Telemetry" y cerrar la pestaña de CLAUDE.md
  descarta lo editado.
- Fuente: https://github.com/winfunc/opcode

### 15. CCManager (kbwo/ccmanager) — abierto MIT, Node TUI, **funciona en Windows** (sin tmux)
- Estados (ocupado, esperando, inactivo) con **estrategia de detección configurable por CLI**, *hooks* al cambiar de estado
  (para notificar o automatizar), presets de comando con argumentos de respaldo, copiar los datos de la sesión de Claude entre
  worktrees, devcontainers y **Auto Approval experimental** (aprueba prompts "seguros" verificados por IA).
- **Novedades:** 4.1.23 (28-06-2026) filtrar por estado con Tab. 4.3.2 (30-08-2026) **`.worktreeinclude`** (copia `.env` y
  certificados ignorados) y borrar worktree desde el menú. 4.4.0 (05-09-2026) **restaurar las sesiones previas al arrancar**.
  4.4.4 (27-09-2026) crear el worktree en segundo plano. 4.4.5 muestra la fecha de modificación del worktree en la lista de
  borrado. Soporta Grok Build y Cursor ("Ready to build?" como espera).
- Fuente: https://github.com/kbwo/ccmanager/releases

### 16. Superset → **Paradev** (ParadevAI/Paradev) — código disponible (ELv2), Electron; macOS, Linux experimental, **sin Windows**; iOS y Android
- Worktree, rama y terminal por tarea. Las TUI nativas de los agentes o chat (ACP).
- **Estado en la barra lateral:** indicador de trabajo, **campanita al terminar**, insignia en el dock si alguien espera e
  **insignias de puertos detectados por workspace**.
- **Diff:** comentar y editar, **seleccionar líneas del diff para enviarlas como feedback al agente**, ver checks del PR y
  fusionar.
- Navegador con modo "Design" (clic en el elemento a cambiar).
- **Novedades:**
  - 2.0 (26-10-2026), con fixes casi diarios en 12/2026.
  - Workspaces en la nube y automatizaciones (Slack, Linear, Sentry, webhook; plan Pro).
  - Presets de terminal (al agregar un agente se crea su preset).
  - Acciones masivas en la barra lateral, fijar workspaces y conmutador ⌘;.
  - Tablero de workspaces tipo Linear.
  - Confirmar antes de cerrar una terminal con un proceso vivo y "cerrar todos los puertos".
- **Críticas (HN 48236770):**
  - Nombre confuso con Apache Superset (renombrada luego).
  - Muro de login y descarga su propio OpenCode en lugar del instalado.
  - Congelamientos y terminal mal renderizada.
  - Solo Mac; 20 US$/mes caro; pedidos de licencia de pago único.
  - Puertos y entornos por worktree como "la parte difícil".
  - Los conflictos de merge no se resuelven solos; pedidos de soporte sin git.
- Fuentes: https://github.com/ParadevAI/Paradev · https://news.ycombinator.com/item?id=48236770

### 17. Emdash → "Emdash Classic" (generalaction/emdash) — abierto Apache-2.0, Electron; **macOS, Windows y Linux**
- Agentes en worktrees, en local o **por SSH/SFTP** (credenciales en el llavero del SO). Issues de Linear, GitHub, Jira, GitLab y
  otros → agente. Diff, PR, **checks de CI** y merge desde la app. *Hooks* marcados en la config de cada CLI para estado,
  notificaciones y reanudación.
- **Novedades:**
  - 1.2.3 (02-09-2026): variables de entorno por proyecto y paneles divididos arrastrando.
  - 1.2.5 (18-09-2026): varias cuentas por integración y diffs que **saltan al primer cambio**.
  - 1.2.7 (27-09-2026): recuerda modelo, esfuerzo y modo de acceso por agente y máquina.
  - 1.2.8 (10-10-2026): **página de Uso con lo que queda de la suscripción de Codex y Claude Code y su cuenta atrás**,
    **comentarios del diff al chat** y LSP en el editor.
  - 1.2.9 (23-10-2026): GitLab MR.
  - 1.2.14 (03-12-2026): **subagentes como chats propios** y prefijo de rama por proyecto.
  - 1.2.16: con 1000 worktrees agrega el repo 6 veces más rápido.
- **Críticas:**
  - HN 47140322: conflictos en dependencias compartidas y config, el .deb roto, la UI se arrastra con 78 tareas, ¿aísla del
    entorno local?, pedido de modo servidor web.
  - Issues de 12-2026 en Windows: actualizar un `.msi` y quitar la entrada vieja borra Emdash, "Open in" se cuelga y los
    backticks se eliminan del prompt.
- Fuentes: https://github.com/generalaction/emdash/releases · https://news.ycombinator.com/item?id=47140322

### 18. Kiro (AWS) — privado; IDE en Mac, Windows y Linux, CLI y Autonomous Agent
- IDE basado en *specs* (requisitos → diseño → tareas) con *hooks* de agente. Desde 10-2026, disparadores Prompt Submit y Agent
  Stop. 1.0.337 (18-08-2026): en Windows el agente usa PowerShell y el perfil de terminal configurado. 1.2.56 (08-10-2026):
  Workflow Feedback, Power Search y Flexible Hook Matching. El Autonomous Agent toma tareas y abre PR en segundo plano.
- Datos más débiles: snippets del changelog y blogs.
- Fuentes: https://kiro.dev/changelog/ide/ · https://kiro.dev/changelog/ide/1-2-56/

### 19. cmux (manaflow-ai/cmux) — abierto GPL, Swift/AppKit + libghostty; **solo macOS**; el competidor más parecido a Kuntur
- **Estado:**
  - **Anillo azul en el panel y pestaña iluminada** cuando un agente pide atención.
  - **Panel de notificaciones** con "saltar a la más reciente sin leer".
  - Barra lateral vertical con **rama git, número y estado del PR vinculado, carpeta, puertos en escucha y texto de la última
    notificación** por workspace.
  - Lee OSC 9/99/777 y **OSC 7501** (0.65.1, 12-10-2026: idle, working, blocked, done, error).
  - *Hooks* instalados también en hosts SSH (0.65.0).
- **Novedades 0.65.x (05/12/14-10-2026):**
  - **Marcador en la barra de desplazamiento por cada prompt enviado al agente** y "riel de turnos" (luego quitado).
  - **Búsqueda global en sesiones abiertas de Claude y Codex por lo que se dijo** (Cmd-Opt-F) y en el scrollback.
  - Cmd-Shift-B vuelve al panel donde enviaste el último prompt.
  - "Find Work": lista de workspaces, agentes, atención y PR.
  - `cmux session move` lleva una sesión de Claude (transcript, memoria y worktree) entre el Mac y un host SSH.
  - `cmux paste --submit` y API por socket.
  - Aviso "agente activo" al cerrar e indicador de candado al escribir contraseña.
  - Eco local predictivo en SSH.
  - `claude-teams` en paneles nativos.
  - Packs de config y comandos por proyecto en `cmux.json`.
  - App de iOS con push cifrado.
  - Sin publicar: "Merge Workspace Into", y que el setup de worktree no copie symlinks que salen del repo.
- **Críticas (HN 47079718):** "un desastre con bugs" al principio (pestañas que no cambian, foco perdido). Arrastrar pestañas sin
  indicador de destino. Atajos difíciles. Por qué no subirlo a Ghostty. Muchos no quieren cambiar de terminal. Motivo del autor:
  la notificación de Claude siempre dice solo "Claude is waiting for your input", sin contexto.
- Fuentes: https://github.com/manaflow-ai/cmux · https://github.com/manaflow-ai/cmux/blob/main/CHANGELOG.md ·
  https://news.ycombinator.com/item?id=47079718

### 20. Agent Deck (asheshgoplani/agent-deck) — abierto MIT, Go + Bubble Tea + tmux; macOS, Linux, **Windows solo vía WSL**; TUI, CLI y web
- Una lista para más de 15 *harnesses* con estado en vivo (corriendo, esperando, inactivo, error) leído por hooks o por pantalla.
  Las sesiones se reanudan al reiniciar. **Bifurcar conversación.**
  `agent-deck session send` (un agente le pasa trabajo a otro) y `session handoff` (lleva una conversación de Claude a un Codex
  nuevo). *Conductor*: un agente vigila al resto y reporta por Telegram, Slack o Discord. Remotos por SSH, web y móvil. MCP,
  skills y worktree por sesión. Sandbox Docker.
- **Novedades:**
  - 1.16.30 (18-10-2026): **presupuestos de costo que bloquean envíos al agotarse** (por sesión, grupo, día, semana o mes),
    deduplicación de costos de Claude, `session command` para slash-commands seguros, vista Triggers y *goals* con tope de
    tokens, turnos y minutos.
  - 1.16.45 (12-12-2026): chat remoto con borrador y bandeja de salida *offline*, `discover` (encuentra conversaciones de
    Claude, Codex y otros sin importar), estado `interactive-menu` en diálogos de arranque de Codex y abrir una sesión la marca
    como vista.
- **Lecciones de seguridad aplicables:**
  - Escapar los bytes de control al enviar teclas.
  - Limpiar los títulos de sesión de escapes y caracteres bidi.
  - No escribir MCP a través de symlinks de `.mcp.json` que apunten fuera del proyecto.
  - OSC 52 del panel solo justo después de una interacción.
- Fuentes: https://github.com/asheshgoplani/agent-deck · https://github.com/asheshgoplani/agent-deck/releases

### 21. Otros encontrados (GitHub, awesome-agent-orchestrators)
- **Calyx** (macOS, libghostty): **bandeja de aprobaciones** de permisos y diff en la terminal.
- **herdr, pohunek, pando, Termio**: demonios que mantienen las sesiones vivas tras cerrar la UI o reiniciar.
- **Agent Console** (Tauri): *snapshots* por turno con diff y **rebobinado**.
- **Claudette**: aprobación de planes, checkpoints y bifurcar el workspace.
- **Codealong** (incluye Windows): rastrea todas las sesiones de agentes ya abiertas en la máquina, por repo y worktree.
- **Caprock**: costo por sesión y **por PR** a precio de API.
- **worktree-clash / Foremerge** (HN 49789356): detectar antes del merge que dos worktrees tocan lo mismo.
- **Agent Duel**: comparación a ciegas de dos modelos en worktrees.
- **patchmux**: combina worktrees paralelos en un solo servidor de desarrollo.
- Fuente: https://github.com/andyrewlee/awesome-agent-orchestrators

---

## Críticas recurrentes de usuarios (transversales)
1. **El cuello de botella es la revisión, no el agente:** "4 agentes terminaron en 25 min; revisar y fusionar me llevó 3 h". En la
   práctica el techo es de 3–4 tareas paralelas. (https://pub.towardsai.net/i-ran-4-claude-code-agents-in-parallel-the-bottleneck-was-me-f596bc7f393e ·
   https://flaviocopes.com/parallel-agent-conflicts/)
2. **Worktrees sin entorno:** faltan `.env`, `node_modules`, puertos en choque y servicios Docker compartidos. Lo resuelven los
   *setup scripts*, `.worktreeinclude` y los puertos por workspace.
3. **Conflictos lógicos** entre ramas paralelas que git no ve hasta fusionar.
4. **Peso y bloqueo:** Electron lento y "me encierra en su flujo"; se prefieren las TUI nativas de los agentes. Ese es el argumento
   de cmux y Superset frente a Conductor.
5. **Privacidad:** telemetría por defecto (Vibe Kanban, Opcode), permisos amplios de GitHub y muros de login.
6. **Notificaciones sin contexto** ("Claude is waiting for your input").
7. **Plataforma:** la mayoría son solo para Mac; Windows queda relegado o dependiente de WSL.
8. **Costo:** varios agentes multiplican la cuota; se piden presupuestos y explicar "a dónde se fue el gasto".

---

## Ideas concretas para Kuntur (que aún no tiene)

| # | Idea | Qué haría en Kuntur | Esfuerzo | Impacto | Origen |
|---|---|---|---|---|---|
| 1 | **Ciclo de vida del worktree: revisar → fusionar → archivar** | Hoy Kuntur solo crea el worktree. Faltan: menú de la pestaña o fila del agente con "Ver cambios contra `main`" (diff existente), "Fusionar (merge/squash) en la rama base", "Crear PR" (`gh pr create --fill`) y "Archivar" (borra el worktree y la rama con confirmación, y **avisa si hay cambios sin commitear**, a diferencia de Desktop, que los borra a los 30 días). También una lista "Worktrees de Kuntur" con su fecha, para limpiar los huérfanos. | Medio | Alto | Crystal "Merge and archive" https://github.com/stravu/crystal/releases · Conductor Checks https://www.conductor.build/llms-full.txt · claude-squad `s`/`c` · ccmanager borrar worktree |
| 2 | **`.worktreeinclude` + script de preparación por repo** | Al crear el worktree, copiar lo listado en `.worktreeinclude` (`.env`, certificados) y, opcionalmente, correr `kuntur-setup.ps1` del repo en la terminal acoplada, con el log visible. Sin copiar symlinks que salgan del repo. | Bajo | Alto | ccmanager 4.3.2 https://github.com/kbwo/ccmanager/releases · Conductor setup scripts / Files to copy · cmux (symlinks) https://github.com/manaflow-ai/cmux/blob/main/CHANGELOG.md · Codex worktrees |
| 3 | **Comentarios en línea en el diff que vuelven al agente** | En la vista previa de diff: clic en una línea → comentario. "Enviar al agente" pega todos como un bloque Markdown (`archivo:línea` + texto) en la sesión del agente, sin Enter, igual que el "enviar salida al agente" que ya existe. | Medio | Alto | Vibe Kanban https://github.com/BloopAI/vibe-kanban · Claude Code Desktop https://code.claude.com/docs/en/desktop · Paradev (seleccionar líneas) · Emdash 1.2.8 |
| 4 | **PR y CI en la pestaña y en la fila del agente** | Con `gh pr view --json number,state,statusCheckRollup` cada 60 s, solo en las pestañas con rama: mostrar `#123` coloreado (amarillo pendiente, verde OK, rojo falla, morado fusionado). Clic = abrir el PR; si falla, "Pedir al agente que arregle el CI" con el log del check. | Bajo-medio | Alto | cmux (rama + PR en la barra lateral) · *agent view* (`#N` por estado) https://code.claude.com/docs/en/agent-view · Desktop "Auto-fix" · Jules CI Fixer https://jules.google/docs/changelog |
| 5 | **Sesiones en segundo plano de Claude (`claude agents --json --all`)** | Leer esa interfaz estable y mostrar en "Agentes" las sesiones de fondo (working/blocked/done/failed) aunque no estén en una pestaña de Kuntur. Clic = pestaña nueva con `claude attach <id>`. "Responder" escribe sin adjuntarse. Cuenta en la bandeja de atención. | Medio | Alto | https://code.claude.com/docs/en/agent-view |
| 6 | **Auto-reanudar al liberarse el límite** | Kuntur ya conoce el `resets_at` de 5 h y de la semana. Si un agente se detiene por el límite, ofrecer "Reanudar cuando se libere": a esa hora escribe "continúa" (o `--resume`) en la sesión y lo notifica. | Medio | Medio-alto | Conductor 0.99 https://www.conductor.build/changelog/0.99.0-auto-resume-for-claude-code-and-codex |
| 7 | **Presupuestos de gasto con aviso o bloqueo** | En Uso: tope diario, semanal o mensual (global o por sesión). Avisar al 80 %; al 100 %, avisar o (opcional) pedir confirmación antes de enviar al agente. Kuntur ya tiene el almacén de costos. | Bajo-medio | Medio | Agent Deck 1.16.30 `[costs.budgets] enforce` https://github.com/asheshgoplani/agent-deck/releases · Devin Budgets https://docs.devin.ai/release-notes/2026 |
| 8 | **Checkpoint automático por prompt y "Volver aquí"** | En el hook `UserPromptSubmit`, `git stash create` (no toca el árbol) guarda el estado en `refs/kuntur/checkpoints/<sesión>/<n>`. En el riel de prompts (idea 9), "Ver cambios desde aquí" o "Restaurar archivos a antes de este prompt", con confirmación. Sirve para cualquier agente, no solo Claude (`/rewind`). | Medio | Alto | Opcode Timeline & Checkpoints https://github.com/winfunc/opcode · Agent Console (snapshots por turno) · Conductor checkpoints · Codex revert |
| 9 | **Marcas de prompt del agente en la barra de desplazamiento** | Kuntur ya marca cada comando (OSC 133). Sumar una marca de otro color por cada prompt enviado al agente (hook `UserPromptSubmit` u OSC 7501), con la vista previa del prompt al pasar el mouse y clic para saltar. | Bajo | Medio | cmux 0.65.0 (marcador por prompt en el scrollbar) https://github.com/manaflow-ai/cmux/blob/main/CHANGELOG.md |
| 10 | **Choques entre worktrees antes de fusionar** | Para las sesiones con worktree del mismo repo: cruzar `git diff --name-only base...HEAD` de cada una y avisar "Claude-1 y Codex-2 tocan `src/lib.rs`" en la fila y en la bandeja. Opcional: `git merge-tree` para un conflicto real. | Bajo-medio | Medio-alto | Foremerge https://news.ycombinator.com/item?id=49789356 · worktree-clash · Nimbalyst (solapes "retenidos") |
| 11 | **Estados de trabajo manuales y "Listas para revisar"** | Además del estado exacto: marcar la sesión como "En revisión" o "Hecho" (o automático al terminar con cambios sin revisar) y agrupar así la sección Agentes. "Marcar como no leído". | Bajo | Medio | Conductor 0.95 (Backlog, En curso, En revisión, Hecho) · *agent view* (grupo "Ready for review") · Devin "Mark done" / "mark unread" |
| 12 | **Puertos en escucha por sesión** | Detectar con sysinfo/`GetExtendedTcpTable` los puertos LISTEN de los procesos hijos de cada pestaña y mostrarlos como chips (`:5173`). Clic = vista previa web. Opcional: `KUNTUR_PORT` distinto por worktree para no chocar. | Medio | Medio | cmux (puertos en la barra lateral) · Paradev (insignias de puertos) · Conductor `CONDUCTOR_PORT` |
| 13 | **Búsqueda global en lo que dijeron los agentes** | Ctrl+Shift+F global: buscar en los transcripts de Claude y Codex (JSONL que Kuntur ya lee para Uso y Auditoría) y en el scrollback de las pestañas abiertas. Resultado = abrir o reanudar ese chat en su carpeta. | Medio | Medio | cmux Cmd-Opt-F · Amp Find Threads https://ampcode.com/chronicle · Conductor (buscar en chats) |
| 14 | **Bifurcar o traspasar una conversación a otra pestaña o agente** | En el menú de la pestaña del agente: "Bifurcar en un worktree nuevo" (`claude --resume <id> --fork-session` en un worktree) y "Pasar a Codex u otro agente" (arma un prompt de traspaso con el resumen, los archivos tocados y el último pedido, y lo pega en una pestaña nueva). | Medio | Medio | Agent Deck fork / `session handoff` https://github.com/asheshgoplani/agent-deck · Amp Handoff y Thread Map · Codex Handoff local↔worktree |
| 15 | **Restaurar los agentes al reabrir Kuntur** | Al cerrar, guardar por pestaña el agente y su `session_id` (los hooks ya lo dan). Al abrir, ofrecer "Reanudar 3 agentes", que relanza `claude --resume` / `codex resume` en su carpeta o worktree. | Bajo-medio | Medio-alto | ccmanager 4.4.0 https://github.com/kbwo/ccmanager/releases · cmux (restaurar sesiones) · Agent Deck (resume al reiniciar) |

**Prioridad sugerida (impacto ÷ esfuerzo):** 2 → 4 → 9 → 1 → 3 → 15 → 11 → 10 → 7 → 5 → 8 → 6 → 12 → 13 → 14.

**Notas de diseño y riesgo para Kuntur:**
- Para el estado y la UI basta con las CLI que ya existen (`git`, `gh`, `claude agents --json`); no hace falta ACP ni un chat
  propio. La crítica más repetida a Conductor y Superset es que tapan las TUI nativas.
- Seguridad: Agent Deck y Vibe Kanban tuvieron fallos en títulos de sesión con escapes, MCP escrito a través de symlinks y el
  servidor local sin comprobar el Host. Cuando se toquen títulos de IA, MCP o `kuntur-serve`, revisar esos tres puntos.
- Windows nativo sin WSL ni Electron sigue siendo el hueco: Conductor, cmux, Paradev y Sculptor no lo cubren, y Agent Deck y
  Claude Squad exigen tmux.
