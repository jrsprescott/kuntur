//! Vista de tabla (0.7.0) para CSV / TSV y `.env`: botón «Tabla» en la barra de la vista previa.
//! Los CSV abren en tabla; los `.env`, en texto (con los valores tapados) y la tabla es opcional.
//! Solo lectura: para editar, «Editar» abre el texto. En `.env` los valores también se tapan aquí.

use std::rc::Rc;

use kuntur_preview::table::{self, Table, TableKind};

use crate::i18n::{T, t};

use super::*;

/// Ancho máximo de una columna, en caracteres.
const MAX_COL_CHARS: usize = 40;
/// Filas que se miran para medir las columnas.
const SAMPLE_ROWS: usize = 200;

/// La tabla de una pestaña, ya armada (se rehace al recargar el archivo).
pub(super) struct TableView {
    kind: TableKind,
    table: Rc<Table>,
    /// Ancho de cada columna, en caracteres.
    widths: Rc<[usize]>,
}

/// Ancho de cada columna (encabezado y primeras filas), entre 3 y [`MAX_COL_CHARS`].
fn widths(t: &Table) -> Vec<usize> {
    let cols = t
        .rows
        .iter()
        .take(SAMPLE_ROWS)
        .map(Vec::len)
        .chain([t.header.len()])
        .max()
        .unwrap_or(0);
    (0..cols)
        .map(|c| {
            std::iter::once(&t.header)
                .chain(t.rows.iter().take(SAMPLE_ROWS))
                .filter_map(|r| r.get(c))
                .map(|s| s.lines().next().unwrap_or_default().chars().count())
                .max()
                .unwrap_or(0)
                .clamp(3, MAX_COL_CHARS)
        })
        .collect()
}

/// Texto de una celda en una línea (los saltos de línea se ven como `⏎`).
pub(in crate::workspace) fn one_line(s: &str) -> String {
    s.replace("\r\n", "⏎").replace('\n', "⏎")
}

impl TableView {
    fn new(kind: TableKind, text: &str) -> Self {
        let table = table::parse(kind, text);
        let widths = widths(&table).into();
        Self {
            kind,
            table: Rc::new(table),
            widths,
        }
    }
}

/// El texto de la pestaña, si está cargado.
fn tab_text(tab: &PreviewTab) -> Option<&str> {
    match &tab.state {
        TabState::Ready {
            content: Content::Text(d) | Content::Markdown(d),
            ..
        } => Some(&d.text),
        _ => None,
    }
}

impl Workspace {
    /// Al cargar: los CSV abren en tabla; si ya estaba en tabla, se rehace con el texto nuevo.
    pub(super) fn sync_table(&mut self, i: usize, first_load: bool) {
        let Some(tab) = self.preview.tabs.get_mut(i) else {
            return;
        };
        let kind = tab.file().and_then(table::kind_for);
        let (Some(kind), Some(text)) = (kind, tab_text(tab)) else {
            tab.table = None;
            return;
        };
        let wanted = tab.table.is_some() || (first_load && kind != TableKind::Env);
        tab.table = wanted.then(|| TableView::new(kind, text));
    }

    /// «Tabla» ↔ texto.
    fn toggle_table(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &mut self.preview.tabs[i]) else {
            return;
        };
        if tab.table.take().is_none()
            && let (Some(kind), Some(text)) = (tab.file().and_then(table::kind_for), tab_text(tab))
        {
            tab.table = Some(TableView::new(kind, text));
        }
        cx.notify();
    }

    pub(super) fn render_table_toggle(&self, tab: &PreviewTab, cx: &mut Context<Self>) -> Option<AnyElement> {
        if tab.editor.is_some() || tab.diff_mode || tab.file().and_then(table::kind_for).is_none() {
            return None;
        }
        let id = tab.id;
        let (icon, tip) = if tab.table.is_some() {
            (IconName::FileCode, t(T::TableShowText))
        } else {
            (IconName::Sheet, t(T::TableShow))
        };
        Some(
            icon_button("preview-table", icon, &self.colors, tip)
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_table(id, cx)))
                .into_any_element(),
        )
    }

    /// La tabla: encabezado fijo, números de fila y desplazamiento horizontal.
    pub(super) fn render_table(&self, tab: &PreviewTab, view: &TableView, c: &UiColors) -> AnyElement {
        let mask = view.kind == TableKind::Env && self.settings.editor.hide_secrets && !tab.reveal_secrets;
        let size = px((self.settings.font_size - 1.0).max(9.0));
        let char_w = size * 0.62;
        let row_h = (size * 1.6).round();
        // Números de fila: sus dígitos más el relleno de la celda (8 px a cada lado).
        let num_w = char_w * (view.table.rows.len().max(1).to_string().len() as f32) + px(20.);
        let total = num_w
            + view
                .widths
                .iter()
                .map(|w| char_w * (*w as f32) + px(16.))
                .fold(px(0.), |a, b| a + b);
        let (text, muted, border, head_bg) = (c.text, c.muted, c.border, c.surface_2);
        let mono = self.mono_font.clone();
        let cell = {
            move |w: Pixels, value: String, color: Hsla| {
                div()
                    .flex_shrink_0()
                    .w(w)
                    .px(px(8.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(mono.clone())
                    .text_color(color)
                    .child(value)
            }
        };
        let header = {
            let mut row = h_flex()
                .h(row_h)
                .w(total)
                .bg(head_bg)
                .border_b_1()
                .border_color(border)
                .text_size(size)
                .font_weight(FontWeight::SEMIBOLD)
                .child(cell(num_w, String::new(), muted));
            for (col, w) in view.widths.iter().enumerate() {
                let name = view.table.header.get(col).map_or_default(|h| one_line(h));
                row = row.child(cell(char_w * (*w as f32) + px(16.), name, text));
            }
            row
        };
        let table = Rc::clone(&view.table);
        let widths = Rc::clone(&view.widths);
        let count = table.rows.len();
        let list = uniform_list(("preview-table", tab.id), count, move |range, _, _| {
            range
                .map(|i| {
                    let mut row = h_flex()
                        .h(row_h)
                        .w(total)
                        .text_size(size)
                        .border_b_1()
                        .border_color(border.opacity(0.4))
                        .child(cell(num_w, (i + 1).to_string(), muted));
                    for (col, w) in widths.iter().enumerate() {
                        let raw = table.rows[i].get(col).map_or_default(String::as_str);
                        // `.env`: la columna del valor se tapa.
                        let value = if mask && col == 1 && !raw.is_empty() {
                            "•".repeat(raw.chars().count().clamp(4, 12))
                        } else {
                            one_line(raw)
                        };
                        row = row.child(cell(char_w * (*w as f32) + px(16.), value, text));
                    }
                    row
                })
                .collect()
        })
        .h_full()
        .w(total);
        let note = view.table.truncated.then(|| {
            div()
                .px(px(10.))
                .py(px(4.))
                .text_size(px(11.))
                .text_color(muted)
                .child(format!("Se muestran las primeras {} filas", table::MAX_ROWS))
        });
        v_flex()
            .size_full()
            .child(
                div()
                    .id(("preview-table-scroll", tab.id))
                    .flex_1()
                    .min_h_0()
                    .overflow_x_scroll()
                    .child(v_flex().h_full().w(total).child(header).child(list)),
            )
            .children(note)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use kuntur_preview::table::{TableKind, parse};

    use crate::workspace::preview_view::table_view::{one_line, widths};

    #[test]
    fn ancho_de_columnas_con_tope() {
        let t = parse(TableKind::Csv, &format!("a,descripcion\n1,{}\n", "x".repeat(100)));
        assert_eq!(widths(&t), [3, 40]);
        assert_eq!(one_line("dos\nlíneas"), "dos⏎líneas");
    }
}
