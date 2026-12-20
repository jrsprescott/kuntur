# Estado del proyecto — nota de traspaso

> Última actualización: 2026-12-20. Léela primero al retomar en otra PC (o pídele a Claude Code que la lea).

## Para retomar (2026-12-20)
- **0.7.2** (rama `fix/0.7.2`): ganchos de Gemini CLI (`install-gemini`) y Antigravity (`install-agy`, con línea de
  estado), traductor en `kuntur-hook/src/source.rs` (enum `Source`), guardarraíl para `run_shell_command` /
  `run_command`; consumo de Kimi y Amp (`others.rs`, códigos 8 y 9 en la base); `TeammateIdle`. Revisado con
  `beautiful-rust:rust-review` (4 correcciones aplicadas). El SFTP se probó de punta a punta con el servidor de
  pruebas (`sftp_editar_en_sitio_como_el_editor`): los servidores reales (172.16.0.30–32) no responden desde la red
  de casa (192.168.18.x); falta probarlo con VPN o en la oficina.
  - Fase C (misma versión): la prueba de libghostty-vt (`docs/plans/fase-c-ghostty-resultados.md`; el código del
    spike quedó en la rama local `fase/c-ghostty`) llevó a **seguir con alacritty** hasta su 1.0; Zig se
    desinstaló. Hechas sobre el motor actual: **17** (`kuntur_term::screen::RawScreen`: copia cruda con el
    candado, 98 → 13,5 µs; medir con `cargo test -p kuntur-term --release -- --ignored medir_captura`),
    **20** (`kuntur_term::restore`, `kuntur-app/src/screen_restore.rs`, ajuste `restaurar_pantalla`, archivos en
    `pantallas/` junto a `config.toml`, se borran al mostrarse; las pruebas de humo no leen ni escriben) y **18**
    (ConPTY 1.25.261109001 en el MSI vía `scripts/msi.ps1`, fijado por SHA-256 y firma de Microsoft; el MSIX de la
    Store todavía no lo lleva).
  - **0.7.3** (rama `feat/0.7.3`): botón "Actualizar a X" en la barra de título (`update_view::render_update_button`;
    búsqueda cada 6 h), y lo de la revisión de seguridad y rendimiento con las skills (`rust-security`,
    `rust-review`, `m10-performance`): URL de descarga solo de GitHub por https, nombre local fijo, sin `"`/`%` en
    la línea de `cmd`, `timeout_per_read`, limpieza de instaladores viejos; pantallas en la carpeta local, con el
    nombre de la sesión y guardadas solo al cerrar de verdad; un bloqueo del emulador por cuadro, búsqueda
    limitada a cada 120 ms al dibujar, enlaces OSC 8 una vez por URI; `sha2` sin duplicar (`notify` 8, el de gpui-component, rompía
    la prueba del vigilante en macOS: se queda en 9).
  - Pendiente: marquesina (redibuja el `Workspace` cada 80 ms mientras se mueve; medir antes de separarla en su
    propia vista), perfil con `codegen-units=1` (compila mucho más lento en 2 núcleos; medir), probar SFTP con VPN.
- **0.7.1** (rama `fix/0.7.1`): correcciones de la revisión con la skill `beautiful-rust:rust-review` (subida
  remota que se perdía al guardar dos veces, reintento tras una subida cortada, borrar las copias remotas,
  error de espera del formateador, deduplicación lineal de Gemini). La subida remota sigue escribiendo en el
  mismo archivo a propósito (permisos, dueño y enlaces), no en temporal + renombrar.
- **0.7.0** (rama `fase/0.7.0`): formatear al guardar (`kuntur_preview::format`), pegar imagen en Markdown,
  editar por SFTP (`preview_view/remote.rs`: baja a `%TEMP%\kuntur\remoto`, sube al guardar, no pisa cambios del
  servidor), vista de tabla CSV/TSV/`.env` (`kuntur_preview::table`, `preview_view/table_view.rs`), consumo de
  Gemini CLI / Qwen Code / Copilot CLI / Factory Droid (`kuntur-usage/src/others.rs`, formatos verificados con
  los lectores de ccusage), `kuntur-hook install-codex` e `install-claude`, eventos `PostCompact`/`TaskCreated`/
  `TaskCompleted`, precios `gpt-6.3-astra`/`gpt-6.2-astra`/`gpt-6.2-sol`, `sysinfo` solo con procesos.
  - Medido (Teros, 3 veces): reposo 1,56–1,87 % de un núcleo, 66 MB. El piso es el vsync de GPUI (redibuja en cada
    cuadro), no de Kuntur.
  - Sandbox: la prueba fallaba por el `whoami` de Git en el PATH y la salida no UTF-8; corregida (la integridad
    baja sí funcionaba).
  - **Pendiente:** ganchos de Gemini CLI y Antigravity (su stdin es camelCase y con otros eventos: falta un
    traductor propio, verificado), lectores de Kimi y Amp, `TeammateIdle`; el SFTP no se probó contra un servidor
    real. Ideas de rendimiento sin aplicar (medir antes): marquesina del título (80 ms con foco), perfil `dist`
    con `codegen-units=1`, quitar `sha2 0.10` de `kuntur-update`, `notify` 9→8. Fase C (libghostty-vt) espera el
    permiso para instalar Zig.
- **0.6.0** (rama `fase/0.6.0`), fases A (editor) y B (agentes): secretos tapados y aviso de `.gitignore`,
  historial local de versiones, «Comparar» por bloques en el conflicto, marca del agente y líneas cambiadas,
  Markdown formato/código (Ctrl+Shift+K), posición recordada, «Preguntar al agente» (`@ruta#Lx-y`), errores de
  JSON/TOML/YAML, autoguardado opcional, archivos en la paleta, guardado con `ReplaceFileW`; modelo y % de contexto
  por agente, eventos `StopFailure`/`Interrupt`/`PostModelSwitch`, `agy` en el catálogo.
  - Medido (Teros, `smoke.ps1 -Measure`): reposo 517 ms, 70 MB, 2 hijos; con editor 309 ms, 78 MB (igual que 0.5.0).
  - **Pendiente para mañana:** 9 (editar por SFTP), 14 (ganchos de Codex, Gemini CLI y Antigravity: verificar sus
    formatos oficiales), precios de `gpt-6.3-astra` y `gpt-6.2-sol` (solo de páginas oficiales), formatear al
    guardar (`editor.formatear_al_guardar` existe en la configuración, sin interfaz ni efecto todavía), vista de tabla para `.env`/CSV, pegar
    imagen en Markdown, eventos `PostCompact`/`TaskCreated`/`TaskCompleted`/`TeammateIdle`. Fase C (libghostty-vt,
    17, 18, 20) espera el permiso para instalar Zig.
  - La prueba `kuntur-sandbox` `el_proceso_aislado_tiene_integridad_baja` falló en esta PC (`whoami` vacío); no se
    tocó ese crate.
- **0.5.0** (rama `fase/editor-archivos`): los archivos se abren y editan dentro de Kuntur, nunca en programas
  externos.
  - Clic en el panel Archivos → vista previa (pestaña transitoria en cursiva; doble clic la fija). «Editar» (lápiz) →
    editor con deshacer, rehacer, guardar (Ctrl+S) y marca «● Sin guardar»; respeta codificación (también
    Windows-1252) y fin de línea.
  - Al guardar se comprueba fecha y tamaño: nunca pisa un cambio de un agente. Respaldo cada segundo de lo no
    guardado en `respaldos-editor\`; se recupera al arrancar.
  - Colores con syntect + `two-face` (~200 lenguajes) con Oniguruma (2-4× más rápido y ~25 MB menos que
    `fancy-regex`); coloreado incremental en el editor (`kuntur_preview::Highlighter`), medido en
    `crates/kuntur-preview/tests/rendimiento.rs` (`--release -- --ignored`).
  - RAM en la prueba de humo: 75–82 MB con el editor abierto. Capturas en `target/capturas-fases/editor-*.png`.
  - Ideas pendientes de la investigación: `docs/investigacion-2026-12/ronda-2026-12-19.md`. Terminal con
    libghostty-vt: más adelante (decisión del usuario).

## Para retomar (2026-12-13)
- **0.4.0** (rama `fase/mejoras-2026-12`): la hoja de ruta de `docs/investigacion-2026-12/` en tres fases.
  - Fase 1: bienvenida al abrir, favoritas aparte, 10 recientes, git por carpeta, Ctrl+Tab por uso, aviso al cerrar,
    reanudar agentes, `.worktreeinclude`, marcas de prompt.
  - Fase 2: guardarraíl, ocultar secretos, MSIX, editor de prompt (Ctrl+Shift+G), cola, plantillas, bandeja de
    atención, acciones Ctrl+K, comentarios en el diff, ciclo del worktree, PR/CI.
  - Fase 3: CLI `kuntur-hook`, atajo global, `kuntur-tmux` (agent teams), control desde el celular, modo aislado,
    bandeja del sistema, densidad, colores, hoja de atajos (Ctrl+Shift+H), reabrir pestaña (Ctrl+Shift+Z), notas.
  - RAM en la prueba de humo: 69–72 MB. Capturas de cada mejora en `target/capturas-fases/` (no se suben).
  - Pendiente de probar a mano: atajo global, celular real en la red, un equipo real de Claude Code con tmux.

## Para retomar (2026-12-12)
- **0.3.2** (rama `fix/webview-cierre-y-servidor`): corrige el cierre de Kuntur al abrir un enlace `localhost`
  (WebView2 creado dentro de un `update` de GPUI; ahora fuera, en `create_web`). Clic normal en una URL → vista
  previa; Ctrl+clic → navegador. Nuevo crate `kuntur-serve` (servidor de prueba con recarga automática, paleta
  "Servidor web"). Pendiente: probar a mano el clic en enlaces y la recarga al guardar.

## Para retomar (2026-12-03)
- **Publicadas:** 0.2.0, 0.2.1 y **0.2.2** (Releases de GitHub, preliminares). El actualizador de la app avisa de
  las versiones nuevas. La 0.2.2 salió del merge del PR #4 (`5f49edd`); MSI SHA-256
  `8FB8703C995B625015A6BB6775A78AA7E1FDEA0C27443779C84945F398E34BE3`.
- **0.2.3** (PR #6 integrado + PR de versión `release/v0.2.3`): Uso y Auditoría solo con 30 días y menos memoria
  (lectura por líneas, `Arc` compartidos, se liberan al cerrar), clic en una tarea de Uso reanuda el chat, columna
  "Chat" en Auditoría y menú del clic derecho en las pestañas. Mediciones en el CHANGELOG. Medidor:
  `cargo run --release -p kuntur-audit --example medir_memoria` (solo imprime totales, nunca comandos ni rutas).
  `scripts\msi.ps1` ya funciona en Windows PowerShell 5.1 (PR #5). Pasos: integrar el PR de versión, `git switch
  main && git pull`, `.\scripts\msi.ps1 -Check`, publicar `v0.2.3` preliminar con el MSI y su SHA-256.
  Falta la prueba manual de reanudar un chat real desde Uso.
- **0.2.4** (PR #9 integrado + PR de versión `release/v0.2.4`): pestañas reordenables (arrastrar y soltar,
  Ctrl+Shift+RePág/AvPág, menú del clic derecho) y entrada de texto del sistema en la terminal
  (`EntityInputHandler` + interceptor `TerminalKeyboard` en `terminal_view.rs`): la ñ de un atajo de AutoHotkey
  (`VK_PACKET` → `WM_CHAR`), teclas muertas, AltGr, Alt+código e IME. Probado a mano: la ñ con AutoHotkey y el
  teclado en inglés. Pendiente: que la paleta y el buscador también acepten texto inyectado (hoy solo leen
  pulsaciones). Desde la 0.2.3 las versiones se publican **estables y Latest**.
- **0.2.5** (PR #11 integrado + PR de versión `release/v0.2.5`): fuentes incluidas en `assets/fonts` (JetBrains
  Mono, Cascadia Mono, Fira Code, Hack, IBM Plex Mono, Geist Mono, Inter, IBM Plex Sans; OFL/MIT con sus
  licencias). Corrige las letras separadas en Windows Server (la fuente del tema faltaba y GPUI caía en Segoe UI,
  proporcional). El MSI las copia a `Program Files\Kuntur\fonts` y `crates/kuntur-app/src/fonts.rs` carga solo la
  familia elegida, solo para Kuntur (no se registran en Windows). Configuración: fuente de la terminal y de la
  interfaz (`fuente_terminal` / `fuente_interfaz` en config.toml), muestra en vivo y "Fuentes en Windows →
  Instalar" (HKCU, sin administrador). El MSI pasa de 15,0 a 18,2 MB; `msi.ps1` suprime ICE60. Sin WiX instalado:
  bajar `wix314-binaries.zip` a una carpeta temporal y apuntar `$env:WIX` ahí. Pendiente: probar a mano el botón
  "Instalar" y la app en el servidor donde se vio el problema. Agregar una fuente: copiarla a
  `assets/fonts/<Carpeta>/` con su licencia, sumarla a `BUNDLED` en `fonts.rs` y a `main.wxs` (una prueba lo exige).
- **0.2.6** (PR #14, #16 y #17 integrados + PR de versión `release/v0.2.6`):
  - **#14 rendimiento:** la marquesina solo redibuja si el texto se mueve; las terminales son vistas cacheadas
    (`dock_view::cached_terminal`: todo cambio visible de `TerminalView` debe llamar a `cx.notify()`); fuentes y
    contraste se calculan una vez por cuadro / por par de colores.
  - **#16 funciones:** tarjeta de uso al pasar el mouse por un agente instalado (`workspace/usage_card.rs`) con el
    historial de límites en `limites.jsonl` (`kuntur_usage::LimitsLog`); Ctrl+clic en `localhost` abre la página en
    la vista previa (`TabSource::Page`, `kuntur_preview::is_local_url`); panel izquierdo con ancho ajustable y
    separador común (`workspace/sash.rs`), anchos en `ancho_panel` / `ancho_vista_previa`; Tab acepta la sugerencia
    (→ ya no); fuera el botón de tema y la muestra de fuente; Segoe UI Symbol como respaldo de símbolos.
  - **#17 lints:** configuración de BeautifulRust (`[workspace.lints]`, `clippy.toml`) con las excepciones anotadas;
    0 advertencias con `clippy -- -D warnings` (regla de `CLAUDE.md`). Decimal → entero en la app con `crate::num`.
  - Pendiente: probar a mano la tarjeta de uso con datos reales, arrastrar los bordes sobre el visor web y Ctrl+clic
    en un servidor local; medir la CPU en reposo antes/después (`smoke.ps1 -Measure`).
- **0.2.7** (PR #19 integrado + PR de versión `release/v0.2.7`): los accesos del MSI ya no llevan `Icon=` y toman
  el ícono de `kuntur.exe`. Antes apuntaban a `C:\Windows\Installer\{ProductCode}\KunturIco`, que se borra en cada
  actualización (`Product Id='*'`), y el acceso anclado a la barra de tareas (copia que Windows no actualiza) quedaba
  en blanco. Quien lo ancló con una versión anterior lo desancla y lo vuelve a anclar una vez. Nunca reemplazar el
  MSI de una versión ya publicada: con la misma versión MajorUpgrade no la detecta y quedan dos instalaciones.
- **0.3.0** (PR #22 y #23 integrados + PR de versión `release/v0.3.0`): rediseño estilo Mac. Efectos (cursor,
  Mica, animaciones, campana visual) del #22; del #23 la terminal como tarjeta, temas Grafito (predeterminado),
  Nórdico, Cálido y Claro, bloques plegables con encabezado fijo (`kuntur-term::fold`: la cuadrícula no cambia,
  solo qué línea va en cada fila), pestañas cápsula y menús compartidos (`menu.rs`), paleta tipo Spotlight, vista
  general de sesiones (Ctrl+Shift+Espacio), Configuración tipo Ajustes del Sistema, vistazo rápido y avisos
  flotantes. Pendiente probar a mano el hover de los menús,
  los clics de los avisos y el teclado de Configuración y del vistazo rápido.
- **0.3.1** (PR #26 integrado + PR de versión `release/v0.3.1`): Ronda 2 de mejoras visuales, hecha con agentes en
  paralelo (un worktree por grupo): acciones al pasar el mouse por un comando (`terminal_view/block_actions.rs`), barra
  lateral tipo Finder (`sidebar.rs`), colores de sintaxis (`kuntur-preview/src/highlight.rs`), menús con teclado
  (`menu_nav.rs`), animaciones de plegado y avisos, sombra del encabezado fijo, tema automático y acento de Windows
  (`system_theme.rs`) y bienvenida (`welcome.rs`). Pendiente probar a mano los clics (acciones, barra lateral,
  bienvenida), "Pedir ayuda" con Claude Code real y el tema automático con el modo real de Windows; unificar las
  carpetas recientes de la bienvenida y de la barra lateral.
- **Firma:** SignPath Foundation **rechazó** la solicitud (2026-11-25): el programa pide visibilidad pública
  (estrellas, forks, colaboradores, menciones externas); se puede volver a postular cuando el proyecto la tenga.
  Mientras tanto las versiones salen **sin firma** (SmartScreen: "Editor desconocido"; el actualizador igual
  verifica el SHA-256). Todo queda listo para firmar (`docs/FIRMA.md`, `msi.ps1 -Sign`): si se aprueba o se paga
  un certificado, cargar los secretos `SIGNPATH_API_TOKEN` y `SIGNPATH_ORGANIZATION_ID` en GitHub.
- **Privacidad:** las capturas para docs se sacan con `scripts\smoke.ps1` en carpetas neutras (`cd C:\Windows; cls`),
  nunca con la carpeta del usuario a la vista; las pruebas de humo no leen modelos locales reales.

## Dónde está cada cosa
- **Versión 0.2.0 — Ajustes v0.2** (en `main` desde el PR #1; **publicada**: release `v0.2.0`): Configuración (Ctrl+,) con temas en círculos, idioma es/en y notificaciones configurables; árbol de archivos y menú contextual tipo VS Code; título del agente en la pestaña con marquesina; imágenes como Warp (Ctrl+V); aviso de actualización con descarga verificada; firma preparada (`docs/FIRMA.md`); acceso directo en el escritorio; binarios sin rutas de la PC. Resultados y pendientes: `docs/plans/ajustes-v0.2-resultados.md`.
- **Versión 0.2.1 — íconos e IA local** (rama `ajustes/v0.2.1`, PR a `main`): ícono nuevo del cóndor, ícono y nombre en la barra (clic → GitHub), íconos de marca de los agentes, sección "IA local" (LM Studio, Ollama, Jan, llama.cpp) con "OpenCode con este modelo", y en Uso "no instalado" y modelos locales a US$ 0. Plan y estado: `docs/plans/2026-11-24-ajustes-v0.2.1.md`.
- Rama **`main`**: Fases 1 a 11 y ajustes v0.2 (versión 0.2.0, etiquetas `v0.1.0` y `v0.2.0`). El repositorio `jrsprescott/kuntur` es **público** desde el 2026-11-24.
- Rama **`fase/f10-mcp`**: Fase 10 · MCP y comandos (`docs/plans/f10-resultados.md`): crate `kuntur-mcp`, gestor de MCP por pestaña (botón, Ctrl+Shift+M, paleta), perfiles con modelo/esfuerzo/permisos, configuración MCP generada por CLI al lanzar (Claude Code, Codex, OpenCode; nunca la global), «Probar», capturas → vista previa y comandos con atajo. Faltan las pruebas manuales ⏳ con MCP y agentes reales.
- Rama **`fase/f11-publicacion`**: Fase 11 · Pulido y publicación (`docs/plans/f11-resultados.md`): licencia MIT OR Apache-2.0, ícono, instalador MSI (`scripts\msi.ps1 -Check`, WiX v3 + cargo-wix; AUMID `Kuntur.Kuntur`), contraste WCAG (Blue corregido), teclado en Uso/Auditoría/Conexiones, medición final, README en inglés + `README.es.md`, CONTRIBUTING, SECURITY, CHANGELOG y revisión de privacidad del historial. El repositorio es **público** desde el 2026-11-24 (revisión de privacidad del historial y del instalador 0.1.0, que se regeneró sin rutas de la PC). Falta instalar el MSI en una PC de prueba ⏳.
- Las ramas `integracion/*` y `fase/*` quedan como historia de cada fase (no hace falta trabajar en ellas).
- Rama **`fase/f3-v5`**: Fase 3 (diseño v5) **terminada** (`docs/plans/f3-resultados.md`).
- Rama **`fase/f4-acoplada`** (sale de `fase/f3-v5`): Fase 4 · Terminal acoplada **terminada** (`docs/plans/f4-resultados.md`); faltan las pruebas manuales ⏳ del usuario.
- Rama de trabajo **`fase/f5-agentes`** (sale de `fase/f4-acoplada`): **Fase 5 terminada** (`docs/plans/f5-resultados.md`, con el detalle en `f5a-resultados.md` y `f5b-resultados.md`). F5a: catálogo configurable, abrir agentes con un clic, agentes de la acoplada, alertas y auditoría. F5b: `kuntur-hook.exe` + named pipe, OSC 7501, estado exacto (trabajando / pide permiso / espera respuesta / terminó), subagentes con su acción, Permitir / Rechazar desde la fila, worktree por agente (la acoplada arranca ahí), "Enviar a terminal", anillo de Claude por su línea de estado e instalador de ganchos con confirmación. Faltan las pruebas manuales ⏳ del usuario (sobre todo **instalar los ganchos** y probar con `claude` real). Pendiente: auditoría desde los hooks.
- Rama **`fase/f6-ssh`** (sale de `fase/f4-acoplada`): Fase 6 · SSH y conexiones **terminada** (`docs/plans/f6-resultados.md`); faltan las pruebas manuales ⏳ contra un servidor real. Se trabajó en paralelo a F5: al integrar, revisar los ganchos en `workspace.rs` (lista en `f6-resultados.md`).
- Rama **`fase/f8-vista-previa`** (sale de `fase/f4-acoplada`, en paralelo con otras fases): Fase 8 · Vista previa y diff **terminada para archivos locales** (`docs/plans/f8-resultados.md`; spike del visor web en `docs/plans/f8-spike-wry.md`); faltan las pruebas manuales ⏳ y los archivos remotos (dependen de F6/F7).
- Rama **`fase/f9-autocompletado`** (sale de `fase/f4-acoplada`, en paralelo con otras fases): Fase 9 · Shell y autocompletado **terminada** (`docs/plans/f9-resultados.md`); faltan las pruebas manuales ⏳ del usuario (escribir rutas y aceptar con Tab).
- Planes: `docs/plans/README.md` (hoja de ruta), `docs/plans/2026-11-23-f3-v5-agentes-y-uso.md` y `docs/plans/2026-11-23-f4-terminal-acoplada.md`.
- Diseño de referencia: `docs/PLAN.md` ("Cambios de la v4") y la simulación `docs/simulacion/index.html`.
- **Especificación del usuario** (adoptada el 2026-11-23): `docs/ESPECIFICACION.md`, con las decisiones tomadas (se mantiene GPUI, costo estimado, spike de `wry`…). La hoja de ruta pasó a 11 fases (nueva F8 · Vista previa y diff).
- Rama **`fase/f7-archivos`** (sale de `fase/f6-ssh`): Fase 7 · Archivos remotos y transferencias **terminada** (`docs/plans/f7-resultados.md`); faltan las pruebas manuales ⏳ contra un servidor real.
- **Decisión (ronda 2, barra lateral tipo Finder):** el panel izquierdo pasa a secciones plegables (Sesiones, Agentes con su estado exacto, Carpetas favoritas/recientes, Conexiones SSH); el árbol sigue en el botón "Archivos", que alterna. Así se resuelve la decisión pendiente de "agentes arriba + árbol abajo" (§3). Pendiente probar a mano: clic en carpetas y conexiones, la estrella de favoritas y plegar secciones.

## Ajustes v0.2 · paso 4: imágenes como Warp (rama `ajustes/v0.2-imagenes`)
Plan: `docs/plans/2026-11-24-ajustes-v0.2.md` (sección 1, con su "Estado").
| Parte | Estado |
|---|---|
| `image_paste.rs` (entrega según agente / SSH, comillas, nombre `captura-AAAAMMDD-HHMMSS.png`, PNG ≤ 2000 px, limpieza > 7 días), `clipboard_image.rs` (`CF_DIB`), `ImagePaste`/`PasteKey` en el catálogo y `pegar_imagen` en `[[agentes]]` | ✅ con pruebas |
| Ctrl+V sin texto, arrastrar archivos, "Imagen…" → Claude Code con su tecla (Alt+V en Windows) / ruta local / subida SFTP | ✅ compila; sin probar con `claude` real |
| Barra del agente con miniaturas `#n`, "Imagen…", ×, aviso; clic → vista previa | ✅ compila; sin captura (un solo monitor) |
| Humo `-PasteImage` (imagen sintética, sin portapapeles) | ✅ agregado, no ejecutado |
| Tab/Backspace/Esc en la barra, agentes remotos en la barra | ⏳ ver el plan |

## Ajustes v0.2 · actualizador, firma y Linux/Mac (rama `ajustes/v0.2-update`)
| Parte | Estado |
|---|---|
| Versión del workspace **0.2.0**; CHANGELOG 0.2.0 (faltan títulos de pestaña e imágenes) | ✅ |
| `kuntur-update`: versión más nueva (incluidas preliminares), MSI + SHA-256, descarga verificada, firma (WinVerifyTrust, mismo firmante si el exe en uso está firmado) | ✅ con pruebas; prueba manual contra GitHub real ✅ |
| Aviso en la línea inferior, Configuración → Actualizaciones, instalar con `msiexec /passive` y reabrir Kuntur | ✅ compila y con pruebas; de punta a punta ⏳ (hace falta una 0.2.x publicada) |
| README/SECURITY: la única conexión de red propia es buscar actualizaciones (desactivable) | ✅ |
| Firma: `msi.ps1 -Sign`, SignPath opcional en la CI, `docs/FIRMA.md` | ✅; certificado ⏳ (usuario) |
| Linux/Mac: carpetas por sistema (`kuntur_config::dirs`), `$SHELL`, trabajos `linux`/`macos` en la CI | ✅ (crates de Rust puro verificados con `cargo check --target`); la app completa ⏳ en la CI |

## Ajustes v0.2 · paso 2: árbol de archivos y menú tipo VS Code (rama `ajustes/v0.2-arbol`)
Plan: `docs/plans/2026-11-24-ajustes-v0.2.md` (secciones 5 y 6).
| Parte | Estado |
|---|---|
| `kuntur-files`: `tree.rs` (raíz, desplegadas, filas aplanadas con profundidad, carga perezosa, relectura de lo visible, fila madre), `path.rs` (`is_within`, `relative`), `share.rs` (enlace de GitHub, `usuario@host:ruta`) | ✅ con pruebas (`MemoryFs`) |
| Árbol en el panel: chevron que gira, sangría con guías, ícono por tipo, clic despliega, ←/→/↑/↓/Enter, Esc vuelve a la terminal, plegar todo | ✅ compila; sin captura (esta PC tiene un solo monitor) |
| Menú (`file_menu.rs`, es/en, sin "Diff This"): Nuevo archivo/carpeta y Cambiar nombre en línea, Eliminar (local a la Papelera con `trash`; remoto "ADVERTENCIA: Eliminar esto"), Copiar ruta / relativa, Cortar/Copiar/Pegar (mismo sistema = renombrar; local↔remoto por la cola), Mostrar en el gestor de archivos, Abrir en la terminal integrada, Agregar al chat / Claude Code: Agregar al chat, Descargar/Subir esto, Compartir ▸ (GitHub / `usuario@host:ruta`), Abrir en vista previa de imágenes (hasta 12 imágenes en la vista previa), Agregar como proyecto Python | ✅ con pruebas de la lógica |
| Buscar en la carpeta…, Abrir línea de tiempo | ⏳ en gris "(próximamente)" |
| Portapapeles del sistema (copiar en Kuntur y pegar en el Explorador, y al revés), selección múltiple, arrastrar dentro del árbol | ⏳ pendiente |
| Pruebas manuales | ⏳ lista en el plan (§ Pruebas manuales) |

## Fase 10: MCP y comandos (rama `fase/f10-mcp`)
| Parte | Estado |
|---|---|
| `kuntur-config`: `[[mcp]]`, `[[mcp_perfiles]]`, `[[comandos]]`, lista MCP y perfil por sesión; secretos en el Administrador de credenciales («Kuntur MCP») | ✅ con pruebas |
| `kuntur-mcp`: catálogo, configuración por CLI (Claude `--mcp-config`, Codex `-c mcp_servers.…`, OpenCode `OPENCODE_CONFIG`), opciones, línea por shell, carpeta temporal por sesión, «Probar» stdio/http, capturas, atajos | ✅ con pruebas e integración contra servidores MCP **falsos** |
| Gestor de MCP (`workspace/mcp_view.rs`), ganchos al lanzar agentes (clic, paleta, worktree), capturas → vista previa, comandos con atajo | ✅ capturas con servidores sintéticos |
| Alta/edición de servidores desde la UI, comandos en la paleta, proxy MCP (estado en vivo) | ⏳ pendiente |

Pruebas de humo: `.\scripts\smoke.ps1 -Sessions 2 -Mcp probar` (servidores **sintéticos**: `kuntur-mcp-falso`, uno que no existe, uno http a un puerto cerrado; secretos en memoria) y `-Mcp linea -Commands 'cls'` (pega **sin Enter** la línea de Claude Code generada; nunca la ejecuta).

## Fase 11: pulido y publicación
| Parte | Estado |
|---|---|
| Licencia, ícono (`assets/kuntur.ico`), recursos de `kuntur.exe` (`build.rs`) | ✅ |
| MSI: `crates/kuntur-app/wix/main.wxs`, `scripts\msi.ps1 -Check` (WiX 3.14.1 en `%LOCALAPPDATA%\Programs\WiX`, variable `WIX`, `cargo-wix`) | ✅ generado y revisado con `msiexec /a`; instalarlo ⏳ |
| Notificaciones con AUMID `Kuntur.Kuntur` cuando está instalado | ✅ código y prueba; verlo instalado ⏳ |
| Contraste WCAG (prueba) y teclado en los paneles | ✅ |
| Medición: `.\scripts\smoke.ps1 -Sessions 5 -Panel full -AgentEvents scripts\smoke-agentes.jsonl -MaxRamMB 120 -Measure` | ✅ ver `f11-resultados.md` |
| Documentación pública y capturas `docs/images/` | ✅ |

## Fase 7: archivos remotos y transferencias
| Parte | Estado |
|---|---|
| `kuntur-files`: trait `FileSystem` (`LocalFs`, `MemoryFs`), rutas POSIX/Windows, nombres de conflicto, carpeta del agente, cola de transferencias y trabajador | ✅ con pruebas |
| `kuntur-ssh`: `SftpFs` (`russh-sftp` 4) sobre la misma conexión (`RemoteSession::sftp`) | ✅ integración con el servidor `russh` en proceso + subsistema SFTP sobre una carpeta temporal |
| Panel "Archivos" local o remoto según la pestaña (nunca mezclados), etiqueta y ruta visibles, soltar desde el Explorador, clic derecho (Descargar…, Copiar ruta, Borrar…), cola con progreso/cancelar/conflictos, zona "para el agente" | ✅ capturas con datos sintéticos |
| WSL `\\wsl$\…` como local | ✅; traducir el `cwd` Linux de `wsl.exe` queda ⏳ |
| Servidor real, archivos grandes, arrastre real desde el Explorador | ⏳ lista manual en `f7-resultados.md` |

Pruebas de humo: `.\scripts\smoke.ps1 -Sessions 1 -Connections remote -Files remote` (árbol y cola **sintéticos**, nunca un servidor real).

## Fase 5b: agentes exactos
Pruebas de humo: `.\scripts\smoke.ps1 -Sessions 3 -Panel full -AgentEvents scripts\smoke-agentes.jsonl` (eventos **sintéticos** por el named pipe real: subagentes, Permitir/Rechazar, comando sugerido, anillo de Claude), `-SendSuggestion 3` ("Enviar a terminal" a la acoplada, sin ejecutar) y `-HooksInstall` (instalador contra `target\smoke-claude-settings.json`; nunca `~/.claude`). `kuntur-hook.exe` se compila junto a `kuntur.exe` (`cargo build -p kuntur-app -p kuntur-hook --release`); los ganchos instalados apuntan al que está junto a `kuntur.exe`.

## Fase 5a: agentes configurables, alertas y auditoría
Pruebas de humo: `.\scripts\smoke.ps1 -Sessions 2 -Audit -AuditQuery 'git' -Badges` (auditoría con datos **sintéticos** e insignias de prueba) y `-Config target\smoke-agentes.toml -Launch 'extra:ping'` (agente extra de prueba con `ping`; el archivo vive en `target\`, ver `f5a-resultados.md`). Las pruebas nunca muestran notificaciones de Windows.

## Fase 6: SSH y conexiones
| Parte | Estado |
|---|---|
| `kuntur-term`: trait `Transport` (PTY local o remoto) y `Pane::with_transport` | ✅ con pruebas |
| `kuntur-ssh` (`russh` 0.65 con `ring`): known_hosts, ssh-agent de Windows → llaves → contraseña, secretos en el Administrador de credenciales (solo con "recordar"), diálogos en la terminal, segundo canal, reconexión, agentes del servidor | ✅ con pruebas de integración contra un servidor `russh` en proceso |
| Gestor de conexiones (botón de ícono, Ctrl+Shift+O, paleta), pestañas remotas, acoplada remota, franja "Desconectado · Reconectar" (Ctrl+Shift+R), restaurar sesiones remotas | ✅ capturas con conexiones sintéticas |
| Guía de OSC 7 para bash/zsh/fish/PowerShell | ✅ `docs/osc7-remoto.md` |
| Conexión a un servidor real, ssh-agent real, `sudo apt upgrade` | ⏳ lista manual en `f6-resultados.md` |

Pruebas de humo: `.\scripts\smoke.ps1 -Sessions 1 -Connections list|form|remote` (conexiones **sintéticas**; nunca `~/.ssh` ni credenciales reales).

## Fase 8: vista previa y diff (rama `fase/f8-vista-previa`)
| Parte | Estado |
|---|---|
| Enlaces en la salida: lógica pura `crates/kuntur-term/src/links.rs` (URLs, rutas absolutas/relativas/entre comillas, `:línea`, solo si existen) | ✅ con pruebas |
| Ctrl+mouse subraya, Ctrl+clic abre, clic derecho → menú (`terminal_view/links.rs`) | ✅ captura con `-Links` |
| Crate `kuntur-preview` (tipo, lectura con límites, diff unificado, `git diff`, `notify`, LibreOffice) | ✅ con pruebas |
| Panel `workspace/preview_view.rs`: división terminal \| vista previa, pestañas, separador, Markdown, imágenes/SVG, texto con números, diff a colores, recarga automática | ✅ capturas Dark/Blue |
| Spike `wry` (WebView2 hijo de GPUI) | ✅ funciona: integrado para PDF/HTML (RAM aparte: ~141 MB HTML, ~256 MB PDF, 0 al cerrar) |
| Office → PDF con LibreOffice | ✅ código y detección; sin probar con un documento real (LibreOffice no está instalado aquí) |
| Archivos remotos por SFTP | ⏳ F6/F7 |

Pruebas de humo: `.\scripts\smoke.ps1 -Sessions 1 -Preview 'crates\kuntur-preview\tests\datos\ejemplo.md'` (`-PreviewDiff`, `-PreviewEdit`, `-Links`); el spike: `.\spikes\wry-gpui\medir.ps1 -Step menu`.

## Fase 9: shell y autocompletado (rama `fase/f9-autocompletado`)
| Parte | Estado |
|---|---|
| OSC 133 (`A`/`B`/`D;código`) en el script de arranque de PowerShell; Kuntur pone `C` al enviar Enter | ✅ probado con ConPTY real |
| Lo escrito en el prompt (`Pane::prompt_input`), solo fuera de programas a pantalla completa | ✅ |
| Motor `kuntur-complete`: rutas, historial por carpeta, memoria de carpetas (frecuencia × recencia, `nucleo-matcher`) | ✅ con pruebas |
| Texto fantasma gris en la terminal: Tab/→ aceptan, Esc oculta (`terminal_view/ghost.rs`) | ✅ capturas |
| Bloques: raya en el margen (tenue = bien, roja = error) (`terminal_view/blocks.rs`) | ✅ capturas |
| `autocompletado = true` en `config.toml`; historial en `%APPDATA%\Kuntur\historial\` | ✅ |
| Completar comandos/parámetros sin historial, completado remoto (F6), plegar/copiar bloques | ⏳ pendiente |

Pruebas de humo: `.\scripts\smoke.ps1 -Sessions 1 -Commands 'cls' -Type 'cd C:\Win'` (texto sin Enter) y `-History 'git status','git log --oneline -5' -Type 'git l'` (historial **sintético** en memoria).

## Fase 4: terminal acoplada
| Parte | Estado |
|---|---|
| Lógica pura `crates/kuntur-app/src/dock.rs` (estado por sesión, Ctrl+` como VS Code, límites del separador, carpeta inicial, Ctrl+`/Ctrl+Ñ) | ✅ con pruebas |
| Vista: `crates/kuntur-app/src/workspace/dock_view.rs` (panel debajo de la principal, separador arrastrable, encabezado "Terminal · shell · carpeta" con ×) | ✅ capturas en Blue/Dark/White |
| Ocultar sin perder historial (el PTY sigue vivo; se suelta solo si su shell termina o se cierra la sesión) | ✅ comprobado con `-Dock reopen` |
| Arranca en la carpeta de la sesión (OSC 9;9) o en la personal | ✅ |
| Alto por sesión guardado en `config.toml` (`dock_ratio` de cada sesión, opcional) | ✅ |
| Botón de ícono en la barra, acción en la paleta, cursor hueco en el panel sin teclado | ✅ |
| Abrir en el **worktree de un agente** | ⏳ pendiente para F5 (depende de los worktrees por agente) |

Prueba de humo de la acoplada: `.\scripts\smoke.ps1 -Sessions 2 -Commands 'cd C:\Windows\Media' -Dock reopen -DockCommands 'Get-Location'` (`-Dock open|reopen`).

## Fase 3 (v5): qué está hecho y qué falta
| Parte | Estado |
|---|---|
| Bloque A: lectores de uso (Claude Code, Codex zstd, OpenCode SQLite), estadísticas por período, catálogo/detección de agentes, carpeta actual por OSC 9;9 | ✅ hecho y revisado (90 pruebas) |
| Task 7: sesiones como **pestañas arriba** | ✅ hecho; capturas revisadas en Blue/Dark/White |
| Task 8: **panel izquierdo de agentes** (buscar, Todos/Esperando/Trabajando, instalados con anillo %, "Archivos") | ✅ hecho; capturas del panel completo, compacto y "Archivos" (falta ver un agente real en la lista: va en la lista manual de `f3-resultados.md`) |
| Task 10 (parte): **RAM** abajo a la derecha | ✅ hecho (64–80 MB en las pruebas de humo, objetivo < 90 MB) |
| Filtros **Hoy / 7 días / 30 días / 1 año / Todo** en `kuntur-usage` (especificación §10) | ✅ hecho, con pruebas |
| Task 9: vista **Uso de agentes** (selector de períodos, tarjetas, tokens por hora/día/semana/mes, mapa de horas, modelos, agentes, tareas top, CSV) + botones de ícono Tema y Estadísticas | ✅ hecho; capturas con datos sintéticos en Blue/Dark/White y "Hoy"; probado contra el historial real (~5 s de lectura en segundo plano) |
| Task 9b: **costo estimado** (`pricing.toml` editable) y **almacén SQLite incremental** | ✅ hecho: precios verificados el 2026-11-23 en las páginas oficiales (Anthropic, OpenAI, DeepSeek, Z.ai, MiniMax); sin precio publicado: MiniMax-M2.7, qwen3.8-max, Kimi, glm-5.3-flash-free. Importación real: 0,66 s la primera vez, 0,04 s las siguientes |
| Task 10 (resto): humo con datos sintéticos de uso (`-Usage`), `f3-resultados.md` | ✅ hecho; CI sin comprobar (falta `gh auth login`) |

Pruebas de humo del panel: `.\scripts\smoke.ps1 -Sessions 1 -Panel files -Commands 'cd C:\Windows\Media'` (`-Panel full|compact|files`).
Vista de uso: `.\scripts\smoke.ps1 -Sessions 1 -Usage 30 -Theme dark` (`-Usage hoy|7|30|ano|todo`): usa **datos sintéticos** generados dentro de la app (`kuntur_usage::synthetic`), nunca el historial real.
Comparación con el período anterior: solo si el historial llega hasta el inicio de ese período (Claude Code borra lo de más de 30 días por defecto); si no, la tarjeta dice "sin datos para comparar".
Las capturas se guardan en `target\` (no se suben): muestran rutas de la PC, no publicarlas.

Decisión pendiente ya tomada: la tarjeta "Tokens de entrada" **incluye la caché** (lectura + escritura) y muestra debajo "NN % desde caché".

## Preparar la PC (una sola vez)
1. **Git** y **GitHub CLI** (`winget install GitHub.cli`), y `gh auth login` con la cuenta personal.
2. **Rust**: `winget install Rustlang.Rustup`, luego en una consola nueva `rustup default stable`.
3. **Visual Studio Build Tools** con "Desarrollo de escritorio con C++" (compilador MSVC + Windows SDK): `winget install Microsoft.VisualStudio.BuildTools` y marcar esa carga de trabajo en el instalador.
4. Fuente **Cascadia Mono** (viene con Windows 11 / Windows Terminal).

## Clonar y compilar
```powershell
git clone https://github.com/jrsprescott/kuntur.git
cd kuntur
git switch fase/f4-acoplada
cargo test --workspace            # ~220 pruebas
cargo build -p kuntur-app --release
.\target\release\kuntur.exe       # o doble clic
.\scripts\smoke.ps1               # prueba de humo: captura target\smoke.png y mide RAM
```
La primera compilación tarda varios minutos (GPUI + SQLite).

## Reglas del proyecto (no romperlas)
- **Privacidad:** nada de rutas personales, nombres de instituciones ni datos reales de historiales en el repo. Las pruebas usan datos sintéticos. La prueba `crates/kuntur-usage/tests/datos_reales.rs` está `#[ignore]` y solo imprime totales.
- **Antes de cada commit:** `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- **Pruebas visuales:** solo con `scripts/smoke.ps1` (entrada por `KUNTUR_SMOKE_INPUT`, captura con PrintWindow). **Nunca** simular teclado del sistema (SendKeys): las teclas pueden caer en otra ventana.
- **Diseño:** minimalista (una barra arriba, jerarquía por texto, color solo para estado), atajos con Ctrl+Shift (excepción heredada de VS Code: Ctrl+` para la terminal acoplada; en teclados en español, Ctrl+Ñ).
- Si en la PC el `PATH` del usuario contiene la entrada `%PATH%` (se infla y Windows lo descarta), Kuntur no encontrará `claude`/`npm`: quitar esa entrada.

## Sincronizar entre PCs
- Al terminar en una PC: `git add -A`, `git commit`, `git push`.
- Al llegar a la otra: `git status` (que esté limpio) y `git pull` en la rama de trabajo (hoy `fase/f4-acoplada`).
- El ejecutable compilado de cada avance se publica como *pre-release* privada en GitHub (Releases), para probar sin compilar.
