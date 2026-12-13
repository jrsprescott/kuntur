# Agent teams de Claude Code en Kuntur (compatibilidad tmux)

Fase 3, 2026-12. Ajuste: **Configuración → Agentes → «Compatibilidad tmux para agent teams»**
(`compatibilidad_tmux` en `config.toml`, **apagado por defecto**).

## Qué resuelve

Claude Code, con los *agent teams* habilitados (`CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`) y
`teammateMode` en `"auto"` o `"tmux"`, abre a cada compañero (*teammate*) en un panel propio de tmux
o iTerm2. En Windows nativo no hay tmux, así que los compañeros quedan dentro de la terminal del
líder (modo *in-process*); ver anthropics/claude-code#24384.

Con el ajuste encendido, Kuntur se hace pasar por tmux en sus terminales **nuevas**:

- `TMUX=\\.\pipe\kuntur-tmux-<pid>-<nonce>,<pid>,0` (Claude Code detecta tmux por esta variable).
- `TMUX_PANE=%N`, el panel de esa terminal.
- La carpeta de `tmux.exe` primero en el `PATH`. `tmux.exe` es una copia de `kuntur-tmux.exe` (el MSI
  instala las dos; en una compilación de desarrollo Kuntur la copia sola junto a `kuntur.exe`).
  Tiene que ser un `.exe`: Node (`spawn`) no ejecuta `.cmd` ni guiones sin shell.

`kuntur-tmux.exe` entiende la línea de comando de tmux y le pide a Kuntur lo que haga falta por el
named pipe de `TMUX` (respuesta por un pipe propio, como el guardarraíl).

## Cómo se ve

Cada `split-window` abre una **pestaña nueva agrupada bajo la del líder**: va justo después del líder
(y de sus otros compañeros), con el nombre del compañero (de `select-pane -T`, de `-n` o del
`--agent-name` / `CLAUDE_CODE_AGENT_NAME` del comando con que se lanza), y en la barra lateral aparece
sangrada debajo del líder con una flecha `↳`. No le quita el foco al usuario.

Por qué pestañas y no la terminal acoplada: un equipo suele tener 3 a 5 compañeros y cada sesión
tiene una sola acoplada; además una pestaña tiene su propio estado de agente (ganchos, alertas,
bandeja, control desde el celular) como cualquier sesión.

Las pestañas de compañeros no se guardan al cerrar Kuntur (no vuelven como pestañas sueltas).

## Subcomandos

Fuentes: la documentación pública de *agent teams* (code.claude.com/docs/en/agent-teams) no detalla
los comandos; la lista sale del issue #24384 (pruebas con psmux y un *shim*) y del uso habitual de
tmux por Claude Code: `-V`, `split-window -h|-v -l 70% -P -F '#{pane_id}'`, `send-keys -t %N … Enter`,
`list-panes -F`, `display-message -p '#{session_name}'`, `select-pane -T`, `kill-pane`,
`select-layout`, `resize-pane`, `set-option`.

| Comando (alias) | En Kuntur |
| --- | --- |
| `-V` | `tmux 3.4` (Claude Code rechaza versiones viejas; psmux falló por decir «0.4»). |
| `split-window` (`splitw`), `new-window` (`neww`) | Pestaña nueva bajo el líder. `-c` carpeta, `-e VAR=valor`, `-n` nombre, `-P -F` imprime el panel; un comando al final se escribe en el shell del panel con Enter. |
| `send-keys` (`send`) | Escribe en el panel. Nombres de tecla (`Enter`, `C-c`, `Escape`, `Up`, `M-x`, `BSpace`…), `-l` literal, `-H` hexadecimal, `-N` repetir. Si el panel se acaba de abrir, espera 1,5 s a que arranque su shell (en orden). |
| `list-panes` (`lsp`) | El líder y sus compañeros, con el formato de `-F`. |
| `display-message -p` (`display`) | Formato del panel (`#{pane_id}`, `#{session_name}`, `#{window_panes}`…). Sin `-p` no hace nada. |
| `select-pane -T título` (`selectp`) | Renombra la pestaña del compañero. Sin `-T` no hace nada (no se le roba el foco al usuario). |
| `kill-pane` (`killp`) | Cierra la pestaña del compañero. |
| `has-session` (`has`) | Éxito si Kuntur responde. |
| `resize-pane`, `select-layout`, `set-option`, `set-window-option`, `set-environment`, `set-hook`, `show-options`, `refresh-client`, `rename-window`, `select-window`, `last-pane`, `break-pane`, `join-pane`, `swap-pane`, `capture-pane`, `list-windows`, `list-sessions`, `kill-session`, `kill-server`, `kill-window`, `wait-for`, `source-file`, `bind-key`, `unbind-key` | Se aceptan sin hacer nada (salen con 0). |
| `new-session`, `attach-session`, `switch-client`, `tmux` sin comando, `tmux -c` | Error: Kuntur no ofrece «otra sesión» de tmux. |

Varios comandos se encadenan con `;` (o `\;`). Opciones globales aceptadas: `-L`, `-S`, `-f`, `-T`
(se ignoran), `-2`, `-u`, `-v`, `-C`, `-D`, `-l`, `-N`. Formatos: `#{variable}`, `##`, alias cortos
(`#D`, `#P`, `#S`, `#I`, `#T`, `#W`, `#H`) y `#{?cond,sí,no}`; los modificadores (`#{=10:…}`) se ignoran
y una variable desconocida queda vacía.

Destinos (`-t`): `%N` (también dentro de `sesion:%N`), `sesion:ventana.N` (índice dentro de la
ventana del líder) y, sin `-t`, el panel de quien llama (`TMUX_PANE`).

## Limitaciones

- **Solo terminales nuevas**: encender o apagar el ajuste afecta a las que se abran después. Al
  apagarlo, las abiertas conservan `TMUX` pero ya no hay pipe: `tmux` falla y Claude Code vuelve al
  modo *in-process*.
- **Shell del compañero**: el panel abre el mismo shell que la sesión del líder. Si Claude Code arma
  el comando del compañero con sintaxis de otro shell (p. ej. POSIX en PowerShell), puede fallar:
  conviene que el líder corra en Git Bash, o usar el modo *in-process*.
- **Sin disposición real**: no hay paneles lado a lado; `-h`/`-v`, `-l`, `select-layout` y
  `resize-pane` no cambian nada. `capture-pane` no devuelve el contenido.
- **Seguridad**: `send-keys` y `kill-pane` solo actúan sobre pestañas de compañeros abiertas con
  `split-window`, nunca sobre las demás terminales del usuario. El pipe rechaza clientes remotos; un
  proceso local del mismo usuario que lea `TMUX` podría abrir compañeros o escribir en ellos (igual que
  podría escribir en cualquier consola suya).
- Como mucho 12 compañeros por líder; sin equipos anidados (Claude Code tampoco los permite).
- No es un tmux general: no hay servidor, ni `attach`, ni copia de buffers, ni atajos `Ctrl+B`.

## Probarlo

```powershell
.\scripts\smoke.ps1 -Sessions 2 -Panel full -AgentTeam -Commands '$a = tmux split-window -h -P -F ''#{pane_id}''; tmux select-pane -t $a -T investigador','$b = tmux split-window -P -F ''#{pane_id}''; tmux select-pane -t $b -T revisor' -Out target\smoke-equipo.png
```

La prueba usa el `tmux.exe` real desde PowerShell (sin abrir ningún agente).
