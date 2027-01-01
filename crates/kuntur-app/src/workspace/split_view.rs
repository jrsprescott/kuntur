//! Dibujo de las sesiones divididas (0.9.0): la pestaña compartida, el título de cada sesión, los
//! separadores y el lado que se pinta al arrastrar una pestaña. El reparto vive en `crate::split`.

use super::title_bar::{TAB_HEIGHT, TAB_RADIUS, TabDrag, tab_look};
use super::*;
use crate::agents_panel::AgentRow;
use crate::i18n::{T, t};
use crate::split::{Axis, Node, Side, Splits, Spot};

/// Alto del título de cada sesión.
const HEADER: f32 = 34.0;

#[derive(Default)]
pub(super) struct SplitState {
    pub(super) splits: Splits,
    /// Sesión agrandada: se ve sola, sin deshacer la división.
    zoomed: Option<u64>,
    /// Dónde caería la pestaña que se está arrastrando: sobre qué sesión y en qué lado.
    drop: Option<(u64, Spot)>,
}

/// Lo que viaja al arrastrar un separador (no se dibuja nada).
#[derive(Clone)]
pub(super) struct SplitDrag {
    member: u64,
    path: Vec<bool>,
}

impl Render for SplitDrag {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl Workspace {
    /// Sesiones de la división de `id` (solo ella si no está dividida).
    pub(super) fn split_panes(&self, id: u64) -> Vec<u64> {
        self.split.splits.of(id).map_or_else(|| vec![id], Node::panes)
    }

    /// Sesiones a la vista: la activa y, si no está agrandada, las de su división.
    pub(super) fn shown_sessions(&self) -> Vec<u64> {
        let Some(active) = self.sessions.active_id() else {
            return Vec::new();
        };
        if self.split.zoomed == Some(active) {
            vec![active]
        } else {
            self.split_panes(active)
        }
    }

    /// Al abrir Kuntur: las divisiones guardadas.
    pub(super) fn restore_splits(&mut self) {
        let ids = self.open_session_ids();
        let saved = std::mem::take(&mut self.settings.splits);
        self.split.splits = Splits::from_saved(&saved, |at| ids.get(usize::try_from(at).ok()?).copied());
    }

    /// Para guardar: cada sesión por su lugar en `saved` (las que se guardan, en orden).
    pub(super) fn splits_to_save(&self, saved: &[u64]) -> Vec<String> {
        self.split
            .splits
            .to_saved(|id| u64::try_from(saved.iter().position(|&s| s == id)?).ok())
    }

    /// Pone `id` a un lado de `target` y la deja activa.
    pub(super) fn place_session(
        &mut self,
        id: u64,
        target: u64,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.split.splits.place(id, target, side) {
            return;
        }
        self.split.zoomed = None;
        // Las de una división van juntas también en la lista.
        let index = |w: &Self, id: u64| w.sessions.iter().position(|e| e.id == id);
        if let (Some(from), Some(to)) = (index(self, id), index(self, target)) {
            self.sessions.move_to(id, if from < to { to } else { to + 1 });
        }
        self.persist();
        self.activate(id, window, cx);
        cx.notify();
    }

    /// "Ver al lado" (menú de la pestaña): a la derecha de la sesión activa.
    pub(super) fn can_open_beside(&self, id: u64) -> bool {
        self.sessions
            .active_id()
            .is_some_and(|a| !self.split.splits.together(id, a) && self.split.splits.can_place(id, a))
    }

    pub(super) fn open_beside(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(active) = self.sessions.active_id() {
            self.place_session(id, active, Side::Right, window, cx);
        }
    }

    pub(super) fn is_split(&self, id: u64) -> bool {
        self.split.splits.of(id).is_some()
    }

    /// La sesión sale de la división y vuelve a tener su pestaña; sigue abierta.
    pub(super) fn unsplit(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let rest = self.split_panes(id).into_iter().find(|&p| p != id);
        if !self.split.splits.remove(id) {
            return;
        }
        self.split.zoomed = None;
        if self.sessions.active_id() == Some(id)
            && let Some(rest) = rest
        {
            self.sessions.activate(rest);
        }
        self.persist();
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Se cerró la sesión.
    pub(super) fn forget_split(&mut self, id: u64) {
        self.split.splits.remove(id);
        if self.split.zoomed == Some(id) {
            self.split.zoomed = None;
        }
    }

    /// Clic en una sesión a la vista: pasa a ser la activa (Archivos y la línea de abajo la siguen).
    pub(super) fn focus_pane(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.sessions.active_id() != Some(id) && self.sessions.activate(id) {
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    // ── Soltar una pestaña ──────────────────────────────────────────────────

    /// La pestaña arrastrada pasa sobre `target`: ¿qué lado se pinta?
    fn drag_over_pane(&mut self, target: u64, ev: &DragMoveEvent<TabDrag>, cx: &mut Context<Self>) {
        let (b, at) = (ev.bounds, ev.event.position);
        let dragged = ev.drag(cx).id;
        let spot = if b.contains(&at) && self.split.splits.can_place(dragged, target) {
            let spot = Spot::at(
                f32::from(at.x - b.origin.x) / f32::from(b.size.width).max(1.),
                f32::from(at.y - b.origin.y) / f32::from(b.size.height).max(1.),
            );
            // El centro solo sirve para cambiar de lugar dos que ya están juntas.
            (spot != Spot::Center || self.split.splits.together(dragged, target)).then_some(spot)
        } else {
            None
        };
        let next = match spot {
            Some(spot) => Some((target, spot)),
            // Otra sesión pudo anotarse ya: solo se borra lo propio.
            None => self.split.drop.filter(|(t, _)| *t != target),
        };
        if next != self.split.drop {
            self.split.drop = next;
            cx.notify();
        }
    }

    fn drop_on_pane(&mut self, dragged: u64, window: &mut Window, cx: &mut Context<Self>) {
        match self.split.drop.take() {
            Some((target, Spot::Edge(side))) => self.place_session(dragged, target, side, window, cx),
            Some((target, Spot::Center)) => {
                self.split.splits.swap(dragged, target);
                self.persist();
            }
            None => {}
        }
        cx.notify();
    }

    /// Capa sobre una sesión mientras se arrastra algo: recibe la pestaña y pinta el lado elegido.
    pub(super) fn render_drop_zone(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !cx.has_active_drag() {
            return None;
        }
        let accent = self.colors.accent;
        let spot = self.split.drop.filter(|(t, _)| *t == id).map(|(_, spot)| spot);
        let paint = spot.map(|spot| {
            let area = div()
                .absolute()
                .rounded(px(crate::motion::CARD_RADIUS))
                .border_1()
                .border_dashed()
                .border_color(accent)
                .bg(accent.opacity(0.22));
            let half = relative(0.5);
            match spot {
                Spot::Center => area.inset_0(),
                Spot::Edge(Side::Left) => area.left_0().top_0().bottom_0().w(half),
                Spot::Edge(Side::Right) => area.right_0().top_0().bottom_0().w(half),
                Spot::Edge(Side::Top) => area.left_0().right_0().top_0().h(half),
                Spot::Edge(Side::Bottom) => area.left_0().right_0().bottom_0().h(half),
            }
        });
        Some(
            div()
                .id(("split-drop", id))
                .absolute()
                .inset_0()
                .on_drag_move(cx.listener(move |this, ev: &DragMoveEvent<TabDrag>, _, cx| {
                    this.drag_over_pane(id, ev, cx);
                }))
                .on_drop(cx.listener(|this, drag: &TabDrag, window, cx| this.drop_on_pane(drag.id, window, cx)))
                .children(paint)
                .into_any_element(),
        )
    }

    /// Prueba de humo: `KUNTUR_SMOKE_DRAG=x1,y1,x2,y2[,soltar]` arrastra de un punto a otro con eventos
    /// internos de la ventana (el mouse del sistema no se toca) y, si se pide, suelta.
    pub(super) fn smoke_drag(window: &Window, cx: &mut Context<Self>) {
        let Ok(text) = std::env::var("KUNTUR_SMOKE_DRAG") else {
            return;
        };
        let at: Vec<f32> = text.split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let &[x1, y1, x2, y2] = at.as_slice() else { return };
        let (from, to) = (point(px(x1), px(y1)), point(px(x2), px(y2)));
        let middle = point((from.x + to.x) / 2., (from.y + to.y) / 2.);
        let moved = |position| {
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::default(),
            })
        };
        let mut events = vec![
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            moved(middle),
            moved(to),
            moved(to),
        ];
        if text.ends_with("soltar") {
            events.push(PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: to,
                modifiers: Modifiers::default(),
                click_count: 1,
            }));
        }
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            for event in events {
                let sent = cx.update(|window, cx| {
                    window.dispatch_event(event, cx);
                });
                if sent.is_err() {
                    break;
                }
                cx.background_executor().timer(Duration::from_millis(150)).await;
            }
        })
        .detach();
    }

    // ── Terminales ──────────────────────────────────────────────────────────

    /// Las sesiones a la vista: una sola, o la división de la activa.
    pub(super) fn render_sessions(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(active) = self.sessions.active_id() else {
            return div().into_any_element();
        };
        let split = self.split.splits.of(active);
        let joined = split.is_none() && self.settings.tab_style == TabStyle::Joined;
        let gap = px(crate::motion::CARD_GAP);
        if let Some(cards) = self.render_compare_cards(cx) {
            return div()
                .size_full()
                .bg(self.colors.surface)
                .pt(px(2.))
                .px(gap)
                .pb(gap)
                .child(cards)
                .into_any_element();
        }
        let body = match split {
            None => self.render_terminals(active, None, cx),
            Some(_) if self.split.zoomed == Some(active) => self.render_pane(active, cx),
            Some(node) => self.render_node(node, active, &[], cx),
        };
        div()
            .size_full()
            .bg(self.colors.surface)
            .pt(px(if joined { 0. } else { 2. }))
            .pr(gap)
            .pb(gap)
            .pl(gap)
            .child(body)
            .into_any_element()
    }

    /// Una parte de la división; `path` es el camino hasta ella (para mover su separador).
    fn render_node(&self, node: &Node, member: u64, path: &[bool], cx: &mut Context<Self>) -> AnyElement {
        let (axis, ratio, first, second) = match node {
            Node::Pane(id) => return self.render_pane(*id, cx),
            Node::Split {
                axis,
                ratio,
                first,
                second,
            } => (*axis, *ratio, first, second),
        };
        let below = |second: bool| [path, &[second]].concat();
        let one = self.render_node(first, member, &below(false), cx);
        let other = self.render_node(second, member, &below(true), cx);
        let accent = self.colors.accent;
        let key: String = path.iter().map(|&s| if s { '1' } else { '0' }).collect();
        let drag = SplitDrag {
            member,
            path: path.to_vec(),
        };
        let gap = px(crate::motion::CARD_GAP);
        let sash = div()
            .id(SharedString::from(format!("split-sash-{key}")))
            .flex_shrink_0()
            .rounded(px(3.))
            .hover(move |s| s.bg(accent.opacity(0.3)))
            .map(|this| match axis {
                Axis::Row => this.w(gap).h_full().cursor_ew_resize(),
                Axis::Column => this.h(gap).w_full().cursor_ns_resize(),
            })
            .on_drag(drag, |drag, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| drag.clone())
            });
        // Cada parte crece según su proporción, sin contar el separador.
        let part = |grow: f32, child: AnyElement| {
            div()
                .flex_basis(px(0.))
                .flex_grow(grow)
                .min_w_0()
                .min_h_0()
                .child(child)
        };
        let here = path.to_vec();
        div()
            .id(SharedString::from(format!("split-{key}")))
            .size_full()
            .flex()
            .map(|this| match axis {
                Axis::Row => this.flex_row(),
                Axis::Column => this.flex_col(),
            })
            .on_drag_move(cx.listener(move |this, ev: &DragMoveEvent<SplitDrag>, _, cx| {
                let drag = ev.drag(cx);
                if drag.path != here {
                    return;
                }
                let member = drag.member;
                let (b, at) = (ev.bounds, ev.event.position);
                let ratio = match axis {
                    Axis::Row => f32::from(at.x - b.origin.x) / f32::from(b.size.width).max(1.),
                    Axis::Column => f32::from(at.y - b.origin.y) / f32::from(b.size.height).max(1.),
                };
                this.split.splits.set_ratio(member, &here, ratio);
                cx.notify();
            }))
            .child(part(ratio, one))
            .child(sash)
            .child(part(1. - ratio, other))
            .into_any_element()
    }

    fn render_pane(&self, id: u64, cx: &mut Context<Self>) -> AnyElement {
        let header = self.render_pane_header(id, cx);
        self.render_terminals(id, Some(header), cx)
    }

    /// Título de una sesión dividida: se arrastra para cambiarla de lugar; agrandar y quitar.
    fn render_pane_header(&self, id: u64, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let is_active = self.sessions.active_id() == Some(id);
        let name = self.tab_label(id, cx);
        let rows = self.agent_rows(cx);
        let row = rows.iter().find(|r| r.session_id == id && !r.docked);
        let status = row.map(|r| {
            let color = match (r.needs_user(), crate::sidebar::AgentStatus::of(r)) {
                (true, _) => c.warn,
                (false, crate::sidebar::AgentStatus::Working) => c.ok,
                _ => c.muted,
            };
            div()
                .min_w_0()
                .flex_shrink(1.)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(px(12.))
                .text_color(color)
                .child(AgentRow::status_text(r))
        });
        let zoomed = self.split.zoomed == Some(id);
        let (zoom_icon, zoom_tip) = if zoomed {
            (IconName::Minimize2, T::SplitRestore)
        } else {
            (IconName::Maximize2, T::SplitZoom)
        };
        let hover = c.hover;
        let button = |key: &'static str, icon: IconName, tip: T| {
            div()
                .id((key, id))
                .size(px(22.))
                .flex_shrink_0()
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(c.muted)
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| Tooltip::new(t(tip)).build(window, cx))
                .child(Icon::new(icon).size(px(13.)))
        };
        h_flex()
            .id(("pane-header", id))
            .h(px(HEADER))
            .flex_shrink_0()
            .pl(px(12.))
            .pr(px(6.))
            .gap(px(8.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .bg(c.terminal)
            .text_color(if is_active { c.text } else { c.muted })
            .on_drag(self.tab_drag(id, &name), |drag, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| drag.clone())
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_tab_menu(id, ev.position, cx);
                }),
            )
            .child(self.tab_mark(id, 15.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .font_weight(FontWeight::MEDIUM)
                    .child(name),
            )
            .children(status)
            .child(
                button("pane-zoom", zoom_icon, zoom_tip).on_click(cx.listener(move |this, _, window, cx| {
                    this.split.zoomed = (!zoomed).then_some(id);
                    this.focus_pane(id, window, cx);
                    cx.notify();
                })),
            )
            .child(
                button("pane-unsplit", IconName::Close, T::SplitRemove)
                    .on_click(cx.listener(move |this, _, window, cx| this.unsplit(id, window, cx))),
            )
            .into_any_element()
    }

    // ── Pestaña compartida ──────────────────────────────────────────────────

    /// Una pestaña para toda la división: "a | b". Cada nombre se usa como su propia pestaña.
    pub(super) fn render_split_tab(&self, panes: &[u64], cx: &mut Context<Self>) -> AnyElement {
        if let Some(tab) = self.render_compare_tab(panes, cx) {
            return tab;
        }
        let c = &self.colors;
        let active = self.sessions.active_id().filter(|id| panes.contains(id));
        let lit: Hsla = rgb(self.tab_icon_of(active.unwrap_or(panes[0]), false).color).into();
        let hover = c.hover;
        let mut parts: Vec<AnyElement> = Vec::new();
        for &id in panes {
            let Some(index) = self.sessions.iter().position(|e| e.id == id) else {
                continue;
            };
            if !parts.is_empty() {
                parts.push(
                    div()
                        .w(px(1.))
                        .h(px(14.))
                        .flex_shrink_0()
                        .bg(c.border)
                        .into_any_element(),
                );
            }
            let name = self.tab_label(id, cx);
            let here = active == Some(id);
            let tip = SharedString::from(name.clone());
            let part = h_flex()
                .id(("split-tab", id))
                .relative()
                .h(px(TAB_HEIGHT - 8.))
                .px(px(6.))
                .gap(px(7.))
                .items_center()
                .rounded(px(TAB_RADIUS - 3.))
                .cursor_pointer()
                .text_color(if here { c.text } else { c.muted })
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .map(|this| self.wire_tab(this, index, id, &name, cx))
                .child(self.tab_mark(id, 15.))
                // Con tres o más, solo la que se usa lleva su nombre.
                .when(panes.len() < 3 || here, |this| {
                    this.child(
                        div()
                            .max_w(px(96.))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .when(here, |this| this.font_weight(FontWeight::MEDIUM))
                            .child(name),
                    )
                })
                .children(self.tab_dot(id, cx))
                .children(self.tab_number_chip(index));
            parts.push(part.into_any_element());
        }
        h_flex()
            .id(("split-tabs", panes[0]))
            .relative()
            .flex_shrink_0()
            .h(px(self.tab_height()))
            .px(px(5.))
            .gap(px(4.))
            .items_center()
            .rounded(px(TAB_RADIUS))
            .border_1()
            .occlude()
            .text_size(px(UI_TEXT))
            .map(|this| {
                if active.is_some() {
                    tab_look(this, self.settings.tab_style, lit, c)
                } else {
                    this.border_color(c.border)
                }
            })
            .children(parts)
            .into_any_element()
    }
}
