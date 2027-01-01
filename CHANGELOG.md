# Changelog

All notable changes to Kuntur. The format follows [Keep a Changelog](https://keepachangelog.com/) and the project
uses [Semantic Versioning](https://semver.org/). Development happened in phases (F1…F11).

## [Unreleased]

## [0.10.0] — Buscar en los chats, deshacer pasos y comparar agentes

### Added
- **Search all your chats** (Ctrl+Shift+S): what was said in every Claude Code, Codex and OpenCode chat, without an
  index; Enter resumes it, or goes to its tab if it is already open. Secrets in the results are hidden.
- **Project buttons** above the terminal: run, build, test and check style, taken from `Cargo.toml`, `package.json` and
  others, plus your own commands (+). They run in the docked terminal and say how it went ("12 bien"). Settings →
  Terminal.
- **Memory by session:** click the memory in the status line to see what each session uses, and close the ones nobody has
  used for 30 minutes. A session with a program running (a server, for example) is never offered.
- **Undo a step:** the Files panel has a "Pasos" tab with each request to an agent, the files it changed and its diff.
  Undo or redo it as one thing; what you changed afterwards is kept and, if it conflicts, nothing is touched. Only in
  git repositories; nothing is written to yours. Settings → Agents.
- **Compare agents** ("+" menu → "Comparar agentes…"): the same task done by two or three agents, each in its own
  worktree, in a single tab with their tests, files, lines, time and cost. Keep one and the other copies are deleted.

## [0.9.0] — Vidrio, sesiones divididas y agentes más claros

### Added
- **Split sessions:** up to four sessions visible at once. Drag a tab to an edge of the terminal (the side where it will
  land is painted), or right-click it → "Ver al lado". Sessions in a split share one tab; each has its own title with
  its agent's state, a button to maximize it and one to take it out (the session stays open). The Files panel follows
  the focused one, and the layout is restored (`divisiones`).
- **Glass window background** (Settings → Appearance): Windows 11's acrylic, with a transparency slider limited so text
  stays readable in every theme. Like in Windows Terminal, it turns solid while the window is not focused.
- **Four tab styles** (glow, capsule, joined to the panel, agent color), **interface and terminal font pairs** (Geist is
  now included) and **agent usage at the top or at the bottom**, all in Settings → Appearance. Defaults do not change.
- **"Agents at work":** a card in the left panel opens a page with every running agent: its last steps, the full command
  it wants to run with Allow / Deny, context used, time and cost, and its subagents.
- **Notifications** (Settings → Notifications): quiet hours, a monthly spending alert at 80% and 100% (it never stops an
  agent), allowing or denying a permission from the Windows notification when the whole command fits in it, and keeping
  the PC awake while an agent works (the screen still turns off).

### Changed
- **Tabs are named after the chat** of their agent, or the folder when there is none, instead of "PowerShell"; resuming a
  chat brings its name back. A name you set yourself always wins. Tabs show the agent's own icon.
- **Agents list:** each row says what the agent was asked and, in words, what it is doing and where. Model, full command
  and cache moved to the tooltip; context only appears when it is almost full.
- **Agent usage page:** cost or tokens, filter by agent, savings from the prompt cache, cost per active hour, chart
  stacked by agent, and cost by model and project.
- **Start screen:** write a task, choose agent and folder and press Enter; below, quick actions and your latest chats.

### Fixed
- Mica and Mica Alt were hidden by an opaque background since 0.8.0.
- Some icons were blank (templates, mark as done, mark as unread, among others).

## [0.8.0] — Bases de datos, nueva distribución de paneles y uso de agentes

### Added
- **Databases** (Ctrl+Shift+D, or the rail): connect to **SQL Server, PostgreSQL, MySQL / MariaDB** and **SQLite** files,
  with saved connections, tables and their columns, a SQL editor (Ctrl+Enter or F5 runs it, Esc cancels), results and a
  detail of the selected row. Each connection is read-only or read and write (create tables, insert, update, delete);
  dropping something, or an update or delete without `WHERE`, asks first. Passwords are only kept in the Windows
  Credential Manager. SQL Server also accepts the Windows user. Results show up to 1,000 rows; each run uses its own
  connection, so a transaction must include its `COMMIT`.
- **Ctrl+Shift+click on a link** opens it outside Kuntur: a URL in the browser, a file selected in File Explorer (it is
  never run) and a folder in File Explorer. It also works when the program in the terminal captures the mouse.
- **Usage limit alerts:** Kuntur warns once at 80% and once at 95% of the 5-hour and weekly limits of Claude Code
  (through its status line) and Codex, with the reset time. Settings → Notifications → "Cuando se acerca al límite de
  uso" (`limite` in `[notificaciones]`, on by default).
- **Prompt cache in the Agents panel:** when Claude Code is not working, its row says how long the prompt cache still
  lasts ("caché 42 min") or that it expired; the tooltip says how many tokens the next message would reprocess. Needs
  Claude Code 2.1.251+ with Kuntur's status line.
- **Claude Code background agents** (`claude --bg`) are listed under "En segundo plano" in the Agents section with their
  state; clicking one opens it in a new tab (`claude attach`). Kuntur asks `claude agents --json` every 30 s (2 min while
  its window is not focused).
- **Four themes with depth:** Aurora (violet), Duna (sunset), Bosque (green) and Bruma (light sky), with a window
  gradient and a soft glow (`glow` in the theme file). They meet WCAG AA like the others.
- **Git marks in the Files panel:** each changed file carries its letter (M, A, U, D, R, !), folders with changes inside a
  dot, and a second icon in the rail lists only the changed files.

### Changed
- **Files moved to the right**, closed by default: a thin icon rail (or Ctrl+Shift+E) opens it. Each tab remembers
  whether it was open, its expanded folders, selection and scroll. Its width is saved (`ancho_archivos`).
- **Icon rail on the left**, always visible: usage, audit, SSH connections, MCP and settings moved there from the title bar.
  With the compact panel, the rail also holds the running agents.
- **"Agents · usage" list** at the bottom of the left panel: name, small bar and percentage of the 5-hour limit, instead
  of rings. Hovering a row still opens the usage card; a dash means the agent does not report limits.
- **Agent usage page:** it now opens with the live limits of Claude Code and Codex (highlighted near the limit) and the
  agents that are waiting for you; a click goes to their tab.
- **Tabs light up:** the active one takes the color of its agent or shell (border, tint and halo), the others stay dim.
  Preview tabs follow the same style and show the file's icon.
- **Visual refresh, same features:** the selected row in the sidebar, menus, palette and inbox uses a soft accent fill
  instead of a solid block; text on accent buttons turns dark when the accent is light; tabs carry a single mark (their
  folder color, at the bottom); the title bar icons share one capsule; a permission request is a card with the command
  in its own block (up to three lines); the theme gallery shows miniature windows.
- **gpui-kit 1.2** (was 0.11). Building Kuntur now needs Rust 1.100 or newer.

## [0.7.3] — Botón de actualizar en la barra de título y revisión de seguridad y rendimiento

### Added
- **Update button in the title bar:** when a new version is published, an "Update to X" button appears at the top
  right; one click downloads the installer, checks its SHA-256 and signature, installs it and reopens Kuntur. It shows
  the download progress in place. Kuntur now checks every 6 h (was 24 h); errors stay in the bottom line.

### Security
- **Updater:** downloads are accepted only from `https://github.com/…/releases/download/…`, never over http (also
  after redirects), and the local file always gets the fixed name `kuntur-<version>-x86_64.msi`. The installer is
  not started if a path contains `"` or `%`, which `cmd` would interpret. A connection that stalls no longer leaves
  the download stuck forever (60 s per read).
- **Restore screen:** the saved text now lives in the local folder (`%LOCALAPPDATA%\Kuntur\pantallas`), not in the
  roaming one, which can travel to a domain server with roaming profiles; files left by 0.7.2 there are deleted.
  It is saved only when the window really closes (not when it hides in the tray or the user cancels), also before
  installing an update. Each file carries its session's name, so a session never shows another one's output.

### Changed
- Old installers in `actualizacion\` are deleted at startup (~25 MB per version).
- **Performance:** one emulator lock per frame instead of two (the visible lines, cursor and copy come from the same
  state); with the search open and continuous output, the search is recomputed at most every 120 ms while drawing
  instead of on every frame; OSC 8 links are checked once per URI instead of once per cell; the download progress
  repaints only when the percentage changes.
- Dependencies: `sha2` 0.10 → 0.11, so it is compiled once (it was duplicated).

## [0.7.2] — Ganchos de Gemini CLI y Antigravity, consumo de Kimi y Amp, restaurar la pantalla y ConPTY incluido

### Added
- **Gemini CLI hooks:** `kuntur-hook install-gemini` adds Kuntur's hooks to `~/.gemini/settings.json` (timeouts in
  milliseconds, the user's own hooks kept, with a backup). Gemini events (`BeforeAgent`, `BeforeTool`, `AfterAgent`,
  `Notification`, `PreCompress`…) are translated to Kuntur's agent states; the hook always answers JSON, as Gemini
  requires.
- **Antigravity CLI hooks:** `kuntur-hook install-agy` adds a `kuntur` group to `~/.gemini/config/hooks.json` and,
  only if there is none, the status line in `~/.gemini/antigravity-cli/settings.json` (model and context %).
- **Guard rail** for the shell tools of Gemini CLI (`run_shell_command`) and Antigravity (`run_command`): a
  dangerous command asks in Kuntur, and a denial is returned in each agent's own format.
- **Usage of Kimi CLI / Kimi Code** (`~/.kimi`, `~/.kimi-code`) and **Amp** (`~/.local/share/amp/threads`), with
  formats checked against ccusage's readers. Amp is now in the agent catalog.
- **`TeammateIdle`** (Claude Code agent teams): the teammate's row stops showing as working.
- **Restore what was on screen** (Settings → Terminal, on by default): when Kuntur closes, the text of each local
  terminal (up to 2,000 lines) is saved next to `config.toml` and shown dimmed, with a "previous session" line,
  when the session reopens. The files are deleted as soon as they are shown; full-screen programs (vim, htop) are
  not saved. Control characters are stripped, so an edited file cannot inject escape sequences.
- **Microsoft's ConPTY bundled** (`conpty.dll` and `x64\OpenConsole.exe`, MIT, version 1.25.261109001): the
  terminal behaves the same on Windows 10 and 11. `scripts/msi.ps1` downloads the pinned NuGet package, checks its
  SHA-256 and Microsoft's Authenticode signature. It also stops Windows from loading a stray `conpty.dll` from the
  PATH.

### Changed
- **Less time holding the terminal lock while drawing:** each frame now copies the raw visible rows under the lock
  (≈13 µs for 200×50) and resolves colors, links, selection and search after releasing it (it used to hold the
  lock ≈98 µs), so the PTY reader no longer waits for the renderer with busy agents.
- `kuntur-hook install-<agent>` shares one installer for Claude Code, Codex, Gemini CLI and Antigravity.
  `--settings` now changes only the hooks file, so a test path never touches the real configuration.

### Tests
- SFTP editing end to end against the in-process SSH server: save shorter in place, detect a change made by someone
  else, delete. (The real servers were not reachable from this network.)

## [0.7.1] — Correcciones del editor remoto y del formateador

### Fixed
- **Remote files:** saving again while the previous save was still uploading no longer drops the newer version;
  it is uploaded when the first upload ends.
- **Remote files:** if the connection drops in the middle of an upload, Kuntur says the server file may be
  incomplete, and the next save retries instead of being refused as "changed on the server". The server file is
  still written in place, so it keeps its permissions, owner and symlinks.
- **Remote files:** the local copy (which may hold secrets from the server) is deleted when its tab is closed, and
  leftover copies are removed at startup (except those with unsaved changes to recover).
- **Format on save:** an error while waiting for the formatter is reported as such, not as "took more than 10 s".
  The setting now says that it runs the project's own Prettier, so turn it on only for trusted repositories.
- **Gemini CLI usage:** long sessions are read in linear time (each message update was a full scan).

### Changed
- `clippy.toml`: removed `allow-expect-in-tests`, which had no effect (BeautifulRust #11).

## [0.7.0] — Formatear al guardar, archivos por SFTP, tablas y más agentes con consumo

### Added
- **Format on save** (Settings → Editor, off by default): `.rs` with rustfmt, JS/TS/JSON/CSS/HTML/Markdown/YAML with
  the project's Prettier (or the global one), Python with Ruff or Black, Go with gofmt, TOML with Taplo and C/C++/
  Java with clang-format, if installed. It runs in the background (10 s limit); if the formatter fails the file is
  saved as typed and a notice says why.
- **Paste an image into Markdown:** Ctrl+V with an image (or an image file path) on the clipboard while editing a
  `.md` saves it as PNG in `imagenes/` next to the document and inserts the relative link.
- **Edit remote files (SFTP):** clicking a file of a remote folder in the Files panel opens it in the preview
  (up to 10 MB); saving uploads it again. If the file changed on the server since it was opened, the upload is
  refused instead of overwriting it.
- **Table view for CSV, TSV and `.env`:** CSV/TSV open as a table (header, row numbers, horizontal scroll; up to
  5000 rows and 50 columns); `.env` can switch to a key/value table whose values stay hidden unless revealed.
  The toolbar button switches between table and text.
- **Token usage of more agents:** Gemini CLI, Qwen Code, GitHub Copilot CLI and Factory Droid are read from their
  local session files (cache tokens separated from input, as each tool reports them), and appear in "Uso de
  agentes" and in the installed-agent card. Copilot CLI and Factory Droid are now in the agent catalog.
- **Codex hooks:** `kuntur-hook install-codex` adds Kuntur's hook to `~/.codex/hooks.json` (keeps the user's hooks,
  makes a backup) so Codex sessions report state, tools and permissions like Claude Code. Codex asks to approve
  new hooks with `/hooks`. `kuntur-hook install-claude` does the same for Claude Code from the command line.
- **Claude Code events:** `PostCompact` (the context % is cleared after compacting) and `TaskCreated` /
  `TaskCompleted` ("tareas 2/5" in the agents panel).
- Prices for `gpt-6.3-astra`, `gpt-6.2-astra` and `gpt-6.2-sol` (official page, standard short-context rate).

### Changed
- `sysinfo` is built with only its process support (Kuntur never used disks, GPU, network or users).

### Fixed
- The sandbox test that checks the low integrity level no longer fails on PCs where Git's `whoami` comes first in
  `PATH` or the console code page is not UTF-8.

## [0.6.1] — Uso de hoy al pasar el mouse por el agente

### Added
- **Today's usage on hover:** the card of an installed agent (bottom of the left panel, also in the compact panel)
  now shows today's tokens (input, output, cache read/written), estimated API cost, messages and sessions, the last
  5 hours and the main model, read from the agent's local logs in the background (at most every 30 s, only when the
  mouse is over the icon). It works without the hooks; the weekly and 5-hour limits still need them, and the card
  says how to install them.

### Changed
- Agents panel: each agent shows its model and context use (or why it stopped) on its own line, with the state
  next to the name so the text is not cut.

## [0.6.0] — Editor más seguro con secretos, historial de versiones y agentes mejor informados

### Added
- **Hidden secrets:** in `.env`, keys, certificates and credential files every value is masked (and known tokens
  such as `sk-ant-…`, `ghp_…` or JWTs in any file). The preview shows `*`; in the editor the cursor line is
  visible so values can still be typed. "Mostrar valores" (eye) reveals them, and Ctrl+C / Ctrl+X on a selection
  that touches a hidden value is blocked with a notice. History and compare views mask them too. Can be turned off
  in Settings → Editor.
- **`.gitignore` warning:** a secrets file that git does not ignore (or that is already committed) shows a banner;
  "Agregar a .gitignore" adds it to the repository's `.gitignore`.
- **Local version history:** every time an open file changes (opened for editing, saved by you, written by an agent
  or by another program) Kuntur keeps a zstd-compressed copy (50 per file, deleted after 7 days, the last 10 always
  kept). "Historial de versiones" lists them, shows what restoring would change and puts the chosen version in the
  editor (unsaved, undoable).
- **Compare with disk:** in the conflict banner (the file changed on disk while you had unsaved edits), "Comparar"
  shows the differing blocks side by side and lets you take yours, the disk's or both, block by block.
- **The agent is editing:** the Claude Code hook now sends the full path of files written by Write / Edit /
  MultiEdit / NotebookEdit. Preview tabs of that file show the agent icon for a minute, history entries are marked
  "Agente", and the lines that changed are highlighted for a few seconds after the reload.
- **Markdown: formatted or source** (button or Ctrl+Shift+K), staying in the same part of the document; reloads no
  longer jump back to the top.
- **Remember position:** each file reopens at the line where it was left (500 files).
- **Ask the agent about lines:** in the editor, Ctrl+Shift+G (or the button) adds `@ruta#L10-24` for the selection
  to the prompt editor of the active session.
- **Syntax errors in JSON, TOML and YAML** are underlined while editing and shown in the toolbar ("Error en la línea
  N"; click goes there). Checked in the background after a pause.
- **Optional auto save** (Settings → Editor, off by default): on leaving the editor or after a pause. It never saves
  over a change made on disk by an agent.
- **Quick file search in the palette** (Ctrl+Shift+P): typing two or more characters also lists files of the
  active session's folder (git files, or a bounded walk outside a repository).
- **Agents:** model and context use per agent in the Agents panel (from Claude Code's status line); the new hook
  events `StopFailure` (shows "detenido: límite de uso" and similar), `Interrupt` and `PostModelSwitch`. The
  Antigravity CLI (`agy`) is detected as a terminal agent.

### Changed
- Saving keeps the file's attributes (hidden, read-only flags, ACL) on Windows by replacing it with `ReplaceFileW`.

## [0.5.0] — Editar archivos dentro de Kuntur, colores para ~200 lenguajes y respaldo de lo no guardado

### Added
- **Edit files in the preview:** clicking a file in the Files panel opens it in the preview (a single click
  replaces the previous "transient" tab, shown in italics; a double click pins it) and never in an external
  program. "Editar" (pencil) turns the tab into an editor with line numbers, search, Undo / Redo / Save buttons,
  Ctrl+S and a "● Sin guardar" marker. The file keeps its encoding (UTF-8, UTF-8 BOM, UTF-16, Windows-1252) and
  line endings; it is written through a temporary file and a rename. Closing a tab, the preview or the window with
  unsaved changes asks first (Guardar / Descartar / Cancelar).
- **Never overwrite an agent's change:** saving checks that the file still has the date and size it had when it
  was read; if an agent changed it, nothing is written and a banner offers "Recargar del disco" or "Mantener la
  mía". If the file changes on disk with no local edits, the editor reloads it.
- **Unsaved changes survive a crash:** while a file has unsaved changes its text is copied every second to
  `respaldos-editor\` in Kuntur's local folder; on the next start those files reopen in the editor with the
  unsaved text. Saving or discarding deletes the copy.
- **Syntax colors for ~200 languages** (syntect with the `bat` grammars via `two-face`: HTML with embedded CSS/JS,
  Vue, Svelte, Dockerfile, PowerShell, Go, Kotlin…), mapped to the theme's eight `[syntax]` colors. The editor
  re-highlights incrementally (only from the edited line until the parser state matches again) with a 6 ms budget
  per key; the rest finishes in short slices between frames. Measured in `kuntur-preview/tests/rendimiento.rs`
  (release, `--ignored`): worst key on a 1 MB file ~1 ms, opening `/*` at the top ~8 ms.
- **Windows-1252 (Latin-1) files** are shown and edited correctly instead of with replacement characters.

## [0.4.0] — Bienvenida al abrir, favoritas aparte y mejoras para agentes en tres fases

### Added
- **Local CLI / API:** `kuntur-hook.exe` gains subcommands to drive Kuntur from scripts and agents over its
  existing named pipe: `new-session [--dir] [--shell] [--agent]` (shell and agent only among the ones Kuntur
  knows), `send --session N TEXT` (writes into that tab's terminal **without Enter** unless `--enter`; control
  characters are stripped and, without bracketed paste, line breaks become spaces), `notify [--title] MESSAGE`
  (in-app notice), `badge --text T --color C [--pid P]` (a chip on the calling tab that goes away when that
  process exits; `--clear` removes it) and `list` (open sessions as JSON). Every terminal gets `KUNTUR_CLI` with
  the path of `kuntur-hook.exe`. Requests are size-checked, replies only go to `kuntur-cli-*` pipes, and the pipe
  now only admits the current user and SYSTEM (the default DACL also gave read access to Everyone). See
  `docs/cli.md`.
- **Global drop-down hotkey ("Quake mode"):** Settings → Terminal → "Atajo global" (`atajo_global`: `desactivado`
  by default, `win_acento`, `ctrl_alt_acento`) registers a system-wide hotkey (Win or Ctrl+Alt + the key below
  Esc; if Win is taken it falls back to Ctrl+Alt) that brings Kuntur to the front even when minimized, or
  minimizes it when it already has focus. "Desplegable desde arriba" (`atajo_global_desplegable`) places it at the
  top of the mouse's screen, full width and 45 % tall. A dedicated thread waits in `GetMessageW` (no polling).
- **Claude Code agent teams in split "panes" on Windows:** new `kuntur-tmux.exe`, a minimal tmux that Kuntur puts
  first on the `PATH` of its terminals as `tmux.exe`, with `TMUX` / `TMUX_PANE` set, when Settings → Agents →
  "Compatibilidad tmux para agent teams" (`compatibilidad_tmux`, off by default) is on. Claude Code then opens each
  teammate with `split-window`, which in Kuntur becomes a new tab grouped right after the lead's tab and indented
  under it in the sidebar; `send-keys`, `list-panes`, `kill-pane`, `select-pane -T`, `display-message -p`,
  `has-session` and `-V` work, and cosmetic commands (`select-layout`, `resize-pane`, `set-option`…) are accepted as
  no-ops. `send-keys` and `kill-pane` only touch teammate tabs. Teammate tabs are not restored on restart. The MSI
  installs `kuntur-tmux.exe` and `tmux\tmux.exe`. Limitations in `docs/agent-teams.md`.
- **Phone control (local network only, optional):** Settings → Agents → "Control desde el celular" starts a tiny
  HTTP server (`kuntur-remote`) on the PC's private LAN IP and shows a QR code with a one-time pairing token; the
  phone gets an `HttpOnly`, `SameSite=Strict` session cookie. The lightweight page (static HTML/JS, no frameworks)
  shows each agent's state and last message, answers Allow / Deny to permission prompts and guardrail requests,
  and sends a short text to a session that is waiting — nothing else. Host and Origin checks, size, rate and
  connection limits, IP blocking after failed attempts, long-poll updates (no polling), and it turns itself off
  after N idle hours (`control_movil_horas`, 2 by default). The switch is never saved. Risks in
  `docs/control-movil.md`.
- **Isolated mode for agents (experimental, off by default):** Settings → Terminal → "Modo aislado para agentes"
  (`[aislamiento] activo = true`) adds "Agentes: abrir … aislado" to the palette, and templates get
  `aislada = true`. The session's shell runs through `kuntur-hook.exe aislar` at Windows **low integrity**: the
  agent and every child (node, git, PowerShell, MCP servers) can only write to the project folder, the agents'
  config folders (`~/.claude`, `~/.codex`, OpenCode's) and a temp folder in `LocalLow`; writes anywhere else in
  the user's disk are denied by Windows. The tab shows a lock. The process tree runs in a Job Object that is
  killed with the session, with optional memory (1/2/4 GB) and CPU (25/50/75 %) caps. Allowed folders get an
  inheritable low-integrity label (never a drive root, the home folder itself or system folders); closing the
  last isolated session of a folder, turning the mode off, or "Aislamiento: quitar las marcas de las carpetas"
  offers to remove them. Claude Code and OpenCode were tested working isolated (Codex was not installed to
  test). It does not restrict reading or network access. Details in `docs/sandbox.md`. Kuntur's hook pipe now
  carries a low-integrity label so isolated agents' hooks still reach it.
- **Sessions survive closing the window (system tray):** Settings → Terminal → "Al cerrar la ventana" (`al_cerrar_ventana`:
  `salir` by default, or `bandeja`). In tray mode the window's × and Alt+F4 hide the window instead of closing it:
  shells, agents and agent notifications keep running, and nothing is drawn while hidden. A notification-area icon
  brings it back (double-click or "Mostrar Kuntur"); its "Salir" goes through the close warning when something is
  still running. The icon is re-added if Explorer restarts.
- **Panels fit short windows:** the welcome card (5 folders, then 3 and no "Atajos útiles" when there is no room),
  the attention inbox, the command palette and its Ctrl+K panel, the close warning, the hooks installer, the worktree
  dialogs and the SSH / MCP panels now cap their height to the window and scroll inside instead of being cut off.
- **Compact density:** Settings → Appearance → "Densidad" (`densidad`: `comoda` / `compacta`): 22 px rows in the
  side panel and menus, smaller menu padding.
- **Folder colors:** every folder (or session without a folder) gets a color derived from its name — a thin bar on
  the tab, the icon of its row in the side panel and in the welcome card — always with at least 3:1 contrast. "Color
  de la carpeta…" in the tab menu picks another one (`colores_carpetas`).
- **Keyboard shortcut sheet (Ctrl+Shift+H):** every shortcut grouped in two columns, with a search box; "Ver todos" in the
  welcome card opens it.
- **Reopen the last closed tab (Ctrl+Shift+Z):** remembers folder, shell, name, agent and note of the last 10 closed
  tabs (in memory); a reopened tab with an agent offers to resume it in the welcome card.
- **Session notes:** "Agregar una nota…" in the tab menu; the note is shown folded above the terminal (click to
  expand), saved with the session (`nota`) and shown on the overview card.
- **Dangerous command guardrail:** Claude Code's `PreToolUse` hook (`kuntur-hook`) now analyzes every Bash /
  PowerShell command before it runs: recursive deletes (`rm -rf`, `Remove-Item -Recurse -Force`, `del /s`, `rd /s`)
  of a drive root, the home or system folders, the whole session folder, paths outside the session folder or
  worktree, paths with unknown variables, and paths that go through a junction or symlink (or folders with one
  inside pointing out); `format`, `Format-Volume`, `diskpart`, `mkfs`, `dd of=/dev/…`; `git push --force`/`-f`/`+ref`,
  `git reset --hard`, `git clean -f`; `DROP TABLE/DATABASE/SCHEMA`, `TRUNCATE TABLE`. It understands quotes,
  variables, `;`, `&&`, `||`, pipes and `bash -c` / `cmd /c` / `powershell -Command`; `rm -rf node_modules` inside
  the repo is low risk and never asks. On risk, Kuntur asks in the agent's row and in a notice ("Permitir una vez" /
  "Denegar", with the reason in Spanish); "Denegar" rejects the tool call and the agent gets the reason. Every
  decision goes to the Audit view. Settings → Terminal → "Guardarraíl de comandos peligrosos" (`guardarrail`:
  `preguntar` by default, `bloquear`, `desactivado`). **It never blocks on its own:** if Kuntur is closed or
  nobody answers within 55 s, the hook steps aside and the agent decides with its usual permissions; "Permitir
  una vez" does not grant extra permissions either. Installing the hooks raises Kuntur's `PreToolUse` hook timeout
  to 65 s.
- **Secret redaction:** the Audit view (list, search and CSV export) and "Copy output" / "Send output to agent" /
  "Ask … for help" hide API keys and tokens (`sk-…`, `sk-ant-…`, `ghp_…`, `github_pat_…`, `AKIA…`, `xox…`, JWTs,
  `-----BEGIN … PRIVATE KEY-----`, `password=…`, passwords in connection URLs, `Bearer …`) as `sk-ant-…[oculto]`;
  git hashes and plain words are left alone. The Audit view also flags when an agent reads `.env`, `*.pem`,
  `id_rsa` and similar files, and the CSV gains an `aviso` column.
- **Microsoft Store preparation (nothing submitted):** `scripts/msix.ps1` builds an unsigned test MSIX from the
  release build with `packaging/msix/AppxManifest.xml` (example identity) and icons from `assets`; `-Check` validates
  the manifest with `makeappx` when it is installed. New `store` cargo feature turns off the built-in updater for
  the Store variant. `packaging/README.md` documents the SignPath Foundation and Microsoft Store steps.- **winget and Scoop manifests** in `packaging/` (ready to submit; see `packaging/README.md`).
- **Worktree setup for agents:** when an agent opens "in a new worktree", Kuntur copies into it what the repo's
  `.worktreeinclude` lists (gitignore-style patterns: `.env`, certificates…) — only paths inside the repository,
  never following symlinks or junctions and never overwriting — and, if the repo has `kuntur-setup.ps1` (or
  `.kuntur/setup.ps1`), runs it in the session's docked terminal with its output visible.
- **Prompt marks in the scrollbar:** every prompt sent to an agent (Claude Code's `UserPromptSubmit` hook, or an
  OSC 7501 with `prompt=`) gets an accent-colored mark next to the command marks; hovering it previews the start
  of the prompt and a click jumps there. Up to 200 per terminal.
- **Resume agents on reopen:** Kuntur remembers which agent (Claude Code, Codex, OpenCode) was running in each
  session and its chat id (from the hooks). On the next start nothing is relaunched on its own: that session's
  welcome card offers "Reanudar Claude Code · chat de hace 2 h" (`claude --resume <id>` in its folder; without an
  id, the folder's last chat) and "Reanudar N agentes" when there are several. Settings → Terminal → "Ofrecer
  reanudar los agentes al abrir Kuntur" (`ofrecer_reanudar`).
- **Ctrl+Tab by recent use:** holding Ctrl after Ctrl+Tab shows a small centered switcher with the sessions from
  most to least recently used (icon, name, folder, and a mark when an agent is waiting); Tab / Shift+Tab move the
  selection, releasing Ctrl goes there and Esc cancels. A quick Ctrl+Tab jumps back to the previous session without
  showing it. Closing the active tab now goes back to the previously used one instead of its neighbor. Holding Ctrl
  alone shows the numbers 1–9 on the tabs (Ctrl+1…9). Settings → Terminal → "Ctrl+Tab por uso reciente"
  (`ctrl_tab_reciente`, on by default) brings back the classic tab order.
- **Ask before closing:** closing a tab, or the window (title bar ×, Alt+F4), while an agent is working or waiting
  or a program is running there asks first with Kuntur's own dialog ("Close anyway" / "Cancel"); when closing the
  window it lists the busy sessions with a button to go to each one. Settings → Terminal → "Avisar antes de
  cerrar" (`confirmar_cierre`, on by default) turns it off.
- **Git status per folder and session:** the welcome card's folders, the sidebar's Folders and the local Sessions
  rows now show a dot (●) for uncommitted changes and ↑N ↓M against the upstream branch; the welcome card also shows
  +A −B changed lines, and every tooltip has the full summary (branch, changed files, ahead/behind, lines). The
  sidebar shows the branch only when it is not `main`/`master` or two rows share a name. Read in the background
  with `git status --porcelain=v2` and `git diff --numstat` (no console window, 2 s limit), cached for up to 32
  folders and refreshed only when the welcome card opens, a session changes folder or finishes a command, at most
  once every 5 s per folder; folders outside a repository never start `git`, and without `git` in the PATH nothing
  is shown or retried.
- **Rich prompt editor (Ctrl+Shift+G):** a floating multi-line box over the bottom of the active session's terminal, with
  normal mouse selection and undo. Ctrl+Enter sends and Enter adds a line (Settings → Terminal → "Ctrl+Enter envía
  en el editor de prompt", `prompt_ctrl_enter_envia`, inverts it); `@` lists the files and folders of the session's
  folder (read in the background); ↑/↓ with an empty box walk that folder's prompt history (up to 50 per folder,
  in `prompts.json` in Kuntur's local data folder, read once in the background); pasting an image saves it as a
  PNG and adds its path; Esc closes it and keeps the draft. Sending pastes the text with bracketed paste and then
  presses Enter, like "Send to agent".
- **Prompt queue:** Alt+Enter (or "Queue") in the prompt editor queues the prompt while the agent works; Kuntur
  sends it, one at a time, when the agent's exact state (hooks / OSC 7501) becomes "waiting for you" or "finished",
  never while it asks for permission. A chip over the terminal shows "N queued · Send now · Remove" and the
  session's sidebar row shows the count. No new timers: it reacts to the hook events and the existing monitor.
- **Session templates:** a template is a name + folder + shell + agent (with extra arguments) + startup commands +
  "in a new worktree" + MCP profile, stored in `config.toml` (`[[plantillas]]`). Right-click a tab (or its sidebar
  row) → "Guardar como plantilla" saves the session's folder, shell, running agent, MCP profile and worktree flag;
  Settings → Plantillas edits each field (click to type; shell, agent and profile cycle on click) or deletes it.
  Templates open from the "+" shell menu, the palette ("Plantilla: <name>") and a small "Plantillas" section in the
  welcome card: a new session in the folder (or a fresh `git worktree` prepared with `.worktreeinclude`), with the
  profile, then the commands and the agent typed a moment apart.
- **Attention inbox:** clicking the sidebar's "N esperando" chip, Ctrl+Shift+I or the palette opens a panel with the
  sessions in Needs you / Working / In review / Done. Actions per session: Handled (out of "Needs you" until its
  activity changes), Snooze (out of the inbox until new activity), Mark as unread, In review and Done (keys A, P,
  U, R, H). "In review" / "Done" and "Mark as unread" are also in the tab and sidebar menus; the review/done mark is
  saved with the session (`bandeja`). Following VS Code's rule, an unread session that is still working counts as
  Working, not as needing you. It reuses the existing 2 s monitor; no new polling.
- **Palette footer and actions (Ctrl+K):** the palette's footer now says what Enter (and Ctrl+Enter) does on the
  selected item plus "Ctrl+K Acciones"; Ctrl+K opens that item's actions, each with its shortcut (which also works
  without opening the list): recent commands (run, paste, run in a new tab, copy), sessions (go, rename, copy path,
  open in Explorer, save as template, mark unread, close), folders (open, open in a new tab, `cd` here, copy path,
  open in Explorer, add to/remove from favorites), templates (open, edit, delete) and actions (run, copy name). While
  searching, the palette also lists open sessions and favorite/recent folders.
- **Inline comments on diffs, sent to the agent:** in the preview's diff, clicking a line opens a box to comment on
  it (Enter saves, Shift+Enter adds a line, Esc cancels); commented lines get an accent mark and the comments are
  listed under the diff (click or pencil to edit, trash to delete). "Enviar N comentarios al agente" pastes them —
  without Enter — into the agent running in that folder or worktree as a Markdown list (`file:line — comment` plus
  the quoted line). Kept in memory only, up to 50, and re-anchored when the diff is recomputed.
- **Close the worktree loop:** right-clicking the tab (or its Sessions row) of a session inside a `git worktree`
  adds "Ver cambios contra <base>" (the whole worktree diffed against where it branched from the base, in the
  preview), "Fusionar en <base>" (merge or squash, after a confirmation that shows the exact command; it runs in
  the docked terminal, in plain sight), "Crear PR" (`gh pr create --fill` in the docked terminal; disabled, with a
  "needs gh" hint, when `gh` is not installed) and "Archivar worktree…" (closes the tab, then `git worktree remove`
  and deletes the branch without a console window; uncommitted changes or unmerged commits are spelled out and
  need an extra confirmation, which switches to `--force` / `-D`). The base is the branch checked out in the main
  folder, read from disk (no process).
- **PR and CI status:** sessions on a branch other than `main`/`master` show a `#123` chip in their Sessions row,
  colored by state (amber pending, green passing, red failing, purple merged); clicking it opens the PR, and when CI
  fails the tab menu offers "Pedir al agente que arregle el CI" (pastes the failing check and its link into the
  agent). Read with `gh pr view --json number,state,statusCheckRollup,url` (no console window, 5 s limit), cached
  for up to 16 branches, and refreshed only when the session's branch appears, after a `git push`/`gh` command in
  that session (at most every 10 s) and at most every 2 minutes per branch while the window has focus; without
  `gh` nothing is shown or retried.

### Changed
- **Welcome card at startup:** the "Nueva sesión" card now also shows when Kuntur opens, on every restored local
  session (before, only when there were no saved sessions).
- **Favorite folders apart:** the welcome card shows "Carpetas favoritas" in its own column and the sidebar's
  Folders section has "Favoritas" and "Recientes" subheadings. The star (on hover) marks or unmarks a folder from
  the welcome card too.
- **Up to 10 recent folders** remembered and shown (was 8 remembered, 5 shown in the sidebar and 4 in the welcome
  card). The welcome card now uses the sidebar's list, filled from the `cd` memory when it has fewer than 10.

## [0.3.2] — Enlaces sin cierres y servidor web de prueba

### Added
- **Built-in web server for testing pages** (like Live Server): palette → "Servidor web: servir la carpeta de la
  sesión" serves the session folder at `http://127.0.0.1:5500/` (next free port if taken), opens it in the preview
  and reloads the page when a file changes. Only reachable from this PC; it never serves hidden files (`.env`,
  `.git`) or anything outside the folder. "Servidor web: detener" stops it. New crate `kuntur-serve`.

### Changed
- **Links:** a plain click on a URL opens it in the preview (dragging still selects text); Ctrl+click on a URL
  now always opens the external browser, `localhost` included. Ctrl+click on a file still opens the preview.

### Fixed
- **Kuntur closed when opening a `localhost` link** (Ctrl+click) if the mouse moved while the web viewer was
  starting, e.g. while waiting for a server that was down. WebView2 is now created outside GPUI's update, so its
  message pump can no longer re-enter the app.

## [0.3.1] — Ronda 2: acciones en cada comando, barra lateral tipo Finder y tema automático

### Added
- **Command actions on hover:** hovering a finished command shows copy command, copy output, run again, fold and
  send to the agent; if it failed, "Ask {agent} for help" sends the command, exit code and output to the session's
  agent. The command menu and the bar share the same actions.
- **Finder-style sidebar:** collapsible sections Sessions, Agents (with their exact state), Folders (favorites and
  recent) and Connections (saved SSH). The search field filters all four; a "N waiting" chip replaces the
  All / Waiting / Working filters.
- **Syntax colors** in Quick Look and the preview, from each theme's `[syntax]` section (defaults when missing), with
  a lightweight built-in highlighter (Rust, Python, JS/TS, JSON, TOML, YAML, Markdown, PowerShell, sh, C family).
- **Keyboard menus:** ↑ ↓, → ← for submenus, Enter, Esc and type-to-jump in the command, shell, tab, files and link
  menus.
- **Automatic theme** (light or dark following Windows, live) with a chosen light and dark theme, and **Windows
  accent color**, adjusted to keep WCAG 3:1 contrast.
- **Welcome card** in a new session: recent folders, installed agents and shortcuts; it goes away when you type or
  press Esc, and can be turned off in Settings → Terminal.

### Changed
- Folding a command animates the output away (180 ms) and toasts slide out; both respect "reduce motion".
- The pinned command header casts a soft shadow.

### Fixed
- After Windows switched light/dark mode, the window frame could take the wrong color.

## [0.3.0] — Rediseño estilo Mac: bloques plegables, paleta Spotlight y avisos dentro de la ventana

### Added
- **Mac-style redesign.** The terminal is a floating card with rounded corners and a soft shadow; tabs are capsules
  with an icon colored by shell (blue PowerShell, purple Git Bash, yellow WSL, green remote, the agent's brand color);
  every menu (command, shell, tab, files, links, local AI) shares one macOS-style look: rounded panel, accent row on
  hover. Four new themes: **Grafito** (new default), **Nórdico**, **Cálido** and **Claro**, all WCAG AA.
- **Foldable command blocks**, like Warp: each command sent from the prompt sits in its own rounded box with ✓ / ✗ /
  running, its duration and exit code on the right. Click the label (or "Fold output" in the command menu) to fold the
  output down to one line, "· 214 hidden lines"; the palette folds or unfolds every command. Selection, search,
  links and scrolling skip folded lines. When a long command's header scrolls off the top it stays **pinned** there;
  click it to jump back to the start.
- **Spotlight palette** (Ctrl+Shift+P): recent commands first, with ✓/✗, exit code and duration — Enter runs one
  again, Ctrl+Enter pastes it without running — then actions with icons and shortcuts.
- **Session overview** (Ctrl+Shift+Space): one card per session with its last lines and state; type to filter, arrows
  and Enter to switch.
- **Settings like macOS System Settings**: sidebar with sections and a search field, grouped rows, switches,
  segmented controls and theme thumbnails.
- **Quick Look** in the Files panel: Space previews the selected file (text with line numbers or image) with "Open in
  editor" and "Paste path"; ↑ ↓ move through the folder.
- **In-app toasts** (top right) while Kuntur is in front: an agent finished, a long command (30 s or more) failed in
  another tab, "Output copied"… with buttons such as "Go to tab" or "Ask the agent". In the background Kuntur still
  uses Windows notifications.
- **Search the output** (Ctrl+Shift+F): screen and scrollback, "3/17" counter, every match highlighted and the
  current one in orange; Enter / Shift+Enter, ↑ ↓ or F3 move between them. Also in the palette.
- **Command blocks** (OSC 133): Ctrl+Shift+↑ / ↓ jumps between commands; clicking a command's left bar opens a menu
  to copy the command, copy its output or **send the output to the agent** running in the session's other terminal
  (pasted without Enter, with the exit code, as a Markdown code block, last 400 lines). Palette: copy / send the last
  command's output.
- **Progress** (OSC 9;4, used by winget, PowerShell 7.4+, cargo, Claude Code…): a thin bar under the tab (accent
  color, red on error, yellow when paused) with the percentage in its tooltip, and on the Windows taskbar button (the
  most relevant one across sessions; animated when indeterminate). Cleared when the command ends, even if the program
  forgot to.
- **OSC 8 hyperlinks** (`ls --hyperlink`, compilers, agents): underlined and opened with Ctrl+click like other links.
  Only `http(s)://` and `file://` open; with Ctrl over a link a bubble shows its real destination.
- **Shell picker**: the arrow next to "+" (or right-click on "+") and the palette open a session with PowerShell 7,
  Windows PowerShell, cmd, Git Bash or any WSL distribution, detected at startup. PowerShell keeps Kuntur's shell
  integration.
- **File icons by type** in the Files panel, like VS Code: colors per language and format (Python, JS/TS, Rust,
  Excel, Word, PDF, images…), special files (Cargo.toml, package.json, .gitignore, Dockerfile, LICENSE, README) and
  folders (.git, src, scripts, tests, docs…). Darker shades on the White theme so they stay readable.
- **Mica window background** (Windows 11 22H2+): Settings → "Window background" offers Mica (default), Mica Alt or
  none. The title bar and side panels let the desktop tint show through, like Windows Terminal; the window frame
  follows the theme (dark or light) and its border takes the accent color. All three themes still meet WCAG AA over
  Mica (checked by a test). Older Windows versions keep an opaque window.
- **Cursor shape and motion**: the cursor takes the shape the program asks for (block, bar or underline: DECSCUSR,
  used by vim, fish and agents) and slides to its new cell while typing or moving.
- **Menus and panels fade in** (palette, Settings, every menu, usage cards) with a soft two-layer shadow; the newly
  selected tab fades its background in. Turned off when Windows "Animation effects" is off.
- **Scrollbar with a mark per command**: a thin bar on the right of the terminal with one mark per command (red if
  it failed); click a mark to bring that command to the top, click elsewhere or drag to scroll.
- **Command duration** in the command menu ("1.5 s", "1 min 05 s").
- **Visual bell**: BEL flashes the terminal border instead of making a sound.
- **Unfocused terminal dimmed** when the main and docked terminals are both visible, so it's clear which one gets
  the keyboard.

### Fixed
- **Tab and Shift+Tab reach the shell** again: gpui-kit's focus navigation took them first, so the ghost-text
  suggestion and PowerShell's completion did nothing.
- **Shift+Enter** inserts a new line in PowerShell (through win32-input-mode) and in Claude Code and other agents
  (ESC CR); programs that enable the kitty keyboard protocol get its encoding.
- **Synchronized output** (mode 2026): an update the program never closes is drawn after the timeout instead of
  freezing the screen.

## [0.2.7] — El ícono anclado a la barra de tareas ya no queda en blanco

### Fixed
- **Taskbar pin keeps its icon after updating.** The Start menu and desktop shortcuts now take the icon from
  `kuntur.exe` instead of the installer's per-version cache (`C:\Windows\Installer\{ProductCode}\`). A copy pinned to
  the taskbar used to show a blank page after each update, because that folder is removed with the old version. Pins
  made before this release still need to be unpinned and pinned again once.

## [0.2.6] — El uso de cada agente a la vista, páginas locales dentro de Kuntur y paneles a tu medida

### Added
- **Usage card for each installed agent.** Hovering an agent icon in the left panel shows how much of the week is
  left (large %, bar), how much was used and when it resets, a chart of the week with a dotted projection ("At this
  pace, X % used by the reset") and the 5-hour session with its own bar and reset time.
- **The 5-hour session ring shows from startup.** The last known limits (Claude Code through its status line, Codex
  through its logs) are kept in `limites.jsonl` in the local data folder — at most one line every 10 minutes per agent,
  nothing older than 8 days — so the ring and the weekly chart no longer wait for the first reading. A window that has
  already reset counts from 0 %.
- **Local web pages in the preview.** Ctrl+click on a link to this PC (`localhost`, `127.x`, `[::1]`, `0.0.0.0`) opens
  it inside Kuntur, with back, forward, reload, its address (click to copy) and "Open in browser"; the tab follows the
  page's navigation and title. Other URLs still open in the browser; the link's right-click menu adds "Ver en Kuntur".
- **Resizable left panel** (200–480 px) by dragging its border. The panel and preview borders are now a 7 px strip
  with a line and an accent grip on hover. Both widths are saved in `config.toml` (`ancho_panel`,
  `ancho_vista_previa`).

### Changed
- **Only Tab accepts the ghost-text suggestion**; → moves the shell cursor again.
- Removed the "Theme and appearance" button from the title bar (themes are in Settings) and the font sample in
  Settings.
- **Less redraw work while idle.** The tab-title marquee only redraws when the text moves (it redrew 12.5 times a
  second, pauses included); terminals are cached views, so redrawing the rest of the window no longer repaints the
  grid; the four font variants are built once per frame and the minimum-contrast color once per (text, background)
  pair instead of once per cell.
- Code quality: the workspace adopts the [BeautifulRust](https://github.com/morganlinton/BeautifulRust) lints and
  passes `cargo clippy -- -D warnings` (from 1657 warnings to 0). Every `unsafe` block documents why it is sound, and
  the in-memory secret stores no longer print their values in `Debug`.

### Fixed
- **Claude Code symbols drawn as color emoji on Windows** (⏺ as a blue square, ✔ as a purple check): none of the
  monospaced fonts has them and Windows took them from Segoe UI Emoji. Segoe UI Symbol is now the terminal's symbol
  fallback, so they take the text color, as in Windows Terminal.
- Copying an image too large for the Windows clipboard header now reports an error instead of writing a truncated
  size; X10 mouse coordinates that do not fit in a byte are no longer sent with a wrong value.

## [0.2.5] — Fuentes incluidas: la terminal se ve igual en cualquier equipo

### Added
- **Kuntur ships its own fonts** and picks them in Settings: "Terminal font" and "Interface font" (‹ › or ←/→,
  "From theme" returns to the theme's), with a live sample of the terminal font that includes the symbols agents
  draw (⏺ ✻ ⎿ ✔ ⠋) and look-alike characters (0O 1lI). Bundled: JetBrains Mono (WezTerm and Ghostty default),
  Cascadia Mono (Windows Terminal), Fira Code (ligatures), Hack (Warp; same roots as Menlo), IBM Plex Mono, Geist Mono
  (close to SF Mono), Inter and IBM Plex Sans — all OFL 1.1 except Hack (MIT + Bitstream Vera); licenses next to each
  font. Fonts the system already has (Consolas, Cascadia Code, Menlo, SF Mono, DejaVu Sans Mono…) are offered too.
  Apple's SF Mono, Menlo and Monaco cannot be redistributed, so Hack and Geist Mono stand in for them.
- The installer copies the fonts to `Program Files\Kuntur\fonts` and Kuntur loads them **only for itself** (like
  WezTerm, Ghostty, Zed and Warp): nothing is registered in Windows and no existing font is replaced or removed. Only
  the chosen families are loaded, and only when the system does not have them. The MSI grows by about 3 MB.
- **Settings → Fonts in Windows → Install** (optional): copies the bundled fonts the user does not have yet to their
  own Windows fonts (`%LOCALAPPDATA%\Microsoft\Windows\Fonts`, no administrator rights), to use them in other apps.
  It skips families already installed and never overwrites a file.

### Fixed
- **Letters spread apart in the terminal on Windows Server and older Windows 10.** When the theme's font (Fira Code,
  JetBrains Mono, IBM Plex Mono) and the fallback (Cascadia Mono) were missing, GPUI fell back to a proportional font
  (Segoe UI) and each letter sat alone in its cell. The fallback chain now only has monospaced fonts (bundled
  JetBrains Mono first, then Cascadia Mono, Consolas, Menlo, DejaVu Sans Mono, Courier New).

## [0.2.4] — Pestañas reordenables y la ñ de cualquier teclado

### Added
- **Tabs can be reordered.** Drag a tab and drop it on another to take its place (the target is highlighted);
  Ctrl+Shift+PgUp / Ctrl+Shift+PgDn move the active tab; the right-click menu adds "Move left" / "Move right". The
  order is saved and the active tab stays active when it moves.

### Fixed
- **Characters typed through the system text input reach the terminal**, whatever the user's Windows language or
  keyboard setup: the ñ of an AutoHotkey or PowerToys shortcut (injected as `VK_PACKET`), dead keys (US-International
  `~` + `n` → ñ), AltGr, Alt+numpad codes and IMEs (Chinese, Japanese, Korean…). The terminal now registers a text
  input handler and writes the text the system composes; key presses are kept for special keys and shortcuts, and a
  keystroke interceptor prevents a character from being written twice. While the palette, Connections, MCP or
  Settings are open, that text does not reach the terminal behind them.

## [0.2.3] — Uso y Auditoría más livianos, reanudar chats y renombrar pestañas

### Added
- **Usage: open a chat from "Tasks that used the most tokens".** Clicking a task opens a new tab in its project
  folder that resumes that chat with its agent (`claude --resume`, `codex resume`, `opencode --session`); the tab is
  named after the chat. Only plain session ids are accepted, so nothing else reaches the shell.
- **Audit: the chat each command was used in.** A new "Chat" column (and CSV column) shows the chat title: the one
  the user set or, if none, the one the agent generated (Claude Code `custom-title` / `ai-title`, Codex
  `session_index.jsonl`). The search also matches chat titles.
- **Tabs: right-click menu** with "Rename…" (the palette field, prefilled with the name the tab shows — the chat title
  when an agent is running; Enter saves, Esc cancels) and "Close tab". Double-click still renames.

### Changed
- **Usage and Audit load at most the last 30 days.** The period selectors are Today / 7 days / 30 days ("1 year" and
  "All" were removed); weekly and monthly chart buckets went with them.
- **Lower memory and faster reads** (measured on a real history of 827 chats, 431 MB):
  - Audit reads each log line by line with a reused buffer and typed JSON that skips text, tool output and written
    files without copying them: peak memory while reading went from 49.7 MB to 5.6 MB.
  - Audit keeps commands once (`Arc`), shared between the cache and the list, with session, chat title and folder
    shared per file: retained memory went from 6.2 MB to 2.8 MB. Files not modified in the last 30 days are not
    opened.
  - Usage asks the store only for the last 30 days and drops the per-response dedup keys: 2.3 MB → 1.3 MB.
  - Closing Usage or Audit (in any way: Esc, opening a tab, an agent, the dock…) releases their data; opening them
    reads again through the incremental store/cache, which only re-reads changed files.

## [0.2.2] — SSH más limpio y seguro

### Fixed
- **SSH: mouse movements showing up as text** (`^[[<35;37;51M…`) after reconnecting. A full-screen program on the
  server (htop, vim, claude…) could leave mouse tracking, the alternate screen or a hidden cursor on when the
  connection dropped; the reconnected shell then received every mouse move as text. Kuntur now resets the terminal
  modes when an SSH connection drops and before it (re)connects (nothing is sent to the server).
- **Local tabs:** when the shell shows its prompt again (OSC 133), mouse tracking left on by a program that exited
  badly is turned off.

### Security
- SSH passwords and key passphrases are wiped from memory right after use (`zeroize`), including what was typed but
  not sent. They were already never written to disk (only to the Windows Credential Manager with "Remember").

## [0.2.1] — íconos e IA local

### Added
- **New app icon:** an Andean condor in neon blue and violet (app, taskbar, Start menu and desktop shortcut), with
  thicker strokes at 16–32 px so it reads in the taskbar.
- **Kuntur icon and name in the title bar** over the full side panel; clicking it opens the project on GitHub.
- **Brand icons** for the agents (Claude, OpenAI/Codex, OpenCode, Qwen, Gemini, Kimi, DeepSeek) and local providers
  (LM Studio, Ollama), from [Lobe Icons](https://github.com/lobehub/lobe-icons) (MIT; logos are trademarks of their
  owners). Custom agents keep their colored letter.
- **Local AI:** Kuntur detects LM Studio, Ollama, Jan and llama.cpp (only `localhost`), lists their models (size,
  loaded or not) in a "Local AI" section and offers **OpenCode with this model** (a per-session OpenCode config with
  the local OpenAI-compatible provider, together with the session MCP servers; the global config is never touched),
  **Quick chat** and **Start server**.
- Code signing and privacy policy (`CODE_SIGNING_POLICY.md`) for the SignPath Foundation application.

### Changed
- **Agent usage:** agents that are no longer installed keep their history and show "not installed"; models served
  locally (LM Studio, Ollama…) count as "Local" with cost US$ 0 instead of "no price".

## [0.2.0] — ajustes v0.2

### Added
- **Settings panel** (gear button, Ctrl+, or the palette): themes as color circles with their name below, font size,
  side panel, **language (automatic / Spanish / English)**, notifications and updates. Changes are saved at once.
- **Notifications that do not nag:** per type (waiting for you, asks for permission, finished), at most one per
  session every N minutes (5 by default) and only when Kuntur is in the background; the rest only adds to the badge.
- **File tree like VS Code's Explorer** (chevrons, indent guides, lazy loading, keyboard) and its **right-click
  menu** in Spanish and English: new file/folder, rename (F2), delete to the Recycle Bin, copy path / relative path,
  cut/copy/paste (local and remote through the transfer queue), reveal in File Explorer, open in integrated
  terminal, add to chat / Claude Code: add to chat, share (GitHub link), images preview, add as Python project.
- **Update notice:** checks GitHub when Kuntur opens and every 24 h (can be turned off); "Update" downloads the MSI,
  verifies its SHA-256 and Authenticode signature, installs it and reopens Kuntur (`crates/kuntur-update`).
- **Desktop shortcut** from the installer.
- Code signing ready: `scripts\msi.ps1 -Sign` (own certificate) and an optional SignPath step in CI
  (see `docs/FIRMA.md`).
- Linux and macOS groundwork: data folders per OS (XDG / Library), `$SHELL` as the default shell, and CI jobs that
  build there (Windows is still the only released platform).
- **AI title in the session tab:** while an agent runs, the tab shows the title it sets (in Claude Code, the topic of
  the conversation) instead of "PowerShell"; when it does not fit, the active tab scrolls it back and forth and stops
  on hover. A name given by hand always wins. Default tab names follow the shell (PowerShell, cmd, bash, zsh…).
- **Warp-style image paste:** Ctrl+V with a screenshot in the clipboard attaches it instead of pasting nothing.
  Claude Code gets its own image-paste key and shows `[Image #N]`; other agents and the plain shell get the saved
  PNG path; SSH tabs upload it by SFTP first. Dragging an image onto the terminal works the same. An agent bar shows
  the thumbnails (click to preview).
- Title bar tooltips in Spanish and English.

### Changed
- Release binaries no longer contain paths of the build machine (`--remap-path-prefix`), and `msi.ps1` refuses to
  build an installer that does.
- The theme button opens Settings at the themes.

## [0.1.0] — 2026-11-24 (preview)

First preview release (phases F1–F11).

### Added (F10 · MCP and commands)
- New `kuntur-mcp` crate: MCP server catalog (`[[mcp]]`, stdio or http) and profiles (`[[mcp_perfiles]]`) in
  `config.toml`; secrets only by name, values in the Windows Credential Manager ("Kuntur MCP").
- MCP manager per tab (plug icon button, Ctrl+Shift+M or the palette): enable/disable servers, apply profiles
  with model/effort/permissions, enter missing secrets and "Test" (launch/connect + `initialize`, 15 s max).
- When an agent is launched, the MCP config for that session is generated for its CLI and never touches the
  global one: Claude Code (`--mcp-config`), Codex (`-c mcp_servers.…`) and OpenCode (`OPENCODE_CONFIG`); a per-session
  temporary folder is removed when the tab closes.
- Screenshots written by an MCP (`${KUNTUR_SALIDA}` / `KUNTUR_MCP_SALIDA`) open by themselves in the preview.
- Custom commands with a shortcut (`[[comandos]]`, per session or global, Ctrl+Shift+key or a modified F key).

### Added (F11 · polish and release)
- MSI installer (WiX v3, `cargo wix`): `kuntur.exe` and `kuntur-hook.exe` in `Program Files\Kuntur`, Start menu
  shortcut with its own AppUserModelID (`Kuntur.Kuntur`), so Windows notifications say "Kuntur".
- App icon and version info embedded in `kuntur.exe`.
- Keyboard navigation in Usage (← → period, Ctrl+S CSV), Audit (← → period, ↑ ↓ agent, Ctrl+S CSV) and
  Connections (↑ ↓, Enter, F2, Del, Ctrl+N).
- WCAG contrast test for the three themes; `smoke.ps1 -Measure` (startup time, idle CPU, private memory).
- Dual license MIT OR Apache-2.0, English README, CONTRIBUTING, SECURITY and this changelog.

### Changed
- Blue theme: darker gradient end and lighter muted/accent/state colors to meet WCAG AA contrast.
- Lower idle CPU: the 2 s agent/RAM monitor only redraws the window when something visible changed (agents,
  their state and elapsed time, the RAM shown in MB, badges, folder, remote state) and reads every 5 s while the
  window is not focused (alerts still arrive). The files panel no longer redraws when a folder re-read is unchanged.
- The Connections panel and the MCP manager are exclusive; Ctrl+Shift+M inside Connections opens the MCP manager
  and Ctrl+Shift+O inside the MCP manager opens Connections.

## F9 · Shell integration and completion
- OSC 133 marks from the PowerShell startup script; command blocks with a thin mark (red on error).
- Ghost-text completion over PSReadLine for paths, folder memory (frecency, `nucleo-matcher`) and per-folder
  history; Tab or → accepts, Esc hides. Off in remote tabs.

## F8 · Preview and diff
- Paths and URLs in the output are detected and clickable (Ctrl+hover underline, Ctrl+click, context menu).
- Split view with tabs: Markdown, images, SVG, text with line numbers, colored diffs (`similar`, `git diff`),
  auto-reload (`notify`); PDF and HTML through WebView2 (`wry`); Office → PDF with LibreOffice when installed.

## F7 · Remote files and transfers
- Files panel for the active tab: local, SFTP or WSL, never mixed, always labeled; drag from Explorer to upload,
  right-click to download; transfer queue with progress, cancel and overwrite/rename; per-session "for the agent"
  folder.

## F6 · SSH and connections
- `russh` client: remote tabs and a docked channel on the same connection, `known_hosts` verification, the Windows
  ssh-agent, keys, passwords only in the Windows Credential Manager, clear reconnect.
- Connection manager (icon button, Ctrl+Shift+O); agents installed on the server; OSC 7 guide for remote shells.

## F5 · Exact agents, alerts and audit
- `kuntur-hook.exe` + named pipe + OSC 7501: exact state (working / asking permission / waiting / done), sub-agents
  with their current action, Allow/Deny from the row, a git worktree per agent, "Send to terminal", Claude status
  line ring (5 h / weekly), hook installer with confirmation.
- Configurable agents (name, executable, arguments, log path) and more agents in the catalog; one click opens an
  agent in the active session.
- Alerts: tab badge and Windows notification; command audit with search, filters and CSV.

## F4 · Docked terminal
- A second terminal under each session (Ctrl+`), resizable, in the session's folder; its height is saved per session.

## F3 · Tabs, agents and usage (design v5)
- Sessions as tabs on top; left agents panel (search, All/Waiting/Working, installed agents with usage ring).
- Agent usage view: Today / 7 / 30 days / 1 year / All, tokens over time, hour heat map, models, agents, top tasks,
  estimated cost (`pricing.toml`), CSV export and an incremental SQLite store. RAM indicator.

## F2 · Sessions and themes
- Multiple sessions, side rail (full ↔ icons) with hover card, custom minimal title bar, Blue/Dark/White themes,
  command palette, saved and restored sessions.

## F1 · Terminal core
- GPUI window with a real PowerShell over ConPTY and `alacritty_terminal`: colors, cursor, scrollback, selection,
  smart copy/paste (Ctrl+C, Ctrl+V, right click, bracketed paste, OSC 52) and resizing.
