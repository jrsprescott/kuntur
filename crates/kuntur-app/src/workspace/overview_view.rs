//! Vista general de las sesiones, como Mission Control de macOS (Ctrl+Shift+Espacio o "Vista
//! general de sesiones" en la paleta): una cuadrícula de tarjetas, una por sesión, con las últimas
//! líneas de su terminal, el color de su shell o agente, el nombre y en qué está. Escribir filtra
//! por nombre, las flechas mueven la selección, Enter (o un clic) va a la sesión y Esc cierra.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, TITLE_BAR_HEIGHT, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use kuntur_agents::AgentState;
use kuntur_term::ShellPhase;

use super::Workspace;
use crate::theme_bridge::UiColors;

/// Columnas de la cuadrícula.
pub(super) const COLUMNS: u16 = 3;
/// Líneas de la miniatura de cada sesión.
const SNAPSHOT_LINES: usize = 8;
const SNAPSHOT_HEIGHT: f32 = 150.0;
const CARD_RADIUS: f32 = 10.0;
/// Atajo que abre y cierra la vista (se muestra arriba a la derecha).
const OVERVIEW_SHORTCUT: &str = "Ctrl+Shift+Espacio";

/// Estado de la vista abierta.
#[derive(Clone, Debug, Default)]
pub(super) struct OverviewState {
    pub query: String,
    /// Posición en la lista ya filtrada.
    pub selected: usize,
}

impl OverviewState {
    /// Vista recién abierta con la tarjeta `selected` elegida (la sesión activa).
    pub fn new(selected: usize) -> Self {
        Self {
            query: String::new(),
            selected,
        }
    }

    /// Agrega texto escrito (sin caracteres de control); la selección vuelve a la primera.
    pub fn insert(&mut self, text: &str) {
        let line = text.lines().next().unwrap_or("");
        self.query.extend(line.chars().filter(|c| !c.is_control()));
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    /// Mueve la selección `delta` tarjetas en una lista de `len`, dando la vuelta.
    pub fn step(&mut self, delta: isize, len: usize) {
        self.selected = wrap_step(self.selected, len, delta);
    }
}

/// Posiciones de las sesiones cuyo nombre coincide con lo escrito (ver `command_palette::matches`).
pub(super) fn filter_sessions<'a>(names: impl IntoIterator<Item = &'a str>, query: &str) -> Vec<usize> {
    names
        .into_iter()
        .enumerate()
        .filter(|(_, name)| crate::command_palette::matches(query, name))
        .map(|(i, _)| i)
        .collect()
}

/// `selected + delta` dentro de `0..len`, dando la vuelta por los dos extremos.
pub(super) fn wrap_step(selected: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    let n = isize::try_from(len).unwrap_or(isize::MAX);
    let from = isize::try_from(selected.min(len - 1)).unwrap_or(0);
    usize::try_from(from.saturating_add(delta).rem_euclid(n)).unwrap_or(0)
}

/// En qué está una sesión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionStatus {
    AtPrompt,
    Running,
    /// Un agente espera una respuesta.
    Waiting,
    /// El último comando terminó con código 0.
    Succeeded,
    /// El último comando falló con este código.
    Failed(i32),
}

impl SessionStatus {
    pub fn label(self) -> String {
        match self {
            Self::AtPrompt => "en el prompt".into(),
            Self::Running => "corriendo".into(),
            Self::Waiting => "te espera".into(),
            Self::Succeeded => "terminó bien".into(),
            Self::Failed(code) => format!("falló · {code}"),
        }
    }
}

/// Estado de la tarjeta: el agente manda (te espera / corriendo); si no, el shell: corriendo un
/// comando, o en el prompt con el resultado del último (`last_exit`: `None` si todavía no terminó
/// ninguno o no informó su código).
pub(super) fn session_status(agent: Option<AgentState>, phase: ShellPhase, last_exit: Option<i32>) -> SessionStatus {
    match (agent, phase, last_exit) {
        (Some(AgentState::Waiting), _, _) => SessionStatus::Waiting,
        (Some(AgentState::Working), _, _) | (None, ShellPhase::Running, _) => SessionStatus::Running,
        (None, _, Some(0)) => SessionStatus::Succeeded,
        (None, _, Some(code)) => SessionStatus::Failed(code),
        (None, _, _) => SessionStatus::AtPrompt,
    }
}

/// Texto junto al título: cuántas sesiones hay o, filtrando, cuántas coinciden.
pub(super) fn subtitle(total: usize, shown: usize, query: &str) -> String {
    if query.is_empty() {
        let open = if total == 1 { "abierta" } else { "abiertas" };
        format!("{total} {open} · escribe para filtrar")
    } else {
        format!("«{query}» · {shown} de {total}")
    }
}

impl SessionStatus {
    fn color(self, c: &UiColors) -> Hsla {
        match self {
            Self::AtPrompt => c.muted,
            Self::Running => c.accent,
            Self::Waiting => c.warn,
            Self::Succeeded => c.ok,
            Self::Failed(_) => c.error,
        }
    }
}

/// Lo que muestra una tarjeta.
struct Card {
    id: u64,
    name: String,
    lines: Vec<String>,
    status: SessionStatus,
    /// Color del agente que corre en la sesión o, sin agente, del shell (remoto o local).
    color: Hsla,
    /// Fase 3: la nota de la sesión (su primera línea).
    note: Option<String>,
}

/// Anillo de la tarjeta elegida: borde de acento y un halo suave alrededor.
fn selection_ring(accent: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: accent.opacity(0.25),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(4.),
        inset: false,
    }]
}

impl Workspace {
    pub(super) fn open_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.connections.open = false;
        self.mcp.open = false;
        self.settings_panel.open = false;
        let active = self
            .sessions
            .active_id()
            .and_then(|id| self.sessions.iter().position(|e| e.id == id))
            .unwrap_or(0);
        self.overview = Some(OverviewState::new(active));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn close_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overview = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overview.is_some() {
            self.close_overview(window, cx);
        } else {
            self.open_overview(window, cx);
        }
    }

    /// Ids de las sesiones que coinciden con el filtro, en el orden de las pestañas.
    fn overview_ids(&self, cx: &App) -> Vec<u64> {
        let Some(o) = &self.overview else {
            return Vec::new();
        };
        let all: Vec<(u64, String)> = self.sessions.iter().map(|e| (e.id, self.tab_label(e.id, cx))).collect();
        filter_sessions(all.iter().map(|(_, name)| name.as_str()), &o.query)
            .into_iter()
            .filter_map(|i| all.get(i).map(|(id, _)| *id))
            .collect()
    }

    /// Cierra la vista y va a la sesión `id`.
    fn choose_overview(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.overview = None;
        self.activate(id, window, cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Teclado con la vista abierta: todo se queda en ella (nada llega a la terminal).
    pub(super) fn on_overview_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.overview_ids(cx);
        let Some(o) = self.overview.as_mut() else {
            return;
        };
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let row = isize::try_from(COLUMNS).unwrap_or(1);
        let key = ks.key.to_ascii_lowercase();
        let delta = match key.as_str() {
            "left" => Some(-1),
            "right" => Some(1),
            "up" => Some(-row),
            "down" => Some(row),
            "tab" => Some(if m.shift { -1 } else { 1 }),
            _ => None,
        };
        if let Some(delta) = delta {
            o.step(delta, ids.len());
            cx.notify();
            return;
        }
        match key.as_str() {
            "escape" => self.close_overview(window, cx),
            "space" if m.control && m.shift => self.close_overview(window, cx),
            "enter" => {
                if let Some(&id) = ids.get(o.selected) {
                    self.choose_overview(id, window, cx);
                }
            }
            "backspace" => o.backspace(),
            // AltGr llega como Ctrl+Alt: también escribe.
            _ if !m.control || m.alt => {
                if let Some(text) = ks.key_char.as_deref() {
                    o.insert(text);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn overview_card(&self, id: u64, cx: &App) -> Option<Card> {
        let c = &self.colors;
        let e = self.sessions.get(id)?;
        let view = e.value.view.read(cx);
        let (phase, last_exit) = view.shell_summary();
        let agent_color = self
            .running
            .iter()
            .find(|(sid, _, _)| *sid == id)
            .and_then(|(_, _, a)| self.catalog.get(&a.agent))
            .map(|a| Hsla::from(rgb(a.color)));
        let shell_color = if e.value.remote.is_some() { c.ok } else { c.accent };
        Some(Card {
            id,
            name: self.tab_label(id, cx),
            lines: view.last_lines(SNAPSHOT_LINES),
            status: session_status(self.exact_session_state(id, cx), phase, last_exit),
            color: agent_color.unwrap_or(shell_color),
            note: self.session_notes.of(id).map(crate::session_note::summary),
        })
    }

    /// Tarjeta: miniatura de la terminal (con anillo de acento si está elegida) y debajo el color,
    /// el nombre y el estado. Un clic va a la sesión.
    fn render_overview_card(&self, index: usize, card: Card, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let id = card.id;
        let muted = c.muted;
        let snapshot = v_flex()
            .w_full()
            .h(px(SNAPSHOT_HEIGHT))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(CARD_RADIUS))
            .bg(c.terminal)
            .overflow_hidden()
            .font_family(self.mono_font.clone())
            .text_size(px(10.))
            .line_height(px(15.))
            .text_color(c.muted)
            .map(|this| {
                if selected {
                    this.border_2().border_color(c.accent).shadow(selection_ring(c.accent))
                } else {
                    this.border_1()
                        .border_color(c.border)
                        .shadow(crate::motion::card_shadow(c.light))
                        .hover(move |s| s.border_color(muted))
                }
            })
            .children(
                card.lines
                    .into_iter()
                    .map(|l| div().w_full().whitespace_nowrap().overflow_hidden().child(l)),
            );
        let caption = h_flex()
            .gap(px(8.))
            .items_center()
            .child(div().size(px(8.)).flex_shrink_0().rounded(px(2.)).bg(card.color))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.text)
                    .child(card.name),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .text_color(card.status.color(c))
                    .child(card.status.label()),
            );
        let note = card.note.map(|n| {
            h_flex()
                .min_w_0()
                .gap(px(6.))
                .items_center()
                .text_size(px(11.5))
                .text_color(c.muted)
                .child(Icon::new(IconName::StickyNote).size(px(12.)).flex_shrink_0())
                .child(
                    div()
                        .min_w_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(n),
                )
        });
        v_flex()
            .id(("overview-card", index))
            .min_w_0()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| this.choose_overview(id, window, cx)))
            .child(snapshot)
            .child(caption)
            .children(note)
            .into_any_element()
    }

    /// La vista a pantalla completa (debajo de la barra de título, así los botones de la ventana
    /// siguen a mano): título, filtro y la cuadrícula de tarjetas.
    pub(super) fn render_overview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let o = self.overview.as_ref()?;
        let c = &self.colors;
        let ids = self.overview_ids(cx);
        let selected = o.selected;
        let header = h_flex()
            .gap(px(12.))
            .items_center()
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text)
                    .child("Sesiones"),
            )
            .child(div().text_size(px(13.)).text_color(c.muted).child(subtitle(
                self.sessions.iter().count(),
                ids.len(),
                &o.query,
            )))
            .child(div().flex_1())
            .child(super::palette_view::key_chip(OVERVIEW_SHORTCUT, c.border, c.muted));
        let data: Vec<Card> = ids.iter().filter_map(|&id| self.overview_card(id, cx)).collect();
        let cards: Vec<AnyElement> = data
            .into_iter()
            .enumerate()
            .map(|(i, card)| self.render_overview_card(i, card, i == selected, cx))
            .collect();
        let body = if cards.is_empty() {
            div()
                .pt(px(40.))
                .text_center()
                .text_size(px(13.))
                .text_color(c.muted)
                .child("Ninguna sesión coincide")
                .into_any_element()
        } else {
            div()
                .id("overview-grid")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                // Aire para el halo de la tarjeta elegida.
                .p(px(6.))
                .child(div().grid().grid_cols(COLUMNS).gap(px(18.)).children(cards))
                .into_any_element()
        };
        let panel = v_flex()
            .id("overview")
            .track_focus(&self.focus)
            .size_full()
            .gap(px(18.))
            .px(px(24.))
            .py(px(20.))
            .font_family(self.ui_font.clone())
            .child(header)
            .child(body);
        // Opaco aunque la ventana use Mica: las terminales de atrás no se trasparentan.
        let backdrop = Hsla { a: 1.0, ..c.surface };
        Some(
            deferred(
                div()
                    .id("overview-backdrop")
                    .absolute()
                    .top(TITLE_BAR_HEIGHT)
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(backdrop)
                    .occlude()
                    .child(crate::motion::appear(panel, "overview-appear")),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// Prueba de humo (`KUNTUR_SMOKE_OVERVIEW`, `KUNTUR_SMOKE_OVERVIEW_QUERY`): vista abierta después
    /// de `delay`, con texto opcional en el filtro.
    pub(super) fn smoke_overview(delay: Duration, window: &mut Window, cx: &mut Context<Self>) {
        if std::env::var_os("KUNTUR_SMOKE_OVERVIEW").is_none() {
            return;
        }
        let query = std::env::var("KUNTUR_SMOKE_OVERVIEW_QUERY").ok();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |w, window, cx| {
                w.open_overview(window, cx);
                if let (Some(q), Some(o)) = (query.as_deref(), w.overview.as_mut()) {
                    o.insert(q);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{OverviewState, SessionStatus, filter_sessions, session_status, subtitle, wrap_step};

    #[test]
    fn subtitulo_con_y_sin_filtro() {
        assert_eq!(subtitle(6, 6, ""), "6 abiertas · escribe para filtrar");
        assert_eq!(subtitle(1, 1, ""), "1 abierta · escribe para filtrar");
        assert_eq!(subtitle(6, 2, "cla"), "«cla» · 2 de 6");
    }
    use kuntur_agents::AgentState;
    use kuntur_term::ShellPhase;

    #[test]
    fn filtra_por_nombre_sin_tildes() {
        let names = ["PowerShell", "Claude", "ssh servidor", "Sesión 4"];
        assert_eq!(filter_sessions(names, ""), [0, 1, 2, 3]);
        assert_eq!(filter_sessions(names, "SER"), [2]);
        assert_eq!(filter_sessions(names, "sesion"), [3]);
        assert!(filter_sessions(names, "zzz").is_empty());
    }

    #[test]
    fn la_seleccion_da_la_vuelta() {
        assert_eq!(wrap_step(0, 5, 1), 1);
        assert_eq!(wrap_step(4, 5, 1), 0);
        assert_eq!(wrap_step(0, 5, -1), 4);
        // Arriba / abajo saltan una fila de tres.
        assert_eq!(wrap_step(1, 6, 3), 4);
        assert_eq!(wrap_step(4, 6, 3), 1);
        assert_eq!(wrap_step(1, 6, -3), 4);
        assert_eq!(wrap_step(0, 0, 1), 0, "sin tarjetas no hay selección");
        assert_eq!(wrap_step(9, 2, 0), 1, "una selección fuera de la lista se acomoda");
    }

    #[test]
    fn escribir_filtra_y_vuelve_a_la_primera() {
        let mut o = OverviewState::new(2);
        o.insert("cl\u{7}a");
        assert_eq!(o.query, "cla");
        assert_eq!(o.selected, 0);
        o.step(1, 3);
        o.backspace();
        assert_eq!(o.query, "cl");
        assert_eq!(o.selected, 0);
    }

    #[test]
    fn el_agente_manda_sobre_el_shell() {
        let s = session_status(Some(AgentState::Waiting), ShellPhase::Running, Some(1));
        assert_eq!(s, SessionStatus::Waiting);
        let s = session_status(Some(AgentState::Working), ShellPhase::Input, None);
        assert_eq!(s, SessionStatus::Running);
    }

    #[test]
    fn estado_del_shell() {
        assert_eq!(
            session_status(None, ShellPhase::Running, Some(0)),
            SessionStatus::Running
        );
        assert_eq!(session_status(None, ShellPhase::Input, None), SessionStatus::AtPrompt);
        assert_eq!(session_status(None, ShellPhase::Unknown, None), SessionStatus::AtPrompt);
        assert_eq!(
            session_status(None, ShellPhase::Input, Some(0)),
            SessionStatus::Succeeded
        );
        assert_eq!(
            session_status(None, ShellPhase::Prompt, Some(2)),
            SessionStatus::Failed(2)
        );
    }

    #[test]
    fn etiquetas_del_estado() {
        assert_eq!(SessionStatus::AtPrompt.label(), "en el prompt");
        assert_eq!(SessionStatus::Running.label(), "corriendo");
        assert_eq!(SessionStatus::Waiting.label(), "te espera");
        assert_eq!(SessionStatus::Succeeded.label(), "terminó bien");
        assert_eq!(SessionStatus::Failed(1).label(), "falló · 1");
    }
}
