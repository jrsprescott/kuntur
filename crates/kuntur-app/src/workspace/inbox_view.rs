//! Bandeja de atención (Fase 2, mejora 14): clic en el chip "N esperando" de la barra lateral,
//! Ctrl+Shift+I o la paleta ("Bandeja de atención"). Un panel flotante con las sesiones en Te
//! necesita / Trabajando / En revisión / Hecho y, en cada una, Atendido, Posponer (hasta nueva
//! actividad), No leído, En revisión y Hecho. Los estados "En revisión" y "Hecho" se ponen también
//! desde el menú de la pestaña (o de su fila en la barra lateral) y se guardan con la sesión.
//!
//! Nada de sondeos nuevos: la bandeja se refresca en la lectura del monitor que ya existe (cada 2 s)
//! y al dibujar. La lógica pura está en `crate::inbox`.

use super::*;
use crate::agents_panel::AgentRow;
use crate::i18n::{T, t};
use crate::inbox::{Activity, Bucket, Entry, InboxKey, Mark};
use crate::sidebar::AgentStatus;

const INBOX_WIDTH: f32 = 580.0;
const ROW_HEIGHT: f32 = 46.0;
/// Alto máximo de la lista (después se desplaza).
const LIST_MAX: f32 = 440.0;

/// Datos SINTÉTICOS de la prueba de humo: actividad y detalle de cada sesión.
struct SmokeRow {
    activity: Activity,
    detail: String,
}

#[derive(Default)]
pub(super) struct InboxState {
    /// Lo que el usuario marcó en cada sesión (las que no tienen nada no están).
    entries: HashMap<u64, Entry>,
    pub(super) open: bool,
    selected: usize,
    /// Sesión activa en el último dibujo (volver a una sesión la da por leída).
    last_active: Option<u64>,
    smoke: HashMap<u64, SmokeRow>,
}

impl Workspace {
    // ── Estado por sesión ───────────────────────────────────────────────────

    /// Actividad de la sesión según la última lectura del monitor y sus insignias.
    fn inbox_activity(&self, id: u64, rows: &[AgentRow]) -> Activity {
        if let Some(s) = self.inbox.smoke.get(&id) {
            return s.activity;
        }
        let mine = rows.iter().filter(|r| r.session_id == id);
        let mut a = Activity {
            badge: self.badges.get(&id).copied().unwrap_or(0),
            ..Activity::default()
        };
        for r in mine {
            a.needs_user |= r.needs_user();
            a.working |= AgentStatus::of(r) == AgentStatus::Working;
        }
        a
    }

    /// En cada lectura del monitor: "Atendido" y "Posponer" dejan de valer si hubo actividad nueva.
    pub(super) fn inbox_on_sample(&mut self, cx: &App) {
        if self.inbox.entries.is_empty() {
            return;
        }
        let rows = self.agent_rows(cx);
        let ids: Vec<u64> = self.inbox.entries.keys().copied().collect();
        for id in ids {
            let now = self.inbox_activity(id, &rows);
            if let Some(e) = self.inbox.entries.get_mut(&id) {
                e.refresh(now);
            }
        }
        self.inbox.entries.retain(|_, e| !e.is_empty());
    }

    /// Antes de dibujar: si cambió la sesión activa, la nueva queda leída.
    pub(super) fn inbox_note_active(&mut self) {
        let active = self.sessions.active_id();
        if active == self.inbox.last_active {
            return;
        }
        self.inbox.last_active = active;
        if let Some(e) = active.and_then(|id| self.inbox.entries.get_mut(&id)) {
            e.seen();
        }
    }

    /// Para `persist`: la marca de la sesión ("revision" / "hecho").
    pub(super) fn inbox_saved(&self, id: u64) -> Option<String> {
        self.inbox
            .entries
            .get(&id)
            .and_then(|e| e.mark)
            .map(|m| m.key().to_string())
    }

    /// Sesión restaurada: su marca guardada.
    pub(super) fn inbox_restore(&mut self, saved: &SessionConfig) {
        let mark = saved.inbox.as_deref().and_then(Mark::from_key);
        if let (Some(mark), Some(id)) = (mark, self.sessions.iter().last().map(|e| e.id)) {
            self.inbox.entries.insert(id, Entry::with_mark(Some(mark)));
        }
    }

    pub(super) fn inbox_forget(&mut self, id: u64) {
        self.inbox.entries.remove(&id);
        self.inbox.smoke.remove(&id);
    }

    /// ¿La sesión está marcada como no leída? (punto en su fila de la barra lateral).
    pub(super) fn inbox_unread(&self, id: u64) -> bool {
        self.inbox.entries.get(&id).is_some_and(|e| e.unread)
    }

    /// ¿La opción del menú de la pestaña es la marca que ya tiene la sesión?
    pub(super) fn inbox_item_marked(&self, id: u64, item: super::title_bar::TabItem) -> bool {
        use super::title_bar::TabItem;
        let mark = self.inbox.entries.get(&id).and_then(|e| e.mark);
        matches!(
            (item, mark),
            (TabItem::MarkReview, Some(Mark::Review)) | (TabItem::MarkDone, Some(Mark::Done))
        )
    }

    fn inbox_entry(&mut self, id: u64) -> &mut Entry {
        self.inbox.entries.entry(id).or_default()
    }

    /// En revisión / Hecho (la misma otra vez la quita). Se guarda con la sesión.
    pub(super) fn inbox_toggle_mark(&mut self, id: u64, mark: Mark, cx: &mut Context<Self>) {
        self.inbox_entry(id).toggle_mark(mark);
        self.inbox.entries.retain(|_, e| !e.is_empty());
        self.persist();
        cx.notify();
    }

    pub(super) fn inbox_mark_unread(&mut self, id: u64, cx: &mut Context<Self>) {
        self.inbox_entry(id).mark_unread();
        cx.notify();
    }

    /// "Atendido": limpia la insignia y la saca de "Te necesita" hasta que algo cambie.
    fn inbox_attend(&mut self, id: u64, cx: &mut Context<Self>) {
        self.badges.remove(&id);
        let rows = self.agent_rows(cx);
        let now = self.inbox_activity(id, &rows);
        self.inbox_entry(id).attend(now);
        cx.notify();
    }

    /// "Posponer": fuera de la bandeja hasta que haya actividad nueva.
    fn inbox_snooze(&mut self, id: u64, cx: &mut Context<Self>) {
        let rows = self.agent_rows(cx);
        let now = self.inbox_activity(id, &rows);
        self.inbox_entry(id).snooze(now);
        cx.notify();
    }

    /// Sesiones por sección (en el orden de las pestañas) y cuántas están pospuestas.
    fn inbox_groups(&self, cx: &App) -> (Vec<(Bucket, Vec<u64>)>, usize) {
        let rows = self.agent_rows(cx);
        let mut items = Vec::new();
        let mut snoozed = 0;
        for e in self.sessions.iter() {
            let now = self.inbox_activity(e.id, &rows);
            let entry = self.inbox.entries.get(&e.id).copied().unwrap_or_default();
            match entry.bucket(now) {
                Some(b) => items.push((e.id, b)),
                None if entry.is_snoozed() => snoozed += 1,
                None => {}
            }
        }
        (crate::inbox::group(&items), snoozed)
    }

    /// Filas en el orden en que se ven: (sección, sesión).
    fn inbox_flat(&self, cx: &App) -> Vec<(Bucket, u64)> {
        self.inbox_groups(cx)
            .0
            .into_iter()
            .flat_map(|(b, ids)| ids.into_iter().map(move |id| (b, id)))
            .collect()
    }

    // ── Abrir y cerrar ──────────────────────────────────────────────────────

    pub(super) fn open_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.overview = None;
        self.connections.open = false;
        self.mcp.open = false;
        self.settings_panel.open = false;
        self.inbox.open = true;
        self.inbox.selected = 0;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn close_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.inbox.open = false;
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inbox.open {
            self.close_inbox(window, cx);
        } else {
            self.open_inbox(window, cx);
        }
    }

    /// Teclado con la bandeja abierta: todo se queda en ella. `true` si estaba abierta.
    pub(super) fn inbox_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.inbox.open {
            return false;
        }
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let key = ks.key.to_ascii_lowercase();
        if m.control && m.shift && key == "i" {
            self.close_inbox(window, cx);
            return true;
        }
        if m.control || m.alt || m.platform {
            return true;
        }
        let flat = self.inbox_flat(cx);
        let n = flat.len();
        let current = flat
            .get(self.inbox.selected.min(n.saturating_sub(1)))
            .map(|&(_, id)| id);
        match crate::inbox::key(&key, m.shift) {
            Some(InboxKey::Up) if n > 0 => self.inbox.selected = (self.inbox.selected + n - 1) % n,
            Some(InboxKey::Down) if n > 0 => self.inbox.selected = (self.inbox.selected + 1) % n,
            Some(InboxKey::Close) => self.close_inbox(window, cx),
            Some(InboxKey::Go) => {
                if let Some(id) = current {
                    self.inbox_go(id, window, cx);
                }
            }
            Some(action) => {
                if let Some(id) = current {
                    self.inbox_action(id, action, cx);
                }
            }
            None => {}
        }
        cx.notify();
        true
    }

    fn inbox_go(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.inbox.open = false;
        self.activate(id, window, cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    fn inbox_action(&mut self, id: u64, action: InboxKey, cx: &mut Context<Self>) {
        match action {
            InboxKey::Attend => self.inbox_attend(id, cx),
            InboxKey::Snooze => self.inbox_snooze(id, cx),
            InboxKey::Unread => self.inbox_mark_unread(id, cx),
            InboxKey::Review => self.inbox_toggle_mark(id, Mark::Review, cx),
            InboxKey::Done => self.inbox_toggle_mark(id, Mark::Done, cx),
            InboxKey::Up | InboxKey::Down | InboxKey::Go | InboxKey::Close => {}
        }
        let n = self.inbox_flat(cx).len();
        self.inbox.selected = self.inbox.selected.min(n.saturating_sub(1));
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    pub(super) fn render_inbox(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.inbox.open {
            return None;
        }
        let c = &self.colors;
        let (groups, snoozed) = self.inbox_groups(cx);
        let rows_cache = self.agent_rows(cx);
        let mut body: Vec<AnyElement> = Vec::new();
        let mut index = 0;
        for (n, (bucket, ids)) in groups.iter().enumerate() {
            body.push(self.inbox_header(*bucket, ids.len(), n == 0));
            for &id in ids {
                body.push(self.inbox_row(index, *bucket, id, &rows_cache, cx));
                index += 1;
            }
        }
        if body.is_empty() {
            body.push(
                div()
                    .py(px(26.))
                    .text_center()
                    .text_size(px(13.))
                    .text_color(c.muted)
                    .child(t(T::InboxEmpty))
                    .into_any_element(),
            );
        }
        // Fase 3: en una ventana baja, menos aire arriba y la lista se desplaza (nada se corta).
        let fit = crate::fit::fit(self.viewport_h, 48., 48. + 34. + 16., LIST_MAX);
        let header = h_flex()
            .h(px(48.))
            .flex_shrink_0()
            .px(px(18.))
            .gap(px(10.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .child(Icon::new(IconName::Inbox).size(px(18.)).text_color(c.muted))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(T::Inbox)),
            )
            .child(div().flex_1())
            .when(snoozed > 0, |d| {
                d.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(c.muted)
                        .child(format!("{snoozed} {}", t(T::InboxSnoozedN))),
                )
            })
            .child(super::palette_view::key_chip("Esc", c.border, c.muted));
        let footer = h_flex()
            .h(px(34.))
            .flex_shrink_0()
            .px(px(18.))
            .items_center()
            .border_t_1()
            .border_color(c.border)
            .text_size(px(11.5))
            .text_color(c.muted)
            .whitespace_nowrap()
            .overflow_hidden()
            .child(div().flex_1().min_w_0().text_ellipsis().child(t(T::InboxKeys)))
            .child(div().pl(px(12.)).child("Ctrl+Shift+I"));
        let panel = v_flex()
            .id("inbox")
            .track_focus(&self.focus)
            .w(px(INBOX_WIDTH))
            .max_w(relative(0.92))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(14.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .text_size(px(UI_TEXT))
            .text_color(c.text)
            .child(header)
            .child(
                v_flex()
                    .id("inbox-list")
                    .max_h(px(fit.list_max))
                    .overflow_y_scroll()
                    .p(px(8.))
                    .children(body),
            )
            .child(footer);
        let dim = black().opacity(if c.light { 0.08 } else { 0.25 });
        Some(
            deferred(
                div()
                    .id("inbox-backdrop")
                    .absolute()
                    .top(TITLE_BAR_HEIGHT)
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(fit.top))
                    .bg(dim)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.close_inbox(window, cx)),
                    )
                    .child(crate::motion::appear(panel, "inbox-appear")),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// Color de cada sección (el mismo del punto de sus filas).
    fn inbox_color(&self, bucket: Bucket) -> Hsla {
        let c = &self.colors;
        match bucket {
            Bucket::NeedsYou => c.warn,
            Bucket::Working => c.ok,
            Bucket::Review => c.accent,
            Bucket::Done => c.muted,
        }
    }

    fn inbox_header(&self, bucket: Bucket, count: usize, first: bool) -> AnyElement {
        let c = &self.colors;
        let title = match bucket {
            Bucket::NeedsYou => T::InboxNeedsYou,
            Bucket::Working => T::InboxWorking,
            Bucket::Review => T::InboxReview,
            Bucket::Done => T::InboxDone,
        };
        h_flex()
            .px(px(10.))
            .pt(px(if first { 6. } else { 14. }))
            .pb(px(4.))
            .gap(px(8.))
            .items_center()
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c.muted)
            .child(div().size(px(7.)).rounded_full().bg(self.inbox_color(bucket)))
            .child(t(title).to_uppercase())
            .child(div().font_weight(FontWeight::NORMAL).child(count.to_string()))
            .into_any_element()
    }

    /// Detalle de la sesión: su agente y lo que hace, o "sin agente".
    fn inbox_detail(&self, id: u64, rows: &[AgentRow]) -> String {
        if let Some(s) = self.inbox.smoke.get(&id) {
            return s.detail.clone();
        }
        let mine: Vec<&AgentRow> = rows.iter().filter(|r| r.session_id == id).collect();
        let pick = mine
            .iter()
            .find(|r| r.needs_user())
            .or_else(|| mine.iter().find(|r| AgentStatus::of(r) == AgentStatus::Working))
            .or_else(|| mine.first());
        match pick {
            Some(r) => format!("{} · {}", r.name(), t(AgentStatus::of(r).label())),
            None => t(T::InboxNoAgent).to_string(),
        }
    }

    fn inbox_row(
        &self,
        index: usize,
        bucket: Bucket,
        id: u64,
        rows: &[AgentRow],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.colors;
        let selected = index == self.inbox.selected;
        let hover = c.hover;
        let entry = self.inbox.entries.get(&id).copied().unwrap_or_default();
        let group: SharedString = format!("inbox-row-{index}").into();
        let fg = |base: Hsla| if selected { white() } else { base };
        let label = self.tab_label(id, cx);
        let detail = self.inbox_detail(id, rows);
        let mut actions: Vec<(InboxKey, IconName, T, bool)> = Vec::new();
        if bucket == Bucket::NeedsYou {
            actions.push((InboxKey::Attend, IconName::Check, T::InboxAttend, false));
        }
        actions.extend([
            (InboxKey::Snooze, IconName::Clock, T::InboxSnooze, false),
            (InboxKey::Unread, IconName::Mail, T::InboxMarkUnread, entry.unread),
            (
                InboxKey::Review,
                IconName::Eye,
                T::InboxMarkReview,
                entry.mark == Some(Mark::Review),
            ),
            (
                InboxKey::Done,
                IconName::CheckCheck,
                T::InboxMarkDone,
                entry.mark == Some(Mark::Done),
            ),
        ]);
        let buttons = actions.into_iter().map(|(action, icon, tip, on)| {
            let tip_text: SharedString = match action {
                InboxKey::Snooze => format!("{} · {}", t(tip), t(T::InboxSnoozeTip)).into(),
                _ => t(tip).into(),
            };
            div()
                .id(SharedString::from(format!("inbox-{index}-{action:?}")))
                .size(px(26.))
                .flex_shrink_0()
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(if on { fg(c.accent) } else { fg(c.muted) })
                .when(on && !selected, |d| d.bg(c.accent.opacity(0.14)))
                .when(on && selected, |d| d.bg(white().opacity(0.22)))
                .hover(move |s| s.bg(if selected { white().opacity(0.18) } else { hover }))
                .tooltip(move |window, cx| Tooltip::new(tip_text.clone()).build(window, cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.inbox_action(id, action, cx);
                }))
                .child(Icon::new(icon).size(px(14.)))
        });
        h_flex()
            .id(("inbox-row", index))
            .group(group.clone())
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .px(px(10.))
            .gap(px(10.))
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .map(|this| {
                if selected {
                    this.bg(c.accent).text_color(white())
                } else {
                    this.text_color(c.text).hover(move |s| s.bg(hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| this.inbox_go(id, window, cx)))
            .child(
                div()
                    .size(px(8.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(fg(self.inbox_color(bucket))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap(px(6.))
                            .items_center()
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(label),
                            )
                            .when(entry.unread, |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .px(px(6.))
                                        .rounded(px(7.))
                                        .text_size(px(10.5))
                                        .bg(if selected {
                                            white().opacity(0.25)
                                        } else {
                                            c.accent.opacity(0.18)
                                        })
                                        .text_color(fg(c.accent))
                                        .child(t(T::InboxUnread)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(11.5))
                            .text_color(if selected { white().opacity(0.85) } else { c.muted })
                            .child(detail),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(2.))
                    .when(!selected, |d| d.opacity(0.).group_hover(group, |s| s.opacity(1.)))
                    .children(buttons),
            )
            .into_any_element()
    }

    // ── Prueba de humo ──────────────────────────────────────────────────────

    /// `KUNTUR_SMOKE_INBOX`: con 5 sesiones, actividad SINTÉTICA en cada una (nunca agentes reales),
    /// marcas a mano y la bandeja abierta a los 3 s.
    pub(super) fn smoke_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::env::var_os("KUNTUR_SMOKE_INBOX").is_none() {
            return;
        }
        self.config_path = None;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(3_000)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                let ids: Vec<u64> = w.sessions.iter().map(|e| e.id).collect();
                let plan: [(&str, Activity, &str, Option<Mark>, bool); 5] = [
                    (
                        "api-pagos",
                        Activity {
                            needs_user: true,
                            ..Activity::default()
                        },
                        "Claude Code · pide permiso · Bash(npm test)",
                        None,
                        false,
                    ),
                    (
                        "notas",
                        Activity::default(),
                        "sin agente · terminó un comando",
                        None,
                        true,
                    ),
                    (
                        "tienda-web",
                        Activity {
                            working: true,
                            ..Activity::default()
                        },
                        "Codex · trabajando · editando carrito.js",
                        None,
                        true,
                    ),
                    (
                        "blog",
                        Activity::default(),
                        "Claude Code · terminó",
                        Some(Mark::Review),
                        false,
                    ),
                    ("docs", Activity::default(), "sin agente", Some(Mark::Done), false),
                ];
                for (&id, (name, activity, detail, mark, unread)) in ids.iter().zip(plan) {
                    w.sessions.rename(id, name.to_string());
                    if let Some(e) = w.sessions.get_mut(id) {
                        e.value.manual_name = true;
                    }
                    w.inbox.smoke.insert(
                        id,
                        SmokeRow {
                            activity,
                            detail: detail.to_string(),
                        },
                    );
                    let mut entry = Entry::with_mark(mark);
                    if unread {
                        entry.mark_unread();
                    }
                    w.inbox.entries.insert(id, entry);
                }
                w.open_inbox(window, cx);
            });
        })
        .detach();
    }
}
