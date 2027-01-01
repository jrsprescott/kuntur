use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::connections::ConnectionConfig;
use crate::databases::DatabaseConfig;
use crate::mcp::{McpProfileConfig, McpServerConfig, ShortcutCommand};
use crate::theme::ThemeId;

/// Vista del riel de sesiones. No existe "oculta": el mínimo son los íconos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SidebarMode {
    Full,
    /// Va al final: serde exige que `#[serde(other)]` sea la última variante.
    #[default]
    #[serde(other)]
    Icons,
}

/// Fondo de la ventana (Windows 11): Mica toma el color del escritorio; Mica Alt, más teñida, es la
/// de las apps con pestañas. Donde no existe (Windows 10, otros sistemas) la ventana es opaca.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowEffect {
    #[serde(rename = "mica_alt")]
    MicaAlt,
    /// Vidrio (0.9.0): acrílico de Windows 11, el escritorio desenfocado. Ver `Settings::glass`.
    #[serde(rename = "vidrio")]
    Acrylic,
    #[serde(rename = "ninguno")]
    None,
    /// Va al final: serde exige que `#[serde(other)]` sea la última variante.
    #[default]
    #[serde(rename = "mica", other)]
    Mica,
}

/// Cómo se ve la pestaña activa (0.9.0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabStyle {
    /// Todas dentro de una cápsula; la activa, más clara.
    #[serde(rename = "capsula")]
    Pill,
    /// La activa se une a la tarjeta de la terminal.
    #[serde(rename = "unida")]
    Joined,
    /// La activa se rellena con el color de su agente o su shell.
    #[serde(rename = "color_agente")]
    AgentColor,
    /// Borde, velo y halo del color del ícono. Va al final: serde exige que `#[serde(other)]` sea la
    /// última variante.
    #[default]
    #[serde(rename = "halo", other)]
    Halo,
}

/// Dónde se ven los límites de uso de los agentes (0.9.0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UsagePlace {
    /// En la barra de título, a la derecha.
    #[serde(rename = "arriba")]
    Top,
    /// Abajo a la izquierda, en el panel. Va al final: serde exige que `#[serde(other)]` sea la
    /// última variante.
    #[default]
    #[serde(rename = "abajo", other)]
    Bottom,
}

/// Idioma de la interfaz. `Auto` = el del sistema (español si empieza con "es"; si no, inglés).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Es,
    En,
    /// Va al final: serde exige que `#[serde(other)]` sea la última variante.
    #[default]
    #[serde(other)]
    Auto,
}

/// Qué hace el × de la ventana (y Alt+F4) (Fase 3): salir, como siempre, o seguir en la bandeja del
/// sistema con las sesiones vivas (los shells y los agentes siguen corriendo).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloseAction {
    /// La ventana se oculta y queda un ícono en el área de notificación.
    #[serde(rename = "bandeja")]
    Tray,
    /// Cierra Kuntur. Va al final: serde exige que `#[serde(other)]` sea la última variante.
    #[default]
    #[serde(rename = "salir", other)]
    Quit,
}

/// Autoguardado del editor de la vista previa (0.6.0). Apagado por defecto: con un agente escribiendo
/// el mismo archivo, guardar solo podría pisar sus cambios (Kuntur nunca guarda si el archivo cambió
/// en el disco desde que se abrió).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoSave {
    /// Al dejar el editor (clic en otro lado, otra pestaña).
    #[serde(rename = "al_salir")]
    OnBlur,
    /// Un rato después de la última tecla.
    #[serde(rename = "tras_pausa")]
    AfterDelay,
    /// Va al final: serde exige que `#[serde(other)]` sea la última variante.
    #[default]
    #[serde(rename = "desactivado", other)]
    Off,
}

/// Opciones del editor de archivos de la vista previa (0.6.0).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorSettings {
    #[serde(rename = "autoguardado")]
    pub autosave: AutoSave,
    /// Segundos sin teclear antes de guardar (con `tras_pausa`).
    #[serde(rename = "autoguardado_segundos")]
    pub autosave_secs: u32,
    /// Formatear al guardar con el formateador del lenguaje, si está instalado (rustfmt, prettier,
    /// ruff…). Apagado por defecto.
    #[serde(rename = "formatear_al_guardar")]
    pub format_on_save: bool,
    /// Tapar los valores de `.env`, claves y tokens (se ven en la línea del cursor o con «Mostrar»).
    #[serde(rename = "ocultar_secretos")]
    pub hide_secrets: bool,
    /// Volver a la línea donde se dejó cada archivo al abrirlo otra vez.
    #[serde(rename = "recordar_posicion")]
    pub remember_position: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            autosave: AutoSave::Off,
            autosave_secs: 2,
            format_on_save: false,
            hide_secrets: true,
            remember_position: true,
        }
    }
}

/// Densidad de la interfaz (Fase 3): filas de 28-30 px (cómoda) o de 22 px y márgenes menores
/// (compacta) en la barra lateral y los menús.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Density {
    #[serde(rename = "compacta")]
    Compact,
    /// Va al final: serde exige que `#[serde(other)]` sea la última variante.
    #[default]
    #[serde(rename = "comoda", other)]
    Comfortable,
}

/// Guardarraíl de comandos peligrosos (Fase 2): qué hace Kuntur cuando el gancho de Claude Code le
/// avisa que un agente va a ejecutar un comando destructivo (`rm -rf` fuera de la carpeta, `git push
/// --force`…).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuardMode {
    /// Lo rechaza sin preguntar.
    #[serde(rename = "bloquear")]
    Block,
    /// No hace nada (decide el agente, con sus permisos).
    #[serde(rename = "desactivado")]
    Off,
    /// Pregunta en la fila del agente y en un aviso: "Permitir una vez" o "Denegar". Va al final:
    /// serde exige que `#[serde(other)]` sea la última variante.
    #[default]
    #[serde(rename = "preguntar", other)]
    Ask,
}

/// Atajo global del sistema para mostrar u ocultar Kuntur (Fase 3, terminal desplegable / "modo
/// Quake"). Apagado por defecto: un atajo global se le quita a todas las demás apps (Windows
/// Terminal usa Win + la tecla bajo Esc para lo mismo; los juegos y otros programas también pueden usarlo).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GlobalHotkey {
    /// Win + la tecla bajo Esc (acento grave en EE. UU., º en el teclado español). Si Windows no lo deja registrar,
    /// se usa Ctrl+Alt + esa tecla.
    #[serde(rename = "win_acento")]
    WinBacktick,
    /// Ctrl+Alt + la tecla bajo Esc.
    #[serde(rename = "ctrl_alt_acento")]
    CtrlAltBacktick,
    /// Sin atajo. Va al final: serde exige que `#[serde(other)]` sea la última variante.
    #[default]
    #[serde(rename = "desactivado", other)]
    Off,
}

/// Notificaciones del sistema de las alertas (§12). La insignia de la pestaña sale siempre; esto
/// solo decide cuándo además aparece la notificación.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "cada interruptor es una clave independiente de config.toml"
)]
pub struct NotificationSettings {
    /// El agente espera tu respuesta.
    #[serde(rename = "espera")]
    pub waiting: bool,
    /// El agente pide permiso para usar una herramienta.
    #[serde(rename = "permiso")]
    pub permission: bool,
    /// El agente terminó.
    #[serde(rename = "termino")]
    pub finished: bool,
    /// Un agente llegó al 80 % o al 95 % de un límite de uso.
    #[serde(rename = "limite")]
    pub limits: bool,
    /// Minutos mínimos entre dos notificaciones de la misma sesión (0 = sin límite).
    #[serde(rename = "intervalo_minutos")]
    pub interval_min: u32,
    /// Solo si Kuntur no está en primer plano.
    #[serde(rename = "solo_en_segundo_plano")]
    pub only_background: bool,
    /// Horas de silencio (0.9.0): sin avisos ni notificaciones entre `quiet_from` y `quiet_to`. La
    /// insignia de la pestaña sigue contando.
    #[serde(rename = "silencio")]
    pub quiet: bool,
    /// Hora local (0-23) en que empieza el silencio.
    #[serde(rename = "silencio_desde")]
    pub quiet_from: u8,
    /// Hora local (0-23) en que termina; si es menor que la de inicio, termina al día siguiente.
    #[serde(rename = "silencio_hasta")]
    pub quiet_to: u8,
    /// Avisar cuando el gasto estimado del mes llega al 80 % y al 100 % de `spend_usd` (0.9.0). Solo
    /// avisa: no detiene a ningún agente.
    #[serde(rename = "aviso_gasto")]
    pub spend: bool,
    /// Monto mensual en dólares para el aviso de gasto.
    #[serde(rename = "gasto_mensual_usd")]
    pub spend_usd: u32,
    /// Último aviso de gasto que se mostró (ver `spend_alert` en `kuntur-app`): así no se repite al
    /// reabrir Kuntur.
    #[serde(rename = "gasto_avisado", skip_serializing_if = "String::is_empty")]
    pub spend_notified: String,
    /// Permitir o rechazar desde la notificación de Windows (0.9.0).
    #[serde(rename = "responder_desde_aviso")]
    pub reply: bool,
}

impl NotificationSettings {
    pub const MAX_INTERVAL_MIN: u32 = 24 * 60;

    /// ¿La hora local `hour` (0-23) cae en las horas de silencio? Con el mismo inicio y fin no hay
    /// silencio (un día entero sin avisos se logra apagando las notificaciones).
    pub fn is_quiet_at(&self, hour: u8) -> bool {
        let (from, to) = (self.quiet_from, self.quiet_to);
        self.quiet
            && if from <= to {
                (from..to).contains(&hour)
            } else {
                hour >= from || hour < to
            }
    }
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            waiting: true,
            permission: true,
            finished: true,
            limits: true,
            interval_min: 5,
            only_background: true,
            quiet: false,
            quiet_from: 22,
            quiet_to: 7,
            spend: false,
            spend_usd: 50,
            spend_notified: String::new(),
            reply: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionConfig {
    pub name: String,
    /// Programa del shell; `None` = el predeterminado (PowerShell 7 o Windows PowerShell).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// Alto de la terminal acoplada (proporción del área de terminales); `None` = el de siempre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock_ratio: Option<f32>,
    /// Sesión remota: nombre de la conexión guardada (`None` = local). §6 de la especificación.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    /// Última carpeta conocida (OSC 7 / OSC 9;9): una sesión remota se reconecta ahí.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Servidores MCP activos en esta sesión (F10, §11).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<String>,
    /// Perfil cuyas opciones (modelo, esfuerzo, permisos) se usan al lanzar agentes aquí.
    #[serde(rename = "perfil", default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// El usuario la renombró: su nombre gana sobre el título del agente (ajustes v0.2).
    #[serde(rename = "nombre_manual", default, skip_serializing_if = "std::ops::Not::not")]
    pub manual_name: bool,
    /// Nota de la sesión (Fase 3): se ve plegada sobre la terminal y en la vista general.
    #[serde(rename = "nota", default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Estado puesto a mano en la bandeja de atención (Fase 2): `"revision"` o `"hecho"`.
    #[serde(rename = "bandeja", default, skip_serializing_if = "Option::is_none")]
    pub inbox: Option<String>,
    /// Sesión en modo aislado (Fase 3): la carpeta del proyecto que puede escribir.
    #[serde(rename = "aislada", default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<String>,
    /// Agente que corría en la sesión al cerrar Kuntur (mejora 7, 2026-12): al volver a abrir, la
    /// bienvenida ofrece reanudarlo. Va al final: es una tabla en el TOML.
    #[serde(rename = "agente_abierto", default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentResumeConfig>,
}

/// Agente abierto en una sesión, para reanudarlo al volver a abrir Kuntur.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentResumeConfig {
    /// Id del agente en el catálogo (`claude`, `codex`, `opencode`).
    #[serde(rename = "agente")]
    pub agent: String,
    /// Id del chat (sesión del agente) si se conoce (Claude Code lo informa por sus hooks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// Carpeta donde corría.
    #[serde(rename = "carpeta", default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Última vez que se lo vio abierto (segundos Unix).
    #[serde(rename = "visto", default)]
    pub seen_at: u64,
}

/// Modo aislado para agentes (Fase 3, experimental; ver `docs/sandbox.md`): el agente corre con
/// integridad baja y solo escribe en la carpeta del proyecto y en la de su configuración.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SandboxSettings {
    /// Muestra "abrir aislado" en la paleta y deja usarlo (apagado por defecto).
    #[serde(rename = "activo")]
    pub enabled: bool,
    /// Memoria máxima del árbol de procesos del agente, en MB (0 = sin límite).
    #[serde(rename = "memoria_mb")]
    pub memory_mb: u32,
    /// CPU máxima del agente, en % de toda la PC (0 = sin límite).
    #[serde(rename = "cpu_porcentaje")]
    pub cpu_percent: u32,
    /// Carpetas extra que el agente aislado puede escribir.
    #[serde(rename = "carpetas_extra", skip_serializing_if = "Vec::is_empty")]
    pub extra_dirs: Vec<String>,
}

/// Plantilla de sesión (Fase 2): todo lo que hace falta para abrir una sesión ya preparada desde
/// "+", la paleta o la bienvenida.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTemplate {
    #[serde(rename = "nombre")]
    pub name: String,
    /// Carpeta donde arranca (`None` = la carpeta personal).
    #[serde(rename = "carpeta", default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Línea de comando del shell (`None` = el predeterminado).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// Id del agente que se abre al final (`claude`, `codex`, `opencode`, `extra:…`).
    #[serde(rename = "agente", default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Argumentos extra para el agente (se agregan a los suyos).
    #[serde(rename = "argumentos", default, skip_serializing_if = "Vec::is_empty")]
    pub agent_args: Vec<String>,
    /// Comandos que se escriben antes de abrir el agente, en orden.
    #[serde(rename = "comandos", default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
    /// Abrir en un `git worktree` nuevo de la carpeta.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub worktree: bool,
    /// Perfil MCP de la sesión (`None` = el perfil inicial de la configuración).
    #[serde(rename = "perfil", default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Abrir en modo aislado (Fase 3; necesita `[aislamiento] activo = true`).
    #[serde(rename = "aislada", default, skip_serializing_if = "std::ops::Not::not")]
    pub sandbox: bool,
}

impl SessionConfig {
    pub fn is_remote(&self) -> bool {
        self.connection.is_some()
    }
}

/// Agente agregado por el usuario (`[[agentes]]` en `config.toml`). Si el ejecutable es el de uno
/// que Kuntur ya conoce, lo ajusta (argumentos, nombre, letra, color).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentConfig {
    #[serde(rename = "nombre")]
    pub name: String,
    /// Comando (buscado en el PATH) o ruta completa del ejecutable.
    #[serde(rename = "ejecutable")]
    pub command: String,
    #[serde(rename = "argumentos", default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Letra de la insignia (por defecto, la primera del nombre).
    #[serde(rename = "letra", default, skip_serializing_if = "Option::is_none")]
    pub letter: Option<char>,
    /// Color `#RRGGBB` de la insignia.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Carpeta de sus registros (reservado: la auditoría solo tiene lectores para Claude Code y Codex).
    #[serde(rename = "registros", default, skip_serializing_if = "Option::is_none")]
    pub logs: Option<String>,
    /// Cómo pega imágenes (ajustes v0.2): "ctrl+v" / "alt+v" (el agente lee el portapapeles con esa
    /// tecla) o "ruta" (Kuntur guarda un PNG y pega su ruta).
    #[serde(rename = "pegar_imagen", default, skip_serializing_if = "Option::is_none")]
    pub image_paste: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "cada interruptor es una clave independiente de config.toml"
)]
pub struct Settings {
    /// Tema elegido (el que se usa sin el tema automático).
    pub theme: String,
    /// Tema automático (Ronda 2): claro u oscuro según el modo de las apps de Windows.
    #[serde(rename = "tema_automatico")]
    pub auto_theme: bool,
    /// Tema del modo claro de Windows (con `tema_automatico`).
    #[serde(rename = "tema_claro")]
    pub light_theme: String,
    /// Tema del modo oscuro de Windows (con `tema_automatico`).
    #[serde(rename = "tema_oscuro")]
    pub dark_theme: String,
    /// El acento del tema se reemplaza por el color de acento de Windows (ajustado al contraste).
    #[serde(rename = "acento_windows")]
    pub windows_accent: bool,
    pub sidebar: SidebarMode,
    pub font_size: f32,
    /// Fuente de la terminal elegida en Configuración (ajustes v0.2.5); `None` = la del tema.
    #[serde(rename = "fuente_terminal", skip_serializing_if = "Option::is_none")]
    pub terminal_font: Option<String>,
    /// Fuente de la interfaz elegida en Configuración (ajustes v0.2.5); `None` = la del tema.
    #[serde(rename = "fuente_interfaz", skip_serializing_if = "Option::is_none")]
    pub ui_font: Option<String>,
    /// Ancho del panel izquierdo completo en píxeles, ajustado arrastrando su borde (`None` = el de
    /// siempre).
    #[serde(rename = "ancho_panel", skip_serializing_if = "Option::is_none")]
    pub panel_width: Option<f32>,
    /// Sesiones que se ven juntas (0.9.0), por su lugar en la lista: `h50(0,1)` = la primera y la
    /// segunda lado a lado. Lo lee y escribe `split.rs` de la aplicación.
    #[serde(rename = "divisiones", skip_serializing_if = "Vec::is_empty")]
    pub splits: Vec<String>,
    /// Ancho del panel "Archivos" de la derecha en píxeles (`None` = el de siempre).
    #[serde(rename = "ancho_archivos", skip_serializing_if = "Option::is_none")]
    pub files_width: Option<f32>,
    /// Barra lateral (ronda 2): secciones plegadas ("sesiones", "agentes", "carpetas", "conexiones").
    #[serde(rename = "secciones_plegadas", skip_serializing_if = "Vec::is_empty")]
    pub collapsed_sections: Vec<String>,
    /// Carpetas favoritas de la barra lateral, en su orden.
    #[serde(rename = "carpetas_favoritas", skip_serializing_if = "Vec::is_empty")]
    pub favorite_folders: Vec<String>,
    /// Carpetas recientes de las sesiones locales, la última primero.
    #[serde(rename = "carpetas_recientes", skip_serializing_if = "Vec::is_empty")]
    pub recent_folders: Vec<String>,
    /// Parte del área central que ocupa la vista previa, de 0 a 1, ajustada arrastrando su borde
    /// (`None` = la de siempre).
    #[serde(rename = "ancho_vista_previa", skip_serializing_if = "Option::is_none")]
    pub preview_ratio: Option<f32>,
    /// Alertas (§12): insignia en la pestaña y notificación de Windows cuando un agente de una
    /// pestaña no visible queda esperando o termina. `false` apaga la notificación (la insignia queda).
    #[serde(rename = "alertas")]
    pub alerts: bool,
    /// Fondo de la ventana (Mica, Mica Alt o ninguno).
    #[serde(rename = "efecto_ventana")]
    pub window_effect: WindowEffect,
    /// Transparencia del vidrio, de 0 (opaco) a 100 (lo más transparente que aún se lee) (0.9.0).
    #[serde(rename = "vidrio_transparencia")]
    pub glass: u8,
    /// Cómo se ve la pestaña activa (0.9.0).
    #[serde(rename = "estilo_pestanas")]
    pub tab_style: TabStyle,
    /// Dónde se ven los límites de los agentes (0.9.0).
    #[serde(rename = "uso_agentes")]
    pub usage_place: UsagePlace,
    /// No dejar que la PC se suspenda mientras un agente trabaja (0.9.0); la pantalla sí se apaga.
    #[serde(rename = "no_suspender")]
    pub keep_awake: bool,
    /// Sugerencias en gris mientras se escribe en el prompt (Tab acepta).
    pub autocompletado: bool,
    /// El título de la pestaña activa se desplaza si no entra (ajustes v0.2).
    pub marquesina: bool,
    /// Tarjeta de bienvenida en las sesiones nuevas: carpetas recientes, agentes y atajos (Ronda 2).
    pub bienvenida: bool,
    /// Al volver a abrir Kuntur, la bienvenida de cada sesión ofrece reanudar el agente que tenía
    /// abierto (nunca lo relanza solo). Mejora 7, 2026-12.
    #[serde(rename = "ofrecer_reanudar")]
    pub resume_agents: bool,
    /// Ctrl+Tab por uso reciente (Fase 1): ventanita con las sesiones de la más reciente a la más
    /// vieja y, al cerrar la activa, volver a la usada antes. `false` = el orden de las pestañas.
    pub ctrl_tab_reciente: bool,
    /// Botones del proyecto (ejecutar, compilar, probar…) sobre la terminal (0.10.0).
    pub botones_proyecto: bool,
    /// Guardar cada pedido a un agente como un paso que se puede deshacer (0.10.0).
    pub deshacer_pasos: bool,
    /// Preguntar antes de cerrar una pestaña o la ventana con un agente o un programa en marcha.
    pub confirmar_cierre: bool,
    /// Guardar lo que se veía en cada terminal al cerrar y mostrarlo al reabrir (idea 20).
    pub restaurar_pantalla: bool,
    /// Editor de prompt (Ctrl+Shift+G, Fase 2): Ctrl+Enter envía y Enter escribe una línea nueva. Apagado,
    /// al revés (Enter envía y Ctrl+Enter o Shift+Enter, línea nueva).
    #[serde(rename = "prompt_ctrl_enter_envia")]
    pub prompt_ctrl_enter: bool,
    /// Atajo global del sistema que muestra u oculta Kuntur aunque esté minimizado (Fase 3).
    #[serde(rename = "atajo_global")]
    pub global_hotkey: GlobalHotkey,
    /// Con el atajo global, Kuntur aparece arriba de la pantalla donde está el mouse, a lo ancho y
    /// con el 45 % del alto ("desplegable"). Apagado, vuelve a donde estaba.
    #[serde(rename = "atajo_global_desplegable")]
    pub global_hotkey_dropdown: bool,
    /// Qué hace el × de la ventana (Fase 3): salir (por defecto) o seguir en la bandeja del sistema.
    #[serde(rename = "al_cerrar_ventana")]
    pub close_action: CloseAction,
    /// Densidad de la barra lateral y los menús (Fase 3): cómoda o compacta.
    #[serde(rename = "densidad")]
    pub density: Density,
    /// Claude Code: además de `--mcp-config`, `--strict-mcp-config` (ignora los MCP del usuario y del
    /// proyecto; solo los de la sesión).
    pub mcp_exclusivo: bool,
    /// `OpenCode`: formato V2 de la configuración (`mcp.servers`) en vez del V1 (`mcp.<nombre>`).
    pub mcp_opencode_v2: bool,
    /// Perfil que se aplica a las sesiones nuevas (`None` = sin MCP).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_perfil_inicial: Option<String>,
    /// Idioma de la interfaz (`auto`, `es`, `en`).
    /// Buscar versiones nuevas en GitHub al arrancar y cada 24 h (la única conexión de red propia
    /// de Kuntur; ajustes v0.2).
    #[serde(rename = "buscar_actualizaciones")]
    pub check_updates: bool,
    #[serde(rename = "idioma")]
    pub language: Language,
    /// Guardarraíl de comandos peligrosos de los agentes (Fase 2): preguntar, bloquear o desactivado.
    #[serde(rename = "guardarrail")]
    pub guard: GuardMode,
    /// Fase 3: "Compatibilidad tmux para agent teams". Las terminales nuevas reciben `TMUX` y
    /// `TMUX_PANE`, y `tmux` (el `kuntur-tmux.exe`) primero en el PATH: los compañeros de un equipo de
    /// Claude Code se abren como pestañas bajo su líder. Apagado por defecto.
    #[serde(rename = "compatibilidad_tmux")]
    pub tmux_compat: bool,
    /// Fase 3: puerto del control desde el celular (solo red local). El interruptor no se guarda:
    /// el servidor nunca arranca solo al abrir Kuntur.
    #[serde(rename = "control_movil_puerto")]
    pub mobile_port: u16,
    /// Fase 3: horas sin uso tras las que el control desde el celular se apaga solo.
    #[serde(rename = "control_movil_horas")]
    pub mobile_idle_hours: u32,
    /// Cuándo se muestran las notificaciones (con `alertas = true`).
    #[serde(rename = "notificaciones")]
    pub notifications: NotificationSettings,
    /// Editor de archivos de la vista previa (0.6.0).
    pub editor: EditorSettings,
    /// Modo aislado para agentes (Fase 3, experimental).
    #[serde(rename = "aislamiento")]
    pub sandbox: SandboxSettings,
    /// Color elegido a mano por carpeta (o por sesión sin carpeta) (Fase 3): clave = la carpeta en
    /// minúsculas (o `sesion:<nombre>`), valor = `#rrggbb`. Sin entrada, el color sale del nombre.
    #[serde(rename = "colores_carpetas", skip_serializing_if = "BTreeMap::is_empty")]
    pub folder_colors: BTreeMap<String, String>,
    pub sessions: Vec<SessionConfig>,
    /// Agentes extra (§5).
    #[serde(rename = "agentes", skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<AgentConfig>,
    /// Conexiones SSH guardadas (gestor de conexiones, F6).
    pub connections: Vec<ConnectionConfig>,
    /// Bases de datos guardadas.
    #[serde(rename = "bases_de_datos", skip_serializing_if = "Vec::is_empty")]
    pub databases: Vec<DatabaseConfig>,
    /// Catálogo de servidores MCP (F10).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<McpServerConfig>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mcp_perfiles: Vec<McpProfileConfig>,
    /// Comandos con atajo (F10).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub comandos: Vec<ShortcutCommand>,
    /// Plantillas de sesión (Fase 2).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plantillas: Vec<SessionTemplate>,
    /// Botones que el usuario agregó a sus proyectos (0.10.0).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub botones: Vec<ProjectButton>,
}

/// Un botón propio: el comando y la carpeta del proyecto donde aparece.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectButton {
    pub carpeta: String,
    pub comando: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "grafito".into(),
            auto_theme: false,
            light_theme: ThemeId::Claro.key().into(),
            dark_theme: ThemeId::Grafito.key().into(),
            windows_accent: false,
            sidebar: SidebarMode::Icons,
            font_size: 14.0,
            terminal_font: None,
            ui_font: None,
            panel_width: None,
            splits: Vec::new(),
            files_width: None,
            collapsed_sections: Vec::new(),
            favorite_folders: Vec::new(),
            recent_folders: Vec::new(),
            preview_ratio: None,
            alerts: true,
            window_effect: WindowEffect::Mica,
            glass: Self::DEFAULT_GLASS,
            tab_style: TabStyle::Halo,
            usage_place: UsagePlace::Bottom,
            keep_awake: false,
            autocompletado: true,
            marquesina: true,
            bienvenida: true,
            resume_agents: true,
            ctrl_tab_reciente: true,
            botones_proyecto: true,
            deshacer_pasos: true,
            confirmar_cierre: true,
            restaurar_pantalla: true,
            prompt_ctrl_enter: true,
            global_hotkey: GlobalHotkey::Off,
            global_hotkey_dropdown: false,
            close_action: CloseAction::Quit,
            density: Density::Comfortable,
            mcp_exclusivo: false,
            mcp_opencode_v2: false,
            mcp_perfil_inicial: None,
            check_updates: true,
            language: Language::Auto,
            guard: GuardMode::Ask,
            tmux_compat: false,
            mobile_port: 8765,
            mobile_idle_hours: 2,
            notifications: NotificationSettings::default(),
            editor: EditorSettings::default(),
            sandbox: SandboxSettings::default(),
            folder_colors: BTreeMap::new(),
            sessions: Vec::new(),
            agents: Vec::new(),
            connections: Vec::new(),
            databases: Vec::new(),
            mcp: Vec::new(),
            mcp_perfiles: Vec::new(),
            comandos: Vec::new(),
            plantillas: Vec::new(),
            botones: Vec::new(),
        }
    }
}

impl Settings {
    /// Transparencia del vidrio si no se eligió otra.
    pub const DEFAULT_GLASS: u8 = 60;

    /// `config.toml` en la carpeta de configuración (`%APPDATA%\Kuntur` en Windows; ver `dirs`).
    pub fn default_path() -> Option<PathBuf> {
        crate::dirs::config_dir().map(|d| d.join("config.toml"))
    }

    /// Nunca falla: si no hay archivo o está roto, devuelve los valores por defecto.
    pub fn load(path: &Path) -> Settings {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| toml::from_str::<Settings>(&t).ok())
            .map_or_default(|mut s| {
                s.font_size = Self::clamp_font(s.font_size);
                s.glass = s.glass.min(100);
                s.notifications.quiet_from = s.notifications.quiet_from.min(23);
                s.notifications.quiet_to = s.notifications.quiet_to.min(23);
                s.notifications.interval_min = s.notifications.interval_min.min(NotificationSettings::MAX_INTERVAL_MIN);
                s
            })
    }

    /// Guarda de forma segura: escribe a un archivo temporal y luego lo renombra.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    pub fn clamp_font(size: f32) -> f32 {
        size.clamp(9.0, 28.0)
    }

    /// Tema que se usa. Con el tema automático, el claro o el oscuro según `system_light` (el modo
    /// de las apps de Windows); si no se sabe (otros sistemas), el elegido. Una clave desconocida
    /// cae en Grafito (o en Claro, el tema claro por defecto).
    pub fn theme_for(&self, system_light: Option<bool>) -> ThemeId {
        let pick = |key: &str, fallback: ThemeId| ThemeId::from_key(key).unwrap_or(fallback);
        match (self.auto_theme, system_light) {
            (true, Some(true)) => pick(&self.light_theme, ThemeId::Claro),
            (true, Some(false)) => pick(&self.dark_theme, ThemeId::Grafito),
            _ => pick(&self.theme, ThemeId::Grafito),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atajo_global_apagado_por_defecto_y_con_claves_en_espanol() {
        let s = Settings::default();
        assert_eq!(s.global_hotkey, GlobalHotkey::Off);
        assert!(!s.global_hotkey_dropdown);
        let s: Settings = toml::from_str("atajo_global = \"win_acento\"\natajo_global_desplegable = true").unwrap();
        assert_eq!(s.global_hotkey, GlobalHotkey::WinBacktick);
        assert!(s.global_hotkey_dropdown);
        let s: Settings = toml::from_str("atajo_global = \"ctrl_alt_acento\"").unwrap();
        assert_eq!(s.global_hotkey, GlobalHotkey::CtrlAltBacktick);
        // Un valor desconocido (de una versión futura) apaga el atajo.
        let s: Settings = toml::from_str("atajo_global = \"f12\"").unwrap();
        assert_eq!(s.global_hotkey, GlobalHotkey::Off);
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kuntur-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("config.toml")
    }

    #[test]
    fn sin_archivo_usa_valores_por_defecto() {
        let s = Settings::load(&tmp("vacio"));
        assert_eq!(s, Settings::default());
        // El tema del rediseño estilo macOS; quien ya eligió otro lo conserva.
        assert_eq!(s.theme, "grafito");
        assert_eq!(s.sidebar, SidebarMode::Icons);
    }

    #[test]
    fn guarda_y_vuelve_a_cargar() {
        let path = tmp("ida-vuelta");
        let s = Settings {
            theme: "blue".into(),
            sidebar: SidebarMode::Full,
            font_size: 15.0,
            terminal_font: Some("Hack".into()),
            alerts: false,
            agents: vec![AgentConfig {
                name: "Aider".into(),
                command: "aider".into(),
                args: vec!["--no-auto-commits".into()],
                letter: Some('R'),
                color: Some("#112233".into()),
                logs: None,
                image_paste: Some("ctrl+v".into()),
            }],
            autocompletado: false,
            sessions: vec![
                SessionConfig {
                    name: "web".into(),
                    shell: None,
                    dock_ratio: None,
                    ..Default::default()
                },
                SessionConfig {
                    name: "api".into(),
                    shell: Some("cmd.exe".into()),
                    dock_ratio: Some(0.5),
                    ..Default::default()
                },
                SessionConfig {
                    name: "servidor".into(),
                    connection: Some("produccion".into()),
                    cwd: Some("/var/www".into()),
                    ..Default::default()
                },
            ],
            connections: vec![ConnectionConfig {
                name: "produccion".into(),
                host: "srv.ejemplo.test".into(),
                port: 2222,
                user: "deploy".into(),
                key: Some("C:\\llaves\\id_ed25519".into()),
                remember: true,
            }],
            ..Default::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[[connections]]"));
        assert!(
            !text.to_lowercase().contains("password"),
            "nunca se guardan contraseñas"
        );
        assert!(Settings::load(&path).sessions[2].is_remote());
    }

    #[test]
    fn fase3_tmux_apagado_y_control_movil_con_sus_claves() {
        let d = Settings::default();
        assert!(!d.tmux_compat, "la compatibilidad tmux viene apagada");
        assert_eq!((d.mobile_port, d.mobile_idle_hours), (8765, 2));
        let s: Settings =
            toml::from_str("compatibilidad_tmux = true\ncontrol_movil_puerto = 9000\ncontrol_movil_horas = 5\n")
                .unwrap();
        assert!(s.tmux_compat);
        assert_eq!((s.mobile_port, s.mobile_idle_hours), (9000, 5));
    }

    #[test]
    fn tema_automatico_sigue_el_modo_de_windows() {
        let mut s = Settings {
            theme: "nordico".into(),
            ..Default::default()
        };
        // Apagado: siempre el elegido.
        for light in [None, Some(true), Some(false)] {
            assert_eq!(s.theme_for(light), ThemeId::Nordico);
        }
        s.auto_theme = true;
        assert_eq!(s.theme_for(Some(true)), ThemeId::Claro);
        assert_eq!(s.theme_for(Some(false)), ThemeId::Grafito);
        // Sin modo del sistema (Linux, macOS): el elegido.
        assert_eq!(s.theme_for(None), ThemeId::Nordico);
        s.light_theme = "white".into();
        s.dark_theme = "calido".into();
        assert_eq!(s.theme_for(Some(true)), ThemeId::White);
        assert_eq!(s.theme_for(Some(false)), ThemeId::Calido);
        // Claves desconocidas: los de siempre.
        s.light_theme = "rosa".into();
        s.dark_theme = String::new();
        assert_eq!(s.theme_for(Some(true)), ThemeId::Claro);
        assert_eq!(s.theme_for(Some(false)), ThemeId::Grafito);
    }

    #[test]
    fn configs_viejas_sin_tema_automatico() {
        let path = tmp("sin-auto");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "theme = \"blue\"
",
        )
        .unwrap();
        let s = Settings::load(&path);
        assert!(!s.auto_theme);
        assert!(!s.windows_accent);
        assert_eq!(s.light_theme, "claro");
        assert_eq!(s.dark_theme, "grafito");
        assert_eq!(s.theme_for(Some(true)), ThemeId::Blue);
        // Y se guardan con sus claves en español.
        let s = Settings {
            auto_theme: true,
            windows_accent: true,
            ..s
        };
        s.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for key in [
            "tema_automatico = true",
            "tema_claro = \"claro\"",
            "tema_oscuro = \"grafito\"",
            "acento_windows = true",
        ] {
            assert!(text.contains(key), "{key}");
        }
        assert_eq!(Settings::load(&path), s);
    }

    #[test]
    fn archivo_roto_no_rompe_la_app() {
        let path = tmp("roto");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "esto no es toml [[[").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn la_vista_oculta_ya_no_existe() {
        // Regla del producto: el riel de sesiones nunca se oculta.
        let path = tmp("oculta");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "sidebar = \"hidden\"\n").unwrap();
        assert_eq!(Settings::load(&path).sidebar, SidebarMode::Icons);
    }

    #[test]
    fn sesiones_de_archivos_viejos_sin_alto_acoplado() {
        let path = tmp("sin-dock");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "[[sessions]]
name = \"web\"
",
        )
        .unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.sessions.len(), 1);
        assert_eq!(s.sessions[0].dock_ratio, None);
        // Y sin alto propio no se escribe el campo.
        let text = toml::to_string_pretty(&s).unwrap();
        assert!(!text.contains("dock_ratio"));
    }

    #[test]
    fn alertas_y_agentes_extra() {
        let path = tmp("agentes");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Archivo viejo: alertas encendidas y sin agentes extra (que tampoco se escriben).
        std::fs::write(
            &path,
            "theme = \"blue\"
",
        )
        .unwrap();
        let s = Settings::load(&path);
        assert!(s.alerts);
        assert!(s.agents.is_empty());
        assert!(!toml::to_string_pretty(&s).unwrap().contains("[[agentes"));

        std::fs::write(
            &path,
            "alertas = false

[[agentes]]
nombre = \"Kimi rápido\"
ejecutable = \"kimi\"
argumentos = [\"--yolo\"]
color = \"#1E88E5\"

[[agentes]]
nombre = \"Mío\"
ejecutable = 'C:\\herramientas\\mio.exe'
letra = \"M\"
",
        )
        .unwrap();
        let s = Settings::load(&path);
        assert!(!s.alerts);
        assert_eq!(s.agents.len(), 2);
        assert_eq!(s.agents[0].name, "Kimi rápido");
        assert_eq!(s.agents[0].args, ["--yolo"]);
        assert_eq!(s.agents[0].letter, None);
        assert_eq!(s.agents[1].command, r"C:\herramientas\mio.exe");
        assert_eq!(s.agents[1].letter, Some('M'));
    }

    #[test]
    fn autocompletado_encendido_por_defecto() {
        let path = tmp("autocompletado");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = \"blue\"\n").unwrap();
        assert!(Settings::load(&path).autocompletado);
        std::fs::write(&path, "autocompletado = false\n").unwrap();
        assert!(!Settings::load(&path).autocompletado);
    }

    #[test]
    fn agente_abierto_de_cada_sesion_ida_y_vuelta() {
        let path = tmp("agente-abierto");
        let mut s = Settings::default();
        assert!(s.resume_agents, "encendido por defecto");
        s.sessions = vec![
            SessionConfig {
                name: "web".into(),
                mcp: vec!["fs".into()],
                manual_name: true,
                agent: Some(AgentResumeConfig {
                    agent: "claude".into(),
                    chat: Some("0b5c9a3e-1111-2222-3333-444455556666".into()),
                    dir: Some(r"C:\proy\web".into()),
                    seen_at: 1_765_000_000,
                }),
                ..SessionConfig::default()
            },
            SessionConfig {
                name: "api".into(),
                agent: Some(AgentResumeConfig {
                    agent: "codex".into(),
                    ..AgentResumeConfig::default()
                }),
                ..SessionConfig::default()
            },
            SessionConfig {
                name: "sin agente".into(),
                ..SessionConfig::default()
            },
        ];
        s.resume_agents = false;
        s.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("ofrecer_reanudar = false"), "{text}");
        assert!(text.contains("agente_abierto"), "{text}");
        assert_eq!(Settings::load(&path), s);
        // Un config.toml anterior (sin estas claves) se sigue leyendo.
        std::fs::write(&path, "[[sessions]]\nname = \"vieja\"\n").unwrap();
        let viejo = Settings::load(&path);
        assert!(viejo.resume_agents);
        assert_eq!(viejo.sessions[0].agent, None);
    }

    #[test]
    fn plantillas_y_estado_de_la_bandeja_ida_y_vuelta() {
        let path = tmp("plantillas");
        let s = Settings {
            plantillas: vec![
                SessionTemplate {
                    name: "API con Claude".into(),
                    dir: Some(r"C:\proy\api".into()),
                    shell: Some("pwsh.exe".into()),
                    agent: Some("claude".into()),
                    agent_args: vec!["--model".into(), "opus".into()],
                    commands: vec!["git pull".into(), "npm install".into()],
                    worktree: true,
                    profile: Some("web".into()),
                    sandbox: false,
                },
                SessionTemplate {
                    name: "Vacía".into(),
                    ..SessionTemplate::default()
                },
            ],
            sessions: vec![SessionConfig {
                name: "web".into(),
                inbox: Some("revision".into()),
                agent: Some(AgentResumeConfig {
                    agent: "claude".into(),
                    ..AgentResumeConfig::default()
                }),
                ..SessionConfig::default()
            }],
            ..Settings::default()
        };
        s.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[[plantillas]]"), "{text}");
        assert!(text.contains("bandeja = \"revision\""), "{text}");
        assert_eq!(Settings::load(&path), s);
        // Un config.toml anterior (sin plantillas) se sigue leyendo.
        std::fs::write(&path, "theme = \"blue\"\n").unwrap();
        assert!(Settings::load(&path).plantillas.is_empty());
    }

    #[test]
    fn bienvenida_encendida_por_defecto() {
        let path = tmp("bienvenida");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "theme = \"blue\"
",
        )
        .unwrap();
        assert!(Settings::load(&path).bienvenida);
        std::fs::write(
            &path,
            "bienvenida = false
",
        )
        .unwrap();
        assert!(!Settings::load(&path).bienvenida);
    }

    #[test]
    fn mcp_perfiles_comandos_y_sesiones_guardan_su_lista() {
        use crate::mcp::{CommandTarget, McpTransport, PermissionMode};
        let path = tmp("mcp");
        let mut s = Settings {
            mcp_perfil_inicial: Some("web".into()),
            ..Default::default()
        };
        s.sessions = vec![SessionConfig {
            name: "api".into(),
            mcp: vec!["db".into(), "docs".into()],
            profile: Some("web".into()),
            ..Default::default()
        }];
        s.mcp = vec![
            McpServerConfig {
                name: "db".into(),
                command: "npx".into(),
                args: vec!["-y".into(), "srv".into()],
                secrets: vec!["DB_PASSWORD".into()],
                env: [("LOG".to_string(), "info".to_string())].into(),
                ..Default::default()
            },
            McpServerConfig {
                name: "docs".into(),
                transport: McpTransport::Http,
                url: "https://mcp.ejemplo.test/mcp".into(),
                token: true,
                ..Default::default()
            },
        ];
        s.mcp_perfiles = vec![McpProfileConfig {
            name: "web".into(),
            servers: vec!["docs".into()],
            model: Some("sonnet".into()),
            effort: Some("high".into()),
            permissions: Some(PermissionMode::Ediciones),
        }];
        s.comandos = vec![ShortcutCommand {
            name: "Pruebas".into(),
            text: "cargo test".into(),
            shortcut: "Ctrl+Alt+T".into(),
            target: CommandTarget::Acoplada,
            enter: false,
            session: Some("api".into()),
        }];
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[[mcp]]") && text.contains("[[mcp_perfiles]]") && text.contains("[[comandos]]"));
        assert!(
            !text.to_lowercase().contains("password ="),
            "los secretos nunca van al archivo"
        );
    }

    #[test]
    fn idioma_y_notificaciones_por_defecto_en_archivos_viejos() {
        let path = tmp("notificaciones-viejo");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = \"blue\"\nalertas = true\n").unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.language, Language::Auto);
        assert_eq!(s.notifications, NotificationSettings::default());
        let n = &s.notifications;
        assert!(n.waiting && n.permission && n.finished && n.limits && n.only_background);
        assert_eq!(n.interval_min, 5);
    }

    #[test]
    fn buscar_actualizaciones_encendido_por_defecto_y_se_puede_apagar() {
        let path = tmp("actualizaciones");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "theme = \"blue\"\n").unwrap();
        assert!(Settings::load(&path).check_updates);
        std::fs::write(&path, "buscar_actualizaciones = false\n").unwrap();
        assert!(!Settings::load(&path).check_updates);
    }

    #[test]
    fn idioma_y_notificaciones_se_guardan() {
        let path = tmp("notificaciones");
        let s = Settings {
            language: Language::En,
            notifications: NotificationSettings {
                waiting: false,
                permission: true,
                finished: false,
                limits: false,
                interval_min: 15,
                only_background: false,
                ..NotificationSettings::default()
            },
            ..Default::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("idioma = \"en\""));
        assert!(text.contains("[notificaciones]") && text.contains("intervalo_minutos = 15"));
    }

    #[test]
    fn idioma_desconocido_vuelve_a_automatico_y_el_intervalo_se_limita() {
        let path = tmp("idioma-raro");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "idioma = \"klingon\"\n[notificaciones]\nintervalo_minutos = 100000\n",
        )
        .unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.language, Language::Auto);
        assert_eq!(s.notifications.interval_min, NotificationSettings::MAX_INTERVAL_MIN);
    }

    #[test]
    fn marquesina_y_nombre_manual() {
        let path = tmp("nombre-manual");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Archivo viejo: marquesina encendida y nombres sin la marca.
        std::fs::write(
            &path,
            "[[sessions]]
name = \"web\"
",
        )
        .unwrap();
        let s = Settings::load(&path);
        assert!(s.marquesina);
        assert!(!s.sessions[0].manual_name);
        // La marca solo se escribe si es verdadera.
        assert!(!toml::to_string_pretty(&s).unwrap().contains("nombre_manual"));
        let mut s = s;
        s.marquesina = false;
        s.sessions[0].manual_name = true;
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("nombre_manual = true") && text.contains("marquesina = false"));
    }

    /// Fase 1: Ctrl+Tab por uso reciente y avisar antes de cerrar, encendidos por defecto (también
    /// en archivos viejos) y con su clave en español.
    #[test]
    fn ctrl_tab_reciente_y_confirmar_cierre() {
        let path = tmp("ctrl-tab");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "marquesina = false\n").unwrap();
        let mut s = Settings::load(&path);
        assert!(s.ctrl_tab_reciente && s.confirmar_cierre);
        s.ctrl_tab_reciente = false;
        s.confirmar_cierre = false;
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("ctrl_tab_reciente = false") && text.contains("confirmar_cierre = false"));
    }

    /// Fase 3: bandeja, densidad, colores y notas, con su valor por defecto (también en archivos
    /// viejos) y su clave en español.
    #[test]
    fn bandeja_densidad_colores_y_notas() {
        let path = tmp("fase3");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "marquesina = false\n").unwrap();
        let mut s = Settings::load(&path);
        assert_eq!(s.close_action, CloseAction::Quit, "por defecto, el × sale como siempre");
        assert_eq!(s.density, Density::Comfortable);
        s.close_action = CloseAction::Tray;
        s.density = Density::Compact;
        s.folder_colors.insert(r"c:\demo\api".into(), "#2f9e44".into());
        s.sessions.push(SessionConfig {
            name: "api".into(),
            note: Some("revisar el login\ny los tests".into()),
            ..SessionConfig::default()
        });
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("al_cerrar_ventana = \"bandeja\""), "{text}");
        assert!(text.contains("densidad = \"compacta\""), "{text}");
        assert!(text.contains("colores_carpetas") && text.contains("nota = "), "{text}");
        std::fs::write(&path, "al_cerrar_ventana = \"otra\"\ndensidad = \"rara\"\n").unwrap();
        let s = Settings::load(&path);
        assert_eq!((s.close_action, s.density), (CloseAction::Quit, Density::Comfortable));
    }

    /// 0.9.0: sin tocar nada, todo se ve como en la 0.8.0; lo elegido se guarda con su clave.
    #[test]
    fn vidrio_pestanas_y_uso() {
        let path = tmp("apariencia-090");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "marquesina = false\n").unwrap();
        let mut s = Settings::load(&path);
        assert_eq!(s.window_effect, WindowEffect::Mica);
        assert_eq!((s.tab_style, s.usage_place), (TabStyle::Halo, UsagePlace::Bottom));
        assert!(!s.keep_awake && !s.notifications.quiet && !s.notifications.spend);
        s.window_effect = WindowEffect::Acrylic;
        s.glass = 45;
        s.tab_style = TabStyle::AgentColor;
        s.usage_place = UsagePlace::Top;
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        for key in [
            "\"vidrio\"",
            "vidrio_transparencia = 45",
            "\"color_agente\"",
            "uso_agentes = \"arriba\"",
        ] {
            assert!(text.contains(key), "{key}: {text}");
        }
        std::fs::write(
            &path,
            "vidrio_transparencia = 240\nestilo_pestanas = \"raro\"\nuso_agentes = \"raro\"\n",
        )
        .unwrap();
        let s = Settings::load(&path);
        assert_eq!(
            (s.glass, s.tab_style, s.usage_place),
            (100, TabStyle::Halo, UsagePlace::Bottom)
        );
    }

    /// 0.9.0: las horas de silencio pueden cruzar la medianoche.
    #[test]
    fn horas_de_silencio() {
        let mut n = NotificationSettings::default();
        assert!(!n.is_quiet_at(23), "apagado de fábrica");
        n.quiet = true;
        assert!(n.is_quiet_at(22) && n.is_quiet_at(0) && n.is_quiet_at(6));
        assert!(!n.is_quiet_at(7) && !n.is_quiet_at(21));
        (n.quiet_from, n.quiet_to) = (13, 15);
        assert!(n.is_quiet_at(13) && n.is_quiet_at(14) && !n.is_quiet_at(15) && !n.is_quiet_at(2));
        (n.quiet_from, n.quiet_to) = (8, 8);
        assert!((0..24).all(|h| !n.is_quiet_at(h)), "mismo inicio y fin: sin silencio");
    }

    /// Fase 2: en el editor de prompt, Ctrl+Enter envía por defecto (también en archivos viejos).
    #[test]
    fn editor_de_prompt_ctrl_enter() {
        let path = tmp("prompt-ctrl-enter");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "marquesina = false\n").unwrap();
        let mut s = Settings::load(&path);
        assert!(s.prompt_ctrl_enter);
        s.prompt_ctrl_enter = false;
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("prompt_ctrl_enter_envia = false"));
    }

    /// `efecto_ventana`: Mica por defecto (también en archivos viejos); un valor desconocido no
    /// rompe la configuración.
    #[test]
    fn efecto_de_ventana() {
        assert_eq!(Settings::default().window_effect, WindowEffect::Mica);
        let s: Settings = toml::from_str("theme = \"dark\"").unwrap();
        assert_eq!(s.window_effect, WindowEffect::Mica);
        let s: Settings = toml::from_str("efecto_ventana = \"mica_alt\"").unwrap();
        assert_eq!(s.window_effect, WindowEffect::MicaAlt);
        let s: Settings = toml::from_str("efecto_ventana = \"ninguno\"").unwrap();
        assert_eq!(s.window_effect, WindowEffect::None);
        let s: Settings = toml::from_str("efecto_ventana = \"vidrio\"").unwrap();
        assert_eq!(s.window_effect, WindowEffect::Acrylic);
        let s: Settings = toml::from_str("efecto_ventana = \"plasma\"").unwrap();
        assert_eq!(s.window_effect, WindowEffect::Mica);
        let text = toml::to_string_pretty(&Settings {
            window_effect: WindowEffect::MicaAlt,
            ..Settings::default()
        })
        .unwrap();
        assert!(text.contains("efecto_ventana = \"mica_alt\""), "{text}");
    }

    /// `guardarrail` (Fase 2): "preguntar" por defecto (también en archivos viejos y con un valor
    /// desconocido).
    #[test]
    fn guardarrail_preguntar_por_defecto() {
        assert_eq!(Settings::default().guard, GuardMode::Ask);
        let s: Settings = toml::from_str("theme = \"dark\"").unwrap();
        assert_eq!(s.guard, GuardMode::Ask);
        let s: Settings = toml::from_str("guardarrail = \"bloquear\"").unwrap();
        assert_eq!(s.guard, GuardMode::Block);
        let s: Settings = toml::from_str("guardarrail = \"desactivado\"").unwrap();
        assert_eq!(s.guard, GuardMode::Off);
        let s: Settings = toml::from_str("guardarrail = \"otro\"").unwrap();
        assert_eq!(s.guard, GuardMode::Ask);
        let text = toml::to_string_pretty(&Settings::default()).unwrap();
        assert!(text.contains("guardarrail = \"preguntar\""), "{text}");
    }

    /// Modo aislado (Fase 3): apagado por defecto y sin límites; ida y vuelta con sus claves en
    /// español, también en una sesión y en una plantilla.
    #[test]
    fn aislamiento_apagado_por_defecto_e_ida_y_vuelta() {
        let s: Settings = toml::from_str("theme = \"dark\"").unwrap();
        assert_eq!(s.sandbox, SandboxSettings::default());
        assert!(!s.sandbox.enabled);
        let path = tmp("aislamiento");
        let s = Settings {
            sandbox: SandboxSettings {
                enabled: true,
                memory_mb: 2048,
                cpu_percent: 50,
                extra_dirs: vec![r"D:\datos".into()],
            },
            sessions: vec![SessionConfig {
                name: "web".into(),
                sandbox: Some(r"D:\web".into()),
                ..SessionConfig::default()
            }],
            plantillas: vec![SessionTemplate {
                name: "aislada".into(),
                sandbox: true,
                ..SessionTemplate::default()
            }],
            ..Settings::default()
        };
        s.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("[aislamiento]") && text.contains("activo = true"),
            "{text}"
        );
        assert!(
            text.contains("memoria_mb = 2048") && text.contains("cpu_porcentaje = 50"),
            "{text}"
        );
        assert!(
            text.contains(r"aislada = 'D:\web'") || text.contains(r#"aislada = "D:\\web""#),
            "{text}"
        );
        assert_eq!(Settings::load(&path), s);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Barra lateral (ronda 2): sin las claves nuevas, listas vacías; con ellas, ida y vuelta.
    #[test]
    fn carpetas_y_secciones_de_la_barra_lateral() {
        let s: Settings = toml::from_str("theme = \"dark\"").unwrap();
        assert!(s.collapsed_sections.is_empty() && s.favorite_folders.is_empty() && s.recent_folders.is_empty());
        let text = toml::to_string_pretty(&Settings::default()).unwrap();
        assert!(
            !text.contains("carpetas_") && !text.contains("secciones_plegadas"),
            "{text}"
        );
        let path = tmp("barra-lateral");
        let s = Settings {
            collapsed_sections: vec!["conexiones".into()],
            favorite_folders: vec![r"C:\demo\api".into()],
            recent_folders: vec![r"C:\demo\web".into(), r"C:\demo\api".into()],
            sessions: vec![SessionConfig {
                name: "web".into(),
                ..Default::default()
            }],
            ..Settings::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
    }

    #[test]
    fn limita_el_tamano_de_fuente() {
        assert_eq!(Settings::clamp_font(4.0), 9.0);
        assert_eq!(Settings::clamp_font(40.0), 28.0);
        assert_eq!(Settings::clamp_font(14.0), 14.0);
    }
}
