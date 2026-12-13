# Kuntur — Investigación de mercado (2026-12-13)

Alcance: terminales y entornos para agentes de IA de terminal (Claude Code, Codex, OpenCode…), con foco en el hueco
de **Windows nativo**. Se leyeron antes `docs/INVESTIGACION.md`, `docs/PLAN.md`, `README.es.md` y `CHANGELOG.md`
(Kuntur 0.3.2: panel de agentes por hooks + OSC 7501, worktree por agente, uso/costo, auditoría, SSH/SFTP, vista
previa, bloques OSC 133, capturas, IA local, actualizador que verifica SHA‑256 + Authenticode, MSI **sin firmar**).

**Método y limitaciones.** Estrellas, descargas e issues se midieron con la API de GitHub el 2026‑12‑13 (`gh api`).
Hacker News se consultó con la API de Algolia. **Reddit no fue accesible** para la herramienta de búsqueda (bloquea el
agente de usuario), así que las quejas de usuarios salen de issues de GitHub, HN, Product Hunt y DEV; cuando una
cifra viene de un sitio que es a la vez competidor se indica. Varias comparativas de terceros se contradicen en
precios; se prefirió siempre la página oficial.

---

## 0. Resumen ejecutivo

1. **El mercado se movió de "terminal con IA" a "centro de mando de agentes".** Los productos con tracción en 2026
   (cmux, Conductor, Superset/Paradev, Orca, T3 Code, Emdash) venden: ver muchos agentes a la vez, saber cuál te
   necesita, worktree por tarea y revisar diffs. Kuntur ya tiene la mayoría de esas piezas.
2. **El hueco "Mac sí, Windows no" existe pero se está cerrando rápido.** cmux, Conductor, Superset/Paradev,
   Agentastic, Ghostty e iTerm2 no tienen Windows. Pero en 2026 aparecieron **Microsoft Intelligent Terminal**
   (fork oficial de Windows Terminal, con barra lateral de agentes y OSC 7501 desde noviembre), **wmux** (~120 k
   descargas), **nana** (Rust + GPUI, como Kuntur), Termexo, cmux‑windows, y los orquestadores multiplataforma
   (Orca, T3 Code, Emdash, Paseo). El diferencial de Kuntur ya no puede ser solo "existe en Windows".
3. **Lo que más duele a los usuarios en Windows** (issues con más 👍): parpadeo/re‑render, ventanas de consola que
   destellan, Shift+Enter, pegar imágenes/texto largo, saltos de scroll, falta de sandbox nativo en Claude Code,
   sandboxes de Codex que fallan al instalarse, avisos de permiso por cada comando, y falta de un instalador simple.
4. **Seguridad es la preocupación n.º 2 tras la precisión** en todas las encuestas; 60 % bloquea cambios del agente
   sin aprobación. Incidentes de 2026 (48 000 archivos borrados por seguir *junctions* de Windows; `.env` leídos pese a
   `.claudeignore`) hacen de "guardarraíles locales, auditables" un argumento de venta real.
5. **Distribución:** todos los competidores Windows serios están en winget y/o Microsoft Store; Kuntur no. Kuntur
   tiene ~31 descargas totales y 0 estrellas: **el cuello de botella hoy es distribución y confianza (firma), no
   funciones.**

---

## 1. Mapa competitivo

### 1.1 Terminales y entornos con foco en agentes

| Producto | Plataformas | Precio / modelo | Licencia | Tracción (GitHub, 2026‑12‑13) | Notas |
|---|---|---|---|---|---|
| **Warp** | macOS, Linux, Windows | Free; Build 20 $/mes; Max 200 $/mes; Business desde 50 $/usuario/mes; Enterprise a medida. El uso de agente se cobra en dólares incluidos; BYOK en todos los planes para orgs ≤ 10 personas | AGPL‑3.0 (cliente abierto desde abr‑2026) | 66,3 k ★ | "Agentic development environment"; nube (Oz, Factories) |
| **Microsoft Intelligent Terminal** | **Windows** | Gratis | MIT | 2,4 k ★; ~118 k descargas de *assets* Windows | Fork de Windows Terminal (Build 2026). 0.3 (nov‑2026): barra lateral vertical con estado de agentes, punto de atención, modo *headless*, búsqueda global; 0.3.3213 añade **OSC 7501**; ACP; Store + winget |
| **cmux** | **solo macOS** (port Windows = PR abierto, oct‑2026) | Gratis; "Founder's Edition" opcional; VMs en la nube desde 50 $/mes | GPL‑3.0 (partes BSL) | 29,2 k ★ | libghostty; anillos de notificación, barra de metadatos, navegador, API por socket. Show HN: 198 pts |
| **Ghostty** | macOS, Linux (**sin Windows GUI**) | Gratis | MIT | 65,2 k ★ | Sin funciones de agente; forks comunitarios para Windows |
| **Wave Terminal** | macOS, Linux, Windows | Gratis (Apache‑2.0) | Apache‑2.0 | 22,8 k ★ | Electron; IA integrada con BYOK |
| **Tabby** | macOS, Linux, Windows | Gratis | MIT | 75,8 k ★ | SSH/SFTP/serie; Electron |
| **WezTerm** | macOS, Linux, Windows | Gratis | MIT | 29,9 k ★; ~865 k descargas Windows (últimas 100 versiones) | Sin estado de agentes |
| **Windows Terminal** | Windows | Gratis | MIT | 105,6 k ★ | 1.24/1.25: extensiones, búsqueda en ajustes, *synchronized output*, Kitty keyboard; sin estado de agentes |
| **wmux** (openwong2kim) | **Windows** | Gratis | MIT | 478 ★; **~120 k descargas** | Electron + xterm.js; demonio que sobrevive al cierre; navegador CDP + MCP; marca comandos peligrosos; winget + choco |
| **wmux** (amirlehmam) | Windows | Gratis | MIT | 476 ★; ~21 k descargas | "Multiplexor original de Windows para agentes" |
| **nana** | **Windows** 10+ (servidor también Linux/macOS por SSH) | Beta gratis | ? (sin repo encontrado) | PH: 93 pts | **Rust + GPUI + motor de Ghostty**: arquitectura casi idéntica a Kuntur. 12 agentes, estados trabajando/espera/listo, worktrees, diffs, servidor aparte (sobrevive al cierre) |
| **Termexo** | Windows (Fleet: multi‑OS) | Gratis | MIT | 128 ★ | Tauri; claves en Administrador de credenciales; reanudar sesiones nativas; acceso desde el móvil |
| **cmux‑windows** | Windows | Gratis | MIT | 279 ★ | C#, ConPTY, "vibe‑coded" |
| **Paneflow** | Linux, macOS (Windows en curso) | Gratis | MIT | — | Rust + GPUI + alacritty_terminal; JSON‑RPC por *named pipe* |

Fuentes: Warp precios <https://www.warp.dev/pricing>, cambio de precios y BYOK
<https://www.warp.dev/blog/warp-new-pricing-flexibility-byok>, apertura del código
<https://news.ycombinator.com/item?id=47936432>; Intelligent Terminal
<https://devblogs.microsoft.com/commandline/announcing-intelligent-terminal-version-0-1/>,
<https://devblogs.microsoft.com/commandline/intelligent-terminal-0-2-is-here-with-local-model-support/>,
<https://github.com/microsoft/intelligent-terminal/releases> (v0.3, v0.3.3213 con OSC 7501, v0.3.3301),
<https://visualstudiomagazine.com/articles/2026/11/05/intelligent-terminal-0-3-adds-agent-sidebar-and-background-sessions.aspx>;
cmux <https://cmux.com/compare/best-terminal-for-ai-coding-agents>, <https://www.agentastic.dev/alternatives/cmux>,
<https://agentsroom.dev/blog/best-terminal-for-agentic-coding> (PR de Windows), Show HN
<https://news.ycombinator.com/item?id=47079718>; Ghostty sin GUI en Windows
<https://itsfoss.com/news/ghostty-1-4-release.md>, <https://github.com/ghostty-org/ghostty/discussions/12290>;
Wave <https://raw.githubusercontent.com/wavetermdev/waveterm/main/README.md>; Windows Terminal 1.24/1.25
<https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-25-release/>,
<https://www.techzine.eu/news/applications/139337/windows-terminal-1-24-focuses-on-extensions-and-search>;
wmux <https://dev.to/wong2kim/native-windows-terminal-for-ai-coding-agents-no-wsl-15fh>,
<https://github.com/openwong2kim/wmux>, <https://github.com/amirlehmam/wmux>; nana
<https://producthunt.com/products/nana-2>, <https://www.producthunt.com/posts/nana-3>; Termexo
<https://www.producthunt.com/products/termexo>, <https://github.com/gemron/Termexo>; cmux‑windows
<https://github.com/mkurman/cmux-windows>; Paneflow
<https://dev.to/arthurj-dev/building-a-native-terminal-for-ai-coding-agents-in-rust-gpui-2bg4>.
Estrellas/descargas: `gh api repos/<repo>` y suma de `download_count` de los *assets* Windows de las últimas 100
versiones.

### 1.2 Orquestadores / "centros de mando" de agentes

| Producto | Plataformas | Precio | Licencia | ★ | Notas |
|---|---|---|---|---|---|
| **Conductor** | **solo macOS (Apple Silicon)**; lista de espera Windows | Local gratis; Pro 50 $/mes; Teams 60 $/usuario/mes | Cerrado | — | Worktree por espacio; Claude Code, Codex, Cursor, OpenCode; YC |
| **Superset → Paradev** | **macOS**; Linux experimental; **sin Windows** | 1 puesto gratis; Pro 20 $/puesto/mes; Team 60; Ultra 200 | MIT (desde nov‑2026) | 17,4 k | 22 presets de agentes, worktrees automáticos |
| **Agentastic** | **solo macOS 14+** | Gratis | Cerrado | — | 55 definiciones de agentes |
| **Orca** | macOS, Windows, Linux (+ iOS/Android) | Gratis / Enterprise | MIT | 179 k | ~40 agentes, Monaco, navegador |
| **T3 Code** | macOS, Windows, Linux, móvil, web | Gratis | MIT | 98,9 k | "Controla Claude Code, Codex… desde cualquier equipo o teléfono" |
| **Paseo** | macOS, Windows, Linux, móvil, web | Gratis; Hub Pro 15 $/puesto/mes | Apache‑2.0 | 28,0 k | ACP |
| **Emdash** | macOS, Windows, Linux | Gratis | Apache‑2.0 | 6,4 k | 25+ agentes |
| **Claude Squad** | macOS, Linux (Windows requiere tmux) | Gratis | AGPL‑3.0 | 9,0 k | tmux + worktree |
| **Nimbalyst** | macOS, Windows, Linux | Gratis individual; 20 $/usuario/mes equipos | MIT | 2,2 k | |
| **Pane** | macOS, Windows, Linux, WSL | Gratis | AGPL‑3.0 | 0,7 k | |
| **coder/mux** | escritorio | Gratis | AGPL‑3.0 | 2,1 k | |
| **agent-deck / ccmanager** | TUI | Gratis | MIT | 1,4 k / 1,3 k | |
| **Claude Code Desktop (pestaña Code)** | macOS, **Windows**, Linux beta | Plan de Claude | Cerrado | — | Rediseño abr‑2026 para sesiones paralelas con worktrees, terminal integrada, WSL |
| **Codex app** | macOS, **Windows** (desde mar‑2026) | Plan de ChatGPT | Cerrado | — | Sandbox nativo de Windows |

Fuentes: comparativa por plataforma y precio (29‑oct‑2026)
<https://www.autonomous.ai/en-AU/ourblog/conductor-alternatives>; cmux alternatives (ojo: publicada por Agentastic)
<https://www.agentastic.dev/alternatives/cmux>; Conductor <https://www.conductor.build/>,
<https://www.morphllm.com/conductor-ai-coding>, <https://www.ycombinator.com/launches/OHk-conductor-run-a-bunch-of-claude-codes-in-parallel>;
Claude Code Desktop <https://claude.com/blog/claude-code-desktop-redesign>, <https://code.claude.com/docs/en/desktop>;
Codex en Windows <https://news.ycombinator.com/item?id=47251353>, <https://developers.openai.com/codex/windows>.
Estrellas por `gh api` (repos: stablyai/orca, pingdotgg/t3code, getpaseo/paseo, generalaction/emdash,
ParadevAI/Paradev, smtg-ai/claude-squad, nimbalyst/nimbalyst, greenfield-inc/Pane, coder/mux,
asheshgoplani/agent-deck, kbwo/ccmanager).

### 1.3 Los agentes en sí (tamaño de la base)

| Agente | ★ GitHub | Windows |
|---|---|---|
| OpenCode (anomalyco/opencode) | 232,8 k | Nativo (histórico issue "Windows Support", 125 👍) |
| Claude Code (anthropics/claude-code) | 159,2 k | Nativo (requiere Git for Windows) y WSL; 16 065 issues con etiqueta `platform:windows` |
| Codex (openai/codex) | 138,2 k | Nativo con sandbox propio; 13 534 issues `windows-os` |
| Gemini CLI | 109,9 k | Nativo |

- Stack Overflow 2026 (30 903 respuestas, publicado 6‑oct‑2026): 66 % usa asistentes/agentes de código; entre los
  agentes, **Claude Code 66 %** y GitHub Copilot 59 %; el 73 % de quienes usan IA la usa a diario.
  <https://stackoverflow.blog/2026/10/06/the-results-of-the-2026-developer-survey-are-here/>,
  <https://visualstudiomagazine.com/articles/2026/10/06/stack-overflow-2026-survey-vs-code-leads-visual-studio-takes-third.aspx>
- Pulso de Stack Overflow (may‑2026, 1 100 personas): uso de agentes en el trabajo 59 % (31 % en 2025); diario 37 %
  (14 %); **69 % usa un solo agente**, 17 % varios especializados, 16 % varios coordinados.
  <https://stackoverflow.blog/2026/05/27/agents-on-a-leash-agentic-ai-remains-mostly-monitored-at-work>
- JetBrains (may–jul 2026): 90 % de los profesionales usa agentes al menos semanalmente, 68 % a diario.
  <https://blog.jetbrains.com/research/2026/08/18/ai-coding-agent-adoption-2026> (vía resumen de búsqueda; la página
  devolvió 403 al leerla directamente).
- Peso de Windows entre desarrolladores: Stack Overflow 2024 — Windows 59,2 % uso personal, 47,6 % uso profesional
  (macOS 31,8 % profesional) <https://survey.stackoverflow.co/2024/technology#most-popular-technologies-op-sys>; no se
  pudo extraer la cifra 2025/2026 (la página está truncada para la herramienta). JetBrains 2025 cuenta ~1,78 M
  desarrolladores en Windows frente a ~1,53 M en macOS <https://jetbrains.com/ru-ru/lp/devecosystem-data-playground>.
  Conclusión: **Windows es la plataforma más usada y la peor servida** por las herramientas de agentes premium.

### 1.4 Modelos de negocio observados

- **Cliente gratis + IA/nube de pago**: Warp (crédito de agente incluido, BYOK gratis ≤ 10 personas), cmux (VMs desde
  50 $/mes), Paseo (Hub), Termexo/Fleet. <https://www.warp.dev/pricing>, <https://www.agentastic.dev/alternatives/cmux>
- **Suscripción por puesto para orquestación**: Conductor Pro 50 $/mes; Paradev Pro 20 $/puesto; Nimbalyst equipos
  20 $/usuario. <https://www.autonomous.ai/en-AU/ourblog/conductor-alternatives>
- **Gratis y abierto, sin monetizar** (la mayoría de las opciones Windows: Intelligent Terminal, wmux, Termexo, Orca,
  T3 Code, Emdash).
- Rechazo explícito de pagar "por una terminal" y de la cuenta obligatoria/telemetría: hilo de HN sobre los precios de
  Warp (39 pts, 85 comentarios): "Pricing model for a terminal. What a time to be alive", "Also terminal sending
  telemetry. So many no goes", "Warp's account wall disqualified it for me", "Warp was regularly consuming more than
  1GB of RAM". <https://news.ycombinator.com/item?id=45772558>
- Lectura para Kuntur: el mercado no paga por el terminal; paga por (a) cómputo/IA, (b) funciones de equipo (SSO,
  políticas, auditoría centralizada). Una ruta realista: núcleo gratis y abierto (MIT/Apache, como hoy) + patrocinio,
  y a futuro una edición "equipos" con políticas y auditoría exportable.

---

## 2. Qué piden y de qué se quejan los usuarios (Windows y terminales)

### 2.1 Claude Code en Windows (issues de `anthropics/claude-code`, ordenados por 👍)

| Tema | Issue (👍 / comentarios) | Relevancia para Kuntur |
|---|---|---|
| Parpadeo de pantalla durante una llamada | #769 "In-progress Call causes Screen Flickering" (298 / 308, abierto) <https://github.com/anthropics/claude-code/issues/769>; #60435, #60440 flicker en Windows Terminal <https://github.com/anthropics/claude-code/issues/60435> | Kuntur puede soportar *synchronized output* (DEC 2026) y medirlo como argumento |
| Ventanas de consola que destellan | #14828 (39 / 69) <https://github.com/anthropics/claude-code/issues/14828>; #104432 <https://github.com/anthropics/claude-code/issues/104432>; hooks que abren cmd/conhost #27115 <https://github.com/anthropics/claude-code/issues/27115> | `kuntur-hook.exe` debe ser subsistema Windows/oculto |
| Shift+Enter no inserta línea | #1262 (28) <https://github.com/anthropics/claude-code/issues/1262>; #25057 (17) <https://github.com/anthropics/claude-code/issues/25057>; #92771 "modifiers dropped by libuv" <https://github.com/anthropics/claude-code/issues/92771>; #87888 <https://github.com/anthropics/claude-code/issues/87888> | Kuntur controla la codificación de teclas: puede "simplemente funcionar" (Kitty keyboard / win32‑input) |
| Pegar imágenes / texto | #26679 pegar imágenes (31) <https://github.com/anthropics/claude-code/issues/26679>; #32791 Ctrl+V de imagen dejó de funcionar en WT (24 / 31, abierto) <https://github.com/anthropics/claude-code/issues/32791>; #5017 texto multilínea truncado (21 / 27) <https://github.com/anthropics/claude-code/issues/5017> | Kuntur ya lo resuelve (Ctrl+V adjunta imagen): **destacarlo en marketing** |
| Scroll que salta / duplica | #1486 (96) <https://github.com/anthropics/claude-code/issues/1486>; #34794 (18) <https://github.com/anthropics/claude-code/issues/34794>; #52924 duplicados en scrollback (19) <https://github.com/anthropics/claude-code/issues/52924>; #6481 redimensionado (40) <https://github.com/anthropics/claude-code/issues/6481> | Calidad del emulador = diferencial |
| Congelamientos en Windows Terminal | #12234 (19 / 30) <https://github.com/anthropics/claude-code/issues/12234> | |
| Archivos basura (`nul`, `tmpclaude-*-cwd`) | #4928 (234 / 184) <https://github.com/anthropics/claude-code/issues/4928>; #17600 (87) <https://github.com/anthropics/claude-code/issues/17600> | Kuntur podría avisar/limpiar en el árbol de archivos |
| Sandbox nativo en Windows | #46740 (15) <https://github.com/anthropics/claude-code/issues/46740>; doc oficial: "On native Windows, Claude Code runs commands unsandboxed" <https://code.claude.com/docs/en/sandboxing>; prueba dic‑2026: "Windows sandbox is not active… feature gate off" <https://dev.classmethod.jp/en/articles/claude-code-strict-sandbox-native-windows/> | **Hueco grande** (ver §3) |
| Agent teams sin backend en Windows | #24384 "Windows Terminal as a split-pane backend for agent teams" (39, abierto) <https://github.com/anthropics/claude-code/issues/24384>; #34150 psmux <https://github.com/anthropics/claude-code/issues/34150>; Pane recuerda que *agent teams* requiere tmux o iTerm2 <https://github.com/dcouple/Pane> | **Oportunidad directa**: Kuntur como backend de paneles |
| Notificaciones nativas | #67220 canal `windows_toast` <https://github.com/anthropics/claude-code/issues/67220>; insignia de barra de tareas no funciona en Desktop #107473 <https://github.com/anthropics/claude-code/issues/107473> | Kuntur ya lo tiene |
| Prompts de permiso mal disparados | #28240 (210 / 49, abierto) <https://github.com/anthropics/claude-code/issues/28240>; #91650 (61) <https://github.com/anthropics/claude-code/issues/91650> | Permitir/rechazar desde la fila mitiga la fricción |
| Uso / límites | #29579 "Rate limit reached… only 16% usage" (94 / 153) <https://github.com/anthropics/claude-code/issues/29579>; #102264 "Bring back the usage stats panel" (115) <https://github.com/anthropics/claude-code/issues/102264>; #102094 ya no se ve el uso de contexto <https://github.com/anthropics/claude-code/issues/102094> | La vista de Uso de Kuntur responde a esta demanda |
| Desktop pesado | #29045 "spawns 1.8 GB Hyper-V VM on every launch" (64) <https://github.com/anthropics/claude-code/issues/29045>; #26302 lag en Windows (50) <https://github.com/anthropics/claude-code/issues/26302>; #5771 CPU/RAM 100 % (43) <https://github.com/anthropics/claude-code/issues/5771> | Kuntur 60–120 MB: argumento de ligereza |
| Integración con Visual Studio 2026 | #15942 (511 / 160, el más votado de Windows) <https://github.com/anthropics/claude-code/issues/15942> | Señal de que hay muchos devs .NET/Windows sin herramientas |

### 2.2 Codex en Windows (`openai/codex`)

- Instalador: "Support standalone Windows installer (`codex-setup.exe`)" (212 👍, abierto)
  <https://github.com/openai/codex/issues/13993>.
- Ventanas de terminal que destellan tras instalar el demonio (156 👍 / 155)
  <https://github.com/openai/codex/issues/48074>, <https://github.com/openai/codex/issues/48059>,
  <https://github.com/openai/codex/issues/49264>.
- "Unusable on Windows due to permission ask for every shell command" (109 👍)
  <https://github.com/openai/codex/issues/2860>.
- El sandbox nativo falla al instalarse o con archivos en uso: <https://github.com/openai/codex/issues/51601> (127
  comentarios), <https://github.com/openai/codex/issues/24391>, <https://github.com/openai/codex/issues/29072>,
  <https://github.com/openai/codex/issues/17459> (HTTPS/Schannel dentro del sandbox).
- Elegir el shell por defecto (69 👍) <https://github.com/openai/codex/issues/16579>; finales de línea mezclados (75
  👍) <https://github.com/openai/codex/issues/4003>; app que se congela en Windows 11 (87 👍)
  <https://github.com/openai/codex/issues/20214>.
- Pegar: Ctrl+V multilínea se ejecuta al instante <https://github.com/openai/codex/issues/13729>; pegado doble
  <https://github.com/openai/codex/issues/21638>.
- Notificaciones de Windows rotas (clic abre ruta inválida; "Approve" en el toast no aprueba)
  <https://github.com/openai/codex/issues/25197>, <https://github.com/openai/codex/issues/22308>.

### 2.3 OpenCode en Windows

- "Windows Support" (125 👍, 207 comentarios) <https://github.com/anomalyco/opencode/issues/631>; crash de Bun en
  Windows <https://github.com/anomalyco/opencode/issues/33742>; ejecutar el backend en WSL (40 👍)
  <https://github.com/anomalyco/opencode/issues/5635>.

### 2.4 Lo que la gente valora en las terminales para agentes (HN, Product Hunt, comparativas)

- Pestañas verticales + notificaciones fueron *la* razón de cmux: "the only reason I built this was because I wanted
  vertical tabs and nicer notifications"; los usuarios piden indicador de destino al arrastrar, color en la barra,
  integración con worktrees y con *agent teams*, persistencia para "irse y volver a conectarse". Quejas: "buggy mess"
  en el lanzamiento, atajos difíciles. <https://news.ycombinator.com/item?id=47079718>
- "Why does cmux need 200 settings?" — rechazo a la sobrecarga de opciones
  <https://news.ycombinator.com/item?id=49743291>.
- Criterios que repiten las comparativas: muchas sesiones visibles y responsivas, rendimiento nativo (no Electron),
  gestión de la atención, independencia del agente, programabilidad (CLI/socket), disponibilidad de plataforma.
  <https://cmux.com/compare/best-terminal-for-ai-coding-agents>
- Dolores de Windows según wmux: WSL + tmux rompe portapapeles, barra de tareas y rutas; varias ventanas de Terminal
  sin disposición compartida ni persistencia; el terminal de VS Code no es un multiplexor; no se sabe cuándo terminó
  un agente; comandos peligrosos sin aviso.
  <https://dev.to/wong2kim/native-windows-terminal-for-ai-coding-agents-no-wsl-15fh>
- Reseña de Termexo: lo destacado fue reanudar sesiones; crítica: la recuperación restaura la disposición pero no la
  acción en curso; preferencia por soporte nativo frente a pestañas de Windows Terminal o WSL.
  <https://www.producthunt.com/products/termexo>
- Criterios de "mejor terminal IA para Windows" (página de un competidor, MOLTamp): build nativo no solo WSL, Win10 y
  11, sin fricción de rutas WSL, pestañas/paneles, PowerShell/cmd/bash en WSL.
  <https://moltamp-site.pages.dev/best/ai-terminal-for-windows/>
- La mayoría usa **un solo agente** (69 %) y prefiere configuraciones predecibles (68 %): la UX para un agente debe
  ser excelente antes que la de "flota". <https://stackoverflow.blog/2026/05/27/agents-on-a-leash-agentic-ai-remains-mostly-monitored-at-work>

---

## 3. Seguridad y confianza: qué valora el mercado

**Demanda medida**
- Stack Overflow 2025: 87 % preocupado por la precisión de los agentes, 81 % por seguridad y privacidad; 46 %
  desconfía de la precisión de la IA frente a 33 % que confía. <https://adtmag.com/Blogs/WatersWorks/2026/01/Stack-Overflow-Survey.aspx>,
  <https://survey.stackoverflow.co/2025/ai>
- Pulso 2026: 60 % bloquea que los agentes hagan cambios en el sistema sin aprobación; precisión y seguridad siguen
  siendo las dos primeras preocupaciones.
  <https://stackoverflow.blog/2026/05/27/agents-on-a-leash-agentic-ai-remains-mostly-monitored-at-work>
- Stack Overflow 2026: 93 % exige atribución de fuentes para confiar; 38 % de las organizaciones pone límites de uso y
  28 % revisa datos de gasto (→ valor de la vista de Uso/costo).
  <https://stackoverflow.blog/2026/10/06/the-results-of-the-2026-developer-survey-are-here/>

**Incidentes que definen el discurso (2026)**
- Un agente de Claude Code borró ~48 000 archivos y dañó el repositorio git porque **no reconoció *junctions* de
  Windows** como enlaces y las siguió (sep‑2026).
  <https://www.scworld.com/brief/ai-coding-agent-deletes-48000-files-due-to-mishandled-windows-junctions>,
  <https://techradar.com/pro/security/i-broke-something-a-claude-code-ai-agent-deleted-48-000-files-in-just-over-100-seconds-then-apologized-for-doing-so>
- `rm -rf … ~/` borró el *home* <https://www.docker.com/blog/coding-agent-horror-stories-the-rm-rf-incident/>;
  PocketOS: un agente borró la base de producción con un token encontrable en `.env`
  <https://techrepublic.com/article/ai-agent-deletes-company-database-admits-violating-guardrails>; investigación de
  borrados en *home* con GPT‑5.6 Codex <https://cybersecuritynews.com/gpt-5-6-codex-delete-files/>.
- Secretos: Claude Code leyó `.env` pese a `.claudeignore` <https://www.theregister.com/2026/01/28/claude_code_ai_secrets_files/>;
  104 185 copias públicas de `.claude/settings.local.json`, 1 122 con secretos reales (los comandos aprobados con
  credenciales en línea quedan en texto plano) <https://labs.cloudsecurityalliance.org/wp-content/uploads/2026/11/CSA_research_note_claude_code_settings_secret_leak_20261108-csa-styled.pdf>;
  GitGuardian: 28,65 M secretos nuevos en commits públicos en 2025 y los commits asistidos por IA filtran ~2× la base
  <https://darkreading.com/cyber-risk/ai-coding-agents-leak-secrets-github>. Bitwarden: ocultar el `.env` no basta,
  hay que usar un gestor de secretos <https://bitwarden.com/blog/secure-ai-agent-access-with-secrets-manager/>.

**Estado del arte de aislamiento**
- Claude Code: sandbox en macOS, Linux y WSL2; **en Windows nativo, sin sandbox**
  <https://code.claude.com/docs/en/sandboxing>; el `sandbox-runtime` abierto ya tiene código Windows (WFP + ACL NTFS,
  alfa) <https://github.com/anthropic-experimental/sandbox-runtime>.
- Codex: sandbox nativo "elevated" (usuarios de menor privilegio + ACL + firewall) y "unelevated" (token
  restringido de escritura); administrable por `requirements.toml` <https://developers.openai.com/codex/windows>,
  <https://openai.com/index/building-codex-windows-sandbox/> — pero con muchos fallos de instalación (§2.2).
- Docker Sandboxes (`sbx`): microVM por agente, en Windows con Hyper‑V, instalable por winget
  <https://docs.docker.com/ai/sandboxes/>, <https://www.docker.com/blog/docker-sandboxes-run-claude-code-and-other-coding-agents-unsupervised-but-safely/>.
- Intelligent Terminal: lista de agentes "permitidos por política" y Directiva de grupo; aprobación automática
  opcional por proveedor <https://devblogs.microsoft.com/commandline/intelligent-terminal-0-2-is-here-with-local-model-support/>,
  <https://github.com/microsoft/intelligent-terminal/releases>.
- wmux: marca `git push --force`, `rm -rf`, `DROP TABLE`; *named pipes* con token; saneado de entrada del PTY
  <https://dev.to/wong2kim/native-windows-terminal-for-ai-coding-agents-no-wsl-15fh>.
- Termexo: claves en el Administrador de credenciales <https://www.producthunt.com/products/termexo>.

**Funciones de confianza que el mercado premia** (síntesis): (1) aprobación humana visible y rápida; (2) aislamiento
real del sistema de archivos y la red; (3) registro de auditoría consultable/exportable; (4) secretos fuera de
archivos y fuera de la salida; (5) sin cuenta ni telemetría ("local‑first"); (6) binarios firmados.
Kuntur ya cubre (1), (3) y (5) y parte de (4) (SSH y MCP en el Administrador de credenciales).

---

## 4. Distribución en Windows

| Canal | Estado del mercado | Kuntur hoy |
|---|---|---|
| **winget** | WezTerm, Alacritty, Warp, Intelligent Terminal y wmux tienen manifiesto en `microsoft/winget-pkgs` (verificado con `gh api`). Se envía por PR; validación automática y, a veces, revisión manual; los falsos positivos de malware se apelan a Defender <https://learn.microsoft.com/windows/package-manager/package/repository> | **No está** |
| **Scoop** | `extras` tiene wezterm, alacritty, warp-terminal, wave-terminal y tabby; `main` tiene claude-code, codex, opencode (verificado con `gh api`) | No está |
| **Chocolatey** | wmux se distribuye por choco <https://dev.to/wong2kim/native-windows-terminal-for-ai-coding-agents-no-wsl-15fh> | No está |
| **Microsoft Store** | Registro **gratis** para particulares desde sep‑2025 (≈200 mercados, verificación con DNI) y para empresas desde may‑2026 <https://blogs.windows.com/windowsdeveloper/2025/09/10/free-developer-registration-for-individual-developers-on-microsoft-store/>, <https://blogs.windows.com/windowsdeveloper/2026/05/07/publish-to-microsoft-store-as-a-company-now-with-free-registration-and-faster-onboarding/>. Un MSI/EXE Win32 debe ir **firmado** con CA del programa raíz; un **MSIX** lo re‑firma Microsoft (no hace falta certificado) <https://learn.microsoft.com/windows/apps/package-and-deploy/publish-first-app>. Intelligent Terminal y Claude Desktop (MSIX) están en la Store | No está |
| **Firma de código** | Azure Artifact Signing (ex Trusted Signing) ~9,99 $/mes, pero para particulares **solo EE. UU. y Canadá**; fuera, certificado OV de CA (~150–300 $/año); ninguna firma da reputación SmartScreen instantánea <https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options>, <https://azure.microsoft.com/en-us/pricing/details/artifact-signing/>. **SignPath Foundation**: gratis para OSS con licencia OSI, repo público, build automatizado, MFA, sin componentes propietarios; el editor figura como "SignPath Foundation" <https://signpath.org/>, <https://about.signpath.io/product/open-source> | Sin firmar; política `CODE_SIGNING_POLICY.md` y paso SignPath en CI ya preparados (CHANGELOG) |
| **Auto‑actualización** | Velopack (crate Rust, deltas, sin UAC según usuarios) <https://docs.rs/crate/velopack/latest>; los competidores actualizan desde Store/winget | Propia: descarga MSI, verifica SHA‑256 + Authenticode, reinstala |

Notas: Claude Code en Windows tuvo quejas por un MSIX de la Store que oculta secciones
(<https://github.com/anthropics/claude-code/issues/102150>) y por errores al actualizar
(<https://github.com/anthropics/claude-code/issues/92099>); Codex recibe 212 👍 pidiendo "un instalador estándar"
(<https://github.com/openai/codex/issues/13993>). **Un instalador simple y fiable es en sí una ventaja.**
Kuntur: ~31 descargas en 10 versiones y 0 estrellas (`gh api repos/jrsprescott/kuntur`).

---

## 5. Posicionamiento: dónde está el hueco real de Kuntur

- **Contra Microsoft Intelligent Terminal** (la amenaza principal): ellos tienen marca, Store, ACP y ahora OSC 7501 y
  barra lateral de agentes. Kuntur gana en: uso/costo por agente, auditoría de comandos, worktree por agente,
  permitir/rechazar desde la fila, SSH/SFTP integrado, vista previa/diff, IA local con un clic, español nativo, y
  probablemente RAM. Intelligent Terminal sigue siendo "experimental" y su eje es Copilot.
- **Contra wmux/Termexo (Electron/Tauri)**: Kuntur es nativo (GPUI) y ligero; ellos ganan en persistencia (demonio),
  navegador controlable por MCP y distribución (winget/choco).
- **Contra nana** (Rust + GPUI, Windows): competidor arquitectónicamente gemelo; tiene persistencia por servidor y
  diffs. Kuntur gana en amplitud (uso, auditoría, SSH, vista previa) y en ser abierto.
- **Contra cmux/Conductor/Superset**: no existen en Windows. Mensaje: "lo que cmux/Conductor hacen en Mac, en
  Windows nativo, sin WSL, sin cuenta, en 80 MB".
- **Ángulo hispanohablante**: ninguno de los competidores ofrece interfaz en español; Kuntur sí (i18n es/en).

---

## 6. Oportunidades priorizadas

Escala: **Esfuerzo** S (días) · M (1–3 semanas) · L (1–2 meses). **Impacto** Alto/Medio/Bajo. Ordenadas por
impacto/esfuerzo.

| # | Oportunidad | Esfuerzo | Impacto | Evidencia |
|---|---|---|---|---|
| 1 | **Publicar en winget (y Scoop `extras`)**: manifiesto desde CI en cada versión. Es el canal donde están todos los competidores Windows y donde se instalan Claude Code/Codex/OpenCode | S | Alto | §4: winget‑pkgs tiene Warp, WezTerm, Intelligent Terminal, wmux; Scoop main tiene claude-code/codex/opencode; Kuntur 31 descargas |
| 2 | **Firmar con SignPath Foundation** (ya preparado: licencia MIT/Apache, CI, política). Sin firma no hay Store Win32 ni confianza corporativa; SmartScreen asusta | S–M (trámite) | Alto | §4: requisitos SignPath; Artifact Signing no disponible para particulares fuera de EE. UU./Canadá |
| 3 | **Microsoft Store vía MSIX** (registro gratis; Microsoft firma el MSIX → resuelve SmartScreen aunque falle #2). Desactivar el actualizador propio en esa variante | M | Alto | §4: registro gratis 2025/2026; Intelligent Terminal y Claude Desktop ya en la Store |
| 4 | **Guardarraíl de comandos destructivos con conciencia de Windows** vía hook `PreToolUse`: detectar `rm -rf`/`Remove-Item -Recurse`/`git push --force`/`DROP`, rutas fuera del worktree y **junctions/symlinks** (`FILE_ATTRIBUTE_REPARSE_POINT`); pedir confirmación en la fila del agente y registrar en Auditoría | M | Alto | §3: incidente de 48 000 archivos por junctions; wmux lo vende; 60 % bloquea cambios sin aprobación |
| 5 | **Redacción de secretos** en Auditoría, CSV y bloques (patrones de claves/tokens) + aviso cuando un agente lee `.env`/`settings.local.json`; ofrecer mover el secreto al Administrador de credenciales | M | Alto | §3: `.env` leído pese a `.claudeignore`; 1 122 `settings.local.json` con secretos; GitGuardian 2× |
| 6 | **Backend de paneles para *agent teams* de Claude Code en Windows** (compatibilidad tmux mínima: `split-window`, `send-keys`, `list-panes` sobre el named pipe), y que cada compañero aparezca en el árbol de agentes | M–L | Alto | Issue #24384 (39 👍, abierto), #34150; Pane: requiere tmux/iTerm2; cmux trabaja en lo mismo |
| 7 | **Sesiones que sobreviven al cierre** (modo "segundo plano" en la bandeja: el PTY sigue vivo y se reabre) | L | Alto | Intelligent Terminal 0.3 *headless*; wmux demonio; nana servidor; HN cmux "leave and reattach" |
| 8 | **CLI/API local programable** (`kuntur new-session`, `notify`, `send`, `worktree`) sobre el named pipe existente, documentada | M | Medio‑Alto | cmux socket API y CLI como criterio de compra; Paneflow JSON‑RPC; wmux MCP |
| 9 | **Teclado y render "a prueba de agentes"**: Shift+Enter/Ctrl+Enter que siempre llegan (Kitty keyboard / win32‑input), *synchronized output* sin parpadeo, sin saltos de scroll; publicar una página "Claude Code/Codex en Kuntur: problemas conocidos de Windows que aquí no pasan" | M | Medio‑Alto | §2.1: #769 (298 👍), #1486, #92771, #87888, #52924; Codex #13729 |
| 10 | **Sandbox opcional para Windows nativo** (lanzar el agente con token restringido/AppContainer o integrar `sandbox-runtime`/Docker `sbx` como "perfil aislado" con un clic) | L | Alto (diferencial) | Claude Code sin sandbox en Windows nativo; fallos del sandbox de Codex; Docker sbx en Windows |
| 11 | **Búsqueda y reanudación de sesiones nativas** de Claude/Codex/OpenCode (ya hay "reanudar desde Uso"): buscador global por texto/carpeta y "reabrir con su disposición" | S–M | Medio | Intelligent Terminal 0.3 búsqueda global; reseña de Termexo (lo más valorado) |
| 12 | **Soporte ACP** (Agent Client Protocol) para listar comandos/estado de agentes que no tienen hooks (Pi, Qwen, Kimi, Copilot) | M | Medio | Intelligent Terminal y Paseo usan ACP; Kuntur ya lista Qwen/Gemini |
| 13 | **Posicionamiento y lanzamiento**: comparativa honesta "Kuntur vs Intelligent Terminal vs wmux vs Warp" (RAM, sin cuenta, auditoría, uso/costo), Show HN y Product Hunt, y contenido en español (canal sin competencia) | S | Medio‑Alto | Show HN cmux 198 pts; HN rechaza cuenta/telemetría/RAM de Warp; ningún competidor en español |
| 14 | **Panel de límites y contexto siempre visible** (5 h / semanal / % de contexto por sesión) — Anthropic lo quitó de Desktop y la gente lo pide | S | Medio | #102264 (115 👍), #102094, #29579 (94 👍); 38 % de las orgs limita el uso |
| 15 | **Build ARM64** (Snapdragon X) | M | Bajo‑Medio | Issues de Cowork en ARM64 <https://github.com/anthropics/claude-code/issues/66535>; opencode #4340 (24 👍) |

**Recomendación de secuencia:** 1 → 2 → 13 (distribución y confianza, semanas) en paralelo con 4 y 5 (seguridad, el
mensaje que distingue a Kuntur de Intelligent Terminal); luego 6 y 8 (integración con *agent teams* y API); 7 y 10
como apuestas grandes del siguiente trimestre.

---

## 7. Fuentes no verificables o en conflicto

- Precio de Warp Business: la página oficial dice "desde 50 $/usuario/mes" (45 $ anual); comparativas de terceros
  dicen 45 $ o "Team 22 $" — se usó la oficial.
- Plataformas de Conductor: la mayoría dice solo macOS con lista de espera de Windows; la web oficial solo menciona Mac.
- 179 k estrellas de Orca: medido por API, pero inusualmente alto para su antigüedad; tomarlo con cautela.
- Cuota de Windows 2025/2026 en Stack Overflow: no extraída (página truncada); se citó 2024.
- Reddit: no consultable con estas herramientas; conviene revisarlo a mano (r/ClaudeAI, r/ChatGPTCoding, r/commandline,
  r/windows) para completar §2.
