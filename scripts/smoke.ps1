<#
.SYNOPSIS
  Prueba de humo de Kuntur: compila, abre la app, escribe comandos DESDE DENTRO (variable
  KUNTUR_SMOKE_INPUT, nunca teclado simulado del sistema), captura solo su ventana y mide RAM.
  Nunca usa la configuración real: KUNTUR_CONFIG apunta siempre a target\smoke-config.toml
  (si no existe, la app usa los valores por defecto).
.EXAMPLE
  .\scripts\smoke.ps1 -Commands 'Write-Host rojo -ForegroundColor Red','dir'
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 3 -Theme blue -Out target\smoke-blue.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Theme white -Palette -PaletteQuery 'tema' -Out target\smoke-palette.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 3 -Commands 'git status' -Overview -Out target\smoke-vista.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Panel files -Out target\smoke-files.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Usage 30 -Theme dark -Out target\smoke-usage.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Audit -AuditQuery 'cargo' -Badges -Out target\smoke-audit.png
  .\scripts\smoke.ps1 -Sessions 1 -Audit -Secrets -Out target\smoke-secretos.png
  .\scripts\smoke.ps1 -Sessions 2 -Panel full -AgentEvents scripts\smoke-guardarrail.jsonl -Out target\smoke-guardarrail.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Commands 'cd C:\Windows' -Dock reopen -DockCommands 'Get-Location' -Out target\smoke-dock.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 3 -Panel full -AgentEvents scripts\smoke-agentes.jsonl -Out target\smoke-exacto.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -HooksInstall -Theme white -Out target\smoke-ganchos.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Connections list -Out target\smoke-conexiones.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Preview 'crates\kuntur-preview\tests\datos\ejemplo.md;crates\kuntur-preview\tests\datos\ejemplo.svg' -Out target\smoke-preview.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Preview 'crates\kuntur-preview\tests\datos\ejemplo.md' -PreviewEdit -PreviewDiff -Out target\smoke-diff.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Preview 'crates\kuntur-preview\tests\datos\ejemplo.rs' -PreviewEditor -Out target\smoke-editor.png
  .\scripts\smoke.ps1 -Sessions 1 -EditorRestore -Out target\smoke-restaurar.png   # después de la anterior
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Commands 'cd crates\kuntur-preview\tests\datos','dir; Write-Host ver .\ejemplo.md:3 y https://example.com' -Links -Out target\smoke-links.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Commands 'cls' -Type 'cd C:\Win' -Out target\smoke-ghost.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Commands 'cls','1..30 | % { "linea $_ kuntur" }' -Search 'kuntur' -Out target\smoke-buscar.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Commands 'cls' -History 'git status --short','git log --oneline -5' -Type 'git l' -Out target\smoke-ghost-hist.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Connections remote -Files remote -Out target\smoke-archivos-remotos.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Mcp probar -Out target\smoke-mcp.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Mcp linea -Commands 'cls' -Out target\smoke-mcp-linea.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Settings en -Theme white -Out target\smoke-settings.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Commands 'cls' -PasteImage -Out target\smoke-imagen.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Theme grafito -Toast -Out target\smoke-avisos.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Theme grafito -Files local -Commands "cd $PWD\crates\kuntur-preview\tests\datos",'cls' -QuickLook ejemplo.toml -Out target\smoke-sintaxis.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -AutoTheme light -Accent '#ffb900' -Settings open -Out target\smoke-tema-auto.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Welcome -Out target\smoke-bienvenida.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Welcome -Resume -Out target\smoke-reanudar.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Commands 'cls','1..8 | % { 1..9 | % { "salida $_" }; Start-Sleep -Milliseconds 800 }' -AgentEvents scripts\smoke-prompts.jsonl -PromptHover -Out target\smoke-marcas-prompt.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 4 -CtrlTab -Out target\smoke-ctrltab.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 4 -Commands 'Start-Sleep 60' -CloseConfirm window -Out target\smoke-cerrar.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Worktree -WtDiff -WaitSec 12 -Out target\smoke-diff-comentarios.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 5 -Panel full -Worktree -TabMenu -WaitSec 10 -Out target\smoke-worktree-menu.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Welcome -GitStatus -Out target\smoke-git-bienvenida.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 3 -Panel full -GitStatus -Commands 'cls' -Out target\smoke-git-barra.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Panel full -Commands "cd $PWD",'cls' -PromptEditor -Out target\smoke-editor-prompt.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 3 -Panel full -Commands 'cls' -AgentEvents scripts\smoke-agentes.jsonl -PromptQueue -Out target\smoke-cola-prompts.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Templates menu -Out target\smoke-plantillas.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 5 -Inbox -Panel full -Out target\smoke-bandeja.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Sandbox -WaitSec 12 -Out target\smoke-aislado.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -PaletteActions 0 -Out target\smoke-paleta-acciones.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Cli -Commands 'cls','& $env:KUNTUR_CLI badge --text tests --color verde','& $env:KUNTUR_CLI notify --title Compilacion "Pruebas sinteticas terminadas"','& $env:KUNTUR_CLI list' -Out target\smoke-cli.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Panel full -AgentTeam -Commands '$a = tmux split-window -h -P -F ''#{pane_id}''; tmux select-pane -t $a -T investigador','$b = tmux split-window -P -F ''#{pane_id}''; tmux select-pane -t $b -T revisor' -Out target\smoke-equipo.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 3 -Commands 'cls' -AgentEvents scripts\smoke-movil.jsonl -Mobile -MobilePage target\smoke-pagina-movil.png -Settings open -SettingsSection agentes -Out target\smoke-movil.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 2 -Tray hide -Measure -Out target\smoke-bandeja-oculta.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Welcome -Height 500 -Out target\smoke-ventana-baja.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 4 -Panel full -Density compacta -Colors pick -Out target\smoke-colores.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 1 -Shortcuts ' ' -Out target\smoke-atajos.png
.EXAMPLE
  .\scripts\smoke.ps1 -Sessions 3 -Notes 'revisar el login\nfalta el test|subir la versión|edit' -Out target\smoke-notas.png
#>
param(
    [string[]]$Commands = @('Write-Host rojo -ForegroundColor Red; Write-Host verde -ForegroundColor Green', 'Get-ChildItem | Select-Object -First 5'),
    [string]$Out = (Join-Path $PSScriptRoot '..\target\smoke.png'),
    [int]$MaxRamMB = 90,
    [int]$WaitSec = 7,
    # Sesiones que abre la app al arrancar (no se guardan). 0 = las de la configuración de prueba.
    [ValidateRange(0, 9)][int]$Sessions = 0,
    # Tema inicial, aplicado en vivo sobre las sesiones ya abiertas.
    [ValidateSet('', 'blue', 'dark', 'white', 'grafito', 'nordico', 'calido', 'claro', 'aurora', 'duna', 'bosque', 'bruma')][string]$Theme = '',
    # Abre la paleta de comandos después de los comandos (solo para capturarla, con los recientes),
    # con texto opcional en el filtro. -PaletteRename la abre ya en "Renombrar sesión" (el texto se
    # agrega al nombre actual).
    [switch]$Palette,
    [string]$PaletteQuery = '',
    [switch]$PaletteRename,
    # Abre la vista general de sesiones (Ctrl+Shift+Espacio) después de los comandos, con texto
    # opcional en el filtro.
    [switch]$Overview,
    [string]$OverviewQuery = '',
    # -TabMenu abre el menú del clic derecho de la pestaña activa (Renombrar…, Cerrar pestaña).
    [switch]$TabMenu,
    # -ShellMenu abre el menú de shells del botón "+" (PowerShell 7, cmd, Git Bash, WSL…).
    [switch]$ShellMenu,
    # Panel izquierdo: completo, compacto (solo íconos) o en "Archivos". Vacío = el de la configuración.
    [ValidateSet('', 'full', 'compact', 'files')][string]$Panel = '',
    # Barra lateral (ronda 2): secciones plegadas al abrir, separadas por coma (sesiones, agentes,
    # carpetas, conexiones). Con -Panel, las carpetas son siempre SINTÉTICAS.
    [string]$Collapsed = '',
    # Abre "Uso de agentes" con datos SINTÉTICOS (nunca el historial real) en ese período.
    [ValidateSet('', 'hoy', '7', '30')][string]$Usage = '',
    # Terminal acoplada de la primera sesión, abierta después de los comandos de la principal (hereda
    # su carpeta). 'reopen' además la oculta y la vuelve a mostrar: el historial debe seguir ahí.
    [ValidateSet('', 'open', 'reopen')][string]$Dock = '',
    # Comandos que se escriben en la terminal acoplada (desde dentro de la app, como -Commands).
    [string[]]$DockCommands = @(),
    # Abre "Auditoría" con datos SINTÉTICOS (nunca los registros reales), con búsqueda inicial opcional.
    [switch]$Audit,
    [string]$AuditQuery = '',
    # Abre «Bases de datos»: ruta de una base SQLite INVENTADA (muestra su tabla «pedidos») o 'form'.
    [string]$Database = '',
    # Fase 2: con -Audit, agrega comandos con secretos FALSOS (se ven ocultos) y avisos del guardarraíl.
    [switch]$Secrets,
    # Insignias de alerta de prueba en las pestañas no activas (nunca muestra notificaciones de Windows).
    [switch]$Badges,
    # "Clic" en el agente instalado con ese id (p. ej. 'extra:ping' definido en -Config) a los 4 s.
    [string]$Launch = '',
    # Configuración de prueba alternativa (por defecto target\smoke-config.toml). Nunca la real.
    [string]$Config = '',
    # Eventos SINTÉTICOS de agentes (líneas JSON, "pane": "#1" = sesión 1, "#1d" = su acoplada) que
    # la app manda por su named pipe real a los 3 s. Nunca se abre un agente real.
    [string]$AgentEvents = '',
    # Agentes de Claude Code en segundo plano: lista SINTÉTICA (scripts\smoke-segundo-plano.json). Nunca
    # se consultan los reales.
    [string]$Background = '',
    # "Clic" en "Enviar a terminal" del comando sugerido de la sesión n (a los 7 s; usar con -AgentEvents).
    [int]$SendSuggestion = 0,
    # Abre "Instalar ganchos de Claude Code" contra target\smoke-claude-settings.json (se crea con un
    # ejemplo si no existe). Nunca contra ~/.claude: la prueba no pulsa "Instalar".
    [switch]$HooksInstall,
    # Gestor de conexiones SSH con conexiones SINTÉTICAS (dominios .test, 127.0.0.1): 'list' abre el
    # panel, 'form' el formulario de edición y 'remote' una pestaña remota a un puerto sin servidor
    # (muestra el error y la franja "Desconectado · Reconectar"). Nunca usa ~/.ssh ni credenciales.
    [ValidateSet('', 'list', 'form', 'remote')][string]$Connections = '',
    # Vista previa (F8): archivos (rutas relativas a la raíz del repo, separadas por ';') que se abren
    # al iniciar; usar solo los archivos SINTÉTICOS de crates\kuntur-preview\tests\datos.
    [string]$Preview = '',
    # Las pestañas de la vista previa abren en modo diff ("Cambios").
    [switch]$PreviewDiff,
    # Copia -Preview (un solo archivo) a target\smoke-preview\ y, a los pocos segundos, le agrega y
    # cambia líneas desde este script: comprueba la recarga automática y el diff contra la versión anterior.
    [switch]$PreviewEdit,
    # Abre el primer archivo de -Preview (copiado a target\smoke-preview\) en el editor de la vista
    # previa y escribe una línea sin guardar: barra del editor, colores y "Sin guardar".
    [switch]$PreviewEditor,
    # Recupera al arrancar los respaldos del editor (target\respaldos-editor\, los deja una corrida
    # anterior con -PreviewEditor que terminó sin guardar). Sin esto, las pruebas no los abren.
    [switch]$EditorRestore,
    # Subraya los enlaces (rutas/URLs) de la primera sesión después de sus comandos y abre el menú
    # contextual del primero que sea una ruta.
    [switch]$Links,
    # Texto que se escribe en la primera sesión DESPUÉS de los comandos y SIN Enter, para capturar
    # el autocompletado en gris (texto fantasma).
    [string]$Type = '',
    # Abre "Buscar en la salida" (Ctrl+Shift+F) en la primera sesión con este texto, después de los
    # comandos, y elige la coincidencia anterior a la más reciente.
    [string]$Search = '',
    # Abre el menú del último comando de la primera sesión (copiar, enviar la salida al agente).
    [switch]$BlockMenu,
    # Pliega el primer comando con salida (bloques plegables).
    [switch]$Fold,
    # Con -Fold: deja la animación de plegado quieta en ese punto (0 a 1) para capturarla.
    [string]$FoldFreeze = '',
    # Teclas para el menú que esté abierto (-TabMenu, -ShellMenu, -BlockMenu, -FileMenu), por el
    # mismo camino que el teclado: p. ej. 'down,down,right' o 'cop'. Nunca teclado del sistema.
    [string]$MenuKeys = '',
    # Cuándo (ms desde el inicio) se mandan las teclas de -MenuKeys.
    [int]$MenuKeysMs = 0,
    # El mouse "sobre" el último comando de la primera sesión: su barra de acciones (copiar,
    # volver a ejecutar, plegar, enviar al agente). No mueve el mouse del sistema.
    [switch]$BlockHover,
    # Avisos flotantes de ejemplo arriba a la derecha (agente que terminó, comando largo que falló y
    # "Salida copiada"), fijos para poder capturarlos. Datos SINTÉTICOS; nunca notificaciones de Windows.
    [switch]$Toast,
    # Fase 3 (CLI): los avisos de `kuntur-hook notify` quedan fijos para capturarlos. Los pedidos los
    # hace la CLI real desde -Commands (`& $env:KUNTUR_CLI badge …`), con textos SINTÉTICOS.
    [switch]$Cli,
    # Bienvenida de una sesión nueva en la primera sesión (sin -Commands: un comando la cerraría), con
    # carpetas recientes SINTÉTICAS en memoria (nunca las reales). -WelcomeFolders las cambia (rutas
    # absolutas o relativas a la raíz del repo; la primera es la más reciente).
    [switch]$Welcome,
    # Ctrl+Tab por uso reciente (Fase 1): con 3 o más sesiones, las activa en otro orden que el de las
    # pestañas, marca la tercera como "esperando" (SINTÉTICO) y deja la ventanita abierta.
    [switch]$CtrlTab,
    # Avisar antes de cerrar (Fase 1): 'tab' pregunta por la pestaña activa y 'window' por la ventana
    # (a los 6 s; con -Commands 'Start-Sleep 60' la primera sesión tiene un programa en marcha y la
    # tercera figura con un agente esperando, SINTÉTICO). Nunca cierra nada solo.
    [ValidateSet('', 'tab', 'window')][string]$CloseConfirm = '',
    [string[]]$WelcomeFolders = @('C:\Windows', '.', 'crates\kuntur-app', 'docs'),
    # Carpetas favoritas SINTÉTICAS de la bienvenida (las reales nunca se muestran ni se guardan).
    [string[]]$WelcomeFavorites = @('crates\kuntur-preview'),
    # Mejora 7: ofertas SINTÉTICAS de "Reanudar" (Claude Code con chat de hace 2 h en la sesión 1,
    # Codex de ayer en la 2) en la bienvenida de cada sesión. Nunca lee ni guarda agentes reales.
    [switch]$Resume,
    # Mejora 6: con -AgentEvents (eventos "prompt" con texto), la vista previa del último prompt de
    # la primera sesión como si el mouse estuviera sobre su marca en la barra de desplazamiento.
    [switch]$PromptHover,
    # 0.6.0: tarjeta de uso de Claude Code abierta junto a su ícono (uso de hoy sintético).
    [switch]$UsageCard,
    # Estado de git (Fase 1, mejora 1): crea en %TEMP%\kuntur-smoke-git repositorios SINTÉTICOS
    # (tienda-web: rama feat/pagos con 2 commits por subir, 1 por bajar y cambios sin confirmar;
    # api-pagos: main con cambios y sin rama remota; blog: main limpia; notas: no es repositorio). Son las carpetas de la barra
    # lateral (con -Panel), las de la bienvenida (con -Welcome) y, sin -Welcome, cada sesión entra a una.
    [switch]$GitStatus,
    # Fase 2: plantillas de sesión SINTÉTICAS en memoria (nunca se guardan): 'menu' abre el menú "+"
    # (shells y plantillas), 'settings' Configuración → Plantillas.
    [ValidateSet('', 'menu', 'settings')][string]$Templates = '',
    # Fase 2: bandeja de atención abierta a los 3 s, con actividad SINTÉTICA en las 5 primeras sesiones
    # (una pide permiso, una sin leer, una trabajando, una "En revisión" y una "Hecho"). Usar -Sessions 5.
    [switch]$Inbox,
    # Fase 3: modo aislado. A los 3 s abre una sesión aislada en una carpeta SINTÉTICA
    # (%TEMP%\kuntur-smoke-aislado\tienda-web) que prueba escribir dentro y fuera; al terminar se
    # quita la marca de la carpeta. Usar con -WaitSec 12 (la primera vez marca la carpeta).
    [switch]$Sandbox,
    # Fase 2: paleta con el panel de acciones (Ctrl+K) abierto sobre la fila n (0 = la primera), después
    # de los comandos; con -PaletteQuery, sobre lo filtrado. Carpetas SINTÉTICAS en memoria.
    [string]$PaletteActions = '',
    # Fase 2 (mejoras 9-11): repos SINTÉTICOS en %TEMP% (un repo, su worktree kuntur/claude-1 y tres
    # repos en ramas con PR) y estados de PR INVENTADOS (nunca se consulta GitHub). Las sesiones
    # entran a: worktree, feat/pagos, fix/login, docs/guia y el repo principal.
    [switch]$Worktree,
    # Con -Worktree: abre "Ver cambios contra main" con dos comentarios sintéticos (y la caja abierta).
    [switch]$WtDiff,
    # Con -Worktree: abre el diálogo de esa acción (archive, merge o squash).
    [ValidateSet('', 'archive', 'merge', 'squash')][string]$WtConfirm = '',
    # Fase 3: compatibilidad tmux para los agent teams encendida en memoria (sin guardar): las
    # terminales reciben TMUX, TMUX_PANE y `tmux` (kuntur-tmux) en el PATH. Con -Commands que llamen a
    # `tmux split-window` se ven los compañeros SINTÉTICOS bajo su líder (nunca se abre un agente).
    [switch]$AgentTeam,
    # Fase 3: control desde el celular encendido en 127.0.0.1 (nunca en la red: sin firewall), con
    # puerto libre. -MobilePage además abre la página con Edge sin cabeza (perfil temporal) y la
    # captura en ese archivo. Usar -AgentEvents scripts\smoke-movil.jsonl para tener datos SINTÉTICOS.
    [switch]$Mobile,
    [string]$MobilePage = '',
    # Historial SINTÉTICO del autocompletado (en memoria; nunca se lee ni escribe el historial real).
    [string[]]$History = @(),
    # Editor de prompt (Fase 2, Ctrl+Shift+G): a los 5 s se abre en la primera sesión con este texto (en ASCII:
    # Windows PowerShell lee este archivo sin BOM como ANSI)
    # SINTÉTICO (`\n` = salto de línea); si termina en `@algo`, con el menú de archivos de la carpeta
    # de la sesión (usar -Commands "cd <carpeta del repo>").
    [switch]$PromptEditor,
    [string]$PromptEditorText = 'Revisa la cola de prompts y agrega pruebas.\nUsa solo datos de prueba;\nmira tambien @cr',
    # Cola de prompts (Fase 2): a los 5 s encola estos prompts SINTÉTICOS (`|` los separa) en la
    # primera sesión. Con -AgentEvents scripts\smoke-agentes.jsonl su agente sigue trabajando y la cola
    # espera (chip sobre la terminal y marca en la barra lateral). Nunca escribe en un agente real.
    [switch]$PromptQueue,
    [string]$PromptQueueText = 'Ahora corre las pruebas y resume los fallos|Luego actualiza el CHANGELOG',
    # Panel "Archivos" (F7). 'remote' (con -Connections remote) muestra un árbol remoto SINTÉTICO en
    # memoria y una cola de transferencias sintética; nunca un servidor real. 'local' = el árbol local.
    [ValidateSet('', 'local', 'remote')][string]$Files = '',
    # Con -Files: abre el menú contextual sobre la primera carpeta del árbol (ajustes v0.2).
    [switch]$FileMenu,
    # Con -Files local: abre el vistazo rápido (Espacio) sobre el archivo con ese nombre ('1': el
    # primero del árbol), después de leer la carpeta. Si no está, no abre nada: usar -Commands para
    # entrar antes a una carpeta de prueba del repo (el árbol sigue a la sesión).
    [string]$QuickLook = '',
    # Gestor de MCP (F10) con servidores SINTÉTICOS (el servidor falso kuntur-mcp-falso, uno que no
    # existe y uno http a un puerto cerrado) y secretos en memoria: 'list' abre el panel, 'probar'
    # además prueba todos (el falso deja una captura que se abre en la vista previa) y 'linea' pega
    # SIN Enter la línea que se usaría para abrir Claude Code con el MCP de la sesión (nunca lo ejecuta).
    [ValidateSet('', 'list', 'probar', 'linea')][string]$Mcp = '',
    # Panel "Configuración" (ajustes v0.2) abierto; 'es' / 'en' además fijan el idioma (sin guardar).
    [ValidateSet('', 'open', 'es', 'en')][string]$Settings = '',
    # Con -Settings: sección elegida en la barra lateral (por el comienzo de su nombre en español:
    # 'apariencia', 'terminal', 'notificaciones', 'idioma', 'actualizaciones').
    [string]$SettingsSection = '',
    # Con -Settings: texto escrito en el buscador de la barra lateral.
    [string]$SettingsQuery = '',
    # Captura lo que se ve en la pantalla (con Mica y el borde de DWM) en vez de PrintWindow, que
    # no incluye el fondo del sistema. La ventana de prueba pasa a "siempre visible" para que nada la
    # tape (se cierra enseguida).
    [switch]$Screen,
    # Fondo de la ventana para la prueba (sin tocar la configuración del usuario).
    [ValidateSet('', 'mica', 'mica_alt', 'vidrio', 'ninguno')][string]$Effect = '',
    # 0.9.0: transparencia del vidrio (0-100), estilo de pestaña, pareja de letra (0-3) y uso arriba.
    [string]$Glass = '',
    [ValidateSet('', 'halo', 'capsula', 'unida', 'color_agente')][string]$Tabs = '',
    [string]$Fonts = '',
    [switch]$UsageTop,
    # 0.9.0: abre la página 'Agentes trabajando' (usar con -AgentEvents).
    # Tarjeta de memoria por sesión abierta (0.10.0).
    [switch]$Memory,
    # Pasos de un agente en el repositorio inventado de -GitStatus (0.10.0), y los cambios del primero.
    [switch]$Steps,
    [switch]$StepDiff,
    # Comparar agentes: 'form' (el cuadro) o 'run' (entera, con un agente inventado); usar con -GitStatus.
    [ValidateSet('', 'form', 'run')]
    [string]$Compare = '',
    [switch]$CompareKeep,
    [switch]$CompareTerminals,
    # Búsqueda en los chats (0.10.0) abierta con este texto, sobre un historial inventado.
    [string]$Chats = '',
    [switch]$Working,
    # 0.9.0: sesiones divididas, p. ej. 'h50(0,v50(1,2))' (usar con -Sessions).
    [string]$Split = '',
    # 0.9.0: arrastra de un punto a otro dentro de la ventana con eventos internos a los 5 s
    # ('x1,y1,x2,y2' o 'x1,y1,x2,y2,soltar'; en px de la ventana). No mueve el mouse del sistema.
    [string]$Drag = '',
    # Compila y prueba la variante de desarrollo: mucho más rápida de compilar; no sirve para medir.
    [switch]$Dev,
    # Tema automático (Ronda 2) con el modo de Windows FINGIDO ('light' / 'dark'): nunca se lee ni
    # se cambia el de Windows del usuario.
    [ValidateSet('', 'light', 'dark')][string]$AutoTheme = '',
    # Color de acento de Windows FINGIDO ('#rrggbb'), aplicado como "Color de acento de Windows".
    [string]$Accent = '',
    # IA local (ajustes v0.2.1) con proveedores y modelos SINTÉTICOS: 'list' la sección del panel,
    # 'menu' además el menú del primer modelo. Nunca lee los modelos reales del usuario.
    [ValidateSet('', 'list', 'menu')][string]$LocalAi = '',
    # Imágenes como Warp (ajustes v0.2): genera una imagen SINTÉTICA (target\smoke-imagen-sintetica.png,
    # nunca una captura real) y la app la entrega en la primera terminal a los 5 s como si se eligiera
    # con "Imagen…" (sin agente: se guarda y se pega su ruta, sin Enter). No toca el portapapeles.
    [switch]$PasteImage,
    # Pantalla donde se abre la ventana, contando de izquierda a derecha desde 0. Por defecto, la de
    # más a la derecha que NO sea la principal (en la PC del usuario: el monitor secundario), para no
    # interrumpir lo que pasa en la principal. La ventana se abre sin tomar el foco.
    [int]$Display = -1,
    # Permite usar la pantalla principal (solo si se pide explícitamente).
    [switch]$AllowPrimary,
    # Medición (F11): tiempo hasta la primera ventana (sondeo cada 10 ms), memoria privada, CPU en
    # reposo durante -IdleSec segundos después de la captura y RAM de los procesos hijos (shells).
    [switch]$Measure,
    [int]$IdleSec = 10,
    # Fase 3: alto de la ventana en px (prueba de ventanas bajas: paneles que se desplazan por dentro).
    [int]$Height = 0,
    # Fase 3: modo bandeja ('on') o, además, ocultar la ventana a los 5 s como el × ('hide'; con
    # -Measure mide la RAM y la CPU con la ventana oculta). El ícono aparece en el área de notificación.
    [ValidateSet('', 'on', 'hide')][string]$Tray = '',
    # Fase 3: notas SINTÉTICAS por sesión, separadas por '|' ('\n' = otra línea); '|edit' al final abre
    # la caja de la segunda sesión.
    [string]$Notes = '',
    # Fase 3: colores por carpeta con carpetas SINTÉTICAS ('on'), y el selector abierto ('pick').
    [ValidateSet('', 'on', 'pick')][string]$Colors = '',
    # Fase 3: densidad de la prueba.
    [ValidateSet('', 'compacta')][string]$Density = '',
    # Fase 3: hoja de atajos (Ctrl+Shift+H) abierta con ese texto en el buscador (' ' = sin texto).
    [string]$Shortcuts = ''
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')
Push-Location $root
try { cargo build -p kuntur-app -p kuntur-hook -p kuntur-mcp -p kuntur-tmux $(if (-not $Dev) { '--release' }) -q } finally { Pop-Location }
# Carpeta donde compila Cargo: respeta CARGO_TARGET_DIR (si no, el exe viejo de target\release
# del repo pasaría por el nuevo).
$release = Join-Path (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory $(if ($Dev) { 'debug' } else { 'release' })
$exe = Join-Path $release 'kuntur.exe'

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class KunturSmoke {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  // La ventana visible más grande del proceso: MainWindowHandle a veces es una ventana auxiliar
  // pequeña (y la captura sale vacía).
  public static IntPtr Largest(uint pid, IntPtr fallback) {
    IntPtr best = fallback; long area = 0;
    EnumWindows((h, l) => {
      uint owner; GetWindowThreadProcessId(h, out owner);
      RECT r;
      if (owner == pid && IsWindowVisible(h) && GetWindowRect(h, out r)) {
        long a = (long)(r.R - r.L) * (r.B - r.T);
        if (a > area) { area = a; best = h; }
      }
      return true;
    }, IntPtr.Zero);
    return best;
  }
}
"@
[KunturSmoke]::SetProcessDPIAware() | Out-Null

# Pantalla de la prueba: nunca la principal salvo -AllowPrimary (ahí el usuario puede estar jugando).
Add-Type -AssemblyName System.Windows.Forms
$screens = @([System.Windows.Forms.Screen]::AllScreens | Sort-Object { $_.Bounds.X })
if ($Display -lt 0) {
    $Display = -1
    for ($i = $screens.Count - 1; $i -ge 0; $i--) { if (-not $screens[$i].Primary) { $Display = $i; break } }
    if ($Display -lt 0) { throw 'No hay otra pantalla además de la principal: usa -AllowPrimary si de verdad quieres abrirla ahí.' }
}
if ($Display -ge $screens.Count) { throw "No existe la pantalla $Display (hay $($screens.Count))." }
if ($screens[$Display].Primary -and -not $AllowPrimary) { throw "La pantalla $Display es la principal: usa -AllowPrimary para abrir la ventana ahí." }

# Lanzar Kuntur como desde el menú Inicio: sin variables heredadas de la herramienta que corre la prueba.
# - NO_COLOR hace que PowerShell quite los colores.
# - CLAUDECODE / CLAUDE_* (si la prueba corre dentro de Claude Code) impiden abrir `claude` dentro de Kuntur.
$saved = @{}
Get-ChildItem Env: | Where-Object { $_.Name -eq 'NO_COLOR' -or $_.Name -like 'CLAUDE*' } | ForEach-Object {
    $saved[$_.Name] = $_.Value
    Remove-Item "Env:$($_.Name)"
}
$smokeEnv = @{
    KUNTUR_CONFIG        = (Join-Path $root 'target\smoke-config.toml')
    KUNTUR_SMOKE_INPUT   = ($Commands -join '\n')
    KUNTUR_SMOKE_DISPLAY = "$Display"
}
if ($Sessions -gt 0) { $smokeEnv.KUNTUR_SMOKE_SESSIONS = "$Sessions" }
if ($Theme) { $smokeEnv.KUNTUR_SMOKE_THEME = $Theme }
if (($Palette -or $PaletteQuery -or $PaletteRename) -and -not $PaletteActions) { $smokeEnv.KUNTUR_SMOKE_PALETTE = $(if ($PaletteRename) { 'rename' } else { '1' }) }
if ($PaletteQuery) { $smokeEnv.KUNTUR_SMOKE_PALETTE_QUERY = $PaletteQuery }
if ($Overview -or $OverviewQuery) { $smokeEnv.KUNTUR_SMOKE_OVERVIEW = '1' }
if ($OverviewQuery) { $smokeEnv.KUNTUR_SMOKE_OVERVIEW_QUERY = $OverviewQuery }
if ($TabMenu) { $smokeEnv.KUNTUR_SMOKE_TAB_MENU = '1' }
if ($ShellMenu) { $smokeEnv.KUNTUR_SMOKE_SHELL_MENU = '1' }
if ($Panel) { $smokeEnv.KUNTUR_SMOKE_PANEL = $Panel }
if ($Collapsed) { $smokeEnv.KUNTUR_SMOKE_COLLAPSED = $Collapsed }
if ($Usage) { $smokeEnv.KUNTUR_SMOKE_USAGE = $Usage }
if ($Database) { $smokeEnv.KUNTUR_SMOKE_DATABASE = $(if ($Database -eq 'form') { $Database } else { (Resolve-Path $Database).Path }) }
if ($Audit -or $AuditQuery) { $smokeEnv.KUNTUR_SMOKE_AUDIT = $(if ($AuditQuery) { $AuditQuery } else { ' ' }) }
if ($Secrets) { $smokeEnv.KUNTUR_SMOKE_SECRETS = '1' }
if ($Badges) { $smokeEnv.KUNTUR_SMOKE_BADGES = '1' }
if ($Launch) { $smokeEnv.KUNTUR_SMOKE_LAUNCH = $Launch }
if ($Config) { $smokeEnv.KUNTUR_CONFIG = (Resolve-Path $Config).Path }
if ($Dock) { $smokeEnv.KUNTUR_SMOKE_DOCK = $Dock }
if ($Glass) { $smokeEnv.KUNTUR_SMOKE_GLASS = $Glass }
if ($Tabs) { $smokeEnv.KUNTUR_SMOKE_TABS = $Tabs }
if ($Fonts) { $smokeEnv.KUNTUR_SMOKE_FONTS = $Fonts }
if ($Drag) { $smokeEnv.KUNTUR_SMOKE_DRAG = $Drag }
if ($Split) { $smokeEnv.KUNTUR_SMOKE_SPLIT = $Split }
if ($Working) { $smokeEnv.KUNTUR_SMOKE_WORKING = '1' }
if ($Steps) {
    $stepsRoot = Join-Path $env:TEMP 'kuntur-smoke-pasos'
    if (Test-Path $stepsRoot) { Remove-Item $stepsRoot -Recurse -Force }
    $smokeEnv.KUNTUR_SMOKE_STEPS = $stepsRoot
}
if ($StepDiff) { $smokeEnv.KUNTUR_SMOKE_STEP_DIFF = '1' }
if ($Compare) {
    $smokeEnv.KUNTUR_SMOKE_COMPARE = $Compare
    $smokeEnv.KUNTUR_SMOKE_STEPS = Join-Path $env:TEMP 'kuntur-smoke-pasos'
    # En lugar de los agentes, un programa que escribe un archivo y termina.
    $fakeAgent = Join-Path $env:TEMP 'kuntur-smoke-agente.cmd'
    [System.IO.File]::WriteAllText($fakeAgent, "@echo off`r`necho Trabajando en la tarea`r`nmkdir src 2>nul`r`n(echo const neto = 1;& echo module.exports = neto;)> src\%RANDOM%.js`r`necho Listo`r`n")
    $smokeEnv.KUNTUR_SMOKE_COMPARE_AGENT = $fakeAgent
}
if ($CompareTerminals) { $smokeEnv.KUNTUR_SMOKE_COMPARE_TERMINALS = '1' }
if ($CompareKeep) { $smokeEnv.KUNTUR_SMOKE_COMPARE_KEEP = '1' }
if ($Memory) { $smokeEnv.KUNTUR_SMOKE_MEMORY = '1' }
if ($Chats) {
    # Historial INVENTADO en una carpeta temporal: nunca el del usuario.
    $chatsHome = Join-Path ([IO.Path]::GetTempPath()) 'kuntur-smoke-chats'
    $claudeDir = Join-Path $chatsHome '.claude\projects\C--demo'
    $codexDir = Join-Path $chatsHome '.codex\sessions\2027'
    New-Item -ItemType Directory -Force $claudeDir, $codexDir | Out-Null
    $fake = @(
        @{ file = "$claudeDir\a1.jsonl"; title = 'Corregir el total con descuento'; cwd = 'C:\demo\api-pagos'; text = 'El total sale mal cuando hay un descuento mayor que el subtotal: corrige el cálculo y agrega pruebas.'; hours = 2 },
        @{ file = "$codexDir\b2.jsonl"; title = ''; cwd = 'C:\demo\tienda-web'; text = 'Cupones del carrito: hay que aplicar el descuento antes del envío, no después'; hours = 74 },
        @{ file = "$claudeDir\c3.jsonl"; title = 'Reporte mensual en PDF'; cwd = 'C:\demo\informes'; text = 'Agrega una columna con el descuento de cada venta y otra con el total neto.'; hours = 200 }
    )
    foreach ($f in $fake) {
        $lines = if ($f.title) {
            @{ type = 'user'; message = [ordered]@{ role = 'user'; content = $f.text }; cwd = $f.cwd } | ConvertTo-Json -Compress -Depth 5
            @{ type = 'ai-title'; aiTitle = $f.title; sessionId = 'x' } | ConvertTo-Json -Compress
        } else {
            @{ type = 'session_meta'; payload = @{ id = 'b2'; cwd = $f.cwd } } | ConvertTo-Json -Compress
            @{ type = 'response_item'; payload = @{ type = 'message'; role = 'user'; content = @(@{ type = 'input_text'; text = $f.text }) } } | ConvertTo-Json -Compress -Depth 6
        }
        [IO.File]::WriteAllLines($f.file, [string[]]$lines)
        (Get-Item $f.file).LastWriteTime = (Get-Date).AddHours(-$f.hours)
    }
    $smokeEnv.KUNTUR_SMOKE_CHATS = $Chats
    $smokeEnv.KUNTUR_SMOKE_CHATS_HOME = $chatsHome
}
if ($UsageTop) { $smokeEnv.KUNTUR_SMOKE_USAGE_TOP = '1' }
if ($AgentEvents) { $smokeEnv.KUNTUR_SMOKE_AGENT_EVENTS = (Resolve-Path $AgentEvents).Path }
if ($Background) { $smokeEnv.KUNTUR_SMOKE_BACKGROUND = (Resolve-Path $Background).Path }
if ($SendSuggestion -gt 0) { $smokeEnv.KUNTUR_SMOKE_SEND_SUGGESTION = "$SendSuggestion" }
if ($HooksInstall) {
    $claudeSettings = Join-Path $root 'target\smoke-claude-settings.json'
    if (-not (Test-Path $claudeSettings)) {
        Set-Content -Path $claudeSettings -Encoding utf8 -Value '{ "model": "opus", "hooks": { "PreToolUse": [ { "matcher": "Bash", "hooks": [ { "type": "command", "command": "mi-script.sh" } ] } ] } }'
    }
    $smokeEnv.KUNTUR_SMOKE_HOOKS_INSTALL = '1'
    $smokeEnv.KUNTUR_CLAUDE_SETTINGS = $claudeSettings
}
if ($Dock -and $DockCommands.Count -gt 0) { $smokeEnv.KUNTUR_SMOKE_DOCK_INPUT = ($DockCommands -join '\n') }
if ($Connections) { $smokeEnv.KUNTUR_SMOKE_CONNECTIONS = $Connections }
if ($Settings) { $smokeEnv.KUNTUR_SMOKE_SETTINGS = $Settings }
if ($SettingsSection) { $smokeEnv.KUNTUR_SMOKE_SETTINGS_SECTION = $SettingsSection }
if ($SettingsQuery) { $smokeEnv.KUNTUR_SMOKE_SETTINGS_QUERY = $SettingsQuery }
if ($Effect) { $smokeEnv.KUNTUR_SMOKE_EFFECT = $Effect }
if ($AutoTheme) { $smokeEnv.KUNTUR_SMOKE_AUTO_THEME = '1'; $smokeEnv.KUNTUR_SMOKE_SYSTEM_MODE = $AutoTheme }
if ($Accent) { $smokeEnv.KUNTUR_SMOKE_WINDOWS_ACCENT = '1'; $smokeEnv.KUNTUR_SMOKE_ACCENT = $Accent }
if ($LocalAi) { $smokeEnv.KUNTUR_SMOKE_LOCAL_AI = $LocalAi }
if ($PasteImage) {
    # Degradado con un rectángulo y un texto: claramente sintético.
    $synthetic = Join-Path $root 'target\smoke-imagen-sintetica.png'
    $bmp = New-Object System.Drawing.Bitmap 640, 360
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush (New-Object System.Drawing.Point 0, 0), (New-Object System.Drawing.Point 640, 360), ([System.Drawing.Color]::FromArgb(31, 79, 194)), ([System.Drawing.Color]::FromArgb(94, 234, 253))
    $g.FillRectangle($brush, 0, 0, 640, 360)
    $g.FillRectangle([System.Drawing.Brushes]::White, 60, 60, 220, 120)
    $font = New-Object System.Drawing.Font 'Segoe UI', 28
    $g.DrawString('Kuntur · imagen de prueba', $font, [System.Drawing.Brushes]::White, 60, 240)
    $g.Dispose()
    $bmp.Save($synthetic, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    $smokeEnv.KUNTUR_SMOKE_PASTE_IMAGE = $synthetic
}
$editFile = $null
if (($PreviewEdit -or $PreviewEditor) -and $Preview -and -not [System.IO.Path]::IsPathRooted($Preview)) {
    # Copia de trabajo fuera del repo (target\ no se sube), para poder modificarla. Una ruta absoluta
    # se edita tal cual: debe ser ya una copia desechable (p. ej. una carpeta de demostración).
    $dir = Join-Path $root 'target\smoke-preview'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $editFile = Join-Path $dir (Split-Path $Preview -Leaf)
    Copy-Item (Join-Path $root $Preview) $editFile -Force
    $Preview = $editFile
}
if ($Preview) {
    $smokeEnv.KUNTUR_SMOKE_PREVIEW = (($Preview -split ';') | Where-Object { $_ } | ForEach-Object {
            if ([System.IO.Path]::IsPathRooted($_)) { $_ } else { Join-Path $root $_ }
        }) -join ';'
}
if ($PreviewDiff) { $smokeEnv.KUNTUR_SMOKE_PREVIEW_DIFF = '1' }
if ($PreviewEditor) { $smokeEnv.KUNTUR_SMOKE_PREVIEW_EDITOR = '1' }
if ($EditorRestore) { $smokeEnv.KUNTUR_SMOKE_RESTORE = '1' }
if ($Links) { $smokeEnv.KUNTUR_SMOKE_LINKS = '1' }
if ($Type) { $smokeEnv.KUNTUR_SMOKE_TYPE = $Type }
if ($Search) { $smokeEnv.KUNTUR_SMOKE_SEARCH = $Search }
if ($BlockMenu) { $smokeEnv.KUNTUR_SMOKE_BLOCK_MENU = '1' }
if ($Fold) { $smokeEnv.KUNTUR_SMOKE_FOLD = '1' }
if ($FoldFreeze) { $smokeEnv.KUNTUR_SMOKE_FOLD_FREEZE = $FoldFreeze }
if ($MenuKeys) { $smokeEnv.KUNTUR_SMOKE_MENU_KEYS = $MenuKeys }
if ($MenuKeysMs -gt 0) { $smokeEnv.KUNTUR_SMOKE_MENU_KEYS_MS = "$MenuKeysMs" }
if ($BlockHover) { $smokeEnv.KUNTUR_SMOKE_BLOCK_HOVER = '1' }
if ($Toast) { $smokeEnv.KUNTUR_SMOKE_TOAST = '1' }
if ($Cli) { $smokeEnv.KUNTUR_SMOKE_CLI = '1' }
if ($PromptEditor) { $smokeEnv.KUNTUR_SMOKE_PROMPT_EDITOR = $PromptEditorText }
if ($PromptQueue) { $smokeEnv.KUNTUR_SMOKE_PROMPT_QUEUE = $PromptQueueText }
if ($GitStatus) {
    $gitRoot = Join-Path $env:TEMP 'kuntur-smoke-git'
    if (Test-Path $gitRoot) { Remove-Item $gitRoot -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $gitRoot | Out-Null
    # git sin la configuración del usuario; su salida (y stderr) no interesa.
    function Invoke-SmokeGit([string]$Dir, [string[]]$GitArgs) {
        $prev = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        & git -C $Dir -c user.name=Kuntur -c user.email=prueba@kuntur.test -c init.defaultBranch=main -c core.autocrlf=false @GitArgs 2>&1 | Out-Null
        $ErrorActionPreference = $prev
        if ($LASTEXITCODE -ne 0) { throw "git $($GitArgs -join ' ') fallo en $Dir" }
    }
    function Set-SmokeLines([string]$File, [int]$Count, [string]$Word) {
        [System.IO.File]::WriteAllText($File, ((1..$Count | ForEach-Object { "$Word $_" }) -join "`n") + "`n")
    }
    $origin = Join-Path $gitRoot 'origen.git'
    $shop = Join-Path $gitRoot 'tienda-web'
    $other = Join-Path $gitRoot 'otra-copia'
    Invoke-SmokeGit $gitRoot @('init', '-q', '--bare', $origin)
    Invoke-SmokeGit $gitRoot @('clone', '-q', $origin, $shop)
    Invoke-SmokeGit $shop @('checkout', '-q', '-b', 'feat/pagos')
    Set-SmokeLines (Join-Path $shop 'pagos.js') 20 'linea'
    Invoke-SmokeGit $shop @('add', '.'); Invoke-SmokeGit $shop @('commit', '-q', '-m', 'pagos')
    Invoke-SmokeGit $shop @('push', '-q', '-u', 'origin', 'feat/pagos')
    # Otra copia sube un commit: tienda-web queda 1 por bajar.
    Invoke-SmokeGit $gitRoot @('clone', '-q', '-b', 'feat/pagos', $origin, $other)
    Set-SmokeLines (Join-Path $other 'LEEME.md') 3 'nota'
    Invoke-SmokeGit $other @('add', '.'); Invoke-SmokeGit $other @('commit', '-q', '-m', 'leeme')
    Invoke-SmokeGit $other @('push', '-q')
    Invoke-SmokeGit $shop @('fetch', '-q')
    # Dos commits sin subir y cambios sin confirmar (+12 -3).
    foreach ($n in 1, 2) {
        Set-SmokeLines (Join-Path $shop "modulo$n.js") 5 'codigo'
        Invoke-SmokeGit $shop @('add', '.'); Invoke-SmokeGit $shop @('commit', '-q', '-m', "modulo $n")
    }
    $text = (1..17 | ForEach-Object { "linea $_" }) + (1..9 | ForEach-Object { "nueva $_" })
    [System.IO.File]::WriteAllText((Join-Path $shop 'pagos.js'), ($text -join "`n") + "`n")
    Set-SmokeLines (Join-Path $shop 'carrito.js') 3 'nuevo'
    # Para los botones del proyecto (0.10.0).
    [System.IO.File]::WriteAllText((Join-Path $shop 'package.json'), '{"scripts":{"dev":"node -v","build":"node -v","test":"node -v","lint":"node -v"}}')
    if ($Compare) {
        [System.IO.File]::WriteAllText((Join-Path $shop 'pnpm-lock.yaml'), '')
        [System.IO.File]::WriteAllText((Join-Path $shop 'pruebas.js'), "console.log('Tests  12 passed (12)')")
        [System.IO.File]::WriteAllText((Join-Path $shop 'package.json'), '{"scripts":{"dev":"node -v","test":"node pruebas.js"}}')
        $scripted = @('package.json', 'pnpm-lock.yaml', 'pruebas.js')
        Invoke-SmokeGit $shop (@('add') + $scripted)
        Invoke-SmokeGit $shop (@('commit', '-q', '-m', 'scripts', '--') + $scripted)
    }
    Invoke-SmokeGit $shop @('add', 'carrito.js')
    $api = Join-Path $gitRoot 'api-pagos'
    Invoke-SmokeGit $gitRoot @('init', '-q', $api)
    Set-SmokeLines (Join-Path $api 'servidor.rs') 10 'fn'
    Invoke-SmokeGit $api @('add', '.'); Invoke-SmokeGit $api @('commit', '-q', '-m', 'inicio')
    Set-SmokeLines (Join-Path $api 'servidor.rs') 14 'fn'
    $blog = Join-Path $gitRoot 'blog'
    Invoke-SmokeGit $gitRoot @('init', '-q', $blog)
    Set-SmokeLines (Join-Path $blog 'index.md') 4 'entrada'
    Invoke-SmokeGit $blog @('add', '.'); Invoke-SmokeGit $blog @('commit', '-q', '-m', 'inicio')
    $plain = Join-Path $gitRoot 'notas'
    New-Item -ItemType Directory -Force -Path $plain | Out-Null
    $smokeEnv.KUNTUR_SMOKE_GIT = (@($shop, $api, $blog, $plain) -join ';')
    if ($Welcome) {
        $WelcomeFavorites = @($shop)
        $WelcomeFolders = @($api, $blog, $plain)
    }
}
if ($Worktree) {
    $wtRoot = Join-Path $env:TEMP 'kuntur-smoke-wt'
    if (Test-Path $wtRoot) {
        # El worktree se registra en el repo: se borra todo junto.
        Remove-Item $wtRoot -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $wtRoot | Out-Null
    function Invoke-WtGit([string]$Dir, [string[]]$GitArgs) {
        $prev = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        & git -C $Dir -c user.name=Kuntur -c user.email=prueba@kuntur.test -c init.defaultBranch=main -c core.autocrlf=false -c commit.gpgsign=false @GitArgs 2>&1 | Out-Null
        $ErrorActionPreference = $prev
        if ($LASTEXITCODE -ne 0) { throw "git $($GitArgs -join ' ') fallo en $Dir" }
    }
    function Set-WtFile([string]$File, [string[]]$Lines) {
        [System.IO.File]::WriteAllText($File, ($Lines -join "`n") + "`n")
    }
    $shopMain = Join-Path $wtRoot 'tienda'
    Invoke-WtGit $wtRoot @('init', '-q', $shopMain)
    New-Item -ItemType Directory -Force -Path (Join-Path $shopMain 'src') | Out-Null
    Set-WtFile (Join-Path $shopMain 'src\carrito.js') @('export function total(items) {', '  let suma = 0;', '  for (const i of items) {', '    suma += i.precio;', '  }', '  return suma;', '}')
    Set-WtFile (Join-Path $shopMain 'LEEME.md') @('# Tienda', '', 'Demo de prueba de Kuntur.')
    Invoke-WtGit $shopMain @('add', '.'); Invoke-WtGit $shopMain @('commit', '-q', '-m', 'inicio')
    $shopWt = Join-Path $wtRoot 'tienda-claude-1'
    Invoke-WtGit $shopMain @('worktree', 'add', '-q', '-b', 'kuntur/claude-1', $shopWt)
    Set-WtFile (Join-Path $shopWt 'src\carrito.js') @('export function total(items, cupon) {', '  let suma = 0;', '  for (const i of items) {', '    suma += i.precio * i.cantidad;', '  }', '  if (cupon) {', '    suma = suma * (1 - cupon.descuento);', '  }', '  return Math.round(suma * 100) / 100;', '}')
    Invoke-WtGit $shopWt @('add', '.'); Invoke-WtGit $shopWt @('commit', '-q', '-m', 'cupones en el carrito')
    Set-WtFile (Join-Path $shopWt 'src\cupon.js') @('export const CUPONES = {', "  VERANO: { descuento: 0.1 },", '};')
    $branchRepos = @()
    foreach ($pair in @(@('pagos', 'feat/pagos'), @('login', 'fix/login'), @('docs', 'docs/guia'))) {
        $dir = Join-Path $wtRoot $pair[0]
        Invoke-WtGit $wtRoot @('init', '-q', $dir)
        Set-WtFile (Join-Path $dir 'LEEME.md') @("# $($pair[0])")
        Invoke-WtGit $dir @('add', '.'); Invoke-WtGit $dir @('commit', '-q', '-m', 'inicio')
        Invoke-WtGit $dir @('checkout', '-q', '-b', $pair[1])
        $branchRepos += $dir
    }
    $smokeEnv.KUNTUR_SMOKE_GIT = (@($shopWt) + $branchRepos + @($shopMain)) -join ';'
    $smokeEnv.KUNTUR_SMOKE_PR = 'kuntur/claude-1=124:pending;feat/pagos=123:failing;fix/login=120:merged;docs/guia=125:ok'
    if ($WtDiff) {
        $smokeEnv.KUNTUR_SMOKE_WT_DIFF = '1'
        $smokeEnv.KUNTUR_SMOKE_DIFF_NOTES = 'Multiplica por la cantidad: falta una prueba para cantidad 0|Redondear en este punto cambia el total: hazlo solo al mostrar el precio'
    }
    if ($WtConfirm) { $smokeEnv.KUNTUR_SMOKE_WT_CONFIRM = $WtConfirm }
}
if ($Welcome) {
    $smokeEnv.KUNTUR_SMOKE_WELCOME = '1'
    $smokeEnv.KUNTUR_SMOKE_RECENT = (($WelcomeFolders | ForEach-Object {
                if ([System.IO.Path]::IsPathRooted($_)) { $_ } else { [System.IO.Path]::GetFullPath((Join-Path $root $_)).TrimEnd([char]92) }
            }) -join ';')
    $smokeEnv.KUNTUR_SMOKE_FAVORITES = (($WelcomeFavorites | ForEach-Object {
                if ([System.IO.Path]::IsPathRooted($_)) { $_ } else { [System.IO.Path]::GetFullPath((Join-Path $root $_)).TrimEnd([char]92) }
            }) -join ';')
}
if ($Resume) { $smokeEnv.KUNTUR_SMOKE_RESUME = 'C:\demo\web' }
if ($PromptHover) {
    # Después de los comandos y de los eventos sintéticos (3 s + sus demoras).
    $smokeEnv.KUNTUR_SMOKE_PROMPT_HOVER = "$(2500 + 600 * $Commands.Count + 9000)"
}
if ($UsageCard) { $smokeEnv.KUNTUR_SMOKE_USAGE_CARD = '1' }
if ($CtrlTab) { $smokeEnv.KUNTUR_SMOKE_CTRL_TAB = '1' }
if ($Templates) { $smokeEnv.KUNTUR_SMOKE_TEMPLATES = $Templates }
if ($Inbox) { $smokeEnv.KUNTUR_SMOKE_INBOX = '1' }
$sandboxDir = $null
if ($Sandbox) {
    $sandboxDir = Join-Path $env:TEMP 'kuntur-smoke-aislado\tienda-web'
    New-Item -ItemType Directory -Force -Path (Join-Path $sandboxDir 'src') | Out-Null
    Set-Content (Join-Path $sandboxDir 'package.json') '{ "name": "tienda-web", "private": true }'
    Set-Content (Join-Path $sandboxDir 'src\index.js') 'console.log("hola")'
    $smokeEnv.KUNTUR_SMOKE_SANDBOX = $sandboxDir
}
if ($PaletteActions) { $smokeEnv.KUNTUR_SMOKE_PALETTE_ACTIONS = $PaletteActions }
if ($AgentTeam) { $smokeEnv.KUNTUR_SMOKE_TMUX = '1' }
$mobileUrlFile = Join-Path $root 'target\smoke-movil-url.txt'
if ($Mobile) {
    if (Test-Path $mobileUrlFile) { Remove-Item $mobileUrlFile -Force }
    $smokeEnv.KUNTUR_SMOKE_MOBILE = '1'
    $smokeEnv.KUNTUR_SMOKE_MOBILE_URL = $mobileUrlFile
}
if ($Height -gt 0) { $smokeEnv.KUNTUR_SMOKE_HEIGHT = "$Height" }
if ($Tray) { $smokeEnv.KUNTUR_SMOKE_TRAY = $Tray }
if ($Notes) { $smokeEnv.KUNTUR_SMOKE_NOTES = $Notes }
if ($Colors) { $smokeEnv.KUNTUR_SMOKE_COLORS = $Colors }
if ($Density) { $smokeEnv.KUNTUR_SMOKE_DENSITY = $Density }
if ($Shortcuts) { $smokeEnv.KUNTUR_SMOKE_SHORTCUTS = $Shortcuts }
if ($CloseConfirm) { $smokeEnv.KUNTUR_SMOKE_CLOSE = $CloseConfirm }
if ($History.Count -gt 0) { $smokeEnv.KUNTUR_SMOKE_HISTORY = ($History -join '\n') }
if ($Files) { $smokeEnv.KUNTUR_SMOKE_FILES = $Files }
if ($FileMenu) {
    $smokeEnv.KUNTUR_SMOKE_FILE_MENU = '1'
    # Después de los comandos de la sesión (2,5 s + 0,6 s por comando) y de leer la carpeta.
    $smokeEnv.KUNTUR_SMOKE_FILE_MENU_MS = "$(2500 + 600 * $Commands.Count + 2000)"
}
if ($QuickLook) {
    $smokeEnv.KUNTUR_SMOKE_QUICKLOOK = $QuickLook
    $smokeEnv.KUNTUR_SMOKE_QUICKLOOK_MS = "$(2500 + 600 * $Commands.Count + 2000)"
}
if ($Mcp) {
    $smokeEnv.KUNTUR_SMOKE_MCP = $Mcp
    $smokeEnv.KUNTUR_SMOKE_MCP_FAKE = (Join-Path $release 'kuntur-mcp-falso.exe')
}
foreach ($k in $smokeEnv.Keys) { Set-Item "Env:$k" $smokeEnv[$k] }
$clock = [System.Diagnostics.Stopwatch]::StartNew()
# La variante de desarrollo es un programa de consola: sin CreateNoWindow se abriría una consola en la
# pantalla principal (y se mediría esa ventana).
$start = New-Object System.Diagnostics.ProcessStartInfo $exe
$start.UseShellExecute = $false
$start.CreateNoWindow = [bool]$Dev
$p = [System.Diagnostics.Process]::Start($start)
foreach ($k in $smokeEnv.Keys) { Remove-Item "Env:$k" }
foreach ($k in $saved.Keys) { Set-Item "Env:$k" $saved[$k] }

$deadline = (Get-Date).AddSeconds(20)
$poll = if ($Measure) { 10 } else { 300 }
while ((Get-Date) -lt $deadline) { Start-Sleep -Milliseconds $poll; $p.Refresh(); if ($p.MainWindowHandle -ne 0) { break } }
$startupMs = $clock.ElapsedMilliseconds
if ($p.MainWindowHandle -eq 0) { Stop-Process -Id $p.Id -Force; throw 'Kuntur no abrió ventana' }
# Comprobar que se abrió en la pantalla pedida y sin quitarle el foco a lo que el usuario usa.
$wr = New-Object KunturSmoke+RECT; [KunturSmoke]::GetWindowRect($p.MainWindowHandle, [ref]$wr) | Out-Null
$cxw = [int](($wr.L + $wr.R) / 2); $cyw = [int](($wr.T + $wr.B) / 2); $sb = $screens[$Display].Bounds
$enPantalla = $cxw -ge $sb.Left -and $cxw -lt $sb.Right -and $cyw -ge $sb.Top -and $cyw -lt $sb.Bottom
"Pantalla $Display ($($sb.Width)x$($sb.Height) en x=$($sb.X)): ventana $(if ($enPantalla) { 'dentro' } else { "FUERA (centro $cxw,$cyw)" }); foco: $(if ([KunturSmoke]::GetForegroundWindow() -eq $p.MainWindowHandle) { 'Kuntur lo TOMÓ' } else { 'no lo tomó' })"
if (-not $enPantalla) { Stop-Process -Id $p.Id -Force; throw 'La ventana no se abrió en la pantalla pedida.' }
# La acoplada se abre después de los comandos de la principal y escribe los suyos; 'reopen' la oculta
# y la vuelve a mostrar (~2 s más).
$dockWait = 0
if ($Dock) { $dockWait = 5 + $DockCommands.Count }
if ($Dock -eq 'reopen') { $dockWait += 3 }
# Los eventos sintéticos salen a los 3 s (más sus demoras).
if ($AgentEvents) { $dockWait += 3 }
if ($AgentTeam) { $dockWait += 4 }
if ($SendSuggestion -gt 0) { $dockWait += 3 }
if ($PromptHover) { $dockWait += 6 }
if ($Links) { $dockWait += 3 }
if ($editFile -and $PreviewEdit) {
    # Cambia la copia como lo haría un agente: una línea modificada y dos nuevas.
    Start-Sleep -Seconds 3
    $text = [System.IO.File]::ReadAllText($editFile)
    $lines = $text -split "`n"
    if ($lines.Count -gt 2) { $lines[2] = $lines[2] + ' (línea cambiada por la prueba)' }
    $text = ($lines -join "`n") + "`n## Agregado por la prueba de humo`n`nEsta sección no estaba al abrir el archivo.`n"
    [System.IO.File]::WriteAllText($editFile, $text, (New-Object System.Text.UTF8Encoding $false))
    $dockWait += 1
}
if ($Type) { $dockWait += 2 }
if ($Search) { $dockWait += 2 }
if ($BlockMenu) { $dockWait += 2 }
if ($BlockHover) { $dockWait += 2 }
# "Probar" + la captura que se abre sola (sondeo cada 2 s).
if ($Mcp -eq 'probar') { $dockWait += 4 }
if ($Mcp -eq 'linea') { $dockWait += 3 }
Start-Sleep -Seconds ($WaitSec + $Commands.Count + $dockWait)
# Windows deja opaco el vidrio de las ventanas sin foco: WM_NCACTIVATE hace que solo esta se dibuje
# como activa, sin quitarle el foco a nadie.
if ($Effect -eq 'vidrio') {
    [KunturSmoke]::SendMessage($p.MainWindowHandle, 0x86, [IntPtr]0, [IntPtr]0) | Out-Null
    [KunturSmoke]::SendMessage($p.MainWindowHandle, 0x86, [IntPtr]1, [IntPtr]0) | Out-Null
    Start-Sleep -Milliseconds 800
}

$r = New-Object KunturSmoke+RECT
$hwnd = [KunturSmoke]::Largest([uint32]$p.Id, $p.MainWindowHandle)
# Si quedó minimizada (pasa a veces sin que nadie la toque), se restaura SIN activarla
# (SW_SHOWNOACTIVATE): no le quita el foco a lo que el usuario esté usando.
if ($Tray -eq 'hide') {
    # Oculta en la bandeja: no se captura (PrintWindow sobre una ventana oculta la deja pidiendo
    # WM_PAINT sin fin y falsea la medida de CPU); queda una imagen vacía.
    $bmp = New-Object System.Drawing.Bitmap 1, 1
    "Ventana oculta en la bandeja: sin captura."
} elseif ([KunturSmoke]::IsIconic($hwnd)) {
    [KunturSmoke]::ShowWindow($hwnd, 4) | Out-Null
    Start-Sleep -Milliseconds 1000
    "Ventana minimizada: restaurada sin foco para la captura."
}
if ($Tray -eq 'hide') {
} elseif ($Screen) {
    # HWND_TOPMOST, sin mover ni cambiar el tamaño ni activar (SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).
    [KunturSmoke]::SetWindowPos($hwnd, [IntPtr](-1), 0, 0, 0, 0, 0x13) | Out-Null
    Start-Sleep -Milliseconds 800
    [KunturSmoke]::GetWindowRect($hwnd, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap ([Math]::Max(1, $r.R - $r.L)), ([Math]::Max(1, $r.B - $r.T))
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size); $g.Dispose()
} else {
    [KunturSmoke]::GetClientRect($hwnd, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap ([Math]::Max(1, $r.R)), ([Math]::Max(1, $r.B))
    $g = [System.Drawing.Graphics]::FromImage($bmp); $hdc = $g.GetHdc()
    [KunturSmoke]::PrintWindow($hwnd, $hdc, 3) | Out-Null
    $g.ReleaseHdc($hdc); $g.Dispose()
}
New-Item -ItemType Directory -Force -Path (Split-Path $Out) | Out-Null
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()

if ($Mobile -and $MobilePage) {
    # La página del celular, con Edge sin cabeza en un perfil temporal (nunca el del usuario).
    # --timeout y no --virtual-time-budget: la espera larga de /api/state nunca deja la red quieta.
    # 484 px: Edge sin cabeza en Windows no deja la ventana más angosta (con menos, recorta la derecha).
    $edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $edge) { 'Edge no está: sin captura de la página móvil.' }
    elseif (-not (Test-Path $mobileUrlFile)) { 'Kuntur no escribió la URL de emparejamiento.' }
    else {
        $url = (Get-Content $mobileUrlFile -Raw).Trim()
        $profileDir = Join-Path $env:TEMP 'kuntur-smoke-edge'
        $pageOut = [System.IO.Path]::GetFullPath($(if ([System.IO.Path]::IsPathRooted($MobilePage)) { $MobilePage } else { Join-Path $root $MobilePage }))
        New-Item -ItemType Directory -Force -Path (Split-Path $pageOut) | Out-Null
        $edgeArgs = @('--headless=new', '--disable-gpu', '--no-first-run', "--user-data-dir=$profileDir", '--hide-scrollbars',
            '--window-size=484,1000', '--force-device-scale-factor=2', '--timeout=5000', "--screenshot=$pageOut", $url)
        $e = Start-Process $edge -ArgumentList $edgeArgs -PassThru -WindowStyle Hidden
        if (-not $e.WaitForExit(30000)) { Stop-Process -Id $e.Id -Force }
        Remove-Item $profileDir -Recurse -Force -ErrorAction SilentlyContinue
        "Página móvil: $pageOut"
    }
}
if ($Measure) {
    # CPU en reposo: tiempo de CPU consumido mientras nadie toca la app (los shells ya terminaron sus comandos).
    $p.Refresh(); $cpu0 = $p.TotalProcessorTime; $wall = [System.Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $IdleSec
    $p.Refresh(); $cpuMs = ($p.TotalProcessorTime - $cpu0).TotalMilliseconds; $wallMs = $wall.ElapsedMilliseconds
    $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)")
    $childMB = [Math]::Round((($children | Measure-Object WorkingSetSize -Sum).Sum) / 1MB)
    "Arranque hasta la primera ventana: $startupMs ms"
    "CPU en reposo ($IdleSec s): $([Math]::Round(100 * $cpuMs / $wallMs, 2)) % de un núcleo ($([Math]::Round($cpuMs)) ms de CPU)"
    "Memoria privada de Kuntur: $([Math]::Round($p.PrivateMemorySize64 / 1MB)) MB"
    "Procesos hijos: $($children.Count) ($((($children | ForEach-Object { $_.Name }) | Sort-Object -Unique) -join ', ')): $childMB MB en total"
}
$p.Refresh(); $ram = [Math]::Round($p.WorkingSet64 / 1MB)
Stop-Process -Id $p.Id -Force
if ($sandboxDir) {
    # La carpeta sintética vuelve a la integridad de siempre y se borra (con su registro).
    Start-Sleep -Milliseconds 500
    & (Join-Path $release 'kuntur-hook.exe') aislar --quitar $sandboxDir
    Remove-Item -Recurse -Force (Split-Path $sandboxDir) -ErrorAction SilentlyContinue
}
"Captura: $Out"
"RAM de Kuntur: $ram MB (máximo $MaxRamMB MB)"
if ($ram -gt $MaxRamMB) { throw "RAM por encima del objetivo: $ram MB" }
'SMOKE OK'
