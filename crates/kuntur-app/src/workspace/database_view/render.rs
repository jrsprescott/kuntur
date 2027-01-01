//! Dibujo del apartado «Bases de datos».

use std::ops::Range;

use gpui_kit::component::input::{Editor, Input};
use kuntur_db::ObjectKind;

use super::form::action;
use super::*;
use crate::databases::{TreeRow, subtitle, tree_row};
use crate::workspace::files_panel::empty_note;
use crate::workspace::preview_view::one_line;

/// Columna de conexiones y tablas, alto del editor y panel de la fila (px).
const SIDE_W: f32 = 250.0;
const EDITOR_H: f32 = 150.0;
const DETAIL_W: f32 = 290.0;
/// Alto de una fila del árbol (px).
const TREE_ROW_H: f32 = 26.0;

/// Texto de una línea con puntos suspensivos.
fn line(size: f32, color: Hsla) -> Div {
    div()
        .min_w_0()
        .text_size(px(size))
        .text_color(color)
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
}

impl Workspace {
    pub(in crate::workspace) fn render_database(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let main = if let Some(form) = &self.database.form {
            self.render_database_form(form, cx)
        } else if let Some(prompt) = &self.database.password {
            self.render_password_prompt(prompt, cx)
        } else if let Some(config) = self.selected_database() {
            self.render_database_work(config, cx)
        } else {
            empty_note(c, t(T::DbEmpty), t(T::DbEmptyHint)).into_any_element()
        };
        h_flex()
            .id("database-view")
            .size_full()
            .items_start()
            .bg(c.terminal)
            .text_color(c.text)
            .child(self.render_database_side(cx))
            .child(div().flex_1().min_w_0().h_full().child(main))
            .into_any_element()
    }

    // ── Izquierda: conexiones y tablas ──────────────────────────────────────

    fn render_database_side(&self, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let rows: Vec<AnyElement> = self
            .settings
            .databases
            .iter()
            .enumerate()
            .map(|(i, d)| self.render_database_row(i, d, cx))
            .collect();
        v_flex()
            .w(px(SIDE_W))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .h(px(44.))
                    .flex_shrink_0()
                    .pl(px(16.))
                    .pr(px(8.))
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(T::KeyDatabase)),
                    )
                    .child(
                        icon_button("db-new", IconName::Plus, c, t(T::DbNew))
                            .on_click(cx.listener(|this, _, window, cx| this.new_database(window, cx))),
                    ),
            )
            .child(
                v_flex()
                    .id("db-connections")
                    .flex_shrink_0()
                    .max_h(relative(0.4))
                    .overflow_y_scroll()
                    .px(px(8.))
                    .pb(px(8.))
                    .gap(px(2.))
                    .children(rows),
            )
            .child(self.render_database_tree(cx))
    }

    fn render_database_row(&self, index: usize, config: &DatabaseConfig, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let on = self.database.selected.as_ref() == Some(&config.name);
        let confirming = self.database.confirm_delete.as_ref() == Some(&config.name);
        let group = SharedString::from(format!("db-row-{index}"));
        let name = config.name.clone();
        let small = |id: &'static str, icon: IconName, tip: T| icon_button((id, index), icon, c, t(tip)).size(px(22.));
        let (edit, delete) = (name.clone(), name.clone());
        let buttons = h_flex()
            .flex_shrink_0()
            .when(!confirming, |this| {
                this.invisible().group_hover(group.clone(), Styled::visible).child(
                    small("db-edit", IconName::Pencil, T::DbEdit).on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.edit_database(&edit, window, cx);
                    })),
                )
            })
            .child(
                // El primer clic pide confirmar; el segundo borra.
                small(
                    "db-delete",
                    IconName::Trash,
                    if confirming { T::DbDeleteConfirm } else { T::DbDelete },
                )
                .when(confirming, |this| this.text_color(c.error))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if confirming {
                        this.delete_database(&delete, cx);
                    } else {
                        this.database.confirm_delete = Some(delete.clone());
                        cx.notify();
                    }
                })),
            );
        let detail = if confirming {
            t(T::DbDeleteConfirm).to_string()
        } else {
            subtitle(&config.source)
        };
        h_flex()
            .id(("db-connection", index))
            .group(group)
            .px(px(8.))
            .py(px(6.))
            .gap(px(9.))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .map(|this| {
                if on {
                    this.bg(c.selected)
                } else {
                    this.hover(move |s| s.bg(hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| this.select_database(&name, window, cx)))
            .child(
                Icon::new(IconName::Database)
                    .size(px(14.))
                    .text_color(if on { c.accent } else { c.muted }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(line(12.5, c.text).child(config.name.clone()))
                    .child(line(11., if confirming { c.error } else { c.muted }).child(detail)),
            )
            .child(buttons)
            .into_any_element()
    }

    fn render_database_tree(&self, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let state = &self.database;
        let note = |text: SharedString, color: Hsla| div().px(px(16.)).text_size(px(12.)).text_color(color).child(text);
        let body = match &state.objects {
            Load::Idle => return v_flex(),
            Load::Loading => note(t(T::DbConnecting).into(), c.muted).into_any_element(),
            Load::Failed(e) => v_flex()
                .gap(px(10.))
                .child(note(e.clone(), c.error))
                .child(
                    h_flex()
                        .px(px(16.))
                        .child(action(c, "db-retry", t(T::DbRetry), false).on_click(cx.listener(
                            |this, _, window, cx| {
                                if let Some(name) = this.database.selected.clone() {
                                    this.select_database(&name, window, cx);
                                }
                            },
                        ))),
                )
                .into_any_element(),
            Load::Ready(objects) if objects.is_empty() => note(t(T::DbNoTables).into(), c.muted).into_any_element(),
            Load::Ready(_) if state.shown.is_empty() => note(t(T::DbNoMatch).into(), c.muted).into_any_element(),
            Load::Ready(_) => {
                let columns = self.expanded_columns();
                uniform_list(
                    "db-tree",
                    state.shown.len() + columns.map_or(0, |(_, n)| n),
                    cx.processor(|this, range: Range<usize>, _, cx| this.render_tree_rows(range, cx)),
                )
                .size_full()
                .px(px(8.))
                .into_any_element()
            }
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(c.border)
            .pt(px(8.))
            .gap(px(8.))
            .when(state.objects.ready().is_some_and(|o| !o.is_empty()), |this| {
                this.children(state.filter.as_ref().map(|(input, _)| {
                    div()
                        .px(px(8.))
                        .child(Input::new(input).text_color(c.text).aria_label(t(T::DbFilter)))
                }))
            })
            .child(div().flex_1().min_h_0().child(body))
    }

    /// Posición (entre las visibles) de la tabla desplegada y cuántas columnas muestra.
    fn expanded_columns(&self) -> Option<(usize, usize)> {
        let table = self.database.table?;
        let at = self.database.shown.iter().position(|&i| i == table)?;
        Some((at, self.database.columns.ready().map_or(0, Vec::len)))
    }

    fn render_tree_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let expanded = self.expanded_columns();
        let (at, columns) = (expanded.map(|(at, _)| at), expanded.map_or(0, |(_, n)| n));
        range
            .filter_map(|i| match tree_row(i, at, columns) {
                TreeRow::Object(position) => self.render_tree_object(*self.database.shown.get(position)?, cx),
                TreeRow::Column(column) => self.render_tree_column(column),
            })
            .collect()
    }

    fn render_tree_object(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = &self.colors;
        let hover = c.hover;
        let object = self.database.objects.ready()?.get(index)?;
        let on = self.database.table == Some(index);
        let icon = match object.kind {
            ObjectKind::Table => IconName::Sheet,
            ObjectKind::View => IconName::Eye,
        };
        Some(
            h_flex()
                .id(("db-object", index))
                .w_full()
                .h(px(TREE_ROW_H))
                .px(px(8.))
                .gap(px(8.))
                .items_center()
                .rounded(px(6.))
                .cursor_pointer()
                .map(|this| {
                    if on {
                        this.bg(c.selected)
                    } else {
                        this.hover(move |s| s.bg(hover))
                    }
                })
                .on_click(cx.listener(move |this, _, window, cx| this.open_database_table(index, window, cx)))
                .child(
                    Icon::new(icon)
                        .size(px(13.))
                        .text_color(if on { c.accent } else { c.muted }),
                )
                .child(line(12.5, c.text).child(object.label()))
                .into_any_element(),
        )
    }

    fn render_tree_column(&self, index: usize) -> Option<AnyElement> {
        let c = &self.colors;
        let column = self.database.columns.ready()?.get(index)?;
        Some(
            h_flex()
                .h(px(TREE_ROW_H))
                .pl(px(29.))
                .pr(px(8.))
                .gap(px(8.))
                .items_center()
                .child(
                    line(12., c.text)
                        .flex_1()
                        .when(column.primary_key, |this| this.font_weight(FontWeight::SEMIBOLD))
                        .child(column.name.clone()),
                )
                .child(line(11., c.muted).flex_shrink_0().max_w(px(110.)).child(format!(
                    "{}{}",
                    column.type_name.to_lowercase(),
                    if column.nullable { "" } else { " *" }
                )))
                .into_any_element(),
        )
    }

    // ── Derecha: consulta y resultados ──────────────────────────────────────

    fn render_password_prompt(&self, prompt: &PasswordPrompt, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let account = self
            .selected_database()
            .and_then(|d| db::password_account(&d.source))
            .unwrap_or_default();
        v_flex()
            .w(px(380.))
            .max_w_full()
            .p(px(28.))
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(T::DbPassword)),
            )
            .child(div().text_size(px(12.)).text_color(c.muted).child(account))
            .child(
                Input::new(&prompt.input)
                    .text_color(c.text)
                    .mask_toggle()
                    .aria_label(t(T::DbPassword)),
            )
            .children(
                prompt
                    .error
                    .clone()
                    .map(|e| div().text_size(px(12.)).text_color(c.error).child(e)),
            )
            .child(
                h_flex().child(
                    action(c, "db-connect", t(T::DbConnect), true)
                        .on_click(cx.listener(|this, _, window, cx| this.submit_database_password(window, cx))),
                ),
            )
            .into_any_element()
    }

    fn render_database_work(&self, config: &DatabaseConfig, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let running = matches!(self.database.result, Load::Loading);
        let run = if running {
            action(c, "db-stop", t(T::DbCancel), false)
                .on_click(cx.listener(|this, _, _, cx| this.cancel_database_query(cx)))
        } else {
            action(c, "db-run", t(T::DbRun), true)
                .tooltip(|window, cx| Tooltip::new("Ctrl+Enter · F5").build(window, cx))
                .on_click(cx.listener(|this, _, window, cx| this.run_database_sql(window, cx)))
        };
        let (access, hint) = if config.read_only {
            (T::DbReadOnly, T::DbReadOnlyHint)
        } else {
            (T::DbReadWrite, T::DbReadWriteHint)
        };
        let header = h_flex()
            .h(px(44.))
            .flex_shrink_0()
            .px(px(16.))
            .gap(px(10.))
            .items_center()
            .child(
                line(13.5, c.text)
                    .font_weight(FontWeight::MEDIUM)
                    .child(config.name.clone()),
            )
            .child(line(12., c.muted).flex_1().child(subtitle(&config.source)))
            .child(
                div()
                    .id("db-read-only")
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .text_color(c.muted)
                    .tooltip(move |window, cx| Tooltip::new(t(hint)).build(window, cx))
                    .child(t(access)),
            )
            .child(run);
        let size = px((self.settings.font_size - 1.0).max(9.0));
        let editor = self.database.editor.as_ref().map(|(editor, _)| {
            div()
                .h(px(EDITOR_H))
                .flex_shrink_0()
                .border_y_1()
                .border_color(c.border)
                .child(
                    Editor::new(editor)
                        .font_family(self.mono_font.clone())
                        .text_size(size)
                        .text_color(c.text)
                        .bg(c.terminal)
                        .aria_label(t(T::DbEditorHint))
                        .h_full()
                        .bordered(false),
                )
        });
        let results = match &self.database.result {
            _ if self.database.pending.is_some() => self.render_pending(cx),
            Load::Idle => empty_note(c, t(T::DbNoQuery), t(T::DbNoQueryHint)).into_any_element(),
            Load::Loading => empty_note(c, t(T::DbRunning), "").into_any_element(),
            Load::Failed(e) => div()
                .p(px(16.))
                .text_size(px(12.5))
                .text_color(c.error)
                .child(e.clone())
                .into_any_element(),
            Load::Ready(view) => self.render_result(view, cx),
        };
        v_flex()
            .size_full()
            .child(header)
            .children(editor)
            .child(div().flex_1().min_h_0().child(results))
            .into_any_element()
    }

    /// Pregunta antes de borrar tablas o cambiar una tabla entera.
    fn render_pending(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let text = match self.database.pending {
            Some((_, Danger::Drops)) => T::DbConfirmDrops,
            _ => T::DbConfirmWhole,
        };
        v_flex()
            .p(px(16.))
            .gap(px(12.))
            .child(div().text_size(px(13.)).child(t(text)))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        action(c, "db-confirm", t(T::DbRunAnyway), true)
                            .bg(c.error)
                            .on_click(cx.listener(|this, _, window, cx| this.confirm_database_query(window, cx))),
                    )
                    .child(action(c, "db-dismiss", t(T::DbCancel), false).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.database.pending = None;
                            this.focus_database(window, cx);
                            cx.notify();
                        },
                    ))),
            )
            .into_any_element()
    }

    /// Tabla de resultados (solo se dibujan las filas que se ven), detalle de la fila y resumen.
    fn render_result(&self, view: &Rc<ResultView>, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let grid = &view.grid;
        let count = grid.rows.len();
        let affected = grid.affected.map(|n| match n {
            1 => t(T::DbOneAffected).to_string(),
            n => format!("{n} {}", t(T::DbAffected)),
        });
        if grid.columns.is_empty() {
            let detail = affected.unwrap_or_default();
            return empty_note(c, t(T::DbDone), format!("{detail} · {} ms", grid.elapsed.as_millis()))
                .into_any_element();
        }
        let mut summary = match count {
            1 => t(T::DbOneRow).to_string(),
            n => format!("{n} {}", t(T::DbRows)),
        };
        if grid.truncated {
            summary = format!("{summary} · {}", t(T::DbTruncated));
        }
        if let Some(affected) = affected {
            summary = format!("{summary} · {affected}");
        }
        let size = px((self.settings.font_size - 1.0).max(9.0));
        let layout = CellLayout::new(size, count, &view.widths);
        let header = h_flex()
            .h(layout.row_h)
            .w(layout.total)
            .flex_shrink_0()
            .bg(c.surface_2)
            .border_b_1()
            .border_color(c.border)
            .font_weight(FontWeight::SEMIBOLD)
            .child(cell(layout.number_w))
            .children(
                grid.columns
                    .iter()
                    .zip(&view.widths)
                    .map(|(name, w)| cell(layout.width(*w)).child(one_line(name))),
            );
        let rows = Rc::clone(view);
        let list = uniform_list(
            "db-rows",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                range
                    .map(|i| this.render_result_row(i, &rows, layout, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.database.scroll)
        .flex_1()
        .min_h_0()
        .w(layout.total);
        let detail = self
            .database
            .row
            .and_then(|i| grid.rows.get(i))
            .map(|row| self.render_row_detail(&grid.columns, row, cx));
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(
                        div()
                            .id("db-results")
                            .track_focus(&self.database.results_focus)
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_x_scroll()
                            .font_family(self.mono_font.clone())
                            .text_size(size)
                            .child(v_flex().h_full().w(layout.total).child(header).child(list)),
                    )
                    .children(detail),
            )
            .child(
                h_flex()
                    .h(px(26.))
                    .flex_shrink_0()
                    .px(px(16.))
                    .items_center()
                    .border_t_1()
                    .border_color(c.border)
                    .text_size(px(11.5))
                    .text_color(c.muted)
                    .child(format!("{summary} · {} ms", grid.elapsed.as_millis())),
            )
            .into_any_element()
    }

    fn render_result_row(
        &self,
        index: usize,
        view: &ResultView,
        layout: CellLayout,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let cells = view.grid.rows.get(index).into_iter().flatten().zip(&view.widths);
        h_flex()
            .id(("db-result", index))
            .h(layout.row_h)
            .w(layout.total)
            .border_b_1()
            .border_color(c.border.opacity(0.4))
            .map(|this| {
                if self.database.row == Some(index) {
                    this.bg(c.selected)
                } else {
                    this.hover(move |s| s.bg(hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| this.select_database_row(index, window, cx)))
            .child(cell(layout.number_w).text_color(c.muted).child((index + 1).to_string()))
            .children(cells.map(|(value, w)| {
                let cell = cell(layout.width(*w));
                match value {
                    Some(text) => cell.child(one_line(text)),
                    None => cell.text_color(c.muted.opacity(0.7)).child("NULL"),
                }
            }))
            .into_any_element()
    }

    /// Panel con todos los valores de la fila elegida; un clic copia el valor.
    fn render_row_detail(&self, columns: &[String], row: &[Option<String>], cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let fields: Vec<AnyElement> = columns
            .iter()
            .zip(row)
            .enumerate()
            .map(|(i, (name, value))| {
                let copy = value.clone();
                let shown = match value {
                    Some(text) => div().child(text.clone()),
                    None => div().text_color(c.muted.opacity(0.7)).child("NULL"),
                };
                v_flex()
                    .id(("db-field", i))
                    .px(px(8.))
                    .py(px(5.))
                    .gap(px(2.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .tooltip(|window, cx| Tooltip::new(t(T::DbCopyValue)).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(text) = copy.clone() {
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                            this.show_notice(t(T::DbValueCopied), cx);
                        }
                    }))
                    .child(div().text_size(px(11.)).text_color(c.muted).child(name.clone()))
                    .child(shown.text_size(px(12.5)))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .id("db-detail")
            .w(px(DETAIL_W))
            .h_full()
            .flex_shrink_0()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(c.border)
            .p(px(8.))
            .gap(px(2.))
            .children(fields)
            .into_any_element()
    }
}

/// Medidas de la tabla de resultados, con la fuente de la terminal.
#[derive(Clone, Copy)]
struct CellLayout {
    char_w: Pixels,
    row_h: Pixels,
    /// Columna de los números de fila.
    number_w: Pixels,
    total: Pixels,
}

impl CellLayout {
    fn new(size: Pixels, rows: usize, widths: &[usize]) -> Self {
        let char_w = size * 0.62;
        let number_w = char_w * (rows.max(1).to_string().len() as f32) + px(20.);
        let mut layout = Self {
            char_w,
            row_h: (size * 1.8).round(),
            number_w,
            total: number_w,
        };
        layout.total = widths.iter().fold(number_w, |sum, w| sum + layout.width(*w));
        layout
    }

    fn width(self, chars: usize) -> Pixels {
        self.char_w * (chars as f32) + px(20.)
    }
}

/// Celda de la tabla de resultados.
fn cell(width: Pixels) -> Div {
    div()
        .flex_shrink_0()
        .w(width)
        .px(px(8.))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
}
