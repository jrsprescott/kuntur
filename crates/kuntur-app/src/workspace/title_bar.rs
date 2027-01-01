//! Barra de título (44 px): botón del panel · pestañas de sesiones (cápsulas, estilo macOS) · `+` ·
//! espacio de arrastre · botones de ícono (Terminal acoplada, Tema, Uso de agentes, Auditoría,
//! Conexiones, MCP, Acciones) · botones de Windows.
#![expect(clippy::unreadable_literal, reason = "colores 0xRRGGBB")]

use gpui_kit::component::TitleBar;
use kuntur_agents::AgentState;
use kuntur_term::progress::Progress;

use super::*;
use crate::menu::{self, Row};

/// Alto de la barra de título: más que el de gpui-kit (34 px), para que las pestañas de 34 px
/// floten con aire arriba y abajo. Los paneles que se abren debajo de la barra lo usan de tope.
pub(super) const TITLE_BAR_HEIGHT: Pixels = px(44.);
/// Ancho máximo de una pestaña (el nombre se corta con elipsis).
const TAB_MAX: f32 = 220.0;
pub(super) const TAB_HEIGHT: f32 = 34.0;
/// Esquinas de la cápsula.
pub(super) const TAB_RADIUS: f32 = 9.0;
/// Ancho máximo del texto de una pestaña (lo demás: ícono, punto de estado, progreso y ×).
const TAB_TEXT_MAX: f32 = 118.0;
/// Barrita de progreso (OSC 9;4) dentro de la pestaña.
const TAB_PROGRESS_W: f32 = 34.0;

/// Marquesina del título de la pestaña activa (ajustes v0.2): solo se mueve si el texto no entra,
/// con la ventana enfocada, sin el mouse encima y con `marquesina = true`. Fuera de eso no hay
/// temporizador (nada se redibuja en reposo).
/// Pestaña que se está arrastrando para cambiarla de lugar: lo que se ve bajo el mouse.
#[derive(Clone)]
pub(super) struct TabDrag {
    pub(super) id: u64,
    name: SharedString,
    bg: Hsla,
    text: Hsla,
    border: Hsla,
}

impl Render for TabDrag {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(TAB_HEIGHT))
            .max_w(px(TAB_MAX))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded(px(TAB_RADIUS))
            .bg(self.bg)
            .border_1()
            .border_color(self.border)
            .shadow_md()
            .opacity(0.9)
            .text_size(px(UI_TEXT))
            .text_color(self.text)
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .child(self.name.clone())
    }
}

#[derive(Default)]
pub(super) struct TabMarquee {
    session: Option<u64>,
    text: String,
    /// Ancho del texto menos el visible (≤ 0: entra).
    overflow: f32,
    hovered: bool,
    clock: crate::marquee::Marquee,
    /// Hay un temporizador corriendo.
    ticking: bool,
}

impl Workspace {
    /// Cambia de lugar una pestaña (arrastrándola o con Ctrl+Shift+RePág/AvPág) y guarda el orden.
    pub(super) fn move_session(&mut self, id: u64, to: usize, cx: &mut Context<Self>) {
        if self.sessions.move_to(id, to) {
            self.persist();
            cx.notify();
        }
    }

    /// Corre una pestaña un lugar a la izquierda (`-1`) o a la derecha (`+1`) y guarda el orden.
    fn shift_session(&mut self, id: u64, delta: isize, cx: &mut Context<Self>) {
        if self.sessions.shift(id, delta) {
            self.persist();
            cx.notify();
        }
    }

    /// Ctrl+Shift+RePág / `AvPág`: corre la pestaña activa.
    pub(super) fn shift_active_session(&mut self, delta: isize, cx: &mut Context<Self>) {
        if let Some(id) = self.sessions.active_id() {
            self.shift_session(id, delta, cx);
        }
    }

    /// Ancho de la columna izquierda: el riel y, si está completo, el panel.
    pub(super) fn panel_width(&self) -> f32 {
        match self.settings.sidebar {
            SidebarMode::Icons => PANEL_COMPACT,
            SidebarMode::Full => PANEL_COMPACT + super::side_panel::full_panel_width(self.settings.panel_width),
        }
    }

    /// Estado más urgente de los agentes de una sesión: esperando gana a trabajando.
    /// Progreso (OSC 9;4) de la sesión: el más relevante de su terminal principal y su acoplada.
    pub(super) fn session_progress(&self, id: u64, cx: &App) -> Option<Progress> {
        let e = self.sessions.get(id)?;
        let main = e.value.view.read(cx).progress();
        let dock = e.value.dock.as_ref().and_then(|d| d.read(cx).progress());
        Progress::most_relevant(main, dock)
    }

    /// La barra de tareas muestra el progreso más relevante de todas las sesiones.
    pub(super) fn sync_taskbar(&mut self, window: &Window, cx: &App) {
        let all = self.sessions.iter().fold(None, |acc, e| {
            Progress::most_relevant(acc, self.session_progress(e.id, cx))
        });
        self.taskbar
            .get_or_insert_with(|| crate::taskbar::Taskbar::new(window))
            .set(all);
    }

    fn session_state(&self, id: u64, cx: &App) -> Option<AgentState> {
        // F5b: con estado exacto si hay eventos (hooks / OSC 7501); si no, por actividad.
        self.exact_session_state(id, cx)
    }

    fn marquee_running(&self) -> bool {
        let m = &self.tab_marquee;
        self.settings.marquesina && self.window_active && !m.hovered && m.overflow > 0.0
    }

    /// Antes de dibujar: mide el título de la pestaña activa (solo cuando cambia) y, si hace falta,
    /// arranca el temporizador de la marquesina, que se detiene solo cuando ya no corresponde.
    pub(super) fn update_marquee(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.sessions.active_id();
        let text = active.map_or_default(|id| self.tab_label(id, cx));
        if self.tab_marquee.session != active || self.tab_marquee.text != text {
            let overflow = if text.is_empty() {
                0.0
            } else {
                let mut f = font(self.ui_font.clone());
                f.weight = FontWeight::MEDIUM;
                let run = TextRun {
                    len: text.len(),
                    font: f,
                    color: self.colors.text,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let width = window
                    .text_system()
                    .shape_line(text.clone().into(), px(UI_TEXT), &[run], None)
                    .width;
                f32::from(width) - TAB_TEXT_MAX
            };
            let m = &mut self.tab_marquee;
            m.session = active;
            m.text = text;
            m.overflow = overflow;
            m.hovered = false;
            m.clock.reset();
        }
        if self.marquee_running() && !self.tab_marquee.ticking {
            self.tab_marquee.ticking = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(crate::marquee::TICK_MS))
                        .await;
                    let go = this
                        .update(cx, |w, cx| {
                            if !w.marquee_running() {
                                w.tab_marquee.ticking = false;
                                return false;
                            }
                            let overflow = w.tab_marquee.overflow;
                            // En las pausas de cada extremo el texto no se mueve: no se redibuja.
                            if w.tab_marquee.clock.tick(overflow) {
                                cx.notify();
                            }
                            true
                        })
                        .unwrap_or(false);
                    if !go {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    pub(super) fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = &self.colors;
        let panel_tip = match self.settings.sidebar {
            SidebarMode::Icons => crate::i18n::t(crate::i18n::T::TipPanelFull),
            SidebarMode::Full => crate::i18n::t(crate::i18n::T::TipPanelCompact),
        };
        let active = self.sessions.active_id();
        let tabs: Vec<AnyElement> = self
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let panes = self.split_panes(e.id);
                if panes.len() < 2 {
                    return Some(self.render_tab(i, e.id, &self.tab_label(e.id, cx), Some(e.id) == active, cx));
                }
                // Las de una división comparten una pestaña, en el lugar de la primera de la lista.
                let first = self.sessions.iter().map(|e| e.id).find(|id| panes.contains(id));
                (first == Some(e.id)).then(|| self.render_split_tab(&panes, cx))
            })
            .collect();

        TitleBar::new()
            .h(TITLE_BAR_HEIGHT)
            // Fase 1: el × pregunta antes si hay algo en marcha (en Windows llega por
            // `on_window_should_close`, ver `close_confirm_view.rs`).
            .on_close_window(cx.listener(|this, _, window, cx| {
                if this.window_may_close(window, cx) {
                    window.remove_window();
                }
            }))
            .bg(c.titlebar)
            .border_color(c.border)
            .pl(px(TITLE_PAD_LEFT))
            .child(
                h_flex()
                    .w_full()
                    .h_full()
                    .items_center()
                    // Columna del panel: el botón queda centrado sobre el panel compacto y las
                    // pestañas empiezan donde empieza la terminal.
                    .child(
                        h_flex()
                            .w(px(self.panel_width() - TITLE_PAD_LEFT))
                            .flex_shrink_0()
                            .child(
                                icon_button("toggle-panel", IconName::PanelLeft, c, panel_tip)
                                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                            )
                            // Ajustes v0.2.1: identidad (ícono + nombre) centrada sobre el panel completo.
                            .when(self.settings.sidebar == SidebarMode::Full, |this| {
                                this.child(render_brand(c))
                                    .child(div().w(px(ICON_BUTTON)).flex_shrink_0())
                            }),
                    )
                    .child(self.render_tab_strip(tabs))
                    .child(self.render_new_session_buttons(cx))
                    // Espacio libre: arrastra la ventana.
                    .child(div().flex_1().min_w(px(24.)).h_full())
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap(px(8.))
                            .pr(px(8.))
                            .items_center()
                            .children(self.render_update_button(cx))
                            .children(self.render_usage_top(cx))
                            .child(self.render_title_actions(cx)),
                    ),
            )
    }

    /// Los botones de ícono de la derecha, juntos en una cápsula.
    fn render_title_actions(&self, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        h_flex()
            .h(px(TAB_HEIGHT))
            .flex_shrink_0()
            .gap(px(2.))
            .px(px(3.))
            .items_center()
            .rounded(px(TAB_RADIUS + 1.))
            .bg(c.card)
            .child(
                icon_button(
                    "dock",
                    IconName::PanelBottom,
                    c,
                    crate::i18n::t(crate::i18n::T::TipDock),
                )
                .when(self.dock_open() && !self.view_open(), |this| {
                    this.bg(c.surface_2).text_color(c.text)
                })
                .on_click(cx.listener(|this, _, window, cx| this.toggle_dock(window, cx))),
            )
            .child(
                icon_button(
                    "command",
                    IconName::Command,
                    c,
                    crate::i18n::t(crate::i18n::T::TipActions),
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_palette(window, cx))),
            )
    }

    /// Pestaña (cápsula): ícono con el color de su shell o agente, nombre (elipsis), punto si sus
    /// agentes esperan o trabajan (o de alertas sin ver, §12), barrita de progreso (OSC 9;4) y `×`
    /// (visible en la activa y al pasar el mouse). La activa se enciende
    /// con el color de su ícono (borde, velo y halo); las demás quedan apagadas. Doble clic renombra; clic medio cierra;
    /// arrastrarla y soltarla sobre otra la deja en el lugar de esa.
    fn render_tab(&self, index: usize, id: u64, name: &str, is_active: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let group: SharedString = format!("tab-{id}").into();
        let hover = c.hover;
        let alerts = self.badges.get(&id).copied().unwrap_or(0);
        let progress = self.session_progress(id, cx);
        let title = self
            .sessions
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| Self::session_title(&e.value.view, cx));
        let remote = self.remote_label(id);
        let icon = self.tab_icon_of(id, remote.is_some());
        let about = remote.or_else(|| self.session_shell(id));
        let tip = self.sandbox_tip(id, tab_tip(name, about, title, alerts, progress, index));

        let lit: Hsla = rgb(icon.color).into();
        let style = self.settings.tab_style;
        // Con "Color del agente", cuánto lleva (o que espera), junto al nombre.
        let pace = (style == TabStyle::AgentColor).then(|| self.tab_pace(id, cx)).flatten();
        let tab = h_flex()
            .id(("tab", id))
            .group(group.clone())
            .relative()
            .flex_shrink_0()
            .max_w(px(TAB_MAX))
            .h(px(self.tab_height()))
            .pl(px(12.))
            .pr(px(7.))
            .gap(px(8.))
            .items_center()
            .rounded(px(TAB_RADIUS))
            .border_1()
            .cursor_pointer()
            .occlude()
            .text_size(px(UI_TEXT))
            .map(|this| {
                if is_active {
                    tab_look(this.text_color(c.text), style, lit, c)
                } else {
                    this.border_color(transparent_black())
                        .text_color(c.muted)
                        .hover(move |s| s.bg(hover))
                }
            })
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .map(|this| self.wire_tab(this, index, id, name, cx))
            // Fase 3: el color de la carpeta, en una raya fina al pie (tenue si no es la activa).
            .child(folder_bar(self.session_color(id, cx), is_active))
            .child(
                div()
                    .flex_shrink_0()
                    .when(!is_active, |this| this.opacity(0.6))
                    .child(self.tab_mark(id, 15.)),
            )
            // Fase 3: candado de la sesión en modo aislado.
            .children(self.sandbox_lock(id))
            .child(self.render_tab_text(id, name, is_active, cx))
            .children(pace.map(|p| div().flex_shrink_0().text_size(px(11.)).text_color(c.muted).child(p)))
            // Fase 3: insignia puesta por un script (`kuntur badge`).
            .children(self.cli_badge_chip(id))
            .children(self.tab_dot(id, cx))
            .children(progress.map(|p| progress_bar(c, p)))
            .child(self.render_tab_close(id, is_active, group, cx))
            // Fase 1: con Ctrl mantenido, el número de la pestaña (Ctrl+1…9).
            .children(self.tab_number_chip(index));
        // La pestaña recién elegida enciende su fondo con un fundido corto.
        if is_active && style == TabStyle::Halo {
            crate::motion::highlight(tab, ("tab-highlight", id), c.terminal).into_any_element()
        } else {
            tab.into_any_element()
        }
    }

    /// Alto de la pestaña según el estilo elegido.
    pub(super) fn tab_height(&self) -> f32 {
        match self.settings.tab_style {
            TabStyle::Pill => TAB_HEIGHT - 6.,
            TabStyle::Joined => f32::from(TITLE_BAR_HEIGHT) - 6.,
            TabStyle::Halo | TabStyle::AgentColor => TAB_HEIGHT,
        }
    }

    /// Punto de estado de la pestaña.
    pub(super) fn tab_dot(&self, id: u64, cx: &App) -> Option<Div> {
        let alerts = self.badges.get(&id).copied().unwrap_or(0);
        tab_status(&self.colors, self.session_state(id, cx), alerts)
    }

    /// Agente de la terminal principal: el que informó por sus avisos o el que se ve corriendo.
    fn tab_agent(&self, id: u64) -> Option<&str> {
        self.exact_agent(id, false).map(|p| p.agent.as_str()).or_else(|| {
            self.running
                .iter()
                .find(|(sid, docked, _)| *sid == id && !docked)
                .map(|(_, _, a)| a.agent.as_str())
        })
    }

    /// Dibujo del ícono: la marca del agente, o el ícono de su shell o conexión.
    pub(super) fn tab_mark(&self, id: u64, size: f32) -> AnyElement {
        if let Some(agent) = self.tab_agent(id) {
            return self.agent_mark(agent, size);
        }
        let icon = self.tab_icon_of(id, self.remote_label(id).is_some());
        Icon::new(icon.icon)
            .size(px(size))
            .flex_shrink_0()
            .text_color(rgb(icon.color))
            .into_any_element()
    }

    /// Lo que viaja al arrastrar una sesión.
    pub(super) fn tab_drag(&self, id: u64, name: &str) -> TabDrag {
        let c = &self.colors;
        TabDrag {
            id,
            name: name.to_string().into(),
            bg: c.terminal,
            text: c.text,
            border: c.border,
        }
    }

    /// Ícono de la pestaña: el agente de su terminal principal, la conexión remota o su shell.
    pub(super) fn tab_icon_of(&self, id: u64, remote: bool) -> TabIcon {
        let shell = self.sessions.get(id).and_then(|e| e.value.shell.as_deref());
        let agent = self.tab_agent(id);
        let brand = agent.map(|a| (a, self.catalog.get(a).map_or(EXTRA_AGENT_GRAY, |d| d.color)));
        tab_icon(shell, remote, brand)
    }

    /// Mouse de la pestaña: arrastrar para reordenar, clic (doble: renombrar), clic medio (cerrar) y
    /// clic derecho (menú).
    pub(super) fn wire_tab(
        &self,
        tab: Stateful<Div>,
        index: usize,
        id: u64,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let drag = self.tab_drag(id, name);
        let accent = self.colors.accent;
        tab
            // Reordenar: se arrastra la pestaña y se suelta sobre otra (queda en su lugar).
            .on_drag(drag, |drag, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| drag.clone())
            })
            .drag_over::<TabDrag>(move |s, drag: &TabDrag, _, _| {
                if drag.id == id {
                    s
                } else {
                    s.bg(accent.opacity(0.18)).border_color(accent)
                }
            })
            .on_drop(cx.listener(move |this, drag: &TabDrag, _, cx| {
                this.move_session(drag.id, index, cx);
            }))
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                if ev.click_count() >= 2 {
                    this.start_rename(id, window, cx);
                } else {
                    this.activate(id, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.request_close_session(id, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_tab_menu(id, ev.position, cx);
                }),
            )
    }

    /// `×` de la pestaña: siempre en la activa; en las demás, al pasar el mouse.
    fn render_tab_close(&self, id: u64, is_active: bool, group: SharedString, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = &self.colors;
        let hover = c.hover;
        div()
            .id(("tab-close", id))
            .size(px(20.))
            .flex_shrink_0()
            .rounded(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(c.muted)
            .hover(move |s| s.bg(hover))
            .when(!is_active, |this| {
                this.opacity(0.).group_hover(group, |s| s.opacity(1.))
            })
            .tooltip(|window, cx| Tooltip::new(crate::i18n::t(crate::i18n::T::TipCloseSession)).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.request_close_session(id, window, cx);
            }))
            .child(Icon::new(IconName::Close).size(px(12.)))
    }
}

/// Color de un agente propio sin color en `config.toml` (el mismo gris del catálogo).
const EXTRA_AGENT_GRAY: u32 = 0x8a8f98;

/// Aspecto de la pestaña activa según el estilo elegido; `lit`, el color de su ícono.
pub(super) fn tab_look<E: Styled + ParentElement>(tab: E, style: TabStyle, lit: Hsla, c: &UiColors) -> E {
    match style {
        TabStyle::Halo => tab
            .rounded(px(TAB_RADIUS))
            .border_1()
            .border_color(lit.opacity(0.45))
            .shadow(tab_glow(lit, c.light))
            .child(tab_veil(lit, TAB_RADIUS - 1.)),
        TabStyle::Pill => tab
            .rounded(px(TAB_RADIUS - 2.))
            .border_1()
            .border_color(c.text.opacity(0.12))
            .bg(c.text.opacity(0.13)),
        // Sin borde y recta abajo: sigue en la tarjeta de la terminal.
        TabStyle::Joined => tab
            .rounded(px(0.))
            .rounded_t(px(TAB_RADIUS))
            .border_color(transparent_black())
            .border_0()
            .bg(c.terminal),
        TabStyle::AgentColor => tab
            .rounded(px(TAB_RADIUS))
            .border_1()
            .border_color(lit.opacity(0.5))
            .bg(lit.opacity(if c.light { 0.16 } else { 0.24 })),
    }
}

/// Cápsula que junta todas las pestañas (estilo "Cápsula").
pub(super) fn tab_track<E: Styled>(tabs: E, c: &UiColors) -> E {
    tabs.rounded(px(TAB_RADIUS + 1.))
        .border_1()
        .border_color(c.border)
        .bg(c.card)
}

impl Workspace {
    /// Las pestañas en fila, colocadas según el estilo elegido.
    fn render_tab_strip(&self, tabs: Vec<AnyElement>) -> Stateful<Div> {
        let gap = crate::motion::CARD_GAP;
        let strip = h_flex().id("tabs").min_w_0().overflow_x_scroll();
        match self.settings.tab_style {
            TabStyle::Pill => tab_track(strip, &self.colors)
                .h(px(TAB_HEIGHT))
                .ml(px(gap))
                .px(px(2.))
                .gap(px(2.))
                .items_center()
                .children(tabs),
            // Pegadas abajo y dentro de la parte recta de la tarjeta de la terminal.
            TabStyle::Joined => strip
                .h_full()
                .pl(px(gap + crate::motion::CARD_RADIUS))
                .gap(px(4.))
                .items_end()
                .children(tabs),
            // La primera se alinea con el borde de la tarjeta de la terminal.
            TabStyle::Halo | TabStyle::AgentColor => {
                strip.h_full().pl(px(gap)).gap(px(6.)).items_center().children(tabs)
            }
        }
    }

    /// Cuánto lleva el agente de la sesión en lo suyo, o "espera" si te necesita.
    fn tab_pace(&self, id: u64, cx: &App) -> Option<String> {
        let rows = self.agent_rows(cx);
        let mut rows = rows.iter().filter(|r| r.session_id == id);
        let row = rows.clone().find(|r| r.needs_user()).or_else(|| rows.next())?;
        Some(if row.needs_user() {
            crate::i18n::t(crate::i18n::T::TabWaits).to_string()
        } else {
            let since = row.exact.as_ref().map_or(row.started_at, |e| e.since);
            crate::agents_panel::format_elapsed(now_secs().saturating_sub(since))
        })
    }
}

/// Halo de la pestaña encendida, del color de su ícono.
fn tab_glow(color: Hsla, light: bool) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: color.opacity(if light { 0.16 } else { 0.28 }),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(10.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// Velo de color de la pestaña encendida: más fuerte arriba, se apaga hacia la tarjeta de abajo.
pub(super) fn tab_veil(color: Hsla, radius: f32) -> Div {
    div().absolute().inset_0().rounded(px(radius)).bg(linear_gradient(
        180.,
        linear_color_stop(color.opacity(0.20), 0.),
        linear_color_stop(color.opacity(0.04), 1.),
    ))
}

/// Raya corta al pie de la pestaña con el color de su carpeta.
fn folder_bar(color: Hsla, is_active: bool) -> Div {
    div()
        .absolute()
        .left(px(12.))
        .bottom(px(2.))
        .w(px(15.))
        .h(px(2.))
        .rounded(px(2.))
        .bg(if is_active { color } else { color.opacity(0.45) })
}

/// Punto de la pestaña: con alertas sin ver (§12), uno de acento ("el agente terminó"; ámbar si
/// además está esperando); si no, el del estado de sus agentes.
fn tab_status(c: &UiColors, state: Option<AgentState>, alerts: u32) -> Option<Div> {
    if alerts > 0 {
        let color = if state == Some(AgentState::Waiting) {
            c.warn
        } else {
            c.accent
        };
        return Some(div().size(px(7.)).flex_shrink_0().rounded_full().bg(color));
    }
    state.map(|s| state_dot(c, s, 6.))
}

/// Colores del ícono de cada clase de pestaña (0xRRGGBB): fijos, se reconocen en cualquier tema.
const POWERSHELL_BLUE: u32 = 0x4ea1ff;
const CMD_SLATE: u32 = 0x8e9aaf;
const POSIX_PURPLE: u32 = 0xc38cf2;
const WSL_YELLOW: u32 = 0xe8b730;
const REMOTE_GREEN: u32 = 0x4cc38a;

/// Ícono de una pestaña y su color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TabIcon {
    pub icon: IconName,
    pub color: u32,
}

/// Ícono de la pestaña según lo que corre en ella: el agente de su terminal principal (con su color
/// de marca; Claude con su asterisco), si no la conexión remota, si no su shell (`None` = el
/// predeterminado, PowerShell).
fn tab_icon(shell: Option<&str>, remote: bool, agent: Option<(&str, u32)>) -> TabIcon {
    if let Some((id, color)) = agent {
        let icon = if id == "claude" {
            IconName::Asterisk
        } else {
            IconName::Bot
        };
        return TabIcon { icon, color };
    }
    if remote {
        return TabIcon {
            icon: IconName::Monitor,
            color: REMOTE_GREEN,
        };
    }
    let program = shell.filter(|s| !s.trim().is_empty());
    let color = match program.map(|s| kuntur_agents::program_stem(s).to_ascii_lowercase()) {
        None => POWERSHELL_BLUE,
        Some(stem) => match stem.as_str() {
            "pwsh" | "powershell" => POWERSHELL_BLUE,
            "cmd" => CMD_SLATE,
            "wsl" => WSL_YELLOW,
            _ => POSIX_PURPLE,
        },
    };
    TabIcon {
        icon: IconName::Terminal,
        color,
    }
}

/// Texto de ayuda de una pestaña: nombre, conexión, título completo, alertas, progreso y atajo.
fn tab_tip(
    name: &str,
    remote: Option<String>,
    title: Option<String>,
    alerts: u32,
    progress: Option<Progress>,
    index: usize,
) -> SharedString {
    let mut parts = vec![name.to_string()];
    parts.extend(remote);
    // El título completo (si la pestaña ya lo muestra, no se repite).
    parts.extend(title.filter(|t| t != name));
    match alerts {
        0 => {}
        1 => parts.push(crate::i18n::t(crate::i18n::T::TipOneAlert).into()),
        n => parts.push(format!("{n} {}", crate::i18n::t(crate::i18n::T::TipAlerts))),
    }
    match progress {
        Some(Progress::Normal(n) | Progress::Error(n) | Progress::Paused(n)) => {
            parts.push(format!("{} {n} %", crate::i18n::t(crate::i18n::T::TipProgress)));
        }
        Some(Progress::Indeterminate) => parts.push(crate::i18n::t(crate::i18n::T::TipProgress).into()),
        None => {}
    }
    if index < 9 {
        parts.push(format!("Ctrl+{}", index + 1));
    }
    parts.join(" · ").into()
}

/// Barrita de progreso (OSC 9;4) dentro de la pestaña: color por estado y largo por porcentaje
/// (indeterminado: llena y tenue).
fn progress_bar(c: &UiColors, p: Progress) -> Div {
    let (color, fraction) = match p {
        Progress::Normal(n) => (c.accent, f32::from(n) / 100.),
        Progress::Error(n) => (c.error, f32::from(n.max(10)) / 100.),
        Progress::Paused(n) => (c.warn, f32::from(n.max(10)) / 100.),
        Progress::Indeterminate => (c.accent.opacity(0.45), 1.),
    };
    div()
        .flex_shrink_0()
        .w(px(TAB_PROGRESS_W))
        .h(px(4.))
        .rounded(px(2.))
        .bg(c.border)
        .child(div().h_full().w(relative(fraction)).rounded(px(2.)).bg(color))
}

impl Workspace {
    /// Texto de la pestaña: con elipsis; en la activa, si no entra, la marquesina (se detiene con el
    /// mouse encima; el tooltip de la pestaña muestra el título completo).
    fn render_tab_text(&self, id: u64, name: &str, is_active: bool, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.tab_marquee;
        let scrolling = is_active && self.settings.marquesina && m.session == Some(id) && m.overflow > 0.0;
        if !scrolling {
            return div()
                .min_w_0()
                .max_w(px(TAB_TEXT_MAX))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .when(is_active, |this| this.font_weight(FontWeight::MEDIUM))
                .child(name.to_string())
                .into_any_element();
        }
        div()
            .id(("tab-text", id))
            .w(px(TAB_TEXT_MAX))
            .flex_shrink_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .font_weight(FontWeight::MEDIUM)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.tab_marquee.hovered = *hovered;
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .left(px(-m.clock.offset()))
                    .whitespace_nowrap()
                    .child(name.to_string()),
            )
            .into_any_element()
    }
}

/// Ícono de Kuntur (el mismo de `assets/kuntur.ico`, en PNG de 64 px).
pub(super) static LOGO: std::sync::LazyLock<Arc<gpui_kit::Image>> = std::sync::LazyLock::new(|| {
    Arc::new(gpui_kit::Image::from_bytes(
        gpui_kit::ImageFormat::Png,
        include_bytes!("../../../../assets/kuntur-64.png").to_vec(),
    ))
});

/// Página del proyecto.
fn project_url() -> String {
    format!("https://github.com/{}", kuntur_update::REPO)
}

/// Identidad en la barra (ajustes v0.2.1): ícono y nombre; un clic abre el proyecto en GitHub.
fn render_brand(c: &UiColors) -> Stateful<Div> {
    let (hover, muted, text) = (c.hover, c.muted, c.text);
    h_flex()
        .id("brand")
        .flex_1()
        .min_w_0()
        .h(px(TAB_HEIGHT))
        .justify_center()
        .items_center()
        .gap(px(7.))
        .rounded(px(7.))
        .cursor_pointer()
        // Sin esto, la barra de título trataría el clic como arrastre de la ventana.
        .occlude()
        .text_color(muted)
        .hover(move |s| s.bg(hover).text_color(text))
        .tooltip(|window, cx| Tooltip::new(crate::i18n::t(crate::i18n::T::BrandTip)).build(window, cx))
        .on_click(|_, _, cx| cx.open_url(&project_url()))
        .child(img(LOGO.clone()).size(px(18.)).flex_shrink_0().rounded(px(4.)))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child("Kuntur"),
        )
}

/// Punto de estado: trabajando = acento, esperando = ámbar.
pub(super) fn state_dot(c: &UiColors, state: AgentState, size: f32) -> Div {
    div().size(px(size)).flex_shrink_0().rounded_full().bg(match state {
        AgentState::Working => c.accent,
        AgentState::Waiting => c.warn,
    })
}

impl Workspace {
    /// "+" (sesión con el shell predeterminado; clic derecho: elegir) y la flecha del menú de shells.
    fn render_new_session_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = &self.colors;
        h_flex()
            .flex_shrink_0()
            .ml(px(4.))
            .child(
                icon_button(
                    "new-session",
                    IconName::Plus,
                    c,
                    crate::i18n::t(crate::i18n::T::TipNewSession),
                )
                .on_click(cx.listener(|this, _, window, cx| this.new_session_welcome(None, window, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_shell_menu(ev.position, cx);
                    }),
                ),
            )
            .child(
                icon_button(
                    "new-session-shell",
                    IconName::ChevronDown,
                    c,
                    crate::i18n::t(crate::i18n::T::TipNewSessionShell),
                )
                .on_click(cx.listener(|this, ev: &ClickEvent, _, cx| {
                    this.open_shell_menu(ev.position(), cx);
                })),
            )
    }
}

/// Una opción del menú de la pestaña.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TabItem {
    Rename,
    /// 0.9.0: ponerla junto a la activa, o sacarla de la división.
    Beside,
    Unsplit,
    /// Fase 3: color de la carpeta y nota de la sesión.
    Color,
    Note,
    MoveLeft,
    MoveRight,
    /// Fase 2: plantillas de sesión y bandeja de atención.
    SaveTemplate,
    MarkReview,
    MarkDone,
    MarkUnread,
    Close,
    /// Fase 2: ciclo del worktree y PR (ver `worktree_view.rs`).
    Wt(crate::worktree_flow::WtAction),
}

impl TabItem {
    /// Texto, ícono y atajo de las opciones fijas.
    pub(super) fn look(self) -> (crate::i18n::T, IconName, Option<&'static str>) {
        use crate::i18n::{T, t};
        match self {
            Self::Rename => (T::TabRename, IconName::Pencil, None),
            Self::Beside => (T::SplitBeside, IconName::Columns2, None),
            Self::Unsplit => (T::SplitRemove, IconName::Maximize2, None),
            Self::Color => (T::TabColor, IconName::Palette, None),
            Self::Note => (T::TabNoteAdd, IconName::StickyNote, None),
            Self::MoveLeft => (T::TabMoveLeft, IconName::ArrowLeft, Some(t(T::TabMoveLeftKey))),
            Self::MoveRight => (T::TabMoveRight, IconName::ArrowRight, Some(t(T::TabMoveRightKey))),
            Self::SaveTemplate => (T::TemplateSave, IconName::LayoutTemplate, None),
            Self::MarkReview => (T::InboxMarkReview, IconName::Eye, None),
            Self::MarkDone => (T::InboxMarkDone, IconName::CheckCheck, None),
            Self::MarkUnread => (T::InboxMarkUnread, IconName::Mail, None),
            Self::Close | Self::Wt(_) => (T::TabClose, IconName::Close, Some("Ctrl+Shift+W")),
        }
    }
}

/// Menú del clic derecho en una pestaña.
pub(super) struct TabMenu {
    id: u64,
    position: Point<Pixels>,
}

impl Workspace {
    /// Abre el menú de la pestaña `id` en `position` (clic derecho en la pestaña o en su fila de
    /// Sesiones).
    pub(super) fn open_tab_menu(&mut self, id: u64, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.tab_menu = Some(TabMenu { id, position });
        self.menu_nav = crate::menu_nav::MenuNav::default();
        cx.notify();
    }

    /// Texto, ícono, dato a la derecha y si se puede usar una opción del menú de la pestaña.
    pub(super) fn tab_item_look(&self, item: TabItem) -> (String, IconName, Option<String>, bool) {
        if let (TabItem::Wt(action), Some(menu)) = (item, self.tab_menu.as_ref()) {
            return self.wt_item_look(menu.id, action);
        }
        let (mut label, icon, hint) = item.look();
        // Fase 3: con nota, "Editar la nota…".
        if item == TabItem::Note
            && let Some(menu) = self.tab_menu.as_ref()
            && self.session_notes.of(menu.id).is_some()
        {
            label = crate::i18n::T::TabNoteEdit;
        }
        (crate::i18n::t(label).to_string(), icon, hint.map(str::to_string), true)
    }

    /// Prueba de humo (`-TabMenu`): el menú de la pestaña activa, abierto bajo ella.
    pub(super) fn smoke_tab_menu(&mut self) {
        if let Some(id) = self.sessions.active_id() {
            self.tab_menu = Some(TabMenu {
                id,
                position: point(px(self.panel_width() + 60.), TITLE_BAR_HEIGHT + px(2.)),
            });
        }
    }

    pub(super) fn close_tab_menu(&mut self, cx: &mut Context<Self>) {
        if self.tab_menu.take().is_some() {
            cx.notify();
        }
    }

    /// Opciones del menú de la pestaña, en orden (las mismas para el mouse y el teclado):
    /// "Renombrar…", mover a la izquierda/derecha (si se puede), "Cerrar pestaña".
    pub(super) fn tab_menu_items(&self) -> Vec<Option<TabItem>> {
        let Some(menu) = self.tab_menu.as_ref() else {
            return Vec::new();
        };
        let Some(index) = self.sessions.iter().position(|e| e.id == menu.id) else {
            return Vec::new();
        };
        let mut items = vec![Some(TabItem::Rename), Some(TabItem::Color), Some(TabItem::Note)];
        if index > 0 {
            items.push(Some(TabItem::MoveLeft));
        }
        if index + 1 < self.sessions.iter().count() {
            items.push(Some(TabItem::MoveRight));
        }
        items.push(None);
        if self.can_open_beside(menu.id) {
            items.extend([Some(TabItem::Beside), None]);
        } else if self.is_split(menu.id) {
            items.extend([Some(TabItem::Unsplit), None]);
        }
        items.push(Some(TabItem::SaveTemplate));
        items.push(None);
        items.extend([TabItem::MarkReview, TabItem::MarkDone, TabItem::MarkUnread].map(Some));
        items.push(None);
        items.push(Some(TabItem::Close));
        // Fase 2: worktree (ver cambios, fusionar, PR, archivar) y PR (abrirlo, arreglar el CI).
        items.extend(self.wt_menu_items(menu.id).into_iter().map(|a| a.map(TabItem::Wt)));
        items
    }

    /// Hace lo de una opción del menú de la pestaña (clic o Enter) y lo cierra.
    pub(super) fn run_tab_item(&mut self, item: TabItem, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.tab_menu.take() else {
            return;
        };
        let id = menu.id;
        match item {
            TabItem::Rename => self.start_rename(id, window, cx),
            TabItem::Beside => self.open_beside(id, window, cx),
            TabItem::Unsplit => self.unsplit(id, window, cx),
            TabItem::Color => self.open_color_pick(id, menu.position, cx),
            TabItem::Note => self.start_note(id, window, cx),
            TabItem::MoveLeft => self.shift_session(id, -1, cx),
            TabItem::MoveRight => self.shift_session(id, 1, cx),
            TabItem::SaveTemplate => self.save_session_as_template(id, cx),
            TabItem::MarkReview => self.inbox_toggle_mark(id, crate::inbox::Mark::Review, cx),
            TabItem::MarkDone => self.inbox_toggle_mark(id, crate::inbox::Mark::Done, cx),
            TabItem::MarkUnread => self.inbox_mark_unread(id, cx),
            TabItem::Close => self.request_close_session(id, window, cx),
            TabItem::Wt(action) => self.run_wt_action(id, action, window, cx),
        }
        cx.notify();
    }

    /// "Renombrar…" (el campo de la paleta, Enter guarda y Esc cancela), mover y "Cerrar pestaña".
    pub(super) fn render_tab_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.tab_menu.as_ref()?;
        let c = &self.colors;
        let rows: Vec<AnyElement> = self
            .tab_menu_items()
            .into_iter()
            .enumerate()
            .map(|(n, item)| {
                let Some(item) = item else {
                    return menu::separator(c).into_any_element();
                };
                let (label, icon, hint, enabled) = self.tab_item_look(item);
                let mut row = Row::new(("tab-menu-item", n), label).icon(icon);
                if let Some(hint) = hint {
                    row = row.hint(hint);
                }
                // La marca de la bandeja que ya tiene la sesión (elegirla otra vez la quita).
                if self.inbox_item_marked(menu.id, item) {
                    row = row.hint("✓");
                }
                row.tracked(self.menu_nav.is_selected(n))
                    .enabled(enabled)
                    .render(c)
                    .on_hover(cx.listener(move |this, inside: &bool, _, cx| this.hover_menu_row(n, *inside, cx)))
                    .on_click(cx.listener(move |this, _, window, cx| this.run_tab_item(item, window, cx)))
                    .into_any_element()
            })
            .collect();
        let list = menu::panel("tab-menu", c)
            .w(px(300.))
            .font_family(self.ui_font.clone())
            .children(rows);
        Some(
            deferred(
                div()
                    .id("tab-menu-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_tab_menu(cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| this.close_tab_menu(cx)),
                    )
                    .child(
                        anchored()
                            .position(menu.position)
                            .snap_to_window_with_margin(px(8.))
                            .child(crate::motion::appear(list, "tab-menu-appear")),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::assets::IconName;

    use super::{CMD_SLATE, POSIX_PURPLE, POWERSHELL_BLUE, REMOTE_GREEN, TabIcon, WSL_YELLOW, tab_icon};

    #[test]
    fn powershell_en_azul_tambien_el_predeterminado() {
        let pwsh = TabIcon {
            icon: IconName::Terminal,
            color: POWERSHELL_BLUE,
        };
        assert_eq!(tab_icon(None, false, None), pwsh);
        assert_eq!(tab_icon(Some("pwsh.exe"), false, None), pwsh);
        assert_eq!(
            tab_icon(
                Some(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
                false,
                None
            ),
            pwsh
        );
    }

    #[test]
    fn cada_shell_con_su_color() {
        assert_eq!(tab_icon(Some("cmd.exe"), false, None).color, CMD_SLATE);
        assert_eq!(tab_icon(Some("wsl.exe -d Debian"), false, None).color, WSL_YELLOW);
        let git_bash = tab_icon(Some(r#""C:\Program Files\Git\bin\bash.exe" --login -i"#), false, None);
        assert_eq!(git_bash.color, POSIX_PURPLE);
        assert_eq!(git_bash.icon, IconName::Terminal);
        let colors = [POWERSHELL_BLUE, CMD_SLATE, POSIX_PURPLE, WSL_YELLOW, REMOTE_GREEN];
        for (i, a) in colors.iter().enumerate() {
            assert!(!colors[i + 1..].contains(a), "colores repetidos");
        }
    }

    #[test]
    fn la_remota_en_verde() {
        assert_eq!(
            tab_icon(None, true, None),
            TabIcon {
                icon: IconName::Monitor,
                color: REMOTE_GREEN,
            }
        );
    }

    #[test]
    fn el_agente_gana_con_su_color_de_marca() {
        assert_eq!(
            tab_icon(None, false, Some(("claude", 0xD97757))),
            TabIcon {
                icon: IconName::Asterisk,
                color: 0xD97757,
            }
        );
        assert_eq!(
            tab_icon(Some("cmd.exe"), true, Some(("codex", 0x10A37F))),
            TabIcon {
                icon: IconName::Bot,
                color: 0x10A37F,
            }
        );
    }
}
