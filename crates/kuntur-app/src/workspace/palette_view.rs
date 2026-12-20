//! Dibujo de la paleta de comandos al estilo de Spotlight / Raycast: centrada arriba, un campo de
//! búsqueda grande, "Comandos recientes" de la sesión activa y "Acciones" bajo títulos chicos, la
//! fila elegida con fondo de acento y un pie con las teclas. El estado y el filtro están en
//! `command_palette.rs`.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, TITLE_BAR_HEIGHT, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::block_menu_view::duration_label;
use crate::command_palette::{
    PaletteAction, PaletteChoice, PaletteEntry, PaletteGroup, PaletteItem, PaletteMode, PaletteState, RecentCommand,
    recent_meta,
};
use crate::theme_bridge::UiColors;

const PALETTE_WIDTH: f32 = 620.0;
const PALETTE_RADIUS: f32 = 14.0;
/// Separación entre la barra de título y la paleta.
const PALETTE_TOP: f32 = 48.0;
const SEARCH_HEIGHT: f32 = 56.0;
const ROW_HEIGHT: f32 = 40.0;
const FOOTER_HEIGHT: f32 = 36.0;
/// Alto máximo de la lista (después se desplaza).
const LIST_MAX: f32 = 420.0;
/// Comandos terminados que se leen de la terminal al abrir (el filtro busca en todos).
const RECENT_SCAN: usize = 200;
/// Atajo que abre y cierra la paleta (se muestra en el pie).
const PALETTE_SHORTCUT: &str = "Ctrl+Shift+P";

/// Ícono de cada acción, del mismo color que el texto.
fn action_icon(action: PaletteAction) -> IconName {
    use PaletteAction as A;
    match action {
        A::NewSession | A::NewSessionWith(_) => IconName::Plus,
        A::Overview => IconName::LayoutDashboard,
        A::RenameSession => IconName::Pencil,
        A::CloseSession => IconName::Close,
        A::NextSession => IconName::ChevronRight,
        A::PrevSession => IconName::ChevronLeft,
        A::ToggleDock => IconName::PanelBottom,
        A::Theme(_) => IconName::Palette,
        A::RailFull | A::RailIcons | A::PanelAgents | A::PanelFiles => IconName::PanelLeft,
        A::FontBigger | A::FontSmaller | A::FontReset => IconName::ALargeSmall,
        A::Usage | A::ExportUsage | A::EditPrices => IconName::ChartColumn,
        A::Audit | A::ExportAudit => IconName::ScrollText,
        A::RefreshAgents | A::LocalAiRefresh => IconName::RefreshCw,
        A::LaunchAgent(_) | A::LaunchInWorktree(_) | A::InstallClaudeHooks => IconName::Bot,
        A::SendSelectionToDock | A::SendSuggestion | A::SendLastOutputToAgent => IconName::ArrowRight,
        A::FindInOutput => IconName::Search,
        A::CopyLastOutput => IconName::Copy,
        A::FoldAll(_) => IconName::ChevronsUpDown,
        A::Connections | A::NewConnection | A::Reconnect => IconName::Server,
        A::Mcp => IconName::Plug,
        A::Settings => IconName::Settings,
        A::ServeFolder => IconName::Globe,
        A::StopWebServers => IconName::Square,
        A::Inbox => IconName::Inbox,
        A::SaveTemplate | A::EditTemplates | A::OpenTemplate(_) => IconName::LayoutTemplate,
        A::LaunchIsolated(_) => IconName::Lock,
        A::UnmarkIsolated => IconName::LockOpen,
    }
}

/// Recuadro chico con una tecla o atajo ("Esc", "Ctrl+Shift+T", "↵ ejecutar").
pub(super) fn key_chip(text: impl Into<SharedString>, border: Hsla, color: Hsla) -> Div {
    div()
        .flex_shrink_0()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(5.))
        .border_1()
        .border_color(border)
        .text_size(px(11.))
        .text_color(color)
        .whitespace_nowrap()
        .child(text.into())
}

/// Título de un grupo, en mayúsculas chicas y tenue.
fn section_header(group: PaletteGroup, first: bool, c: &UiColors) -> AnyElement {
    let title = match group {
        PaletteGroup::Recent => "COMANDOS RECIENTES",
        PaletteGroup::Sessions => crate::i18n::t(crate::i18n::T::PaletteSessions),
        PaletteGroup::Folders => crate::i18n::t(crate::i18n::T::PaletteFolders),
        PaletteGroup::Files => crate::i18n::t(crate::i18n::T::PaletteFiles),
        PaletteGroup::Actions => "ACCIONES",
    };
    div()
        .px(px(10.))
        .pt(px(if first { 6. } else { 12. }))
        .pb(px(4.))
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c.muted)
        .child(title)
        .into_any_element()
}

impl Workspace {
    /// Comandos terminados de la terminal que tiene el teclado en la sesión activa.
    pub(super) fn palette_recent(&self, cx: &App) -> Vec<RecentCommand> {
        self.sessions
            .active_id()
            .and_then(|id| self.focus_target(id))
            .map(|v| v.read(cx).recent_commands(RECENT_SCAN))
            .unwrap_or_default()
    }

    /// Enter en la paleta: ejecuta la acción elegida o vuelve a correr el comando reciente
    /// (`paste`: Ctrl+Enter, lo deja escrito sin ejecutarlo).
    pub(super) fn run_palette_choice(&mut self, paste: bool, window: &mut Window, cx: &mut Context<Self>) {
        match self.palette.as_ref().and_then(PaletteState::selected_choice) {
            Some(PaletteChoice::Action(action)) => self.run_action(action, window, cx),
            Some(PaletteChoice::Command(command)) => self.run_recent(command, paste, window, cx),
            Some(PaletteChoice::Session(id)) => {
                self.close_palette(window, cx);
                self.activate(id, window, cx);
            }
            Some(PaletteChoice::Folder(path)) => {
                self.close_palette(window, cx);
                self.open_folder(&path, window, cx);
            }
            Some(PaletteChoice::File(path)) => {
                self.close_palette(window, cx);
                self.open_from_files(std::path::PathBuf::from(path), true, window, cx);
            }
            None => {}
        }
    }

    /// Escribe `command` en la terminal activa: con Enter, o pegado para revisarlo (`paste`).
    pub(super) fn run_recent(&mut self, command: String, paste: bool, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.sessions.active_id().and_then(|id| self.focus_target(id));
        self.close_palette(window, cx);
        if let Some(view) = target {
            let view = view.read(cx);
            if paste {
                view.paste_text(command, Duration::ZERO);
            } else {
                view.send_line(command, Duration::ZERO);
            }
        }
    }

    /// Lleva a la vista la fila elegida (la primera muestra además el título de su grupo).
    pub(super) fn scroll_palette_to_selection(&self) {
        if let Some(p) = &self.palette {
            let row = if p.selected == 0 { 0 } else { p.row_position(p.selected) };
            self.palette_scroll.scroll_to_item(row);
        }
    }

    /// Prueba de humo (`KUNTUR_SMOKE_PALETTE`, `KUNTUR_SMOKE_PALETTE_QUERY`): paleta abierta después
    /// de `delay`, con texto o ya en "renombrar".
    pub(super) fn smoke_palette(delay: Duration, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(mode) = std::env::var("KUNTUR_SMOKE_PALETTE") else {
            return;
        };
        let query = std::env::var("KUNTUR_SMOKE_PALETTE_QUERY").ok();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |w, window, cx| {
                w.open_palette(window, cx);
                if mode == "rename" {
                    w.run_action(PaletteAction::RenameSession, window, cx);
                }
                if let (Some(q), Some(p)) = (query.as_deref(), w.palette.as_mut()) {
                    p.insert(q);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Paleta flotante centrada arriba: campo, lista agrupada y pie. Un clic fuera la cierra.
    pub(super) fn render_palette(&self, p: &PaletteState, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let renaming = match &p.mode {
            PaletteMode::Rename { current, .. } => Some(current.clone()),
            PaletteMode::Search => None,
        };
        let body: AnyElement = match &renaming {
            Some(current) => h_flex()
                .h(px(44.))
                .px(px(18.))
                .items_center()
                .text_size(px(12.5))
                .text_color(c.muted)
                .child(format!("Renombrar «{current}»"))
                .into_any_element(),
            None => self.palette_list(p, cx),
        };

        // El foco vive en el panel (no en la raíz): un clic en la barra o el riel no le quita el
        // teclado a la terminal.
        let panel = v_flex()
            .id("palette")
            .track_focus(&self.focus)
            .w(px(PALETTE_WIDTH))
            .max_w(relative(0.92))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(PALETTE_RADIUS))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .child(self.palette_field(p, renaming.is_some()))
            .child(body)
            .child(palette_footer(c, renaming.is_some(), &self.palette_footer_hints()));
        // Fase 2: el panel de acciones (Ctrl+K) va encima, abajo a la derecha; fuera del recorte
        // de la paleta, así una lista corta no lo corta.
        let panel = div()
            .relative()
            .w(px(PALETTE_WIDTH))
            .max_w(relative(0.92))
            .child(panel.w_full().max_w_full())
            .children(self.render_palette_actions(cx));

        let dim = black().opacity(if c.light { 0.08 } else { 0.25 });
        deferred(
            div()
                .id("palette-backdrop")
                .absolute()
                .top(TITLE_BAR_HEIGHT)
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .items_start()
                .justify_center()
                .pt(px(self.palette_fit().top))
                .bg(dim)
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_palette(window, cx)),
                )
                .child(crate::motion::appear(panel, "palette-appear")),
        )
        .with_priority(1)
        .into_any_element()
    }

    /// Fase 3: aire de arriba y alto de la lista según el alto de la ventana (en una ventana baja la
    /// paleta entra entera y la lista se desplaza).
    pub(super) fn palette_fit(&self) -> crate::fit::Fit {
        crate::fit::fit(
            self.viewport_h,
            PALETTE_TOP,
            SEARCH_HEIGHT + FOOTER_HEIGHT + 16.,
            LIST_MAX,
        )
    }

    /// Campo de búsqueda de 56 px: lupa, texto de 20 px (o guía tenue), cursor y "Esc".
    fn palette_field(&self, p: &PaletteState, renaming: bool) -> Div {
        let c = &self.colors;
        let placeholder = if renaming {
            "Nombre de la sesión"
        } else {
            "Buscar comandos y acciones"
        };
        let caret = div().w(px(2.)).h(px(24.)).flex_shrink_0().rounded(px(1.)).bg(c.accent);
        let text = h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .text_size(px(20.))
            .whitespace_nowrap()
            .overflow_hidden()
            .map(|this| {
                if p.query.is_empty() {
                    this.child(caret)
                        .child(div().ml(px(1.)).text_color(c.muted).child(placeholder))
                } else if p.replace_on_type {
                    // Nombre propuesto, "seleccionado": lo que se escriba lo reemplaza.
                    this.child(
                        div()
                            .px(px(2.))
                            .rounded(px(4.))
                            .bg(c.accent.opacity(0.28))
                            .text_color(c.text)
                            .child(p.query.clone()),
                    )
                    .child(caret)
                } else {
                    this.child(div().text_color(c.text).child(p.query.clone())).child(caret)
                }
            });
        h_flex()
            .h(px(SEARCH_HEIGHT))
            .flex_shrink_0()
            .px(px(18.))
            .gap(px(12.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .child(
                Icon::new(if renaming { IconName::Pencil } else { IconName::Search })
                    .size(px(20.))
                    .text_color(c.muted),
            )
            .child(text)
            .child(key_chip("Esc", c.border, c.muted))
    }

    /// Lista con los títulos de grupo y las filas como hijos directos (ver `row_position`).
    fn palette_list(&self, p: &PaletteState, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let entries = p.entries();
        if entries.is_empty() {
            return div()
                .py(px(22.))
                .text_center()
                .text_size(px(13.))
                .text_color(c.muted)
                .child("Sin resultados")
                .into_any_element();
        }
        let mut children: Vec<AnyElement> = Vec::with_capacity(entries.len() + 2);
        let mut index = 0;
        for (n, (group, count)) in p.sections().into_iter().enumerate() {
            children.push(section_header(group, n == 0, c));
            for entry in &entries[index..index + count] {
                let selected = index == p.selected;
                children.push(match entry {
                    PaletteEntry::Recent(r) => self.recent_row(index, r, selected, cx),
                    PaletteEntry::Session(s) => self.palette_session_row(index, s, selected, cx),
                    PaletteEntry::Folder(f) => self.palette_folder_row(index, f, selected, cx),
                    PaletteEntry::File(f) => self.palette_file_row(index, f, selected, cx),
                    PaletteEntry::Action(item) => self.action_row(index, item, selected, cx),
                });
                index += 1;
            }
        }
        v_flex()
            .id("palette-list")
            .track_scroll(&self.palette_scroll)
            .max_h(px(self.palette_fit().list_max))
            .overflow_y_scroll()
            .p(px(8.))
            .children(children)
            .into_any_element()
    }

    /// Base de una fila: 40 px, esquinas de 8 px; la elegida con fondo de acento y texto blanco.
    pub(super) fn palette_row_base(&self, id: ElementId, selected: bool) -> Stateful<Div> {
        let c = &self.colors;
        let hover = c.hover;
        h_flex()
            .id(id)
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .px(px(10.))
            .gap(px(12.))
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(13.))
            .map(|this| {
                if selected {
                    this.bg(c.accent).text_color(white())
                } else {
                    this.text_color(c.text).hover(move |s| s.bg(hover))
                }
            })
    }

    /// Comando reciente: ✓ / ✗ (o un círculo si no se sabe), el comando en monoespaciada, el código si
    /// falló y la duración; la fila elegida muestra "↵ ejecutar".
    fn recent_row(&self, index: usize, r: &RecentCommand, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let (icon, color) = match r.exit {
            Some(0) => (IconName::CircleCheck, c.ok),
            Some(_) => (IconName::CircleX, c.error),
            None => (IconName::Minus, c.muted),
        };
        let duration = r.duration.map(duration_label);
        let meta = recent_meta(r.exit, duration.as_deref());
        let command = r.command.clone();
        let line = command.lines().next().unwrap_or_default().to_string();
        let fg = |base: Hsla, alpha: f32| if selected { white().opacity(alpha) } else { base };
        self.palette_row_base(("palette-recent", index).into(), selected)
            .on_click(cx.listener(move |this, _, window, cx| this.run_recent(command.clone(), false, window, cx)))
            .child(Icon::new(icon).size(px(16.)).text_color(fg(color, 1.0)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(self.mono_font.clone())
                    .when(selected, |this| this.font_weight(FontWeight::SEMIBOLD))
                    .child(line),
            )
            .when(!meta.is_empty(), |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .text_color(fg(c.muted, 0.85))
                        .child(meta),
                )
            })
            .when(selected, |this| {
                this.child(key_chip("↵ ejecutar", white().opacity(0.5), white()))
            })
            .into_any_element()
    }

    /// Acción: ícono, "Grupo:" en tenue + acción, ✓ si es lo actual y su atajo.
    fn action_row(&self, index: usize, item: &PaletteItem, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let action = item.action;
        let (group, label) = match item.label.split_once(": ") {
            Some((g, l)) => (Some(format!("{g}:")), l.to_string()),
            None => (None, item.label.to_string()),
        };
        let fg = |base: Hsla, alpha: f32| if selected { white().opacity(alpha) } else { base };
        self.palette_row_base(("palette-item", index).into(), selected)
            .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx)))
            .child(
                Icon::new(action_icon(action))
                    .size(px(16.))
                    .text_color(fg(c.muted, 1.0)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(5.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when_some(group, |this, g| this.child(div().text_color(fg(c.muted, 0.8)).child(g)))
                    .child(div().min_w_0().text_ellipsis().child(label)),
            )
            .when(self.is_current(action), |this| {
                this.child(Icon::new(IconName::Check).size(px(14.)).text_color(fg(c.accent, 1.0)))
            })
            .when_some(item.shortcut, |this, s| {
                this.child(key_chip(s, fg(c.border, 0.5), fg(c.muted, 1.0)))
            })
            .into_any_element()
    }
}

/// Pie de 36 px: lo que hace Enter (y Ctrl+Enter) sobre el elemento elegido, "Ctrl+K Acciones"
/// (Fase 2) y el atajo de la paleta.
fn palette_footer(c: &UiColors, renaming: bool, item: &[(String, &'static str)]) -> Div {
    let hints: Vec<String> = if renaming {
        vec!["↵ guardar".into(), "Esc cancelar".into()]
    } else if item.is_empty() {
        vec!["↑ ↓ elegir".into()]
    } else {
        item.iter()
            .map(|(keys, label)| format!("{keys} {label}"))
            .chain(std::iter::once(format!(
                "Ctrl+K {}",
                crate::i18n::t(crate::i18n::T::PaletteActions)
            )))
            .collect()
    };
    h_flex()
        .h(px(FOOTER_HEIGHT))
        .flex_shrink_0()
        .px(px(18.))
        .gap(px(18.))
        .items_center()
        .border_t_1()
        .border_color(c.border)
        .text_size(px(12.))
        .text_color(c.muted)
        .whitespace_nowrap()
        .overflow_hidden()
        .children(hints.into_iter().map(|h| div().flex_shrink_0().child(h)))
        .child(div().flex_1())
        .child(PALETTE_SHORTCUT)
}
