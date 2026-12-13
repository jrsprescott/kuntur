# Modo aislado para agentes (experimental)

Claude Code no tiene sandbox en Windows nativo ("On native Windows, Claude Code runs commands unsandboxed",
<https://code.claude.com/docs/en/sandboxing>) y el de Codex falla a menudo al instalarse (ver
`docs/investigacion-2026-12/mercado.md` §3). Kuntur ofrece un **modo aislado opcional**: el agente y todo lo que
lance (node, git, PowerShell, servidores MCP…) solo pueden **escribir** en la carpeta del proyecto, en la de
configuración del agente y en una carpeta temporal propia. En el resto del disco del usuario, Windows les niega la
escritura.

Está **apagado por defecto** y es experimental.

## Cómo se usa

1. Configuración → Terminal → **Modo aislado para agentes (experimental)** (`config.toml`:
   `[aislamiento] activo = true`). Ahí mismo, opcional: **memoria máxima** (sin límite, 1, 2 o 4 GB) y **CPU
   máxima** (sin límite, 25, 50 o 75 %) para todo el árbol de procesos del agente.
2. Entrar con una sesión a la carpeta del proyecto y, en la paleta (Ctrl+Shift+P), **«Agentes: abrir Claude Code
   aislado (experimental)»** (o el agente que sea). Se abre una sesión nueva en esa carpeta, aislada, con el
   agente adentro.
3. La pestaña lleva un **candado**; su ayuda dice «Aislado: solo escribe en <carpeta>».

También:

- Una plantilla con `aislada = true` abre su sesión aislada en la carpeta de la plantilla (o del worktree nuevo).
  «Guardar como plantilla» desde una sesión aislada la guarda así.
- Las sesiones aisladas se recuerdan al cerrar Kuntur y vuelven a abrirse aisladas (con el modo encendido).
- `carpetas_extra = ['D:\datos']` en `[aislamiento]` agrega carpetas escribibles.

## Cómo funciona

Mecanismo: **nivel de integridad bajo** de Windows (Mandatory Integrity Control), el mismo que usaban el modo
protegido de Internet Explorer y el visor de Adobe Reader.

- `kuntur-hook.exe aislar --escribir <carpeta>… -- <shell>` es el envoltorio que Kuntur pone como programa de la
  sesión. Copia el token del usuario, le quita los privilegios (`CreateRestrictedToken` con
  `DISABLE_MAX_PRIVILEGE`) y le pone **integridad baja** (`S-1-16-4096`); con ese token abre el shell
  (`CreateProcessAsUserW`) en la misma consola (ConPTY de Kuntur). Todo lo que el shell lance hereda la integridad
  baja.
- Windows no deja que un proceso de integridad baja escriba en objetos de integridad media o mayor
  (`NO_WRITE_UP`): casi todo el disco del usuario (los archivos sin etiqueta cuentan como de integridad media).
- Las carpetas permitidas reciben una **etiqueta de integridad baja heredable** (`S:(ML;OICI;NW;;;LW)`, lo mismo
  que `icacls <carpeta> /setintegritylevel (OI)(CI)low`); Windows la propaga a lo que ya hay adentro y a lo que se
  cree después. La primera vez, en una carpeta grande (`node_modules`), tarda unos segundos: el envoltorio lo avisa.
- Se marcan: la carpeta del proyecto; las de configuración de los agentes **que ya existan** (`~\.claude`,
  `~\.codex`, `~\.config\opencode`, `~\.local\share\opencode`, `~\.local\state\opencode`, `~\.cache\opencode`) y el
  archivo `~\.claude.json`; y las carpetas extra. Nunca se marca la raíz de una unidad, la carpeta personal ni lo
  que la contiene, `C:\Users`, Windows, Archivos de programa ni `ProgramData`, ni carpetas de red (lo comprueba
  Kuntur y otra vez el envoltorio).
- Temporales: `TEMP`/`TMP` apuntan a `%USERPROFILE%\AppData\LocalLow\Kuntur\tmp` (`LocalLow` ya es de integridad
  baja); la caché de npx va a `LocalLow\Kuntur\cache\npm`. Se agregan `KUNTUR_AISLADO=1` y `DISABLE_AUTOUPDATER=1`
  (el actualizador de Claude Code escribe en `~\.local` y fallaría).
- **Job Object**: el shell aislado y todos sus hijos van en un Job Object con `KILL_ON_JOB_CLOSE` (cerrar la
  pestaña mata todo el árbol, también procesos en segundo plano) y, si se pidieron, `JobMemoryLimit` y
  `CpuRateControl` con tope duro.
- El named pipe de los ganchos de Kuntur lleva la etiqueta de integridad baja (solo la etiqueta: la DACL sigue
  siendo la de siempre, del mismo usuario y sin clientes remotos), para que las alertas y el estado de un agente
  aislado sigan llegando.
- Cada carpeta marcada se anota en `%LOCALAPPDATA%\Kuntur\carpetas-aisladas.txt` (integridad media: el agente
  aislado no puede editarlo).

## Qué protege

- Que el agente (o un comando que ejecute, o un paquete de npm con un script de instalación malicioso) **escriba,
  borre o renombre** archivos fuera de la carpeta del proyecto: el escritorio, Documentos, otros repositorios,
  otras unidades, `%APPDATA%`, el registro de `HKCU` (salvo `Software\AppDataLow`), la configuración de Kuntur.
  Probado: `Set-Content` en el escritorio → «Acceso denegado»; `del` y `mkdir` fuera → denegados; Claude Code al
  que se le pidió crear un archivo en el escritorio → `EPERM: operation not permitted`.
- Que abra procesos de integridad media para escribir en ellos (inyección), o mande mensajes de ventana a
  programas normales (UIPI).
- Que deje procesos colgados al cerrar la sesión (Job Object), y con límites, que se coma la RAM o la CPU de una PC
  chica.

## Qué NO protege

- **La lectura.** El agente puede leer todo lo que el usuario puede leer: `~\.ssh`, `.env` de otros proyectos,
  cookies del navegador… Para eso hace falta AppContainer (ver abajo) o una máquina virtual.
- **La red.** El agente puede conectarse a cualquier sitio (lo necesita para su API). Puede mandar afuera lo que
  lea.
- **Lo que quede escrito en el proyecto o en su configuración y se ejecute después sin aislar.** El agente puede
  escribir ganchos de git (`.git\hooks`), scripts de `package.json`, `.claude\settings.json` del proyecto, o los
  ganchos de `~\.claude\settings.json`: la próxima vez que el usuario use git, npm o el agente **sin** aislar, eso
  corre con todos sus permisos. Es inherente a cualquier sandbox que deja escribir en el proyecto (le pasa igual al
  de Codex). Revisa los cambios antes de usarlos fuera del modo aislado.
- Otros procesos de integridad baja del usuario (pocos hoy) también pueden escribir en las carpetas marcadas.
- Si Kuntur corre como administrador, el agente aislado sigue en integridad baja, pero conserva el SID de
  Administradores: no lo uses así.
- No es una frontera de seguridad oficial de Microsoft para código hostil decidido; es una barrera contra errores
  y daños accidentales (el incidente de los 48 000 archivos borrados, `rm -rf` mal resuelto…), igual que el
  guardarraíl de comandos.

## Qué funciona aislado (pruebas reales, 13-dic-2026, Windows 11 26100)

| Programa | Aislado | Notas |
|---|---|---|
| Claude Code 2.1.346 (`claude -p`, con Write y Bash) | **Sí** | Escribió en el proyecto, guardó su historial en `~\.claude`, y el intento de escribir en el escritorio dio `EPERM`. |
| OpenCode 2.4.5 (`opencode run`) | **Sí** | Respondió con su proveedor configurado. |
| Codex | Sin probar | No estaba instalado en la PC de prueba. Su propio sandbox de Windows probablemente no se pueda instalar desde integridad baja: usa uno u otro. |
| node 24, git 2.56, Windows PowerShell 5.1, cmd | **Sí** | `git commit` dentro del proyecto, `node -e writeFileSync`, `Set-Content` dentro. |
| Ganchos de Kuntur (`kuntur-hook.exe`) | **Sí** | Gracias a la etiqueta baja del pipe (prueba `el_gancho_de_un_agente_aislado_llega`). |
| ConPTY de Kuntur | **Sí** | El shell aislado usa la consola de la pestaña (prueba de humo). |

Avisos conocidos: el historial de PSReadLine y las cachés de PowerShell en `%APPDATA%`/`%LOCALAPPDATA%` no se
pueden escribir (PowerShell sigue funcionando); los archivos que un servidor MCP quiera dejar en la carpeta
temporal de MCP de Kuntur fallan.

## Por qué no AppContainer

Se probó (13-dic-2026) un AppContainer de verdad (`CreateAppContainerProfile` + `SECURITY_CAPABILITIES` en
`STARTUPINFOEX`): `cmd`, `node -v`, `git --version` y `claude --version` arrancan, pero **Claude Code no sirve**:
«Settings file could not be read: EPERM … `~\.claude\settings.json`» y «Not logged in»; sin la capacidad
`internetClient` tampoco hay red. Hacerlo andar exigiría dar ACL de lectura al SID del contenedor sobre el perfil
del usuario, la instalación de node/git/el agente y cada proyecto (o usar un contenedor «menos privilegiado»,
aún más cerrado): muchas ACL por todo el disco, justo lo que no queremos dejar. Codex llegó a la misma conclusión
(<https://openai.com/index/building-codex-windows-sandbox/>) y usa tokens restringidos con ACL. La integridad
baja da la protección más útil (escritura) sin tocar nada fuera de las carpetas permitidas.

## Cómo deshacerlo

- Al cerrar la última sesión aislada de una carpeta, al apagar el modo, o desde la paleta con **«Aislamiento:
  quitar las marcas de las carpetas»**: quita la etiqueta de todas las carpetas anotadas que no use una sesión
  aislada abierta.
- A mano: `kuntur-hook.exe aislar --quitar "D:\mi\proyecto"` (junto a `kuntur.exe`), o con Windows:
  `icacls "D:\mi\proyecto" /setintegritylevel (OI)(CI)medium /T` (deja una etiqueta media explícita, que equivale
  a no tener etiqueta).
- Ver qué tiene una carpeta: `icacls "D:\mi\proyecto"` → la línea `Mandatory Label\Low Mandatory Level:(OI)(CI)(NW)`.
- Quitar la marca devuelve la carpeta y lo de adentro a la integridad media de siempre (también lo que creó el
  agente). Quedan las carpetas `LocalLow\Kuntur\tmp` y `cache` (se pueden borrar).

## Código

- `crates/kuntur-sandbox`: qué carpetas se permiten (`policy`), argumentos del envoltorio (`cmdline`), etiquetas
  en SDDL (`label`), registro (`record`) y la parte de Windows (`win`: token, etiquetas, Job Object, proceso).
  Pruebas de integración en `tests/aislado.rs` (escribe dentro y no fuera, código de salida, límites, integridad
  baja; no requieren administrador).
- `crates/kuntur-hook/src/main.rs`: el subcomando `aislar`.
- `crates/kuntur-app/src/sandbox.rs` (lógica pura) y `workspace/sandbox_view.rs` (paleta, candado, avisos).
