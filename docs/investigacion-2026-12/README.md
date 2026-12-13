# Investigación de mercado y producto — diciembre 2026

Cuatro investigaciones en paralelo (13-dic-2026) con más de 50 productos revisados en sus webs, READMEs, changelogs,
capturas e issues. Cada informe detallado, con sus fuentes (URL por afirmación), está en esta carpeta:

| Informe | Qué cubre |
|---|---|
| [terminales.md](terminales.md) | Warp, Wave, Tabby, WezTerm, Windows Terminal, Ghostty, iTerm2, Hyper, Rio, Alacritty/Kitty, Contour, Termius |
| [agentes.md](agentes.md) | Conductor, Claude Squad, Crystal/Nimbalyst, Vibe Kanban, Sculptor, Cursor, Claude Code Desktop, Codex, Jules, Devin, Amp, Opcode, CCManager, Paradev, Emdash, Kiro, cmux, Agent Deck… |
| [interfaz.md](interfaz.md) | Zed, VS Code, Cursor, Windsurf/Devin, JetBrains (Toolbox, Fleet), Sublime, GitHub Desktop, Fork, GitKraken, Raycast, PowerToys, Arc/Zen, Linear, Nova |
| [mercado.md](mercado.md) | Competidores en Windows, precios, quejas de usuarios de Claude Code/Codex en Windows, seguridad, distribución |

> Aviso: algunos datos vienen de una sola fuente o de agregadores y los informes los marcan (por ejemplo, la compra
> de Conductor, el cambio de nombre de Cursor, fechas de Kiro/Factory). Verificar antes de citarlos en público.

## Conclusiones

1. **Todos convergen en el mismo flujo**: worktree por tarea → estado por agente → diff con comentarios que vuelven
   al agente → PR con CI → fusionar y archivar. Kuntur ya tiene la primera mitad (worktree, estado exacto, diff);
   le falta cerrar el ciclo.
2. **El hueco de Windows existe pero se achica.** cmux, Conductor, Paradev, Sculptor y Ghostty no están en Windows;
   Claude Squad y Agent Deck exigen WSL/tmux. Pero llegaron **Microsoft Intelligent Terminal** (Store, winget, barra
   de agentes, OSC 7501), **wmux** y **nana** (Rust + GPUI, gemelo de Kuntur).
3. **El cuello de botella de Kuntur no son las funciones sino la distribución y la confianza**: no está en winget,
   Scoop ni la Store, no está firmado, y tiene pocas descargas.
4. **Quejas que Kuntur puede resolver**: parpadeo y saltos de scroll de Claude Code en Windows, Shift+Enter, prompts
   largos difíciles de escribir en una TUI, worktrees sin `.env`, revisar es más lento que generar, RAM de las apps
   Electron, telemetría por defecto, falta de sandbox en Windows nativo.
5. **Ventajas para comunicar**: nativo y liviano (sin Electron), sin cuenta, uso/costo por agente, auditoría,
   SSH/SFTP, vista previa, **interfaz en español** (ningún competidor la tiene).

## Hoja de ruta propuesta

Prioridad por impacto ÷ esfuerzo, cruzando las ideas que aparecieron en varios informes (entre paréntesis, en
cuántos y de dónde viene).

### Ya (esfuerzo bajo, impacto alto)

| # | Mejora | Origen |
|---|---|---|
| 1 | **Rama, cambios sin confirmar (●), ↑↓ y +/− líneas** en cada sesión y carpeta (barra lateral y bienvenida), leído con caché al cambiar de carpeta o terminar un comando | 3 informes · Warp vertical tabs, GitKraken 12, cmux, GitHub Desktop |
| 2 | **Ctrl+Tab por uso reciente** con ventanita, y números 1-9 visibles al mantener Ctrl/Alt | 3 informes · Zed, Warp, Tabby, WT 1.26, Raycast |
| 3 | **Bienvenida con teclado**: Alt+1…9 abre carpetas; **Ctrl+clic / Ctrl+Enter = pestaña nueva** en esa carpeta | Zed Open Recent, PowerToys, Raycast |
| 4 | **Avisar antes de cerrar** una pestaña o la ventana con un agente trabajando | Ghostty 1.4, WT 1.26 |
| 5 | **`.worktreeinclude` + script de preparación** al crear un worktree (copiar `.env`, correr `kuntur-setup.ps1`) | ccmanager, Conductor, Codex, cmux |
| 6 | **Marcas de cada prompt al agente** en la barra de desplazamiento, con vista previa y salto | cmux 0.65 |
| 7 | **Restaurar los agentes al reabrir** Kuntur (`claude --resume` / `codex resume` en su carpeta) | 2 informes · ccmanager, cmux, Agent Deck, Wave |
| 8 | **Publicar en winget y Scoop** desde CI en cada versión | mercado |

### Después (esfuerzo medio, impacto alto)

| # | Mejora | Origen |
|---|---|---|
| 9 | **Comentarios en línea en el diff que se envían al agente** | 3 informes · Warp, iTerm2 3.7, Vibe Kanban, Claude Desktop |
| 10 | **Cerrar el ciclo del worktree**: Ver cambios → Fusionar → Crear PR (`gh`) → Archivar (avisando si hay cambios sin commit) | Crystal, Conductor, Claude Squad |
| 11 | **Estado de PR y CI** en la pestaña (`#123` de color) con "Pedir al agente que arregle el CI" | cmux, agent view, Jules |
| 12 | **Cola de prompts**: se envía sola cuando el agente queda esperando | Warp `/queue` |
| 13 | **Plantillas de sesión** (carpeta + agente + comandos + worktree + MCP) desde "+", paleta y bienvenida | 2 informes · Warp Tab Configs, WT Workspaces |
| 14 | **Bandeja de atención** con Atendido / Posponer / No leído y estados "En revisión" / "Hecho" | 3 informes · VS Code Inbox, Conductor, Devin |
| 15 | **Guardarraíl de comandos destructivos** (incluidas junctions de Windows) vía `PreToolUse`, y **redacción de secretos** en Auditoría | mercado (incidente de 48 000 archivos, fugas de `.env`) |
| 16 | **Firma con SignPath** y **Microsoft Store (MSIX)** | mercado |
| 17 | **Pie de paleta y Ctrl+K con acciones** por elemento | Raycast, PowerToys |
| 18 | **Editor de prompt enriquecido (Ctrl+G)**: multilínea, `@archivo`, imágenes, historial | Warp Rich Input |

### Apuestas grandes (próximo trimestre)

- **Backend de paneles para *agent teams*** de Claude Code en Windows (compatibilidad mínima con tmux): issue abierto
  y sin solución en Windows.
- **Sesiones que sobreviven al cerrar la ventana** (PTY en segundo plano en la bandeja).
- **Sandbox opcional en Windows nativo** (token restringido / AppContainer).
- **Control desde el móvil** (estado y Permitir/Denegar por LAN/Tailscale).
- **Terminal desplegable global** (modo Quake con `RegisterHotKey`).
- **CLI/API local** (`kuntur new-session`, `notify`, `badge`) sobre el named pipe.

### Pulido suelto (cada uno, menos de un día)

Densidad compacta, color por carpeta, hoja de atajos (Ctrl+/), "120×34" al redimensionar, copiar con colores,
reabrir la última sesión cerrada, notas por sesión, ventana oculta hasta el primer frame.
