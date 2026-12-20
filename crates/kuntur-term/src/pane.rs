use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use alacritty_terminal::event::Event;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::TermMode;
use portable_pty::{CommandBuilder, native_pty_system};

use crate::agent_signal::AgentSignal;
use crate::cwd::{CwdScanner, OscEvent};
use crate::emulator::{Emulator, InputLine};
use crate::paste::paste_bytes;
use crate::progress::Progress;
use crate::prompt_marks::{PromptMark, PromptMarks};
use crate::shell::{Block, ShellPhase, ShellState};
use crate::size::GridSize;
use crate::transport::{LocalPty, Transport};

/// Qué programa abrir en el panel.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneOptions {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub size: GridSize,
    /// Variables de entorno extra para el programa (p. ej. `KUNTUR_PIPE`, `KUNTUR_SESSION`).
    pub env: Vec<(String, String)>,
    /// Bytes que el emulador muestra antes de la primera salida del programa (idea 20: lo que se
    /// veía al cerrar, ver [`crate::restore::preamble`]).
    pub preamble: Vec<u8>,
}

impl PaneOptions {
    /// PowerShell 7 si está instalado; si no, Windows PowerShell. Envuelve el `prompt` (el del perfil
    /// del usuario, si lo hay) para que además informe la carpeta actual con OSC 9;9, como Windows
    /// Terminal, y las marcas de prompt OSC 133; lo que el usuario ve no cambia.
    pub fn default_shell(size: GridSize) -> Self {
        #[cfg(not(windows))]
        {
            // Linux/Mac (ajustes v0.2): el shell del usuario ($SHELL), con sesión de login.
            let program = std::env::var("SHELL")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "/bin/bash".into());
            Self {
                program,
                args: vec!["-l".into()],
                cwd: None,
                size,
                env: Vec::new(),
                preamble: Vec::new(),
            }
        }
        #[cfg(windows)]
        Self::powershell(size)
    }

    /// Opciones para la línea de comando del shell de una sesión (`None` = el predeterminado). Ver
    /// [`crate::shells`].
    pub fn for_shell(line: Option<&str>, size: GridSize) -> Self {
        let Some(line) = line.map(str::trim).filter(|l| !l.is_empty()) else {
            return Self::default_shell(size);
        };
        let (program, args) = crate::shells::program_and_args(line, std::path::Path::is_file);
        // Un PowerShell sin argumentos propios: con la integración (OSC 133, carpeta).
        #[cfg(windows)]
        {
            let stem = std::path::Path::new(&program)
                .file_stem()
                .map(|s| s.to_string_lossy().to_ascii_lowercase());
            if args.is_empty() && matches!(stem.as_deref(), Some("pwsh" | "powershell")) {
                return Self {
                    program,
                    ..Self::powershell(size)
                };
            }
        }
        Self {
            preamble: Vec::new(),
            program,
            args,
            cwd: None,
            size,
            env: Vec::new(),
        }
    }

    #[cfg(windows)]
    fn powershell(size: GridSize) -> Self {
        let program = if find_in_path("pwsh.exe") {
            "pwsh.exe"
        } else {
            "powershell.exe"
        };
        Self {
            preamble: Vec::new(),
            program: program.into(),
            args: vec![
                "-NoLogo".into(),
                "-NoExit".into(),
                "-Command".into(),
                PROMPT_HOOK.into(),
            ],
            cwd: None,
            size,
            env: Vec::new(),
        }
    }
}

/// Script de `-Command`: sin comillas dobles (para no depender de cómo cada PowerShell parte la línea
/// de comandos). Envuelve el `prompt` original (el del perfil del usuario, si lo hay); lo que el
/// usuario ve no cambia. Al texto del prompt le agrega, invisibles:
/// - `ESC ] 133 ; D ; <código> ESC \` si terminó un comando desde el prompt anterior (`Get-History`
///   cambió; el primer prompt no cuenta: el propio `-Command` puede entrar al historial); el código
///   es 0 si `$?` es verdadero, si no `$LASTEXITCODE` (o 1),
/// - `ESC ] 9 ; 9 ; "<carpeta>" ESC \` (carpeta actual, como Windows Terminal),
/// - `ESC ] 133 ; A ESC \` antes del prompt y `ESC ] 133 ; B ESC \` después: ahí empieza lo que
///   escribe el usuario (ver [`crate::shell`]).
#[cfg_attr(not(windows), allow(dead_code))]
const PROMPT_HOOK: &str = concat!(
    "$global:__kunturPrompt = $function:prompt; $global:__kunturId = -1; ",
    "function global:prompt { ",
    "$ok = $?; $c = $global:LASTEXITCODE; ",
    "$e = [string][char]27; $t = $e + '\\'; $d = ''; $w = ''; ",
    "$h = [int](Get-History -Count 1).Id; $p = $global:__kunturId; $global:__kunturId = $h; ",
    "if ($p -ge 0 -and $h -ne $p) { ",
    "$n = if ($ok) { 0 } elseif ($c) { $c } else { 1 }; ",
    "$d = $e + ']133;D;' + $n + $t } ",
    "$l = $executionContext.SessionState.Path.CurrentLocation; ",
    "$o = (& $global:__kunturPrompt) -join ''; ",
    "if ($l.Provider.Name -eq 'FileSystem') { ",
    "$q = [string][char]34; $w = $e + ']9;9;' + $q + $l.ProviderPath + $q + $t } ",
    "$d + $w + $e + ']133;A' + $t + $o + $e + ']133;B' + $t }"
);

#[cfg_attr(not(windows), allow(dead_code))]
fn find_in_path(exe: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file()))
}

/// Comando y salida de un bloque (ver [`Pane::block_text`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockText {
    pub command: String,
    pub output: String,
    pub exit: Option<i32>,
    /// Cuánto tardó el comando.
    pub duration: Option<std::time::Duration>,
}

/// Un programa conectado a su emulador: local (`ConPTY`) o remoto (cualquier [`Transport`]).
pub struct Pane {
    emulator: Arc<Mutex<Emulator>>,
    transport: Arc<dyn Transport>,
    exited: Arc<AtomicBool>,
    title: Arc<Mutex<Option<String>>>,
    clipboard: Arc<Mutex<Option<String>>>,
    cwd: Arc<Mutex<Option<PathBuf>>>,
    last_output: Arc<Mutex<Instant>>,
    agent_signal: Arc<Mutex<Option<AgentSignal>>>,
    shell: Arc<Mutex<ShellState>>,
    /// Progreso del programa (OSC 9;4).
    progress: Arc<Mutex<Option<Progress>>>,
    /// `ConPTY` pidió `win32-input-mode` (ver [`crate::keys::encode_key_for`]).
    win32_input: Arc<AtomicBool>,
    /// Sonó la campana (BEL) y la UI todavía no lo vio.
    bell: Arc<AtomicBool>,
    /// Prompts enviados al agente (hooks u OSC 7501 con `prompt=`), para la barra de desplazamiento.
    prompts: Arc<Mutex<PromptMarks>>,
}

/// El transporte es un `dyn Transport`: se muestra si el programa sigue vivo y su carpeta.
impl std::fmt::Debug for Pane {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pane")
            .field("exited", &self.exited.load(Ordering::SeqCst))
            .field("cwd", &self.cwd.lock().ok().and_then(|c| c.clone()))
            .finish_non_exhaustive()
    }
}

/// Aviso de salida nueva, compartido por el hilo lector y el del modo 2026.
type OnChange = Arc<Mutex<Box<dyn Fn() + Send>>>;

fn notify(on_change: &OnChange) {
    (on_change.lock().expect("mutex envenenado: otro hilo entró en pánico"))();
}

/// Adónde van las respuestas y avisos del emulador.
struct Outputs {
    transport: Arc<dyn Transport>,
    clipboard: Arc<Mutex<Option<String>>>,
    title: Arc<Mutex<Option<String>>>,
    bell: Arc<AtomicBool>,
}

/// Atiende los eventos del emulador: respuestas al programa, portapapeles (OSC 52), título y
/// campana.
fn dispatch_events(
    events: Vec<Event>,
    transport: &Arc<dyn Transport>,
    clipboard: &Mutex<Option<String>>,
    title: &Mutex<Option<String>>,
    bell: &AtomicBool,
) {
    for event in events {
        match event {
            // Respuestas que el programa pidió (posición del cursor, atributos…).
            Event::PtyWrite(s) => {
                let _ = transport.write(s.as_bytes());
            }
            Event::ClipboardStore(_, text) => {
                *clipboard.lock().expect("mutex envenenado: otro hilo entró en pánico") = Some(text);
            }
            Event::Title(t) => {
                *title.lock().expect("mutex envenenado: otro hilo entró en pánico") = Some(t);
            }
            Event::Bell => bell.store(true, Ordering::SeqCst),
            _ => {}
        }
    }
}

/// Espera a que venza la actualización sincronizada abierta y, si el programa no la cerró, dibuja
/// lo que quedó guardado. El hilo lector no puede hacerlo: está bloqueado leyendo.
fn watch_sync(emulator: Arc<Mutex<Emulator>>, armed: &Arc<AtomicBool>, out: Outputs, on_change: OnChange) {
    let flag = Arc::clone(armed);
    let spawned = thread::Builder::new().name("kuntur-sync-2026".into()).spawn(move || {
        loop {
            let deadline = emulator
                .lock()
                .expect("mutex envenenado: otro hilo entró en pánico")
                .sync_deadline();
            let Some(deadline) = deadline else { break };
            thread::sleep(deadline.saturating_duration_since(Instant::now()));
            let events = {
                let mut emu = emulator.lock().expect("mutex envenenado: otro hilo entró en pánico");
                if !emu.flush_expired_sync() {
                    // Se cerró (o empezó otra): volver a mirar el plazo.
                    continue;
                }
                emu.take_events()
            };
            dispatch_events(events, &out.transport, &out.clipboard, &out.title, &out.bell);
            notify(&on_change);
        }
        flag.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        armed.store(false, Ordering::SeqCst);
    }
}

impl Pane {
    /// Abre el programa en un PTY local. `on_change` se llama (desde otro hilo) cada vez que hay
    /// salida nueva.
    pub fn spawn(opts: &PaneOptions, on_change: impl Fn() + Send + 'static) -> anyhow::Result<Pane> {
        let pair = native_pty_system().openpty(opts.size.into())?;

        let mut cmd = CommandBuilder::new(&opts.program);
        // portable-pty arma el entorno releyendo el registro y SUMA el PATH del sistema y del usuario.
        // Con PATH grandes supera los 32.767 caracteres y Windows no deja lanzar procesos desde el
        // shell ("no hay suficientes recursos de memoria"). Usamos exactamente el entorno de Kuntur.
        cmd.env_clear();
        for (key, value) in std::env::vars_os() {
            cmd.env(key, value);
        }
        cmd.args(&opts.args);
        if let Some(dir) = &opts.cwd {
            cmd.cwd(dir);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Kuntur");
        for (key, value) in &opts.env {
            cmd.env(key, value);
        }

        let child = pair.slave.spawn_command(cmd)?;
        drop(pair.slave);

        let reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let transport = Arc::new(LocalPty::new(pair.master, writer, child));
        Self::start(transport, reader, opts.size, &opts.preamble, on_change)
    }

    /// Conecta un emulador nuevo a un transporte cualquiera: `reader` trae la salida del programa
    /// (su fin = el programa terminó) y `transport` lleva las teclas, el tamaño y las respuestas.
    pub fn with_transport(
        transport: Arc<dyn Transport>,
        reader: Box<dyn Read + Send>,
        size: GridSize,
        on_change: impl Fn() + Send + 'static,
    ) -> anyhow::Result<Pane> {
        Self::start(transport, reader, size, &[], on_change)
    }

    /// Como [`Self::with_transport`], con `preamble` ya en el emulador antes del lector.
    fn start(
        transport: Arc<dyn Transport>,
        mut reader: Box<dyn Read + Send>,
        size: GridSize,
        preamble: &[u8],
        on_change: impl Fn() + Send + 'static,
    ) -> anyhow::Result<Pane> {
        let mut first = Emulator::new(size);
        if !preamble.is_empty() {
            first.feed(preamble);
        }
        let emulator = Arc::new(Mutex::new(first));
        let exited = Arc::new(AtomicBool::new(false));
        let title = Arc::new(Mutex::new(None));
        let clipboard = Arc::new(Mutex::new(None));
        let cwd = Arc::new(Mutex::new(None));
        let last_output = Arc::new(Mutex::new(Instant::now()));
        let agent_signal = Arc::new(Mutex::new(None));
        let prompts = Arc::new(Mutex::new(PromptMarks::default()));
        let shell = Arc::new(Mutex::new(ShellState::default()));
        let win32_input = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(None));
        let bell = Arc::new(AtomicBool::new(false));
        // También lo llama el hilo del modo 2026: `on_change` no tiene por qué ser `Sync`.
        let on_change: OnChange = Arc::new(Mutex::new(Box::new(on_change)));
        // Hay un hilo esperando que venza una actualización sincronizada (modo 2026).
        let sync_watch = Arc::new(AtomicBool::new(false));

        {
            let win32_input = Arc::clone(&win32_input);
            let progress = Arc::clone(&progress);
            let agent_signal = Arc::clone(&agent_signal);
            let prompts = Arc::clone(&prompts);
            let shell = Arc::clone(&shell);
            let bell = Arc::clone(&bell);
            let (emulator, transport, exited, title, clipboard, cwd, last_output) = (
                Arc::clone(&emulator),
                Arc::clone(&transport),
                Arc::clone(&exited),
                Arc::clone(&title),
                Arc::clone(&clipboard),
                Arc::clone(&cwd),
                Arc::clone(&last_output),
            );
            thread::Builder::new().name("kuntur-pty-lector".into()).spawn(move || {
                let mut buf = vec![0u8; 64 * 1024];
                let mut scanner = CwdScanner::new();
                loop {
                    let n = match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    *last_output.lock().expect("mutex envenenado: otro hilo entró en pánico") = Instant::now();
                    if let Some(on) = crate::keys::win32_input_mode_change(&buf[..n]) {
                        win32_input.store(on, Ordering::SeqCst);
                    }
                    // Antes del emulador y sin tocar los bytes, un único escáner: carpeta nueva
                    // (OSC 7 / 9;9), marcas de shell (OSC 133) y estado de un agente (OSC 7501). El
                    // emulador se alimenta por tramos para saber dónde quedó el cursor en cada marca.
                    let chunk = &buf[..n];
                    let events = {
                        let mut emu = emulator.lock().expect("mutex envenenado: otro hilo entró en pánico");
                        let mut fed = 0;
                        for (end, ev) in scanner.feed_events(chunk) {
                            match ev {
                                OscEvent::Cwd(dir) => {
                                    *cwd.lock().expect("mutex envenenado: otro hilo entró en pánico") =
                                        Some(PathBuf::from(dir));
                                }
                                OscEvent::Mark(mark) => {
                                    emu.feed(&chunk[fed..end]);
                                    fed = end;
                                    // Volvió el prompt: si un programa que se cerró mal dejó el
                                    // mouse encendido, se apaga (si no, el shell recibe sus
                                    // movimientos como texto).
                                    if mark == crate::shell::ShellMark::PromptStart {
                                        emu.mouse_off_if_on();
                                    }
                                    // Terminó el comando: su progreso también (aunque lo hayan
                                    // interrumpido sin quitarlo).
                                    if matches!(mark, crate::shell::ShellMark::CommandEnd(_)) {
                                        *progress.lock().expect("mutex envenenado: otro hilo entró en pánico") = None;
                                    }
                                    shell
                                        .lock()
                                        .expect("mutex envenenado: otro hilo entró en pánico")
                                        .apply(mark, emu.cursor_abs());
                                }
                                OscEvent::Progress(req) => {
                                    let mut p = progress.lock().expect("mutex envenenado: otro hilo entró en pánico");
                                    *p = req.apply(*p);
                                }
                                OscEvent::Agent(signal) => {
                                    // Un prompt al agente: se marca donde quedó el cursor.
                                    if let Some(text) = &signal.prompt {
                                        emu.feed(&chunk[fed..end]);
                                        fed = end;
                                        prompts
                                            .lock()
                                            .expect("mutex envenenado: otro hilo entró en pánico")
                                            .push(emu.cursor_abs().line, text);
                                    }
                                    *agent_signal
                                        .lock()
                                        .expect("mutex envenenado: otro hilo entró en pánico") = Some(signal);
                                }
                            }
                        }
                        emu.feed(&chunk[fed..]);
                        if emu.sync_deadline().is_some() && !sync_watch.swap(true, Ordering::SeqCst) {
                            watch_sync(
                                Arc::clone(&emulator),
                                &sync_watch,
                                Outputs {
                                    transport: Arc::clone(&transport),
                                    clipboard: Arc::clone(&clipboard),
                                    title: Arc::clone(&title),
                                    bell: Arc::clone(&bell),
                                },
                                Arc::clone(&on_change),
                            );
                        }
                        emu.take_events()
                    };
                    dispatch_events(events, &transport, &clipboard, &title, &bell);
                    notify(&on_change);
                }
                exited.store(true, Ordering::SeqCst);
                notify(&on_change);
            })?;
        }

        Ok(Pane {
            emulator,
            transport,
            exited,
            title,
            clipboard,
            cwd,
            last_output,
            agent_signal,
            shell,
            progress,
            win32_input,
            bell,
            prompts,
        })
    }

    /// El usuario mandó un prompt al agente (evento de los hooks): se marca la línea del cursor.
    pub fn add_prompt_mark(&self, text: &str) {
        let line = self.with_emulator(|e| e.cursor_abs().line);
        self.prompts
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .push(line, text);
    }

    /// Copia de las marcas de prompts (para la vista previa).
    pub fn prompt_marks(&self) -> Vec<PromptMark> {
        self.prompts
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .iter()
            .cloned()
            .collect()
    }

    /// ¿Sonó la campana desde la última vez que se preguntó?
    pub fn take_bell(&self) -> bool {
        self.bell.swap(false, Ordering::SeqCst)
    }

    /// `ConPTY` pidió `win32-input-mode`: las teclas que VT no distingue se pueden mandar completas.
    /// Progreso que informó el programa (OSC 9;4), si hay.
    pub fn progress(&self) -> Option<Progress> {
        *self
            .progress
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
    }

    pub fn win32_input(&self) -> bool {
        self.win32_input.load(Ordering::SeqCst)
    }

    /// Envía bytes al programa (teclas).
    pub fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
        self.transport.write(bytes)
    }

    /// Pega texto respetando el modo bracketed paste del programa.
    pub fn paste(&self, text: &str) -> std::io::Result<()> {
        let bracketed = self
            .emulator
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .mode()
            .contains(TermMode::BRACKETED_PASTE);
        self.write(&paste_bytes(text, bracketed))
    }

    pub fn resize(&self, size: GridSize) -> anyhow::Result<()> {
        self.transport.resize(size)?;
        self.emulator
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .resize(size);
        Ok(())
    }

    /// Texto de lo que se ve y del historial reciente, para guardarlo al cerrar (idea 20). `None`
    /// con un programa a pantalla completa (vim, htop): esa pantalla no tiene sentido sin él.
    pub fn saved_text(&self) -> Option<String> {
        self.with_emulator(|e| {
            if e.mode().contains(alacritty_terminal::term::TermMode::ALT_SCREEN) {
                return None;
            }
            let last = e.last_abs_line();
            let span = i64::try_from(crate::restore::MAX_LINES * 2).unwrap_or(i64::MAX);
            let first = last.saturating_sub(span).max(0);
            crate::restore::trim_saved(&e.text_of_lines(first, last))
        })
    }

    /// Acceso al emulador (selección, scroll, captura de pantalla).
    pub fn with_emulator<R>(&self, f: impl FnOnce(&mut Emulator) -> R) -> R {
        f(&mut self
            .emulator
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico"))
    }

    /// Texto que un programa pidió copiar con OSC 52 (la UI lo pasa al portapapeles de Windows).
    pub fn take_clipboard_request(&self) -> Option<String> {
        self.clipboard
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .take()
    }

    pub fn title(&self) -> Option<String> {
        self.title
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .clone()
    }

    /// PID del programa (el shell de la sesión); `None` si es remoto.
    pub fn pid(&self) -> Option<u32> {
        self.transport.pid()
    }

    /// Carpeta actual informada por el shell (OSC 7 / OSC 9;9); `None` hasta el primer aviso.
    pub fn cwd(&self) -> Option<PathBuf> {
        self.cwd
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .clone()
    }

    /// Último estado de agente informado por OSC 7501 desde la llamada anterior (y lo olvida).
    pub fn take_agent_signal(&self) -> Option<AgentSignal> {
        self.agent_signal
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .take()
    }

    /// Estado de la integración de shell (OSC 133).
    pub fn shell_state(&self) -> ShellState {
        self.shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .clone()
    }

    /// Barra de desplazamiento: historial, pantalla y una marca por comando.
    pub fn scroll_map(&self) -> crate::ScrollMap {
        let starts: Vec<(i64, Option<i32>)> = self
            .shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .blocks
            .iter()
            .map(|b| (b.start, b.exit))
            .collect();
        let prompts: Vec<i64> = self
            .prompts
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .iter()
            .map(|m| m.line)
            .collect();
        self.with_emulator(|e| {
            let mut map = e.scroll_map(&starts);
            map.prompts = prompts
                .into_iter()
                .filter_map(|l| usize::try_from(l).ok().filter(|&l| l < map.total))
                .collect();
            map
        })
    }

    /// Desplaza el historial para que `line` (desde la más vieja, como en [`crate::ScrollMap`])
    /// quede arriba de la pantalla.
    pub fn scroll_to_line(&self, line: usize) {
        self.with_emulator(|e| e.scroll_to_abs_line(i64::try_from(line).unwrap_or(i64::MAX)));
    }

    /// Lo que el usuario lleva escrito en el prompt; `None` si el shell no está esperando entrada
    /// (corre un comando, `claude`, `vim`…), si no informa marcas OSC 133 o si no se puede leer.
    pub fn prompt_input(&self) -> Option<InputLine> {
        let start = self
            .shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .at_input()?;
        self.with_emulator(|e| e.input_since(start))
    }

    /// El usuario envió la línea con Enter: desde aquí corre un comando (marca `C` de Kuntur).
    pub fn mark_command_start(&self) {
        let command = self.prompt_input().map(|l| l.text);
        let at = self.with_emulator(|e| e.cursor_abs());
        let mut shell = self.shell.lock().expect("mutex envenenado: otro hilo entró en pánico");
        if shell.phase == ShellPhase::Input {
            shell.command_sent(at, command);
        }
    }

    /// Bloque (comando terminado) que contiene la línea absoluta `line`.
    pub fn block_at_line(&self, line: i64) -> Option<Block> {
        self.shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .blocks
            .iter()
            .rev()
            .find(|b| (b.start..=b.end).contains(&line))
            .cloned()
    }

    /// Los comandos terminados y el que corre ahora (su primera línea y cuánto lleva).
    pub fn blocks_and_running(&self) -> (Vec<Block>, Option<(i64, Duration)>) {
        let shell = self.shell.lock().expect("mutex envenenado: otro hilo entró en pánico");
        (shell.blocks.clone(), shell.running(std::time::Instant::now()))
    }

    /// Pliega o despliega la salida del comando que empieza en `start` (ver [`crate::fold`]).
    /// `None` si no hay tal comando o no tuvo salida; si no, si quedó plegado.
    pub fn toggle_fold(&self, start: i64) -> Option<bool> {
        self.shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .toggle_fold(start)
    }

    /// Pliega o despliega todos los comandos.
    pub fn set_all_folded(&self, folded: bool) {
        self.shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .set_all_folded(folded);
    }

    /// Línea absoluta que va en cada fila de la pantalla, saltando la salida de los comandos
    /// plegados. Sin pliegues (o con un programa a pantalla completa o que usa el mouse) es la
    /// pantalla del emulador tal cual.
    pub fn view_lines(&self) -> Vec<Option<i64>> {
        let hidden = self
            .shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .hidden();
        self.with_emulator(|e| view_of(e, &hidden))
    }

    /// La pantalla lista para dibujar, con los pliegues aplicados.
    pub fn capture(&self, palette: &crate::Palette) -> crate::Screen {
        self.capture_folding(palette, None)
    }

    /// Como [`Self::capture`], con un bloque a medio plegar o desplegar (la animación; ver
    /// [`crate::fold::partially_hidden`]).
    pub fn capture_folding(&self, palette: &crate::Palette, folding: Option<crate::fold::Folding>) -> crate::Screen {
        let hidden = self
            .shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .hidden();
        // Un solo bloqueo del emulador por cuadro: las líneas visibles, el cursor y la copia salen
        // del mismo estado (si el PTY desplaza la pantalla entre dos bloqueos, no concordarían).
        // Con el emulador bloqueado, solo la copia cruda; los colores y enlaces se resuelven después
        // para no frenar al lector del PTY (idea 17).
        let raw = self.with_emulator(|e| {
            let lines = match folding {
                None => view_of(e, &hidden),
                Some(f) => {
                    let rows = e.term().screen_lines();
                    view_of(
                        e,
                        &crate::fold::partially_hidden(&hidden, f, rows, e.display_offset() == 0),
                    )
                }
            };
            e.search_refresh_throttled();
            crate::screen::RawScreen::copy(e, lines)
        });
        raw.resolve(palette)
    }

    /// Desplaza el historial `lines` líneas visibles (positivo = hacia arriba), saltando la
    /// salida de los comandos plegados.
    pub fn scroll_lines(&self, lines: i32) {
        let hidden = self
            .shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .hidden();
        self.with_emulator(|e| {
            if hidden.is_empty() {
                e.scroll(lines);
                return;
            }
            let Some(top) = view_of(e, &hidden).into_iter().flatten().next() else {
                return;
            };
            let last = e.last_abs_line();
            let target = crate::fold::step(&hidden, top, -i64::from(lines), last);
            e.scroll_to_abs_line(target);
        });
    }

    /// El último bloque (el comando terminado más reciente).
    pub fn last_block(&self) -> Option<Block> {
        self.shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .blocks
            .last()
            .cloned()
    }

    /// Comando y salida de un bloque, como texto.
    pub fn block_text(&self, block: &Block) -> BlockText {
        self.with_emulator(|e| {
            let command = block.command.clone().unwrap_or_else(|| match block.input {
                Some(from) => e.text_from(from, block.output - 1),
                None => e.text_of_lines(block.start, block.output - 1),
            });
            BlockText {
                command,
                output: e.text_of_lines(block.output, block.end),
                exit: block.exit,
                duration: block.duration,
            }
        })
    }

    /// Lleva arriba de la pantalla el comando anterior (`older`) o el siguiente al que está arriba
    /// ahora. Sin siguiente, vuelve al final. `false` si no hay bloques.
    pub fn jump_to_block(&self, older: bool) -> bool {
        let starts: Vec<i64> = self
            .shell
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .blocks
            .iter()
            .map(|b| b.start)
            .collect();
        if starts.is_empty() {
            return false;
        }
        self.with_emulator(|e| {
            let top = e.top_abs_line();
            let target = if older {
                starts.iter().rev().find(|&&s| s < top).copied()
            } else {
                starts.iter().find(|&&s| s > top).copied()
            };
            match target {
                Some(line) => e.scroll_to_abs_line(line),
                None if older => e.scroll_to_abs_line(starts[0]),
                None => {
                    let offset = i32::try_from(e.display_offset()).unwrap_or(i32::MAX);
                    e.scroll(-offset);
                }
            }
        });
        true
    }

    /// Tiempo desde la última salida del programa.
    pub fn last_output_age(&self) -> Duration {
        self.last_output
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .elapsed()
    }

    pub fn has_exited(&self) -> bool {
        self.exited.load(Ordering::SeqCst) || self.transport.has_exited()
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.transport.kill();
    }
}

/// Ver [`Pane::view_lines`].
fn view_of(e: &Emulator, hidden: &[(i64, i64)]) -> Vec<Option<i64>> {
    let rows = e.term().screen_lines();
    let top = e.top_abs_line();
    let full_screen = e.mode().contains(TermMode::ALT_SCREEN) || e.mouse_mode().report != crate::MouseReporting::Off;
    if hidden.is_empty() || full_screen {
        return (0..rows)
            .map(|r| Some(top + i64::try_from(r).unwrap_or(i64::MAX)))
            .collect();
    }
    let anchor = (e.display_offset() > 0).then_some(top);
    crate::fold::view_lines(hidden, e.last_abs_line(), rows, anchor)
}

#[cfg(test)]
mod transport_tests {
    use super::*;

    /// Transporte falso: guarda lo escrito y los tamaños.
    #[derive(Default)]
    struct Recorder {
        written: Mutex<Vec<u8>>,
        sizes: Mutex<Vec<GridSize>>,
        killed: AtomicBool,
    }

    impl Transport for Recorder {
        fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
            self.written
                .lock()
                .expect("mutex envenenado: otro hilo entró en pánico")
                .extend_from_slice(bytes);
            Ok(())
        }
        fn resize(&self, size: GridSize) -> anyhow::Result<()> {
            self.sizes
                .lock()
                .expect("mutex envenenado: otro hilo entró en pánico")
                .push(size);
            Ok(())
        }
        fn kill(&self) {
            self.killed.store(true, Ordering::SeqCst);
        }
    }

    fn wait(cond: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if cond() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// BEL (`\a`) suelto es la campana: se avisa una vez (la UI parpadea). El BEL que cierra un OSC
    /// (título, carpeta) no cuenta.
    #[test]
    fn la_campana_se_avisa_una_vez() {
        let rec = Arc::new(Recorder::default());
        let salida = b"\x1b]0;titulo\x07listo\x07".to_vec();
        let pane = Pane::with_transport(
            Arc::<Recorder>::clone(&rec),
            Box::new(std::io::Cursor::new(salida)),
            GridSize::new(80, 24),
            || {},
        )
        .unwrap();
        assert!(wait(|| pane.has_exited()));
        assert!(pane.take_bell(), "sonó la campana");
        assert!(!pane.take_bell(), "ya se avisó");

        let sin_campana = Pane::with_transport(
            Arc::<Recorder>::clone(&rec),
            Box::new(std::io::Cursor::new(b"\x1b]0;solo titulo\x07".to_vec())),
            GridSize::new(80, 24),
            || {},
        )
        .unwrap();
        assert!(wait(|| sin_campana.has_exited()));
        assert!(!sin_campana.take_bell());
    }

    #[test]
    fn un_transporte_cualquiera_alimenta_el_emulador() {
        let rec = Arc::new(Recorder::default());
        // Texto, la carpeta por OSC 7 (como un bash remoto) y una consulta de posición del cursor.
        let salida = b"hola remoto\r\n\x1b]7;file://servidor/var/www\x07\x1b[6n".to_vec();
        let pane = Pane::with_transport(
            Arc::<Recorder>::clone(&rec),
            Box::new(std::io::Cursor::new(salida)),
            GridSize::new(80, 24),
            || {},
        )
        .unwrap();
        assert!(wait(|| pane.has_exited()), "el fin del lector termina el panel");
        assert!(pane.with_emulator(|e| e.contains_text("hola remoto")));
        assert_eq!(pane.cwd().as_deref(), Some(std::path::Path::new("/var/www")));
        assert_eq!(pane.pid(), None);
        // La respuesta del emulador (posición del cursor) vuelve por el transporte.
        assert!(
            String::from_utf8_lossy(&rec.written.lock().expect("mutex envenenado: otro hilo entró en pánico"))
                .contains('R')
        );
        pane.write(b"ls\r").unwrap();
        assert!(
            rec.written
                .lock()
                .expect("mutex envenenado: otro hilo entró en pánico")
                .ends_with(b"ls\r")
        );
        pane.resize(GridSize::new(100, 30)).unwrap();
        assert_eq!(
            rec.sizes
                .lock()
                .expect("mutex envenenado: otro hilo entró en pánico")
                .as_slice(),
            &[GridSize::new(100, 30)]
        );
        drop(pane);
        assert!(
            rec.killed.load(Ordering::SeqCst),
            "cerrar el panel cierra el transporte"
        );
    }

    /// Ajustes v0.2.2: un programa a pantalla completa activa el mouse y se cierra mal (sin
    /// apagarlo); cuando el shell vuelve a mostrar el prompt (OSC 133;A), Kuntur lo apaga.
    #[test]
    fn al_volver_el_prompt_se_apaga_el_mouse_que_quedo_encendido() {
        let rec = Arc::new(Recorder::default());
        let salida = b"\x1b[?1003h\x1b[?1006hprograma\r\n\x1b]133;A\x1b\\PS C:\\> \x1b]133;B\x1b\\".to_vec();
        let pane = Pane::with_transport(
            rec,
            Box::new(std::io::Cursor::new(salida)),
            GridSize::new(80, 24),
            || {},
        )
        .unwrap();
        assert!(wait(|| pane.has_exited()));
        assert!(pane.with_emulator(|e| e.contains_text("PS C:")));
        assert_eq!(
            pane.with_emulator(|e| e.mouse_mode().report),
            crate::mouse::MouseReporting::Off
        );
    }

    /// Sin marca de prompt (un programa sigue corriendo), el mouse que pidió se respeta.
    #[test]
    fn sin_prompt_el_mouse_del_programa_se_respeta() {
        let rec = Arc::new(Recorder::default());
        let salida = b"\x1b[?1003h\x1b[?1006hhtop corriendo".to_vec();
        let pane = Pane::with_transport(
            rec,
            Box::new(std::io::Cursor::new(salida)),
            GridSize::new(80, 24),
            || {},
        )
        .unwrap();
        assert!(wait(|| pane.has_exited()));
        assert_eq!(
            pane.with_emulator(|e| e.mouse_mode().report),
            crate::mouse::MouseReporting::Motion
        );
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;

    fn wait_for(pane: &Pane, needle: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if pane.with_emulator(|e| e.contains_text(needle)) {
                return true;
            }
            thread::sleep(Duration::from_millis(50));
        }
        false
    }

    #[test]
    fn ejecuta_un_programa_y_muestra_su_salida() {
        let opts = PaneOptions {
            preamble: Vec::new(),
            program: "cmd.exe".into(),
            args: vec!["/c".into(), "echo hola-kuntur".into()],
            cwd: None,
            size: GridSize::new(80, 24),
            env: Vec::new(),
        };
        let pane = Pane::spawn(&opts, || {}).expect("no se pudo abrir el PTY");
        assert!(wait_for(&pane, "hola-kuntur"));
    }

    #[test]
    fn envia_teclas_a_un_shell_interactivo() {
        let opts = PaneOptions {
            preamble: Vec::new(),
            program: "cmd.exe".into(),
            args: vec!["/q".into(), "/k".into(), "prompt $G".into()],
            cwd: None,
            size: GridSize::new(80, 24),
            env: Vec::new(),
        };
        let pane = Pane::spawn(&opts, || {}).unwrap();
        pane.write(b"echo teclado-ok\r").unwrap();
        assert!(wait_for(&pane, "teclado-ok"));
    }

    fn wait_cwd(pane: &Pane) -> Option<PathBuf> {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if let Some(dir) = pane.cwd() {
                return Some(dir);
            }
            thread::sleep(Duration::from_millis(50));
        }
        None
    }

    #[test]
    fn la_carpeta_actual_llega_por_osc_9_9() {
        let opts = PaneOptions {
            preamble: Vec::new(),
            program: "cmd.exe".into(),
            args: vec!["/c".into(), "echo \x1b]9;9;C:\\Windows\x07listo-osc".into()],
            cwd: None,
            size: GridSize::new(80, 24),
            env: Vec::new(),
        };
        let pane = Pane::spawn(&opts, || {}).unwrap();
        assert!(pane.pid().is_some_and(|p| p > 0));
        assert_eq!(wait_cwd(&pane).as_deref(), Some(std::path::Path::new(r"C:\Windows")));
        assert!(wait_for(&pane, "listo-osc"));
        assert!(
            !pane.with_emulator(|e| e.contains_text("9;9")),
            "la secuencia no se ve en pantalla"
        );
        assert!(pane.last_output_age() < Duration::from_secs(10));
    }

    /// El shell elegido en el menú: cualquier PowerShell sin argumentos lleva la integración (OSC
    /// 133 y carpeta); los demás, su línea tal cual.
    #[cfg(windows)]
    #[test]
    fn opciones_para_el_shell_elegido() {
        let size = GridSize::new(80, 24);
        let o = PaneOptions::for_shell(Some("pwsh.exe"), size);
        assert_eq!(o.program, "pwsh.exe");
        assert!(o.args.iter().any(|a| a == "-NoExit"));
        let o = PaneOptions::for_shell(Some(r#""C:\Program Files\PowerShell\7\pwsh.exe""#), size);
        assert_eq!(o.program, r"C:\Program Files\PowerShell\7\pwsh.exe");
        assert!(o.args.iter().any(|a| a == "-NoExit"));
        let o = PaneOptions::for_shell(Some("wsl.exe -d Ubuntu"), size);
        assert_eq!(o.program, "wsl.exe");
        assert_eq!(o.args, ["-d", "Ubuntu"]);
        let o = PaneOptions::for_shell(Some("powershell.exe -NoProfile"), size);
        assert_eq!(o.args, ["-NoProfile"], "con argumentos propios, se respetan");
        assert_eq!(PaneOptions::for_shell(None, size), PaneOptions::default_shell(size));
        assert_eq!(
            PaneOptions::for_shell(Some("  "), size),
            PaneOptions::default_shell(size)
        );
    }

    /// Una línea del menú de shells con argumentos abre el programa con ellos.
    #[cfg(windows)]
    #[test]
    fn abre_un_shell_desde_su_linea_de_comando() {
        let opts = PaneOptions::for_shell(Some("cmd.exe /k echo hola-desde-cmd"), GridSize::new(80, 10));
        let pane = Pane::spawn(&opts, || {}).unwrap();
        assert!(wait_until(|| pane.with_emulator(|e| e.contains_text("hola-desde-cmd"))));
    }

    #[test]
    fn el_shell_por_defecto_informa_su_carpeta() {
        let dir = std::env::current_dir().unwrap();
        let mut opts = PaneOptions::default_shell(GridSize::new(120, 30));
        assert!(opts.args.iter().any(|a| a == "-NoExit"));
        opts.cwd = Some(dir.clone());
        let pane = Pane::spawn(&opts, || {}).unwrap();
        let got = wait_cwd(&pane).expect("PowerShell no informó la carpeta");
        let norm = |p: &std::path::Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
        assert_eq!(norm(&got), norm(&dir));
        assert!(
            !pane.with_emulator(|e| e.contains_text("9;9")),
            "el prompt no debe mostrar la secuencia"
        );
    }

    /// El mismo script en Windows PowerShell 5.1 (el que se usa si no hay pwsh), que parte la línea de
    /// comandos distinto.
    #[test]
    fn el_script_del_prompt_sirve_en_windows_powershell() {
        let dir = std::env::current_dir().unwrap();
        let mut opts = PaneOptions::default_shell(GridSize::new(120, 30));
        opts.program = "powershell.exe".into();
        opts.args.insert(1, "-NoProfile".into());
        opts.cwd = Some(dir.clone());
        let pane = Pane::spawn(&opts, || {}).unwrap();
        let got = wait_cwd(&pane).expect("Windows PowerShell no informó la carpeta");
        assert!(
            got.to_string_lossy()
                .eq_ignore_ascii_case(dir.to_string_lossy().trim_end_matches('\\'))
        );
        assert!(wait_for(&pane, "PS "), "el prompt por defecto sigue visible");
    }

    fn wait_until(mut f: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if f() {
                return true;
            }
            thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// OSC 133 de verdad a través de `ConPTY` con Windows PowerShell 5.1: Kuntur sabe dónde empieza
    /// la entrada, lee lo escrito y recibe el código de salida del comando.
    #[test]
    fn powershell_marca_el_prompt_con_osc_133() {
        let mut opts = PaneOptions::default_shell(GridSize::new(120, 30));
        opts.program = "powershell.exe".into();
        opts.args.insert(1, "-NoProfile".into());
        opts.cwd = Some(std::env::current_dir().unwrap());
        let pane = Pane::spawn(&opts, || {}).unwrap();
        assert!(
            wait_until(|| pane.prompt_input().is_some()),
            "no llegó la marca B: {:?}",
            pane.shell_state()
        );
        assert_eq!(
            pane.prompt_input().unwrap().text,
            "",
            "la entrada empieza vacía (sin el prompt)"
        );
        pane.write(b"echo kuntur-133").unwrap();
        assert!(wait_until(|| pane
            .prompt_input()
            .is_some_and(|l| l.text == "echo kuntur-133")));
        let l = pane.prompt_input().unwrap();
        assert!(l.at_end);
        assert!(!pane.with_emulator(|e| e.contains_text("133;")), "las marcas no se ven");

        pane.mark_command_start();
        assert_eq!(pane.shell_state().phase, ShellPhase::Running);
        assert_eq!(pane.prompt_input(), None, "mientras corre no hay entrada");
        pane.write(b"\r").unwrap();
        assert!(wait_until(|| pane.shell_state().finished == 1));
        assert_eq!(pane.shell_state().last_exit, Some(0));
        // El comando enviado con Enter desde Kuntur queda como bloque visible, con su código.
        let (blocks, running) = pane.blocks_and_running();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].exit, Some(0));
        assert!(blocks[0].end >= blocks[0].output, "comando + salida: {blocks:?}");
        assert_eq!(running, None);
        // Plegado: la salida deja de verse y el encabezado sigue.
        assert_eq!(pane.toggle_fold(blocks[0].start), Some(true));
        let lines = pane.view_lines();
        assert!(!lines.contains(&Some(blocks[0].output)), "{lines:?}");
        assert!(lines.contains(&Some(blocks[0].start)));
        assert_eq!(pane.toggle_fold(blocks[0].start), Some(false));
        assert!(pane.view_lines().contains(&Some(blocks[0].output)));
        assert!(wait_until(|| pane.prompt_input().is_some()));

        pane.write(b"cmd /c exit 3\r").unwrap();
        assert!(wait_until(|| pane.shell_state().finished == 2));
        assert_eq!(pane.shell_state().last_exit, Some(3));
    }

    /// Regresión: portable-pty relee el registro y concatena el PATH del sistema y del usuario.
    /// Con PATH grandes pasa de 32.767 caracteres y Windows no deja lanzar procesos desde el shell
    /// ("no hay suficientes recursos de memoria"). El hijo debe recibir el PATH de Kuntur tal cual.
    #[test]
    fn el_hijo_hereda_el_path_sin_duplicarlo() {
        let esperado = std::env::var_os("PATH").unwrap_or_default().encode_wide().count();
        let opts = PaneOptions {
            preamble: Vec::new(),
            program: "powershell.exe".into(),
            args: vec![
                "-NoProfile".into(),
                "-Command".into(),
                "'PATHLEN=' + $env:Path.Length".into(),
            ],
            cwd: None,
            size: GridSize::new(80, 24),
            env: Vec::new(),
        };
        let pane = Pane::spawn(&opts, || {}).unwrap();
        assert!(wait_for(&pane, "PATHLEN="), "PowerShell no respondió");
        let linea = pane.with_emulator(|e| {
            (0..24)
                .map(|r| e.line_text(r))
                .find(|l| l.contains("PATHLEN="))
                .unwrap_or_default()
        });
        let recibido: usize = linea.trim().trim_start_matches("PATHLEN=").parse().unwrap();
        assert_eq!(recibido, esperado, "el PATH del hijo no coincide con el de Kuntur");
    }

    #[test]
    fn pasa_variables_y_lee_osc_7501() {
        let opts = PaneOptions {
            preamble: Vec::new(),
            program: "cmd.exe".into(),
            args: vec![
                "/c".into(),
                "echo VAR=%KUNTUR_PRUEBA%& echo \x1b]7501;state=permission;agent=claude\x07listo-7501".into(),
            ],
            cwd: None,
            size: GridSize::new(80, 24),
            env: vec![("KUNTUR_PRUEBA".into(), "valor-123".into())],
        };
        let pane = Pane::spawn(&opts, || {}).unwrap();
        assert!(wait_for(&pane, "VAR=valor-123"));
        assert!(wait_for(&pane, "listo-7501"));
        let signal = pane.take_agent_signal().expect("llegó la señal");
        assert_eq!(signal.state, crate::agent_signal::SignalState::Permission);
        assert_eq!(signal.agent.as_deref(), Some("claude"));
        assert!(pane.take_agent_signal().is_none(), "se entrega una sola vez");
        let screen: Vec<String> = pane.with_emulator(|e| (0..24).map(|r| e.line_text(r)).collect());
        assert!(!screen.iter().any(|l| l.contains("state=")), "{screen:?}");
    }

    /// `ConPTY` pide `win32-input-mode` al arrancar y, en el prompt de PowerShell, Shift+Enter llega
    /// como la tecla de verdad: `PSReadLine` agrega una línea (`>>`) en vez de ejecutar.
    #[test]
    fn shift_enter_agrega_una_linea_en_powershell() {
        use crate::keys::{InputSide, Key, KeyTarget, Mods, encode_key_for};
        let mut opts = PaneOptions::default_shell(GridSize::new(120, 30));
        opts.program = "powershell.exe".into();
        opts.args.insert(1, "-NoProfile".into());
        opts.cwd = Some(std::env::current_dir().unwrap());
        let pane = Pane::spawn(&opts, || {}).unwrap();
        assert!(wait_until(|| pane.prompt_input().is_some()));
        assert!(pane.win32_input(), "ConPTY pidió win32-input-mode");

        pane.write(b"echo uno").unwrap();
        assert!(wait_until(|| pane.prompt_input().is_some_and(|l| l.text == "echo uno")));
        let shift = Mods {
            ctrl: false,
            alt: false,
            shift: true,
        };
        let target = KeyTarget {
            app_cursor: false,
            kitty: false,
            input: InputSide::ShellWin32,
        };
        pane.write(&encode_key_for(&Key::Enter, shift, target).unwrap())
            .unwrap();
        pane.write(b"echo dos").unwrap();
        assert!(
            wait_until(|| pane.with_emulator(|e| e.contains_text(">> echo dos"))),
            "PSReadLine no agregó la línea"
        );
        assert_eq!(pane.shell_state().finished, 0, "no se ejecutó nada");
    }

    /// Bloques con PowerShell real: cada comando enviado con Enter guarda lo escrito y su salida,
    /// y Ctrl+Shift+↑ lleva arriba el comando anterior.
    #[test]
    fn el_bloque_guarda_comando_y_salida() {
        let mut opts = PaneOptions::default_shell(GridSize::new(100, 8));
        opts.program = "powershell.exe".into();
        opts.args.insert(1, "-NoProfile".into());
        opts.cwd = Some(std::env::current_dir().unwrap());
        let pane = Pane::spawn(&opts, || {}).unwrap();
        for (i, cmd) in ["echo primera; echo dos", "echo tercera; cmd /c exit 4"]
            .iter()
            .enumerate()
        {
            assert!(wait_until(|| pane.prompt_input().is_some_and(|l| l.text.is_empty())));
            pane.write(cmd.as_bytes()).unwrap();
            assert!(wait_until(|| pane.prompt_input().is_some_and(|l| l.text == *cmd)));
            pane.mark_command_start();
            pane.write(b"\r").unwrap();
            assert!(wait_until(|| pane.shell_state().blocks.len() == i + 1));
        }
        let first = pane.shell_state().blocks[0].clone();
        let text = pane.block_text(&first);
        assert_eq!(text.command, "echo primera; echo dos");
        assert_eq!(text.output, "primera\ndos");
        assert_eq!(text.exit, Some(0));
        let last = pane.last_block().unwrap();
        assert_eq!(pane.block_text(&last).output, "tercera");
        assert_eq!(last.exit, Some(4));

        // Pantalla de 8 filas: llenarla para que el primer bloque quede en el historial.
        pane.write(b"1..20\r").unwrap();
        assert!(wait_until(|| pane.with_emulator(|e| e.contains_text("20"))));
        assert!(wait_until(|| pane.prompt_input().is_some()));
        assert!(pane.jump_to_block(true));
        assert!(pane.jump_to_block(true));
        let top = pane.with_emulator(|e| e.top_abs_line());
        let blocks = pane.shell_state().blocks;
        assert!(blocks.iter().any(|b| b.start == top), "un prompt quedó arriba");
        assert!(pane.jump_to_block(false));
        assert!(pane.jump_to_block(false));
        assert!(pane.jump_to_block(false));
        assert_eq!(pane.with_emulator(|e| e.display_offset()), 0, "volvió al final");
    }

    /// Enter antes de que el shell muestre lo escrito (o un comando que Kuntur no vio): el comando
    /// del bloque se lee de la pantalla desde la marca `B`, sin el prompt.
    #[test]
    fn el_comando_leido_de_la_pantalla_no_incluye_el_prompt() {
        let mut opts = PaneOptions::default_shell(GridSize::new(100, 10));
        opts.program = "powershell.exe".into();
        opts.args.insert(1, "-NoProfile".into());
        opts.cwd = Some(std::env::current_dir().unwrap());
        let pane = Pane::spawn(&opts, || {}).unwrap();
        assert!(wait_until(|| pane.prompt_input().is_some_and(|l| l.text.is_empty())));
        pane.mark_command_start();
        pane.write(b"echo hola\r").unwrap();
        assert!(wait_until(|| pane.shell_state().blocks.len() == 1));
        let block = pane.last_block().unwrap();
        assert_eq!(pane.block_text(&block).command, "echo hola");
        assert_eq!(pane.block_text(&block).output, "hola");
    }

    /// OSC 9;4 (progreso): se guarda, y al volver el prompt se quita aunque el programa no lo haya
    /// hecho (un programa interrumpido no deja la barra colgada).
    #[test]
    fn el_progreso_se_ve_y_se_quita_al_volver_el_prompt() {
        use crate::progress::Progress;
        let mut opts = PaneOptions::default_shell(GridSize::new(100, 10));
        opts.program = "powershell.exe".into();
        opts.args.insert(1, "-NoProfile".into());
        opts.cwd = Some(std::env::current_dir().unwrap());
        let pane = Pane::spawn(&opts, || {}).unwrap();
        assert!(wait_until(|| pane.prompt_input().is_some_and(|l| l.text.is_empty())));
        assert_eq!(pane.progress(), None);
        let cmd = "Write-Host -NoNewline ([char]27 + ']9;4;1;40' + [char]7); Start-Sleep -Milliseconds 1500";
        pane.write(format!("{cmd}\r").as_bytes()).unwrap();
        assert!(wait_until(|| pane.progress() == Some(Progress::Normal(40))));
        let before = pane.shell_state().finished;
        assert!(wait_until(|| pane.shell_state().finished > before));
        assert_eq!(pane.progress(), None);
    }
}
