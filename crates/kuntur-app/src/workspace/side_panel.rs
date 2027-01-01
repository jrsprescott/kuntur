//! Panel izquierdo como la barra lateral del Finder (ronda 2): buscador y secciones plegables
//! Sesiones, Agentes, Carpetas y Conexiones; abajo, "Agentes · uso", una fila por agente
//! instalado con su límite. Completo (240 px, o el ancho que se le dé arrastrando su borde) ↔
//! compacto (solo el riel de íconos, ver `rail_view.rs`); nunca se oculta. La lógica vive en `crate::sidebar`.
#![expect(clippy::unreadable_literal, reason = "colores 0xRRGGBB")]

use std::f32::consts::{FRAC_PI_2, TAU};

use kuntur_ssh::LinkState;

use super::files_panel::empty_note;
use super::title_bar::state_dot;
use super::*;
use crate::agent_icons::{AgentIcon, IconStyle};
use crate::agents_panel::{RingLevel, filter_rows, format_elapsed, ring_pct};
use crate::command_palette::matches;
use crate::i18n::{T, t};
use crate::sidebar::{
    AgentStatus, SHOWN_RECENT, Section, Tone, folder_label, folder_rows, is_collapsed, link_tone, push_recent,
    same_folder, session_in_folder, tab_for_connection, toggle_collapsed, toggle_favorite,
};

/// Lado de la celda de un agente instalado; la insignia va dentro del anillo.
const INSTALLED_TILE: f32 = 32.0;
const INSTALLED_BADGE: f32 = 24.0;
/// Fila de la barra "Agentes · uso", cuántas se ven sin desplazar y el ancho de su barrita.
const USAGE_ROW: f32 = 26.0;
const USAGE_ROWS: f32 = 6.5;
const USAGE_BAR: f32 = 48.0;

/// Ancho mínimo del panel completo al arrastrar su borde (px).
const PANEL_MIN: f32 = 200.0;
/// Ancho máximo del panel completo al arrastrar su borde (px).
const PANEL_MAX: f32 = 480.0;

/// Valor que viaja mientras se arrastra el borde del panel izquierdo.
#[derive(Clone, Copy, Debug)]
pub(super) struct PanelDrag;

impl Render for PanelDrag {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Ancho del panel completo: el guardado (dentro de los límites) o el de siempre.
pub(super) fn full_panel_width(saved: Option<f32>) -> f32 {
    saved
        .filter(|w| w.is_finite())
        .map_or(PANEL_FULL, |w| w.clamp(PANEL_MIN, PANEL_MAX))
}

/// Ancho del panel según el mouse al arrastrar su borde; `origin_x` = borde izquierdo de la ventana (el
/// riel va antes que el panel).
pub(super) fn panel_width_for_pointer(origin_x: f32, pointer_x: f32) -> f32 {
    full_panel_width(Some(pointer_x - origin_x - PANEL_COMPACT))
}

/// Color de un límite según lo usado: acento, aviso o error.
fn limit_color(pct: f32, c: &UiColors) -> Hsla {
    match RingLevel::from_pct(pct) {
        RingLevel::Critical => c.error,
        RingLevel::High => c.warn,
        RingLevel::Normal => c.accent,
    }
}

/// Color de marca 0xRRGGBB → GPUI.
pub(super) fn brand(color: u32) -> Hsla {
    rgb(color).into()
}

/// Tooltip de la fila: agente, lugar, modelo y contexto, el comando entero y la caché.
fn agent_row_tip(r: &AgentRow, now: u64) -> String {
    let mut head = vec![r.name().to_string(), r.place()];
    head.extend(r.extra());
    let mut lines = vec![head.join(" · ")];
    lines.extend(r.exact.as_ref().and_then(|e| e.action.clone()));
    if let Some(cache) = r.cache(now) {
        lines.push(cache.label());
        if let Some(tokens) = r.exact.as_ref().and_then(|e| e.cache?.recache_tokens) {
            let tokens = crate::usage_format::compact(tokens);
            lines.push(format!("{} {tokens} tokens", t(T::CacheRecache)));
        }
    }
    lines.join("\n")
}

/// Texto de una línea con elipsis.
pub(super) fn one_line(text: String) -> Div {
    div()
        .min_w_0()
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(text)
}

/// Insignia de un agente: letra en su color sobre un fondo tenue de ese color.
pub(super) fn badge(letter: char, color: u32, size: f32, radius: f32) -> Div {
    let color = brand(color);
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(radius))
        .flex()
        .items_center()
        .justify_center()
        .bg(color.opacity(0.18))
        .text_color(color)
        .text_size(px(size * 0.46))
        .font_weight(FontWeight::BOLD)
        .child(letter.to_string())
}

/// Insignia con el ícono de marca del agente (ajustes v0.2.1) sobre el mismo fondo tenue de su color;
/// sin ícono, la letra de siempre. Los logos de un solo color se pintan en el color de marca (se ven
/// igual de bien en los temas oscuros y en el claro); los de color, tal cual.
pub(super) fn icon_badge(icon: Option<AgentIcon>, letter: char, color: u32, size: f32, radius: f32) -> Div {
    let Some(icon) = icon else {
        return badge(letter, color, size, radius);
    };
    let tint = brand(color);
    let inner = px(size * 0.62);
    let base = div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(radius))
        .flex()
        .items_center()
        .justify_center()
        .bg(tint.opacity(0.18));
    match icon.style {
        IconStyle::Color => base.child(img(icon.path).size(inner)),
        IconStyle::Mono => base.child(svg().path(icon.path).size(inner).text_color(tint)),
    }
}

/// El ícono de marca del agente, sin fondo; sin ícono, su letra.
pub(super) fn agent_glyph(icon: Option<AgentIcon>, letter: char, color: u32, size: f32) -> AnyElement {
    let tint = brand(color);
    match icon {
        Some(icon) if matches!(icon.style, IconStyle::Color) => {
            img(icon.path).size(px(size)).flex_shrink_0().into_any_element()
        }
        Some(icon) => svg()
            .path(icon.path)
            .size(px(size))
            .flex_shrink_0()
            .text_color(tint)
            .into_any_element(),
        None => div()
            .flex_shrink_0()
            .text_size(px(size * 0.85))
            .font_weight(FontWeight::BOLD)
            .text_color(tint)
            .child(letter.to_string())
            .into_any_element(),
    }
}

/// Anillo de porcentaje (0–100) que empieza arriba y avanza en sentido horario.
fn ring(pct: f32, color: Hsla, track: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let stroke = 2.0;
            let size = bounds.size.width.min(bounds.size.height).as_f32();
            let r = (size - stroke) / 2.0;
            let (cx, cy) = (
                bounds.origin.x.as_f32() + bounds.size.width.as_f32() / 2.0,
                bounds.origin.y.as_f32() + bounds.size.height.as_f32() / 2.0,
            );
            let at = |a: f32| point(px(cx + r * a.cos()), px(cy + r * a.sin()));
            let start = -FRAC_PI_2;
            // Pista completa (dos medias vueltas: un arco de 360° no se puede dibujar de una vez).
            let mut t = PathBuilder::stroke(px(stroke));
            t.move_to(at(start));
            t.arc_to(point(px(r), px(r)), px(0.), false, true, at(start + TAU / 2.0));
            t.arc_to(point(px(r), px(r)), px(0.), false, true, at(start + TAU - 0.001));
            if let Ok(path) = t.build() {
                window.paint_path(path, track);
            }
            let frac = (pct / 100.0).clamp(0.0, 0.9999);
            if frac > 0.0 {
                let mut p = PathBuilder::stroke(px(stroke));
                p.move_to(at(start));
                p.arc_to(point(px(r), px(r)), px(0.), frac > 0.5, true, at(start + frac * TAU));
                if let Ok(path) = p.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .size_full()
}

impl Workspace {
    /// Insignia del agente `id` del catálogo (gris con "?" si ya no está).
    pub(super) fn agent_badge(&self, id: &str, size: f32, radius: f32) -> Div {
        let (letter, color) = self.catalog.get(id).map_or(('?', 0x888888), |a| (a.letter, a.color));
        icon_badge(crate::agent_icons::for_agent(id), letter, color, size, radius)
    }

    /// Insignia de un agente de los historiales de uso / auditoría.
    pub(super) fn usage_badge(&self, kind: AgentKind, size: f32, radius: f32) -> Div {
        match self.catalog.by_usage(kind) {
            Some(a) => icon_badge(crate::agent_icons::for_agent(&a.id), a.letter, a.color, size, radius),
            None => badge('?', 0x888888, size, radius),
        }
    }

    /// ¿El agente de este historial sigue instalado? (Uso de agentes marca los que no.)
    pub(super) fn usage_installed(&self, kind: AgentKind) -> bool {
        self.catalog
            .by_usage(kind)
            .is_some_and(|a| self.installed.contains(&a.id))
    }

    pub(super) fn render_side_panel(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let panel = v_flex()
            .h_full()
            .flex_shrink_0()
            // Sin borde: la tarjeta de la terminal, con su sombra, ya separa (estilo macOS).
            .bg(c.surface);
        match self.settings.sidebar {
            SidebarMode::Icons => {
                let agents = self.render_compact(cx);
                self.render_rail(agents, cx).into_any_element()
            }
            // El borde derecho es un separador que se arrastra (ver `sash.rs`); el ancho total
            // (panel + separador) es el de `panel_width`, con el que se alinea la barra de título.
            SidebarMode::Full => h_flex()
                .h_full()
                .flex_shrink_0()
                .child(self.render_rail(div().flex_1().into_any_element(), cx))
                .child(
                    panel
                        .border_r_0()
                        .w(px(self.panel_width() - PANEL_COMPACT - sash::HIT_WIDTH))
                        .child(self.render_finder_view(window, cx))
                        .child(self.render_panel_footer(cx)),
                )
                .child(sash::vertical_sash(
                    "panel-sash",
                    PanelDrag,
                    sash::SashColors {
                        background: c.surface,
                        line: c.border,
                        accent: c.accent,
                    },
                ))
                .into_any_element(),
        }
    }

    // ── Barra tipo Finder (completo) ────────────────────────────────────────

    /// Buscador arriba y, debajo, las secciones Sesiones, Agentes, Carpetas y Conexiones, cada una
    /// con su encabezado plegable. La búsqueda filtra todas (y muestra las plegadas si coinciden).
    fn render_finder_view(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let query = self.agent_query.trim().to_string();
        let searching = !query.is_empty();
        let rows = self.agent_rows(cx);
        let mut body: Vec<AnyElement> = Vec::new();
        for section in Section::ALL {
            let collapsed = is_collapsed(&self.settings.collapsed_sections, section);
            let (items, empty) = match section {
                Section::Sessions => (self.sidebar_sessions(&query, &rows, cx), None),
                Section::Agents => (
                    {
                        let mut items = self.sidebar_agents(&query, &self.rows_outside_compare(&rows), cx);
                        if !searching {
                            items.splice(0..0, self.compare_rows(cx));
                        }
                        if !searching && let Some(card) = self.working_card(&rows, cx) {
                            items.insert(0, card);
                        }
                        items.extend(self.sidebar_background(&query, cx));
                        items
                    },
                    Some(self.side_note(t(T::SideNoAgents)).into_any_element()),
                ),
                Section::Folders => (
                    self.sidebar_folders(&query, cx),
                    Some(self.side_note(t(T::SideNoFolders)).into_any_element()),
                ),
                Section::Connections => (self.sidebar_connections(&query, cx), Some(self.add_connection_row(cx))),
            };
            // Buscando, solo las secciones con resultados (aunque estén plegadas).
            if searching && items.is_empty() {
                continue;
            }
            let extra = match section {
                Section::Agents => self.waiting_chip(&rows, cx),
                Section::Connections => Some(self.manage_connections_button(cx)),
                _ => None,
            };
            let folded = collapsed && !searching;
            let top = if body.is_empty() { 4. } else { 12. };
            body.push(self.section_header(section, folded, top, extra, cx));
            if folded {
                continue;
            }
            if items.is_empty() {
                body.extend(empty);
            } else {
                body.extend(items);
            }
        }
        if body.is_empty() {
            body.push(empty_note(c, t(T::SideNoMatch), "").into_any_element());
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .child(self.render_search(window, cx))
            .child(
                v_flex()
                    .id("side-sections")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(8.))
                    .pb(px(8.))
                    .gap(px(1.))
                    .children(body),
            )
            .into_any_element()
    }

    /// Encabezado chico de una sección: clic pliega o despliega; la flecha aparece al pasar el
    /// mouse (siempre, si está plegada).
    fn section_header(
        &self,
        section: Section,
        collapsed: bool,
        top: f32,
        extra: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.colors;
        let group: SharedString = format!("side-head-{}", section.key()).into();
        let tip = if collapsed {
            t(T::SideExpand)
        } else {
            t(T::SideCollapse)
        };
        h_flex()
            .id(SharedString::from(format!("side-head-{}", section.key())))
            .group(group.clone())
            .h(px(crate::density::metrics().side_head))
            .mt(px(top))
            .px(px(10.))
            .gap(px(6.))
            .items_center()
            .flex_shrink_0()
            .cursor_pointer()
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c.muted)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_section(section, cx)))
            .child(div().flex_1().min_w_0().child(t(section.title())))
            .children(extra)
            .child(
                div()
                    .id(SharedString::from(format!("side-fold-{}", section.key())))
                    .opacity(if collapsed { 1. } else { 0. })
                    .group_hover(group, |s| s.opacity(1.))
                    .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                    .child(
                        Icon::new(if collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        })
                        .size(px(12.)),
                    ),
            )
            .into_any_element()
    }

    /// Nota tenue cuando una sección está vacía.
    fn side_note(&self, text: &'static str) -> Div {
        div()
            .px(px(10.))
            .py(px(4.))
            .text_size(px(11.5))
            .text_color(self.colors.muted)
            .child(text)
    }

    /// Fila base: ícono chico de color y nombre; la seleccionada, en una cápsula del acento suave.
    fn side_row(
        &self,
        id: impl Into<ElementId>,
        icon: IconName,
        icon_color: Hsla,
        label: String,
        selected: bool,
    ) -> Stateful<Div> {
        let c = &self.colors;
        let hover = c.hover;
        h_flex()
            .id(id)
            // Fase 3: 22 px con la densidad compacta.
            .h(px(crate::density::metrics().side_row))
            .flex_shrink_0()
            .px(px(10.))
            .gap(px(9.))
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(12.5))
            .map(|this| {
                if selected {
                    this.bg(c.selected).text_color(c.text).font_weight(FontWeight::MEDIUM)
                } else {
                    this.text_color(c.text).hover(move |s| s.bg(hover))
                }
            })
            .child(Icon::new(icon).size(px(15.)).text_color(icon_color))
            .child(
                div()
                    .flex_1()
                    // Un mínimo para que las marcas de la derecha (estado de git) no lo borren.
                    .min_w(px(76.))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(label),
            )
    }

    /// Color de un tono de estado.
    pub(super) fn tone_color(&self, tone: Tone) -> Hsla {
        match tone {
            Tone::Ok => self.colors.ok,
            Tone::Warn => self.colors.warn,
            Tone::Muted => self.colors.muted,
        }
    }

    // ── Sesiones ──

    /// Las pestañas abiertas; clic = ir a ella. A la derecha, las alertas sin ver o un punto ámbar
    /// si un agente de la sesión te espera.
    fn sidebar_sessions(&self, query: &str, rows: &[AgentRow], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = &self.colors;
        let active = self.sessions.active_id();
        // (sesión, nombre, remota, carpeta actual si es local).
        let ids: Vec<(u64, String, bool, Option<String>)> = self
            .sessions
            .iter()
            .map(|e| {
                let remote = e.value.remote.is_some();
                let cwd = (!remote)
                    .then(|| e.value.view.read(cx).cwd())
                    .flatten()
                    .map(|p| p.to_string_lossy().into_owned());
                (e.id, e.name.clone(), remote, cwd)
            })
            .collect();
        let labels: Vec<String> = ids.iter().map(|(id, ..)| self.tab_label(*id, cx)).collect();
        let ids_order: Vec<u64> = ids.iter().map(|(id, ..)| *id).collect();
        ids.into_iter()
            .zip(&labels)
            .filter_map(|((id, name, remote, cwd), label)| {
                let label = label.clone();
                if !matches(query, &format!("{label} {name}")) {
                    return None;
                }
                let selected = Some(id) == active;
                // Estado de git de la carpeta de la sesión (la rama, solo si aporta).
                let repeated = labels.iter().filter(|l| **l == label).count() > 1;
                let git = cwd.as_deref().and_then(|p| self.git_of(p));
                let marks = git.and_then(|s| {
                    let branch = s
                        .branch
                        .as_deref()
                        .is_some_and(|b| crate::git_status::show_branch(b, repeated));
                    self.git_marks(s, super::git_view::MarksPlace::Sidebar { branch })
                });
                let tip: Option<SharedString> = cwd
                    .as_deref()
                    .and_then(|p| self.git_tip(p).map(|g| format!("{p}\n{g}").into()));
                let badge = self.badges.get(&id).copied().unwrap_or(0);
                let attention = rows.iter().any(|r| r.session_id == id && r.needs_user());
                let trailing = if badge > 0 {
                    Some(
                        div()
                            .flex_shrink_0()
                            .px(px(6.))
                            .h(px(16.))
                            .rounded(px(8.))
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .bg(c.warn.opacity(0.2))
                            .text_color(c.warn)
                            .child(badge.to_string()),
                    )
                } else if attention {
                    Some(div().size(px(7.)).flex_shrink_0().rounded_full().bg(c.warn))
                } else if self.inbox_unread(id) {
                    // Fase 2: "Marcar como no leído".
                    Some(div().size(px(7.)).flex_shrink_0().rounded_full().bg(c.accent))
                } else {
                    None
                };
                // Fase 3: el compañero de un equipo (agent teams) va sangrado bajo su líder.
                let leader = self.teammate_leader(id);
                let icon = if remote {
                    IconName::Server
                } else if leader.is_some() {
                    IconName::CornerDownRight
                } else {
                    IconName::SquareTerminal
                };
                let tip = tip.or_else(|| {
                    let lead = leader.and_then(|l| labels.get(ids_order.iter().position(|&x| x == l)?))?;
                    Some(format!("{} {lead}", t(T::TmuxTeammateTip)).into())
                });
                Some(
                    self.side_row(
                        ("side-session", usize::try_from(id).unwrap_or(usize::MAX)),
                        icon,
                        // Fase 3: el color de su carpeta.
                        self.session_color(id, cx),
                        label,
                        selected,
                    )
                    .when(leader.is_some(), |d| d.ml(px(14.)))
                    .on_click(cx.listener(move |this, _, window, cx| this.activate(id, window, cx)))
                    // Fase 2: el mismo menú que la pestaña (plantilla, bandeja, worktree, PR, cerrar…).
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.open_tab_menu(id, ev.position, cx);
                        }),
                    )
                    .when_some(tip, |this, tip| {
                        this.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    })
                    .children(marks)
                    // Fase 2: prompts en cola de la sesión.
                    .children(self.prompt_queue_mark(id))
                    .children(self.pr_chip(id, cx))
                    .children(trailing)
                    .into_any_element(),
                )
            })
            .collect()
    }

    // ── Agentes ──

    /// Agentes corriendo (filtrados por la búsqueda y, si se eligió, solo los que esperan).
    fn sidebar_agents(&self, query: &str, rows: &[AgentRow], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let active = self.sessions.active_id();
        let now = now_secs();
        filter_rows(rows, query)
            .into_iter()
            .map(|r| self.render_agent_row(r, Some(r.session_id) == active, now, cx))
            .collect()
    }

    /// "N esperando" junto al título de Agentes: clic abre la bandeja de atención (Fase 2).
    fn waiting_chip(&self, rows: &[AgentRow], cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = &self.colors;
        let n = rows.iter().filter(|r| r.needs_user()).count();
        if n == 0 {
            return None;
        }
        Some(
            div()
                .id("side-waiting")
                .px(px(6.))
                .h(px(16.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.warn)
                .hover({
                    let bg = c.warn.opacity(0.15);
                    move |s| s.bg(bg)
                })
                .tooltip(|window, cx| Tooltip::new(t(T::InboxTip)).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_inbox(window, cx);
                }))
                .child(format!("{n} {}", t(T::SideOnlyWaiting)))
                .into_any_element(),
        )
    }

    /// Fila de un agente (0.9.0): la tarea y cuánto lleva; debajo, la carpeta y qué hace en palabras
    /// (en ámbar si te necesita). El contexto, solo cuando queda poco. Modelo, comando y caché, al
    /// pasar el mouse. Más abajo, Permitir / Rechazar y el comando sugerido.
    fn render_agent_row(&self, r: &AgentRow, in_active: bool, now: u64, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let sid = r.session_id;
        let hover = c.hover;
        let status = AgentStatus::of(r);
        let elapsed = format_elapsed(now.saturating_sub(r.exact.as_ref().map_or(r.started_at, |e| e.since)));
        let tip = SharedString::from(agent_row_tip(r, now));
        let failed = r.exact.as_ref().is_some_and(|e| e.failure.is_some()) && status == AgentStatus::Done;
        let second = if r.needs_user() && r.exact.is_some() || failed {
            c.warn
        } else {
            c.muted
        };
        let main = h_flex()
            .id(("agent", usize::try_from(r.key()).unwrap_or(usize::MAX)))
            .py(px(6.))
            .px(px(10.))
            .gap(px(9.))
            .items_start()
            .rounded(px(8.))
            .cursor_pointer()
            .map(|this| {
                if in_active {
                    this.bg(c.hover)
                } else {
                    this.hover(move |s| s.bg(hover))
                }
            })
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.activate(sid, window, cx)))
            .child(div().pt(px(1.)).child(self.agent_mark(&r.agent, 16.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap(px(6.))
                            .items_baseline()
                            .child(
                                one_line(r.title().to_string())
                                    .flex_1()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c.text),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(11.))
                                    .text_color(c.muted)
                                    .child(elapsed),
                            ),
                    )
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap(px(6.))
                            .items_center()
                            .when(status == AgentStatus::Working, |d| {
                                d.child(div().size(px(6.)).flex_shrink_0().rounded_full().bg(c.ok))
                            })
                            .child(one_line(r.subtitle()).text_size(px(11.5)).text_color(second)),
                    )
                    .children(r.context_alert().map(|pct| {
                        one_line(format!("{} · {pct} %", t(T::ContextFull)))
                            .text_size(px(11.))
                            .text_color(c.warn)
                    })),
            );
        let extras = self.render_row_extras(r, cx);
        if extras.is_empty() {
            return main.into_any_element();
        }
        // Con algo que responder (permiso) es una tarjeta con el borde del color del aviso.
        let asks = status == AgentStatus::Permission;
        v_flex()
            .rounded(px(10.))
            .border_1()
            .border_color(if asks {
                c.warn.opacity(0.35)
            } else {
                transparent_black()
            })
            .when(asks, |this| this.my(px(3.)).bg(c.warn.opacity(0.07)))
            .child(main)
            .children(extras)
            .into_any_element()
    }

    // ── Carpetas ──

    /// Favoritas y recientes, cada grupo con su subtítulo (si hay favoritas); clic = ir a la sesión
    /// que ya está ahí o abrir una nueva. La estrella (al pasar el mouse) la marca o desmarca como
    /// favorita.
    fn sidebar_folders(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rows: Vec<_> = folder_rows(
            &self.settings.favorite_folders,
            &self.settings.recent_folders,
            SHOWN_RECENT,
        )
        .into_iter()
        .filter(|f| matches(query, &f.path))
        .collect();
        let favs = rows.iter().take_while(|f| f.favorite).count();
        let mut items = self.folder_items(rows, cx);
        if favs > 0 {
            if items.len() > favs {
                items.insert(favs, self.side_subtitle(t(T::SideRecent)).into_any_element());
            }
            items.insert(0, self.side_subtitle(t(T::SideFavorites)).into_any_element());
        }
        items
    }

    /// Subtítulo chico dentro de una sección (Favoritas, Recientes).
    pub(super) fn side_subtitle(&self, text: &'static str) -> Div {
        div()
            .px(px(10.))
            .pt(px(6.))
            .pb(px(2.))
            .text_size(px(10.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.colors.muted)
            .child(text)
    }

    fn folder_items(&self, rows: Vec<crate::sidebar::FolderRow>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = &self.colors;
        let current = self.active_cwd(cx).map(|p| p.to_string_lossy().into_owned());
        let labels: Vec<String> = rows.iter().map(|f| folder_label(&f.path)).collect();
        rows.into_iter()
            .enumerate()
            .map(|(i, f)| {
                let here = current.as_deref().is_some_and(|cur| same_folder(cur, &f.path));
                let group: SharedString = format!("side-folder-{i}").into();
                // Estado de git (la rama, solo si no es main/master o si otra fila se llama igual).
                let label = folder_label(&f.path);
                let repeated = labels.iter().filter(|l| **l == label).count() > 1;
                let marks = self.git_of(&f.path).and_then(|s| {
                    let branch = s
                        .branch
                        .as_deref()
                        .is_some_and(|b| crate::git_status::show_branch(b, repeated));
                    self.git_marks(s, super::git_view::MarksPlace::Sidebar { branch })
                });
                let tip: SharedString = match self.git_tip(&f.path) {
                    Some(summary) => format!("{}\n{summary}\n{}", f.path, t(T::SideFolderTip)),
                    None => format!("{}\n{}", f.path, t(T::SideFolderTip)),
                }
                .into();
                let star_tip = if f.favorite {
                    t(T::SideUnfavorite)
                } else {
                    t(T::SideFavorite)
                };
                let (open_path, star_path) = (f.path.clone(), f.path.clone());
                let accent = c.accent;
                self.side_row(
                    ("side-folder", i),
                    if here { IconName::FolderOpen } else { IconName::Folder },
                    self.folder_color(&f.path),
                    label,
                    false,
                )
                .group(group.clone())
                .when(here, |this| this.font_weight(FontWeight::MEDIUM))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| this.open_folder(&open_path, window, cx)))
                .children(marks)
                .child(
                    div()
                        .id(("side-folder-star", i))
                        .flex_shrink_0()
                        .text_color(if f.favorite { accent } else { c.muted })
                        .when(!f.favorite, |this| {
                            this.opacity(0.).group_hover(group, |s| s.opacity(1.))
                        })
                        .hover(move |s| s.text_color(accent))
                        .tooltip(move |window, cx| Tooltip::new(star_tip).build(window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_favorite_folder(&star_path, cx);
                        }))
                        .child(Icon::new(IconName::Star).size(px(12.))),
                )
                .into_any_element()
            })
            .collect()
    }

    // ── Conexiones ──

    /// Conexiones SSH guardadas; clic = ir a su pestaña o conectar. El punto dice si está conectada
    /// (verde), conectando (ámbar) o caída (tenue).
    fn sidebar_connections(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = &self.colors;
        let tabs = self.remote_tabs();
        self.settings
            .connections
            .iter()
            .filter(|conn| matches(query, &format!("{} {} {}", conn.name, conn.user, conn.host)))
            .enumerate()
            .map(|(i, conn)| {
                let state =
                    tab_for_connection(tabs.iter().map(|(id, n, s)| (*id, n.as_str(), *s)), &conn.name).map(|(_, s)| s);
                let dot = link_tone(state).map(|tone| {
                    div()
                        .size(px(7.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(self.tone_color(tone))
                });
                let tip: SharedString = format!("{}@{} · {}", conn.user, conn.host, t(T::SideConnectionTip)).into();
                let name = conn.name.clone();
                let icon_color = if state == Some(LinkState::Connected) {
                    c.ok
                } else {
                    c.accent
                };
                self.side_row(("side-conn", i), IconName::Server, icon_color, conn.name.clone(), false)
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_connection(&name, window, cx)))
                    .children(dot)
                    .into_any_element()
            })
            .collect()
    }

    /// Sin conexiones guardadas: una fila tenue que abre el formulario.
    fn add_connection_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        self.side_row(
            "side-conn-add",
            IconName::Plus,
            c.muted,
            t(T::SideNoConnections).into(),
            false,
        )
        .text_color(c.muted)
        .on_click(cx.listener(|this, _, window, cx| this.new_connection_form(window, cx)))
        .into_any_element()
    }

    /// Botón chico en el encabezado de Conexiones: abre el gestor.
    fn manage_connections_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let text = c.text;
        div()
            .id("side-conn-manage")
            .size(px(16.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(c.muted)
            .hover(move |s| s.text_color(text))
            .tooltip(|window, cx| Tooltip::new(t(T::SideManageConnections)).build(window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.toggle_connections(window, cx);
            }))
            .child(Icon::new(IconName::Settings).size(px(12.)))
            .into_any_element()
    }

    /// Pestañas remotas abiertas: (sesión, conexión, estado).
    fn remote_tabs(&self) -> Vec<(u64, String, LinkState)> {
        self.sessions
            .iter()
            .filter_map(|e| {
                e.value
                    .remote
                    .as_ref()
                    .map(|r| (e.id, r.connection.clone(), r.main.state()))
            })
            .collect()
    }

    // ── Acciones de la barra ──

    pub(super) fn toggle_section(&mut self, section: Section, cx: &mut Context<Self>) {
        toggle_collapsed(&mut self.settings.collapsed_sections, section);
        self.persist();
        cx.notify();
    }

    pub(super) fn toggle_favorite_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        toggle_favorite(&mut self.settings.favorite_folders, path);
        self.persist();
        cx.notify();
    }

    /// Clic en una carpeta: la sesión local que ya está ahí (primero la activa) o una nueva en ella.
    /// Si la carpeta ya no existe, sale de las recientes.
    pub(super) fn open_folder(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.sessions.active_id();
        let mut local: Vec<(u64, String)> = self
            .sessions
            .iter()
            .filter(|e| e.value.remote.is_none())
            .filter_map(|e| {
                e.value
                    .view
                    .read(cx)
                    .cwd()
                    .map(|p| (e.id, p.to_string_lossy().into_owned()))
            })
            .collect();
        local.sort_by_key(|(id, _)| Some(*id) != active);
        if let Some(id) = session_in_folder(local.iter().map(|(id, p)| (*id, p.as_str())), path) {
            self.activate(id, window, cx);
            return;
        }
        if !Path::new(path).is_dir() {
            self.settings.recent_folders.retain(|r| !same_folder(r, path));
            self.persist();
            cx.notify();
            return;
        }
        let previous = self.exact.next_session_dir.replace(PathBuf::from(path));
        self.new_session(window, cx);
        self.exact.next_session_dir = previous;
    }

    /// Clic en una conexión: su pestaña (y si se cayó, reconecta) o una pestaña nueva conectada.
    fn open_connection(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = self.remote_tabs();
        match tab_for_connection(tabs.iter().map(|(id, n, s)| (*id, n.as_str(), *s)), name) {
            Some((id, state)) => {
                self.activate(id, window, cx);
                if state == LinkState::Disconnected {
                    self.reconnect_active(cx);
                }
            }
            None => self.connect_to(name, window, cx),
        }
    }

    /// Anota la carpeta de la sesión activa (local) entre las recientes (lo llama el monitor).
    pub(super) fn note_recent_folder(&mut self, cx: &mut Context<Self>) {
        if !self.record_folders {
            return;
        }
        let Some(cwd) = self.active_cwd(cx) else {
            return;
        };
        let path = cwd.to_string_lossy().into_owned();
        let home = self.home.as_ref().map(|h| h.to_string_lossy().into_owned());
        if push_recent(&mut self.settings.recent_folders, &path, home.as_deref()) {
            self.persist();
            cx.notify();
        }
    }
    /// Buscador: campo propio (como la paleta) con cursor cuando tiene el foco.
    fn render_search(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = &self.colors;
        let focused = self.search_focus.is_focused(window);
        // `Div` no implementa `Clone`: el cursor se construye cada vez que se usa.
        let accent = c.accent;
        let caret = move || div().w(px(1.5)).h(px(14.)).flex_shrink_0().bg(accent);
        let query = self.agent_query.clone();
        div().px(px(10.)).pt(px(10.)).pb(px(4.)).child(
            h_flex()
                .id("agent-search")
                .track_focus(&self.search_focus)
                .h(px(30.))
                .px(px(10.))
                .gap(px(8.))
                .items_center()
                .rounded(px(9.))
                .bg(c.card)
                .border_1()
                .border_color(if focused { c.accent.opacity(0.6) } else { c.hover })
                .cursor_text()
                .on_click(cx.listener(|this, _, window, cx| {
                    window.focus(&this.search_focus, cx);
                    cx.notify();
                }))
                .child(Icon::new(IconName::Search).size(px(14.)).text_color(c.muted))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .map(|this| {
                            if query.is_empty() {
                                this.when(focused, |this| this.child(caret()))
                                    .child(div().ml(px(1.)).text_color(c.muted).child(t(T::SideSearch)))
                            } else {
                                this.child(div().text_color(c.text).child(query.clone()))
                                    .when(focused, |this| this.child(caret()))
                            }
                        }),
                )
                .when(!query.is_empty(), |this| {
                    this.child(
                        div()
                            .id("agent-search-clear")
                            .size(px(18.))
                            .rounded(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(c.muted)
                            .cursor_pointer()
                            .hover(|s| s.text_color(c.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.agent_query.clear();
                                cx.notify();
                            }))
                            .child(Icon::new(IconName::Close).size(px(12.))),
                    )
                }),
        )
    }

    // ── Pie: agentes instalados e IA local ──────────────────────────────────────────

    fn render_panel_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = &self.colors;
        // Pestaña remota (F6): los agentes instalados en el servidor, no los de esta PC.
        let remote = self.active_remote_agents();
        let (ids, others) = match &remote {
            Some(names) => crate::connections::remote_agent_ids(&self.catalog, names),
            None => (self.installed.clone(), Vec::new()),
        };
        let rows: Vec<AnyElement> = ids.iter().map(|id| self.installed_row(id, cx)).collect();
        let hover = c.hover;
        // 0.9.0: los límites se pueden ver arriba; los de un servidor siempre van aquí.
        let here = self.settings.usage_place == UsagePlace::Bottom || remote.is_some();
        let has_agents = here && (!rows.is_empty() || !others.is_empty());
        v_flex()
            .flex_shrink_0()
            .border_t_1()
            .border_color(c.border)
            .px(px(8.))
            .pt(px(8.))
            .pb(px(8.))
            .gap(px(6.))
            .when(has_agents, |this| {
                this.child(
                    div()
                        .id("side-usage")
                        .px(px(6.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .text_size(px(11.))
                        .text_color(c.muted)
                        .tooltip(|window, cx| Tooltip::new(t(T::SideUsageTip)).build(window, cx))
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_usage(window, cx)))
                        .child(if remote.is_some() {
                            t(T::SideOnServer)
                        } else {
                            t(T::SideInstalled)
                        }),
                )
                .child(
                    v_flex()
                        .id("side-usage-rows")
                        .max_h(px(USAGE_ROW * USAGE_ROWS))
                        .overflow_y_scroll()
                        .children(rows),
                )
                .when(!others.is_empty(), |this| {
                    this.child(
                        div()
                            .px(px(6.))
                            .text_size(px(11.))
                            .text_color(c.muted)
                            .child(others.join(" · ")),
                    )
                })
            })
            // Ajustes v0.2.1: IA local (LM Studio, Ollama…), ver `local_ai_view.rs`.
            .children(self.render_local_ai(cx))
    }

    /// Tarjeta de uso de un agente instalado (límites, gráfico semanal y uso de hoy).
    pub(super) fn usage_card(&self, id: &str) -> Option<super::usage_card::UsageCard> {
        let agent = self.catalog.get(id)?;
        // Codex: sus registros; Claude Code: su línea de estado (F5b, con los ganchos instalados).
        // Si una ventana ya se reinició, cuenta desde 0 (ver `limits_log::current`).
        let now = super::now_secs_i64();
        let limits = match agent.usage {
            Some(AgentKind::Codex) => self.codex_limits.as_ref(),
            Some(AgentKind::ClaudeCode) => self.exact.claude_limits.as_ref(),
            _ => None,
        }
        .map(|l| kuntur_usage::limits_log::current(l, now));
        let action = if agent.ide {
            "IDE · clic: abrir en la carpeta de la sesión"
        } else {
            "clic: abrir en la sesión activa"
        };
        let series = match (agent.usage, limits.as_ref().and_then(|l| l.secondary_resets_at)) {
            (Some(kind), Some(end)) => self.limits_log.week_series(kind, end),
            _ => Vec::new(),
        };
        Some(super::usage_card::UsageCard {
            name: agent.name.clone().into(),
            icon: crate::agent_icons::for_agent(&agent.id),
            letter: agent.letter,
            color: agent.color,
            usage: agent.usage,
            limits,
            series,
            now,
            action,
            colors: self.colors.clone(),
            today: self.today_usage.clone(),
        })
    }

    /// Agente instalado en el riel: insignia dentro de un anillo cuando hay porcentaje real de su
    /// límite; sin dato, sin anillo.
    fn installed_tile(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let Some(card) = self.usage_card(id) else {
            return Empty.into_any_element();
        };
        let track = c.muted.opacity(0.25);
        let ring = ring_pct(card.limits.as_ref()).map(|p| ring(p, limit_color(p, c), track));
        let badge = icon_badge(
            card.icon,
            card.letter,
            card.color,
            INSTALLED_BADGE,
            INSTALLED_BADGE / 2.,
        );
        self.wire_installed(id, card, cx)
            .relative()
            .size(px(INSTALLED_TILE))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .children(ring)
            .child(badge)
            .into_any_element()
    }

    /// Fila de "Agentes · uso": ícono, nombre, barrita y porcentaje; sin dato real, una raya.
    fn installed_row(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let Some(card) = self.usage_card(id) else {
            return Empty.into_any_element();
        };
        let pct = ring_pct(card.limits.as_ref());
        let badge = icon_badge(card.icon, card.letter, card.color, 18., 5.);
        let name = card.name.clone();
        self.wire_installed(id, card, cx)
            .h(px(USAGE_ROW))
            .flex_shrink_0()
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .text_size(px(12.))
            .child(badge)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(c.text)
                    .child(name),
            )
            .children(pct.map(|p| {
                div()
                    .w(px(USAGE_BAR))
                    .h(px(4.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(c.muted.opacity(0.25))
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(relative(p / 100.))
                            .bg(limit_color(p, c)),
                    )
            }))
            .child(
                div()
                    .w(px(34.))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(11.))
                    .text_color(c.muted)
                    .child(pct.map_or_else(|| "—".to_string(), |p| format!("{p:.0} %"))),
            )
            .into_any_element()
    }

    /// Los agentes con límite conocido en la barra de título (0.9.0): ícono, barrita y porcentaje.
    pub(super) fn render_usage_top(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.settings.usage_place != UsagePlace::Top {
            return None;
        }
        let c = &self.colors;
        let items: Vec<AnyElement> = self
            .installed
            .iter()
            .filter_map(|id| {
                let card = self.usage_card(id)?;
                let pct = ring_pct(card.limits.as_ref())?;
                let color = match RingLevel::from_pct(pct) {
                    RingLevel::Normal => brand(card.color),
                    RingLevel::High | RingLevel::Critical => limit_color(pct, c),
                };
                let icon = agent_glyph(card.icon, card.letter, card.color, 15.);
                Some(
                    self.wire_installed(id, card, cx)
                        .occlude()
                        .h(px(28.))
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .rounded(px(7.))
                        .child(icon)
                        .child(
                            div()
                                .w(px(USAGE_BAR))
                                .h(px(4.))
                                .rounded_full()
                                .bg(c.muted.opacity(0.25))
                                .child(div().h_full().rounded_full().w(relative(pct / 100.)).bg(color)),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(c.muted)
                                .whitespace_nowrap()
                                .child(format!("{pct:.0} %")),
                        )
                        .into_any_element(),
                )
            })
            .collect();
        (!items.is_empty()).then(|| h_flex().flex_shrink_0().gap(px(2.)).children(items).into_any_element())
    }

    /// Lo común de un agente instalado: su tarjeta al pasar el mouse y abrirlo en la sesión activa con
    /// un clic (§3).
    fn wire_installed(&self, id: &str, card: super::usage_card::UsageCard, cx: &mut Context<Self>) -> Stateful<Div> {
        let hover = self.colors.hover;
        let launch_id = id.to_string();
        div()
            .id(SharedString::from(format!("installed-{id}")))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .tooltip(move |_, cx| card.view(cx))
            // Al pasar el mouse se relee el uso de hoy (en segundo plano, como mucho cada 30 s).
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if *hovered {
                    this.refresh_today_usage(cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.launch_agent(&launch_id, window, cx)))
    }

    // ── Compacto ────────────────────────────────────────────────────

    /// Lo que el riel lleva en medio con el panel compacto: buscador, agentes que corren e
    /// instalados.
    fn render_compact(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let rows = self.agent_rows(cx);
        let active = self.sessions.active_id();
        let hover = c.hover;
        let agents: Vec<AnyElement> = rows
            .iter()
            .map(|r| {
                let sid = r.session_id;
                let is_active = Some(sid) == active;
                let tip: SharedString = format!("{} · {} · {}", r.name(), r.place(), r.detail()).into();
                div()
                    .id(("compact-agent", usize::try_from(r.key()).unwrap_or(usize::MAX)))
                    .relative()
                    .w(px(PANEL_COMPACT))
                    .h(px(38.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.activate(sid, window, cx)))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .when(is_active, |this| this.child(accent_bar(c.accent, 18.)))
                    .child(
                        div()
                            .relative()
                            .size(px(34.))
                            .rounded(px(9.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|this| {
                                if is_active {
                                    this.bg(c.surface_2)
                                } else {
                                    this.hover(move |s| s.bg(hover))
                                }
                            })
                            .child(self.agent_badge(&r.agent, 26., 7.))
                            .child(
                                div()
                                    .absolute()
                                    .top(px(1.))
                                    .right(px(1.))
                                    .p(px(1.5))
                                    .rounded_full()
                                    .bg(c.surface)
                                    .child(state_dot(c, r.state, 7.)),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        // Pestaña remota (F6): los del servidor.
        let ids = match self.active_remote_agents() {
            Some(names) => crate::connections::remote_agent_ids(&self.catalog, &names).0,
            None => self.installed.clone(),
        };
        let tiles: Vec<AnyElement> = ids.iter().map(|id| self.installed_tile(id, cx)).collect();

        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_center()
            .gap(px(4.))
            .child(div().w(px(24.)).h(px(1.)).my(px(4.)).bg(c.border))
            .child(
                icon_button("compact-search", IconName::Search, c, t(T::SideSearch))
                    .size(px(34.))
                    .rounded(px(9.))
                    .on_click(cx.listener(|this, _, window, cx| this.focus_search(window, cx))),
            )
            .child(
                v_flex()
                    .id("compact-agents")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .gap(px(2.))
                    .children(agents),
            )
            .child(div().w(px(24.)).h(px(1.)).my(px(4.)).bg(c.border))
            .child(v_flex().items_center().gap(px(4.)).children(tiles))
            // Ajustes v0.2.1: proveedores de IA local.
            .child(
                v_flex()
                    .items_center()
                    .gap(px(4.))
                    .children(self.render_local_ai_compact(cx)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: GPUI exporta su propio atributo `test`, que taparía el de Rust.
    use super::{PANEL_COMPACT, PANEL_FULL, PANEL_MAX, PANEL_MIN, full_panel_width, panel_width_for_pointer};

    #[test]
    fn el_ancho_guardado_respeta_los_limites() {
        assert_eq!(full_panel_width(None), PANEL_FULL);
        assert_eq!(full_panel_width(Some(300.0)), 300.0);
        assert_eq!(full_panel_width(Some(50.0)), PANEL_MIN);
        assert_eq!(full_panel_width(Some(9_000.0)), PANEL_MAX);
        assert_eq!(
            full_panel_width(Some(f32::NAN)),
            PANEL_FULL,
            "un valor roto vuelve al de siempre"
        );
    }

    #[test]
    fn el_ancho_sigue_al_mouse_desde_el_borde_izquierdo() {
        assert_eq!(panel_width_for_pointer(0.0, PANEL_COMPACT + 320.0), 320.0);
        assert_eq!(panel_width_for_pointer(10.0, PANEL_COMPACT + 320.0), 310.0);
        assert_eq!(panel_width_for_pointer(0.0, PANEL_COMPACT + 20.0), PANEL_MIN);
    }
}
