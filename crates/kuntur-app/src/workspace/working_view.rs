//! "Agentes trabajando" (0.9.0): la tarjeta del panel, con cuántos agentes hay y si alguno te
//! necesita, y la página que abre, con una tarjeta por agente: qué hizo, qué hace, cuánto contexto
//! lleva, su costo y Permitir / Rechazar / Ver sesión.

use kuntur_agents::{Answer, ExactState, Step, can_answer};

use super::files_panel::empty_note;
use super::settings_view::segmented_colors;
use super::*;
use crate::agents_panel::{RingLevel, format_elapsed};
use crate::i18n::{T, t};

/// Tarjetas por fila.
const COLUMNS: usize = 2;
/// Íconos que se ven en la tarjeta del panel.
const MAX_ICONS: usize = 6;

/// Qué agentes se ven en la página.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Needs,
    Running,
    Done,
}

impl Filter {
    const ALL: [Self; 4] = [Self::All, Self::Needs, Self::Running, Self::Done];

    fn label(self) -> &'static str {
        t(match self {
            Self::All => T::WorkingAll,
            Self::Needs => T::WorkingFilterNeeds,
            Self::Running => T::WorkingFilterOn,
            Self::Done => T::WorkingFilterDone,
        })
    }

    /// El filtro de una fila (nunca `All`): cada agente cuenta en uno solo.
    fn of(row: &AgentRow) -> Self {
        if row.needs_user() {
            Self::Needs
        } else if row.exact_state() == Some(ExactState::Done) {
            Self::Done
        } else {
            Self::Running
        }
    }

    fn accepts(self, row: &AgentRow) -> bool {
        self == Self::All || self == Self::of(row)
    }
}

/// La página.
#[derive(Default)]
pub(super) struct WorkingState {
    pub(super) open: bool,
    filter: Filter,
}

/// Costo en dólares con coma ("US$ 0,42").
fn cost_text(cents: u32) -> String {
    format!("US$ {},{:02}", cents / 100, cents % 100)
}

/// Cuántos agentes te necesitan, trabajan y terminaron.
fn tally(rows: &[AgentRow]) -> [usize; 3] {
    [Filter::Needs, Filter::Running, Filter::Done].map(|f| rows.iter().filter(|r| f.accepts(r)).count())
}

fn needs_word(n: usize) -> String {
    format!(
        "{n} {}",
        t(if n == 1 {
            T::WorkingNeedsOne
        } else {
            T::WorkingNeedsMany
        })
    )
}

fn done_word(n: usize) -> String {
    format!("{n} {}", t(if n == 1 { T::WorkingDoneOne } else { T::WorkingDoneMany }))
}

impl Workspace {
    pub(super) fn toggle_working(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.working.open {
            self.close_working(window, cx);
        } else {
            self.hide_views();
            self.working.open = true;
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn close_working(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.working.open = false;
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Esc cierra; ← / → cambian el filtro.
    pub(super) fn on_working_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = ev.keystroke.modifiers;
        let key = ev.keystroke.key.to_ascii_lowercase();
        if key == "escape" && !m.modified() {
            self.close_working(window, cx);
        } else if let Some(forward) = crate::keynav::horizontal(&key, m.modified()) {
            self.working.filter = crate::keynav::cycle(&Filter::ALL, self.working.filter, forward);
            cx.notify();
        } else {
            return false;
        }
        true
    }

    // ── Tarjeta del panel ───────────────────────────────────────────────────

    /// La tarjeta sobre la lista de agentes; un clic abre la página.
    pub(super) fn working_card(&self, rows: &[AgentRow], cx: &mut Context<Self>) -> Option<AnyElement> {
        if rows.is_empty() {
            return None;
        }
        let c = &self.colors;
        let hover = c.hover;
        let [needs, running, done] = tally(rows);
        let mut agents: Vec<&str> = Vec::new();
        let mut folders: HashSet<&str> = HashSet::new();
        for r in rows {
            if !agents.contains(&r.agent.as_str()) {
                agents.push(&r.agent);
            }
            folders.extend(r.folder.as_deref());
        }
        let places = folders.len();
        let icons = agents.iter().take(MAX_ICONS).map(|id| self.agent_mark(id, 15.));
        let mut counts: Vec<(String, Hsla)> = Vec::new();
        if running > 0 {
            counts.push((format!("{running} {}", t(T::WorkingRunning)), c.ok));
        }
        if needs > 0 {
            counts.push((needs_word(needs), c.warn));
        }
        if done > 0 && counts.len() < 2 {
            counts.push((done_word(done), c.muted));
        }
        let counts = counts.into_iter().enumerate().flat_map(|(i, (text, color))| {
            let dot = (i > 0).then(|| div().text_color(c.muted).child("·"));
            dot.into_iter()
                .chain(std::iter::once(div().text_color(color).child(text)))
        });
        Some(
            v_flex()
                .id("working-card")
                .flex_shrink_0()
                .mb(px(6.))
                .px(px(12.))
                .py(px(10.))
                .gap(px(7.))
                .rounded(px(10.))
                .border_1()
                .border_color(if self.working.open { c.accent } else { c.border })
                .bg(c.card)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tooltip(|window, cx| Tooltip::new(t(T::WorkingTip)).build(window, cx))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_working(window, cx)))
                .child(
                    h_flex()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t(T::WorkingTitle)),
                        )
                        .child(Icon::new(IconName::ArrowUpRight).size(px(13.)).text_color(c.accent)),
                )
                .child(
                    h_flex()
                        .gap(px(7.))
                        .items_center()
                        .text_size(px(11.5))
                        .text_color(c.muted)
                        .children(icons)
                        .when(places > 0, |d| {
                            let word = t(if places == 1 {
                                T::WorkingProject
                            } else {
                                T::WorkingProjects
                            });
                            d.child(format!("{} {places} {word}", t(T::WorkingIn)))
                        }),
                )
                .child(
                    h_flex()
                        .gap(px(5.))
                        .text_size(px(11.5))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .children(counts),
                )
                .into_any_element(),
        )
    }

    /// Ícono del agente `id`, sin fondo.
    pub(super) fn agent_mark(&self, id: &str, size: f32) -> AnyElement {
        let (letter, color) = self.catalog.get(id).map_or(('?', 0x88_8888), |a| (a.letter, a.color));
        side_panel::agent_glyph(crate::agent_icons::for_agent(id), letter, color, size)
    }

    // ── Página ──────────────────────────────────────────────────────────────

    pub(super) fn render_working(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let rows = self.agent_rows(cx);
        let now = now_secs();
        let shown: Vec<&AgentRow> = rows.iter().filter(|r| self.working.filter.accepts(r)).collect();
        let cards: Vec<AnyElement> = shown.iter().map(|r| self.agent_card(r, now, cx)).collect();
        let mut lines: Vec<Div> = Vec::new();
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            let line: Vec<AnyElement> = cards.by_ref().take(COLUMNS).collect();
            let filler = COLUMNS - line.len();
            lines.push(
                h_flex()
                    .w_full()
                    .flex_shrink_0()
                    .items_stretch()
                    .gap(px(14.))
                    .children(line)
                    .children((0..filler).map(|_| div().flex_1().min_w_0())),
            );
        }
        let subagents: Vec<Div> = shown.iter().filter_map(|r| self.subagents_card(r)).collect();
        v_flex()
            .id("working-view")
            .size_full()
            .overflow_y_scroll()
            .bg(c.terminal)
            .px(px(28.))
            .pt(px(20.))
            .pb(px(28.))
            .gap(px(14.))
            .child(self.working_header(&rows, cx))
            .when(shown.is_empty(), |d| {
                d.child(empty_note(c, t(T::WorkingNone), t(T::WorkingNoneHint)))
            })
            .children(lines)
            .children(subagents)
            .into_any_element()
    }

    /// Título, cuentas y el filtro.
    fn working_header(&self, rows: &[AgentRow], cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let hover = c.hover;
        let [needs, running, done] = tally(rows);
        let mut parts = Vec::new();
        if running > 0 {
            parts.push(format!("{running} {}", t(T::WorkingRunning)));
        }
        if needs > 0 {
            parts.push(needs_word(needs));
        }
        if done > 0 {
            parts.push(done_word(done));
        }
        let (track, picked) = segmented_colors(c);
        let filters = Filter::ALL.into_iter().zip([rows.len(), needs, running, done]);
        let filters = filters.enumerate().map(|(i, (filter, n))| {
            let on = filter == self.working.filter;
            div()
                .id(("working-filter", i))
                .h(px(26.))
                .px(px(11.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .cursor_pointer()
                .text_size(px(12.))
                .map(|d| {
                    if on {
                        d.bg(picked).text_color(c.text).font_weight(FontWeight::MEDIUM)
                    } else {
                        d.text_color(c.muted).hover(move |s| s.bg(hover))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.working.filter = filter;
                    cx.notify();
                }))
                .child(format!("{} {n}", filter.label()))
        });
        h_flex()
            .flex_shrink_0()
            .gap(px(16.))
            .items_center()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(T::WorkingTitle)),
                    )
                    .child(div().text_size(px(12.5)).text_color(c.muted).child(parts.join(" · "))),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .p(px(3.))
                    .gap(px(2.))
                    .rounded(px(9.))
                    .bg(track)
                    .border_1()
                    .border_color(c.border)
                    .children(filters),
            )
    }

    /// Tarjeta de un agente.
    fn agent_card(&self, r: &AgentRow, now: u64, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let status = crate::sidebar::AgentStatus::of(r);
        let tone = self.tone_color(status.tone());
        let asks = r.exact_state() == Some(ExactState::Permission);
        let place = self.card_place(r, cx);
        let header = h_flex()
            .gap(px(11.))
            .items_center()
            .child(self.agent_mark(&r.agent, 22.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        line(r.title().to_string())
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(line(place).text_size(px(11.5)).text_color(c.muted)),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(6.))
                    .items_center()
                    .text_size(px(11.5))
                    .text_color(tone)
                    .child(div().size(px(6.)).rounded_full().bg(tone))
                    .child(t(status.label())),
            );
        v_flex()
            .id(SharedString::from(format!("agent-card-{}", r.key())))
            .flex_1()
            .min_w_0()
            .p(px(16.))
            .gap(px(12.))
            .rounded(px(12.))
            .bg(c.surface_2)
            .border_1()
            .border_color(if asks { c.warn.opacity(0.6) } else { c.border })
            .child(header)
            .child(if asks { self.card_ask(r) } else { self.card_steps(r) })
            .child(div().flex_1())
            .child(self.card_numbers(r, now))
            .child(self.card_buttons(r, asks, cx))
            .into_any_element()
    }

    /// "api-pagos · main": la carpeta y su rama.
    fn card_place(&self, r: &AgentRow, cx: &App) -> String {
        let cwd = self.terminal(r.session_id, r.docked).and_then(|v| v.read(cx).cwd());
        let branch = cwd
            .and_then(|p| self.git_of(&p.to_string_lossy())?.branch.clone())
            .filter(|b| !b.is_empty());
        let mut parts: Vec<String> = Vec::new();
        parts.extend(r.folder.clone());
        parts.extend(branch);
        if r.task.is_some() {
            parts.push(r.name().to_string());
        }
        parts.join(" · ")
    }

    /// Lo último que hizo y lo que hace; al terminar, su resumen.
    fn card_steps(&self, r: &AgentRow) -> Div {
        let c = &self.colors;
        let Some(e) = &r.exact else {
            return div().text_size(px(12.)).text_color(c.muted).child(r.status_text());
        };
        let summary = e.summary.clone().filter(|_| e.state == ExactState::Done);
        let nothing = e.steps.is_empty() && summary.is_none();
        v_flex()
            .gap(px(7.))
            .children(e.steps.iter().map(|s| self.step_line(s)))
            .children(summary.map(|text| self.card_line(IconName::MessageSquare, c.muted, t(T::WorkingSummary), text)))
            .when(nothing, |d| {
                d.child(div().text_size(px(12.)).text_color(c.muted).child(r.status_text()))
            })
    }

    fn step_line(&self, s: &Step) -> Div {
        let c = &self.colors;
        let (icon, color) = if s.done {
            (IconName::Check, c.ok)
        } else {
            (IconName::LoaderCircle, c.accent)
        };
        self.card_line(icon, color, crate::agent_words::verb(s), crate::agent_words::object(s))
    }

    fn card_line(&self, icon: IconName, color: Hsla, verb: &'static str, text: String) -> Div {
        let c = &self.colors;
        h_flex()
            .gap(px(8.))
            .items_center()
            .text_size(px(12.))
            .child(Icon::new(icon).size(px(13.)).flex_shrink_0().text_color(color))
            .child(div().flex_shrink_0().font_weight(FontWeight::MEDIUM).child(verb))
            .child(
                line(text)
                    .font_family(self.mono_font.clone())
                    .text_size(px(11.5))
                    .text_color(c.muted),
            )
    }

    /// Lo que pide permiso, entero.
    fn card_ask(&self, r: &AgentRow) -> Div {
        let c = &self.colors;
        let what = r
            .exact
            .as_ref()
            .and_then(|e| e.command.clone().or_else(|| e.permission.clone()));
        v_flex()
            .gap(px(7.))
            .child(div().text_size(px(12.)).text_color(c.muted).child(t(T::WorkingWants)))
            .children(what.map(|what| {
                div()
                    .id(SharedString::from(format!("card-ask-{}", r.key())))
                    .max_h(px(160.))
                    .overflow_y_scroll()
                    .px(px(11.))
                    .py(px(9.))
                    .rounded(px(7.))
                    .bg(c.terminal)
                    .border_1()
                    .border_color(c.border)
                    .font_family(self.mono_font.clone())
                    .text_size(px(11.5))
                    .child(what)
            }))
    }

    /// Contexto usado, tiempo y costo.
    fn card_numbers(&self, r: &AgentRow, now: u64) -> Div {
        let c = &self.colors;
        let context = r.exact.as_ref().and_then(|e| e.context_pct);
        let since = r.exact.as_ref().map_or(r.started_at, |e| e.since);
        let mut numbers = vec![format_elapsed(now.saturating_sub(since))];
        numbers.extend(r.exact.as_ref().and_then(|e| e.cost_cents).map(cost_text));
        h_flex()
            .gap(px(10.))
            .items_center()
            .text_size(px(11.5))
            .text_color(c.muted)
            .children(context.map(|pct| {
                let color = match RingLevel::from_pct(f32::from(pct)) {
                    RingLevel::Critical => c.error,
                    RingLevel::High => c.warn,
                    RingLevel::Normal => c.accent,
                };
                h_flex()
                    .flex_1()
                    .gap(px(10.))
                    .items_center()
                    .child(t(T::ContextWord))
                    .child(
                        div().flex_1().h(px(4.)).rounded_full().bg(c.text.opacity(0.12)).child(
                            div()
                                .h_full()
                                .rounded_full()
                                .w(relative(f32::from(pct.min(100)) / 100.))
                                .bg(color),
                        ),
                    )
                    .child(format!("{pct} %"))
            }))
            .child(div().flex_shrink_0().child(numbers.join(" · ")))
    }

    /// Permitir / Rechazar / Ver sesión; al terminar, Revisar cambios / Responder.
    fn card_buttons(&self, r: &AgentRow, asks: bool, cx: &mut Context<Self>) -> Div {
        let (sid, docked, key) = (r.session_id, r.docked, r.key());
        let button = |name: &str, label: T, primary: bool| {
            self.small_button(format!("card-{name}-{key}").into(), t(label), primary)
        };
        let see = |label: T, cx: &mut Context<Self>| {
            button("see", label, false).on_click(cx.listener(move |this, _, window, cx| this.activate(sid, window, cx)))
        };
        let row = h_flex().gap(px(7.));
        if asks {
            let answers = can_answer(&r.agent).then(|| {
                [
                    (Answer::Allow, "allow", T::WorkingAllow),
                    (Answer::Deny, "deny", T::WorkingDeny),
                ]
                .map(|(answer, name, label)| {
                    let agent = r.agent.clone();
                    button(name, label, name == "allow").on_click(cx.listener(move |this, _, _, cx| {
                        this.answer_permission(sid, docked, &agent, answer, cx);
                    }))
                })
            });
            return row
                .children(answers.into_iter().flatten())
                .child(see(T::WorkingSee, cx));
        }
        if r.exact_state() == Some(ExactState::Done) {
            let review = button("review", T::WorkingReview, false).on_click(cx.listener(move |this, _, window, cx| {
                this.activate(sid, window, cx);
                this.show_changes(window, cx);
            }));
            return row.child(review).child(see(T::WorkingReplyTo, cx));
        }
        row.child(see(T::WorkingSee, cx))
    }

    /// "Subagentes de …": uno por uno, con lo que hace cada uno.
    fn subagents_card(&self, r: &AgentRow) -> Option<Div> {
        let c = &self.colors;
        let e = r.exact.as_ref()?;
        let (on, total) = e.subagent_counts();
        if on == 0 {
            return None;
        }
        let items = e.subagents.iter().map(|s| {
            let doing = s
                .action
                .clone()
                .unwrap_or_else(|| t(if s.working { T::WorkingWorking } else { T::WorkingIdle }).to_string());
            h_flex()
                .w(relative(0.5))
                .pr(px(12.))
                .gap(px(7.))
                .items_center()
                .text_size(px(12.))
                .child(div().size(px(6.)).flex_shrink_0().rounded_full().bg(if s.working {
                    c.ok
                } else {
                    c.muted.opacity(0.6)
                }))
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::MEDIUM)
                        .child(s.kind.clone()),
                )
                .child(line(doing).text_color(c.muted))
        });
        Some(
            v_flex()
                .flex_shrink_0()
                .p(px(16.))
                .gap(px(10.))
                .rounded(px(12.))
                .bg(c.surface_2)
                .border_1()
                .border_color(c.border)
                .child(
                    h_flex()
                        .gap(px(9.))
                        .items_center()
                        .child(
                            line(format!("{} {}", t(T::WorkingSubagents), r.title()))
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .px(px(8.))
                                .rounded_full()
                                .bg(c.text.opacity(0.08))
                                .text_size(px(11.))
                                .text_color(c.muted)
                                .child(format!("{on} {} {total} {}", t(T::WorkingOf), t(T::WorkingWorking))),
                        ),
                )
                .child(h_flex().flex_wrap().gap_y(px(7.)).children(items)),
        )
    }
}

/// Texto de una línea con elipsis.
fn line(text: String) -> Div {
    div()
        .min_w_0()
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::cost_text;

    #[test]
    fn costo_con_dos_decimales() {
        assert_eq!(cost_text(42), "US$ 0,42");
        assert_eq!(cost_text(5), "US$ 0,05");
        assert_eq!(cost_text(1_230), "US$ 12,30");
    }
}
