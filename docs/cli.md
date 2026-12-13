# CLI de Kuntur (controlar Kuntur desde scripts y agentes)

`kuntur-hook.exe` —el mismo programa que usan los ganchos de Claude Code, instalado junto a `kuntur.exe`— tiene
subcomandos para controlar una instancia abierta de Kuntur: abrir pestañas, escribir en una terminal, mostrar
avisos y poner insignias en las pestañas. Sirve para scripts de compilación, para agentes sin integración propia
(OpenCode, Qwen, Gemini…) y para automatizar el arranque de un proyecto.

¿Por qué `kuntur-hook` y no `kuntur`? `kuntur.exe` es una aplicación de ventana: la consola no espera a que
termine ni muestra lo que escribe. `kuntur-hook.exe` es de consola: devuelve un código de salida y escribe la
respuesta (por ejemplo, el JSON de `list`).

## Dónde está

Dentro de cualquier terminal de Kuntur, la variable `KUNTUR_CLI` tiene su ruta:

```powershell
& $env:KUNTUR_CLI list
```

```bash
"$KUNTUR_CLI" list          # Git Bash
```

Para escribir solo `kuntur` en PowerShell, un alias en tu perfil (`$PROFILE`):

```powershell
if ($env:KUNTUR_CLI) { Set-Alias kuntur $env:KUNTUR_CLI }
```

Los ejemplos de abajo usan ese alias.

## Subcomandos

| Subcomando | Qué hace |
|---|---|
| `kuntur new-session [--dir D] [--shell S] [--agent A]` | Abre una pestaña nueva. Escribe `{"id":…,"number":…}`. |
| `kuntur send (--session N \| --id ID) [--enter] TEXTO` | Escribe `TEXTO` en la terminal de esa sesión. **Sin `--enter` no se ejecuta**: queda escrito para revisarlo. |
| `kuntur notify [--title T] MENSAJE` | Aviso flotante dentro de Kuntur (arriba a la derecha). |
| `kuntur badge --text T [--color C] [--pid P] [--session N \| --id ID]` | Insignia en la pestaña de la terminal que lo llama (o la indicada). |
| `kuntur badge --clear [--session N \| --id ID]` | Quita la insignia. |
| `kuntur list` | Sesiones abiertas en JSON. |
| `kuntur help` | Ayuda. |

Opción común: `--kuntur PID` elige la instancia si hay varias abiertas (el PID de `kuntur.exe`).

Notas:

- **Sesión:** `--session N` es el número de la pestaña (1, 2…, como Ctrl+1…9); cambia si se cierran o mueven
  pestañas. `--id ID` es el id estable que da `kuntur list`.
- **Texto desde la entrada estándar:** `TEXTO` (o `MENSAJE`) igual a `-` lo lee de la entrada estándar. `--`
  termina las opciones (para un texto que empieza con `--`).
- **`--dir`** puede ser relativa: se resuelve desde la carpeta donde se llama.
- **`--shell`** se busca entre los shells que Kuntur detectó (los del botón "+"): por su nombre (`"PowerShell 7"`,
  `cmd`, `"Git Bash"`), por su programa (`pwsh`, `powershell`, `bash`, `wsl`) o por parte del nombre (`ubuntu`).
  Nunca un ejecutable cualquiera.
- **`--agent`** es el id de un agente del catálogo de Kuntur (`claude`, `codex`, `opencode`, `gemini`…, o
  `extra:<nombre>` de los agentes de `config.toml`). Kuntur escribe su comando en la pestaña nueva, como el clic
  en el panel de agentes.
- **Colores de `badge`:** `#rrggbb`, `#rgb` o `rojo`, `verde`, `azul`, `amarillo`, `naranja`, `morado`, `rosa`,
  `cian`, `gris` (también en inglés). Sin `--color`, azul. Hasta 16 caracteres de texto.
- **`--pid`:** la insignia se borra sola cuando ese proceso termina (Kuntur lo mira cada 2 a 5 s, con el monitor
  que ya tiene). Sin `--pid`, queda hasta `--clear` o hasta cerrar la pestaña.

### Códigos de salida

| Código | Significado |
|---|---|
| 0 | Hecho (lo que haya que mostrar sale por stdout). |
| 1 | Kuntur no está abierto, no respondió en 5 s o rechazó el pedido (el motivo sale por stderr). |
| 2 | Argumentos inválidos. |

## Ejemplos

Insignia mientras corren las pruebas, que se va sola al terminar (PowerShell):

```powershell
$p = Start-Process cargo -ArgumentList 'test' -NoNewWindow -PassThru
kuntur badge --text 'tests' --color amarillo --pid $p.Id
$p.WaitForExit()
if ($p.ExitCode -eq 0) { kuntur notify --title 'Pruebas' 'Todo verde' }
else { kuntur badge --text 'falló' --color rojo }
```

Avisar desde un script largo cuando termina:

```powershell
.\scripts\release.ps1; kuntur notify --title 'Release' "Terminó con código $LASTEXITCODE"
```

Abrir un proyecto con su agente:

```powershell
kuntur new-session --dir C:\proyectos\api --shell pwsh --agent claude
```

Dejarle un prompt escrito al agente de la pestaña 2 (sin enviarlo):

```powershell
kuntur send --session 2 'Revisa los cambios de src/parser.rs y agrega pruebas'
Get-Content .\prompt.md | kuntur send --session 2 -
```

Ejecutar un comando en otra pestaña (aquí sí con Enter):

```powershell
kuntur send --session 3 --enter 'npm run dev'
```

Sesiones abiertas:

```powershell
kuntur list | ConvertFrom-Json | Format-Table number, name, agent, cwd
```

```json
[
  {
    "number": 1,
    "id": 1,
    "name": "PowerShell",
    "cwd": "C:\\proyectos\\api",
    "shell": "PowerShell",
    "agent": "claude",
    "active": true,
    "remote": false,
    "badge": "tests"
  }
]
```

## Seguridad

- **Solo el usuario actual.** El named pipe de Kuntur (`\\.\pipe\kuntur-<pid>`) admite solo al usuario que abrió
  Kuntur y a SYSTEM (DACL propia; la de Windows por defecto también daba lectura a "Todos"), y rechaza clientes
  de red. Cualquier programa que corra con tu usuario puede usar la CLI, igual que puede escribir en tus
  archivos.
- **Nada se ejecuta sin que se vea.** `send` deja el texto escrito y solo pulsa Enter con `--enter`; quita los
  caracteres de control (no puede inyectar secuencias de escape ni cerrar el pegado) y, si el programa de la
  terminal no usa pegado entre corchetes (bracketed paste), los saltos de línea se vuelven espacios.
  `new-session` abre una pestaña visible y solo con shells y agentes que Kuntur ya conoce.
- **Tamaños acotados.** Pedidos de hasta 64 KiB; `send` hasta 32 KiB; `notify` hasta 400 caracteres (título,
  80); insignias de hasta 16. Kuntur solo responde en pipes `\\.\pipe\kuntur-cli-…`.

## Protocolo (para quien quiera hablarle sin `kuntur-hook`)

Una conexión al pipe de la instancia = un pedido: una línea JSON con `ctl` (versión, hoy `1`), `op`, el pipe de
respuesta y la terminal que llama (`KUNTUR_SESSION`, opcional):

```json
{"ctl":1,"op":{"op":"badge","text":"tests","color":"verde","pid":4242},"reply":"\\\\.\\pipe\\kuntur-cli-77-1734","caller":"k1"}
```

Antes de mandarlo, el cliente crea su pipe de respuesta (`\\.\pipe\kuntur-cli-<algo>`); Kuntur escribe ahí
`{"ok":true,"data":…}` o `{"ok":false,"error":"…"}`. Los tipos están en `crates/kuntur-hook/src/ctl.rs`.

Fuera de una terminal de Kuntur, la CLI busca las instancias abiertas por el nombre de su pipe; dentro, usa la de
`KUNTUR_PIPE`.
