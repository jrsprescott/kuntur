# Kuntur Terminal IA Agente

**English** · [Español](README.es.md)

> **Status: early preview (0.7).** Usable day to day on Windows 11, but expect rough edges. Feedback is welcome.

[![Download for Windows](https://img.shields.io/badge/Download-Windows%20x64%20(.msi)-2f81f7?style=for-the-badge&logo=windows)](https://github.com/jrsprescott/kuntur/releases/latest)
[![Latest release](https://img.shields.io/github/v/release/jrsprescott/kuntur?include_prereleases&style=for-the-badge&label=version)](https://github.com/jrsprescott/kuntur/releases/latest)

**[⬇ Download the latest version](https://github.com/jrsprescott/kuntur/releases/latest)** — open the page and download `kuntur-<version>-x86_64.msi` under *Assets*.
Already installed? Kuntur tells you when a new version is out and updates in one click.

**Kuntur Terminal IA Agente** — *Kuntur* means *condor* in Quechua — is a lightweight terminal for Windows, written in Rust, built for working with
AI coding agents on the command line (Claude Code, Codex, OpenCode, Qwen, Gemini…). Like a condor seeing the whole
valley from above, you see every session at a glance and what each agent is doing right now.

![Kuntur with three sessions, the agents panel (working, asking permission, done), a docked terminal and the Update button at the top right (Dark theme)](docs/images/kuntur-dark.png)

- **Light:** about **60–80 MB of RAM** with one window, under **120 MB** with five sessions and several agents
  (Warp uses ~900 MB on the same machine). Native GPU rendering through [GPUI](https://www.gpui.rs/).
- **Private by design:** everything runs locally. No account, no telemetry; its only network call of its own is an
  optional update check against GitHub (can be turned off).

## Features

- **Real terminal:** ConPTY + `alacritty_terminal` (colors, truecolor, mouse, alternate screen, bracketed paste,
  OSC 52 clipboard); smart Ctrl+C (copies when there is a selection), Ctrl+V, right-click paste.
- **Sessions as tabs** (Mac-style capsules), saved and restored; the terminal as a floating card; side panel full or
  icons-only; eleven themes (**Grafito**, **Nórdico**, **Cálido**, **Claro**, **Aurora**, **Duna**, **Bosque**, **Bruma**, **Blue**, **Dark**, **White**) from
  `themes/*.toml`; Spotlight-style palette with recent commands (Ctrl+Shift+P); session overview (Ctrl+Shift+Space);
  in-app toasts.
- **Agents panel:** running agents and sub-agents in a compact tree with their current action and exact state
  (working / asking for permission / waiting for you / done) through Claude Code hooks (`kuntur-hook.exe`, a named
  pipe and OSC 7501). Allow or deny from the row, a git worktree per agent, "Send to terminal" for suggested commands.
- **Dangerous command guardrail:** before Claude Code runs `rm -rf` outside the session folder, through a junction or
  symlink, `git push --force`, `git reset --hard`, `DROP TABLE`…, Kuntur asks "Permitir una vez" / "Denegar" with
  the reason, and logs it in the Audit view. It never blocks on its own: if Kuntur is closed or you don't answer in
  55 s, the agent decides with its usual permissions. Settings → Terminal → "Guardarraíl de comandos peligrosos".
- **Undo what an agent did:** each request is a step you can review, undo and redo, keeping what you changed afterwards.
- **Compare agents:** the same task done by two or three agents, each in its own worktree; compare tests, lines, time and
  cost, and keep one.
- **Search every chat** of Claude Code, Codex and OpenCode (Ctrl+Shift+S) and resume it.
- **Project buttons** (run, build, test, check style and your own) and **memory used by each session**.
- **Docked terminal** (Ctrl+`) under each session, in the session's folder or the agent's worktree.
- **Alerts:** a badge on the tab and a Windows notification when an agent in a hidden tab finishes or needs you.
- **Limits and cache in sight:** a warning at 80% and 95% of the 5-hour and weekly limits (Claude Code and Codex), how
  long Claude Code's prompt cache still lasts, and its background agents (`claude --bg`) in the same panel.
- **Agent usage:** tokens per day, hour heat map, models, top tasks and an **estimated cost**
  (editable `pricing.toml`), for Today / 7 days / 30 days (only the last 30 days are loaded), with CSV export; click a
  top task to resume that chat in a new tab. Read incrementally from the agents' own local logs into a local SQLite
  store.
- **Audit:** every command an agent ran in the last 30 days (date, agent, chat, folder, command), with search,
  filters and CSV.
- **SSH and SFTP** (`russh`): saved connections, `known_hosts` check, the Windows ssh-agent, passwords only in the
  Windows Credential Manager; remote tabs with a docked channel on the same connection; remote file tree with
  upload (drag and drop from Explorer), download and a transfer queue. Local and remote are never mixed.
- **Databases:** SQL Server, PostgreSQL, MySQL / MariaDB and SQLite: tables, columns, a SQL editor, results and row
  detail. Each connection is read-only or read and write. Passwords only in the Windows Credential Manager.
- **Preview and diff:** paths and URLs in the output are clickable; Markdown, images, SVG, colored diffs, PDF and
  HTML (WebView2) in a split view that reloads on change.
- **Shell integration:** OSC 133 **foldable command blocks** (each command in its own box with ✓/✗, duration and
  exit code; fold the output to one line; the header stays pinned while you read a long output) and **ghost-text completion** for
  paths, folder memory and per-folder history (Tab or → accepts).
- **Screenshots for your agent, like Warp:** Ctrl+V with an image in the clipboard attaches it — Claude Code shows
  `[Image #N]`, other agents get the saved PNG path, SSH tabs upload it first — and an agent bar shows thumbnails.
- **The tab shows what the agent is doing:** the title the agent sets (in Claude Code, the topic of the
  conversation) replaces "PowerShell"; long titles scroll on the active tab and stop on hover.
- **File tree like VS Code's Explorer** with its right-click menu (new file/folder, rename, delete to the Recycle
  Bin, cut/copy/paste between local and remote, copy path, reveal in File Explorer, add to chat…).
- **Settings** (Ctrl+,): themes, terminal and interface font, font size, language (Spanish / English), notifications that do not nag (per type,
  at most one per session every few minutes, only in the background) and update checks.
- **Local AI:** detects LM Studio and Ollama (and Jan, llama.cpp), lists their models and opens **OpenCode with a
  local model** in one click — an agent that runs 100 % on your machine, no cloud and no cost.
- **Updates in one click:** when a new version is out, an **Update to X** button appears at the top right of the title
  bar; Kuntur downloads the installer, verifies its SHA-256 and signature, installs it and reopens.

| Settings (Blue) | Files and right-click menu (Dark) |
|---|---|
| ![Settings panel with themes as color circles](docs/images/kuntur-settings.png) | ![File tree with the VS Code-like context menu](docs/images/kuntur-files.png) |

| Usage (Blue) | Preview (White) |
|---|---|
| ![Agent usage view with synthetic data](docs/images/kuntur-usage.png) | ![Markdown preview](docs/images/kuntur-preview.png) |

| Editor with syntax highlighting (Grafito) | Attention inbox (Nórdico) |
|---|---|
| ![Built-in editor with Rust syntax highlighting](docs/images/kuntur-editor.png) | ![Attention inbox: sessions that need you, working, in review and done](docs/images/kuntur-inbox.png) |

## Install

Download `kuntur-<version>-x86_64.msi` from the [latest release](https://github.com/jrsprescott/kuntur/releases/latest) and run it. It installs `kuntur.exe` and
`kuntur-hook.exe` in `C:\Program Files\Kuntur` and adds **Kuntur** to the Start menu and the desktop. Uninstall from *Settings →
Apps*; your settings in `%APPDATA%\Kuntur` are kept.

**Code signing:** Windows releases are **not signed yet**, so SmartScreen may show "Unknown publisher" (*More info →
Run anyway*). Each release note lists the installer's SHA-256, and the in-app updater verifies it before installing.
The signing pipeline is ready for when a certificate is available; see [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)
(signing and privacy policy).

Requirements: Windows 11 x64 (tested; Windows 10 1809+ should work, since it has ConPTY), a GPU with DirectX 11/12. No fonts to install: Kuntur
ships its own (JetBrains Mono, Cascadia Mono, Fira Code, Hack, IBM Plex Mono, Geist, Geist Mono, Inter and IBM Plex Sans; see
[`assets/fonts`](assets/fonts)), so it looks the same on Windows Server or a bare Windows 10. The PDF/HTML preview uses the WebView2 runtime that comes with Windows.

## Build from source

Requirements: Rust stable (1.100+) and Visual Studio Build Tools with "Desktop development with C++" (MSVC +
Windows SDK).

```powershell
git clone https://github.com/jrsprescott/kuntur.git
cd kuntur
cargo build -p kuntur-app -p kuntur-hook --release
.\target\release\kuntur.exe
```

The first build takes several minutes (GPUI and SQLite). To build the MSI you also need WiX Toolset v3.14 and
`cargo install cargo-wix`; then run `.\scripts\msi.ps1` (see [CONTRIBUTING.md](CONTRIBUTING.md)).

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| Ctrl+Shift+P | Command palette (recent commands, themes, sessions, actions; Ctrl+Enter pastes a command without running it) |
| Ctrl+Shift+Space | Session overview (type to filter, arrows + Enter to switch) |
| Space in the Files panel | Quick Look of the selected file |
| Click on a command's duration label | Fold / unfold its output |
| Ctrl+, | Settings (themes, language, notifications, updates) |
| Ctrl+Shift+T / Ctrl+Shift+W | New session / close session |
| Right-click on "+" (or the arrow next to it) | New session with another shell (PowerShell 7, Windows PowerShell, cmd, Git Bash, WSL) |
| Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1…9 | Switch sessions |
| Ctrl+Shift+B | Side panel: full ↔ icons |
| Ctrl+Shift+E | Files panel, on the right (local or remote; each tab remembers its own) |
| Ctrl+` (Ctrl+Ñ on Spanish keyboards) | Show/hide the docked terminal |
| Ctrl+Shift+U | Agent usage (← → period, Ctrl+S export CSV) |
| Ctrl+Shift+A | Audit (type to search, ← → period, ↑ ↓ agent, Ctrl+S export CSV) |
| Ctrl+Shift+D | Databases (Ctrl+Enter or F5 run, Esc cancel, ↑ ↓ row, Ctrl+C copy row) |
| Ctrl+Shift+O | SSH connections (↑ ↓ select, Enter connect, F2 edit, Del delete, Ctrl+N new) |
| Ctrl+Shift+R | Reconnect a remote tab |
| Ctrl+= / Ctrl+− / Ctrl+0 | Font size |
| Click on a URL | Open it in the preview (drag still selects text) |
| Ctrl+Shift+click on a link | Open outside Kuntur: URL → browser, file → selected in File Explorer, folder → File Explorer |
| Ctrl+click / right-click on a link | Open (URL → browser, file → preview) / link menu (also OSC 8 hyperlinks; Ctrl over a link shows where it goes) |
| Ctrl+Shift+F | Search the output (Enter / Shift+Enter or ↑ ↓: next / previous, Esc: close) |
| Ctrl+Shift+↑ / ↓ | Jump to the previous / next command |
| Click on a mark in the scrollbar | Bring that command to the top (red marks: the command failed) |
| Click on a command's left bar | Copy the command, copy its output, or send the output to the session's agent |
| Shift+Enter | New line without running (PowerShell prompt, Claude Code and other agents) |
| Tab | Accept the ghost-text suggestion |
| Esc | Closes whatever is on top (palette, panel, menu); otherwise goes to the shell |

## Privacy

- Kuntur has **no telemetry**. Its **only network connection of its own** is the update check: when it opens and
  every 24 h it asks the public GitHub API for the latest release (User-Agent `Kuntur/<version>`, no user data) and,
  only when you click "Update", downloads the installer and checks its SHA-256 and signature. Turn it off in
  Settings → Updates (`buscar_actualizaciones = false`). The other connections are the SSH
  sessions you open and whatever the programs you run inside the terminal do (an HTML file you preview may load
  what it references, as in any browser; links open in your default browser).
- Usage, costs and audit are computed **locally** from the agents' log files on your disk; nothing leaves your PC.
  API keys, tokens and passwords in commands are hidden (`…[oculto]`) in the Audit view, its CSV and when you copy
  or send a command's output to an agent.
- To undo an agent's steps, Kuntur keeps how your files were before each request in `%LOCALAPPDATA%\Kuntur\pasos`, for
  7 days and without the files git ignores. Turn it off in Settings → Agents.
- SSH passwords are stored only in the Windows Credential Manager, and only if you tick "remember".
- Claude Code hooks are installed only after you confirm, and only add entries pointing to `kuntur-hook.exe`.

## Accessibility

Every panel can be driven from the keyboard, Esc behaves the same everywhere, font size is adjustable and all eleven
themes meet WCAG AA contrast (checked by a test). Screen readers are **not** supported yet: GPUI does not expose
an accessibility tree (UI Automation) on Windows.

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md). Changes are listed in
[CHANGELOG.md](CHANGELOG.md). Feature guides (in Spanish) live in [`docs/`](docs/).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Kuntur by you, as
defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

The agent and AI provider logos come from [Lobe Icons](https://github.com/lobehub/lobe-icons) (MIT; see
`crates/kuntur-app/assets/agents/LICENSE-lobe-icons.txt`). The logos are trademarks of their respective owners and
are used only to identify each tool; this does not imply any affiliation or endorsement.
