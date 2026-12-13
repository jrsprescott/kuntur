//! Barra de desplazamiento de la terminal con una marca por comando (como VS Code y Warp): una raya
//! por cada inicio de comando (OSC 133), roja si falló. Clic en una marca lleva ese comando arriba
//! de la pantalla; clic en otro lugar (o arrastrar) centra esa parte del historial. Solo aparece
//! cuando hay historial.
//!
//! Mejora 6 (2026-12): además, una marca de otro color (el acento de la paleta) por cada prompt
//! enviado al agente (hooks `UserPromptSubmit` u OSC 7501 con `prompt=`); al pasar el mouse se ve el
//! comienzo del prompt y el clic salta ahí.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;
use kuntur_term::ScrollMap;

use super::TerminalView;
use crate::i18n::{T, t};

/// Ancho de la barra.
pub(super) const WIDTH: f32 = 8.0;
/// Alto mínimo del pulgar, para poder agarrarlo con un historial largo.
const MIN_THUMB: f32 = 18.0;
/// Distancia (px) a la que un clic "acierta" una marca.
const MARK_HIT: f32 = 4.0;
/// Alto de la marca de un prompt (las de comandos miden 2 px).
const PROMPT_MARK_H: f32 = 3.0;
/// Ancho máximo de la vista previa de un prompt.
const PREVIEW_W: f32 = 340.0;

/// Dónde dibujar el pulgar y las marcas en una barra de `height` px.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Geometry {
    /// Arriba y alto del pulgar.
    pub thumb: (f32, f32),
    /// Alto de cada marca y si el comando falló.
    pub marks: Vec<(f32, bool)>,
    /// Alto de cada marca de prompt al agente.
    pub prompts: Vec<f32>,
}

fn y_of(map: &ScrollMap, line: usize, height: f32) -> f32 {
    line as f32 / map.total as f32 * height
}

/// `None` si no hay historial (todo entra en la pantalla).
pub(super) fn geometry(map: &ScrollMap, height: f32) -> Option<Geometry> {
    if map.total <= map.rows || height <= 0.0 {
        return None;
    }
    let total = map.total as f32;
    let thumb_h = (map.rows as f32 / total * height).max(MIN_THUMB).min(height);
    // Con el alto mínimo, el pulgar recorre lo que queda de la barra.
    let scrollable = (map.total - map.rows) as f32;
    let thumb_y = map.top as f32 / scrollable * (height - thumb_h);
    let marks = map
        .marks
        .iter()
        .map(|&(line, exit)| (y_of(map, line, height), exit.is_some_and(|c| c != 0)))
        .collect();
    let prompts = map.prompts.iter().map(|&line| y_of(map, line, height)).collect();
    Some(Geometry {
        thumb: (thumb_y, thumb_h),
        marks,
        prompts,
    })
}

/// La marca de prompt más cercana a `y` px (a no más de [`MARK_HIT`]): su línea.
pub(super) fn prompt_at(map: &ScrollMap, y: f32, height: f32) -> Option<usize> {
    if map.total <= map.rows || height <= 0.0 {
        return None;
    }
    map.prompts
        .iter()
        .map(|&line| (line, (y_of(map, line, height) - y).abs()))
        .filter(|&(_, d)| d <= MARK_HIT)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(line, _)| line)
}

/// Línea a llevar arriba de la pantalla al hacer clic a `y` px de la barra: la de la marca si se
/// acertó una (un prompt gana sobre un comando); si no, la que deja esa parte del historial centrada.
pub(super) fn target_line(map: &ScrollMap, y: f32, height: f32) -> usize {
    let total = map.total as f32;
    let max_top = map.total.saturating_sub(map.rows);
    if let Some(line) = prompt_at(map, y, height) {
        return line.min(max_top);
    }
    let hit = map
        .marks
        .iter()
        .map(|&(line, _)| (line, (line as f32 / total * height - y).abs()))
        .filter(|&(_, d)| d <= MARK_HIT)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((line, _)) = hit {
        return line.min(max_top);
    }
    let center = (y / height).clamp(0.0, 1.0) * total;
    let top = (center - map.rows as f32 / 2.0).max(0.0);
    crate::num::floor_usize(top).min(max_top)
}

/// Arriba de la vista previa: centrada en la marca, sin salirse de la barra.
fn preview_top(mark_y: f32, height: f32) -> f32 {
    (mark_y - 14.0).clamp(0.0, (height - 64.0).max(0.0))
}

impl TerminalView {
    /// El usuario mandó un prompt al agente de esta terminal (evento de los hooks): se marca en la
    /// barra de desplazamiento.
    pub fn add_prompt_mark(&mut self, text: &str, cx: &mut Context<Self>) {
        self.pane.add_prompt_mark(text);
        cx.notify();
    }

    /// Prueba de humo: la vista previa del último prompt, como si el mouse estuviera sobre su marca.
    pub fn smoke_hover_last_prompt(&mut self, cx: &mut Context<Self>) {
        self.prompt_hover = self
            .pane
            .prompt_marks()
            .last()
            .and_then(|m| usize::try_from(m.line).ok());
        cx.notify();
    }

    fn set_prompt_hover(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        if self.prompt_hover != line {
            self.prompt_hover = line;
            cx.notify();
        }
    }

    /// Vista previa del prompt bajo el mouse, a la izquierda de la barra.
    fn render_prompt_preview(&self, map: &ScrollMap, height: f32) -> Option<AnyElement> {
        let line = self.prompt_hover.filter(|l| map.prompts.contains(l))?;
        let mark = self
            .pane
            .prompt_marks()
            .into_iter()
            .find(|m| usize::try_from(m.line).ok() == Some(line))?;
        let colors = self.block_colors();
        let fg = colors.fg;
        let accent = super::to_color(self.palette.ansi[4]);
        let text = if mark.text.is_empty() {
            t(T::PromptMarkNoText).to_string()
        } else {
            mark.text
        };
        Some(
            div()
                .absolute()
                .top(px(preview_top(y_of(map, line, height), height)))
                .right(px(WIDTH + 6.))
                .w(px(PREVIEW_W))
                .max_h(px(110.))
                .overflow_hidden()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(7.))
                .bg(colors.label_bg)
                .border_1()
                .border_color(fg.opacity(0.16))
                .shadow_md()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(accent)
                        .child(t(T::PromptMarkTitle)),
                )
                .child(div().text_size(px(12.)).text_color(fg.opacity(0.9)).child(text))
                .into_any_element(),
        )
    }

    /// La barra (si hay historial), sobre el borde derecho de la terminal.
    pub(super) fn render_scrollbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let map = self.pane.scroll_map();
        if map.total <= map.rows {
            return None;
        }
        let ok = super::to_color(self.palette.fg).opacity(0.4);
        let failed = super::to_color(self.palette.ansi[1]);
        let prompt_color = super::to_color(self.palette.ansi[4]);
        let thumb_color = super::to_color(self.palette.fg).opacity(0.22);
        let track: Rc<Cell<Bounds<Pixels>>> = Rc::clone(&self.scroll_track);
        let preview = self.render_prompt_preview(&map, f32::from(track.get().size.height));
        let paint_map = map;
        let paint_track = Rc::clone(&track);
        let scroll_to = move |this: &mut Self, pos: Point<Pixels>, track: &Rc<Cell<Bounds<Pixels>>>| {
            let b = track.get();
            let line = target_line(
                &this.pane.scroll_map(),
                f32::from(pos.y - b.origin.y),
                f32::from(b.size.height),
            );
            this.pane.scroll_to_line(line);
        };
        let (down_track, move_track) = (Rc::clone(&track), Rc::clone(&track));
        Some(
            div()
                .id("terminal-scrollbar")
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(WIDTH))
                .cursor(CursorStyle::Arrow)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        scroll_to(this, ev.position, &down_track);
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                    let b = move_track.get();
                    if !b.contains(&ev.position) {
                        return;
                    }
                    if ev.pressed_button == Some(MouseButton::Left) {
                        cx.stop_propagation();
                        scroll_to(this, ev.position, &move_track);
                        cx.notify();
                    }
                    let line = prompt_at(
                        &this.pane.scroll_map(),
                        f32::from(ev.position.y - b.origin.y),
                        f32::from(b.size.height),
                    );
                    this.set_prompt_hover(line, cx);
                }))
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if !*hovered {
                        this.set_prompt_hover(None, cx);
                    }
                }))
                .child(
                    canvas(
                        move |bounds, _, _| paint_track.set(bounds),
                        move |bounds, (), window, _| {
                            let Some(g) = geometry(&paint_map, f32::from(bounds.size.height)) else {
                                return;
                            };
                            let x = bounds.origin.x + px(2.);
                            let w = bounds.size.width - px(3.);
                            let (ty, th) = g.thumb;
                            window.paint_quad(
                                fill(
                                    Bounds::new(point(x, bounds.origin.y + px(ty)), size(w, px(th))),
                                    thumb_color,
                                )
                                .corner_radii(px(3.)),
                            );
                            for (y, bad) in g.marks {
                                let mark = Bounds::new(point(x, bounds.origin.y + px(y)), size(w, px(2.)));
                                window.paint_quad(fill(mark, if bad { failed } else { ok }));
                            }
                            // Los prompts encima de los comandos, un poco más anchos y altos.
                            for y in g.prompts {
                                let mark = Bounds::new(
                                    point(bounds.origin.x + px(1.), bounds.origin.y + px(y)),
                                    size(bounds.size.width - px(1.), px(PROMPT_MARK_H)),
                                );
                                window.paint_quad(fill(mark, prompt_color).corner_radii(px(1.)));
                            }
                        },
                    )
                    .size_full(),
                )
                .children(preview)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    // Sin `use super::*`: gpui-kit exporta su propio `test`.
    use super::{MIN_THUMB, geometry, preview_top, prompt_at, target_line};
    use kuntur_term::ScrollMap;

    fn map(total: usize, top: usize, rows: usize, marks: Vec<(usize, Option<i32>)>) -> ScrollMap {
        ScrollMap {
            total,
            top,
            rows,
            marks,
            prompts: Vec::new(),
        }
    }

    #[test]
    fn sin_historial_no_hay_barra() {
        assert_eq!(geometry(&map(30, 0, 30, vec![]), 600.0), None);
    }

    #[test]
    fn pulgar_y_marcas_en_proporcion() {
        // 300 líneas, 30 en pantalla, al final del historial.
        let g = geometry(&map(300, 270, 30, vec![(0, Some(0)), (150, Some(2))]), 600.0).expect("barra");
        assert_eq!(g.thumb, (540.0, 60.0));
        assert_eq!(g.marks, vec![(0.0, false), (300.0, true)]);
        // Arriba de todo.
        assert_eq!(geometry(&map(300, 0, 30, vec![]), 600.0).expect("barra").thumb.0, 0.0);
    }

    #[test]
    fn el_pulgar_no_se_vuelve_invisible_con_mucho_historial() {
        let g = geometry(&map(100_000, 99_970, 30, vec![]), 600.0).expect("barra");
        assert_eq!(g.thumb, (600.0 - MIN_THUMB, MIN_THUMB));
    }

    #[test]
    fn clic_en_una_marca_lleva_ese_comando_arriba() {
        let m = map(300, 270, 30, vec![(100, Some(1))]);
        // La marca está en y = 200; un clic a 3 px la acierta.
        assert_eq!(target_line(&m, 203.0, 600.0), 100);
        // Lejos de las marcas: centra esa zona (y = 300 → línea 150, arriba 135).
        assert_eq!(target_line(&m, 300.0, 600.0), 135);
        // En los extremos no se pasa del principio ni del final.
        assert_eq!(target_line(&m, 0.0, 600.0), 0);
        assert_eq!(target_line(&m, 600.0, 600.0), 270);
    }

    #[test]
    fn marcas_de_prompts_hover_y_salto() {
        let mut m = map(300, 270, 30, vec![(101, Some(0))]);
        m.prompts = vec![100, 200];
        let g = geometry(&m, 600.0).expect("barra");
        assert_eq!(g.prompts, vec![200.0, 400.0]);
        // El mouse a 3 px de la marca del prompt la encuentra; lejos, no.
        assert_eq!(prompt_at(&m, 403.0, 600.0), Some(200));
        assert_eq!(prompt_at(&m, 300.0, 600.0), None);
        // Un prompt y un comando casi en el mismo lugar: gana el prompt.
        assert_eq!(target_line(&m, 201.0, 600.0), 100);
        // Sin historial no hay marcas que encontrar.
        let mut sin = map(30, 0, 30, vec![]);
        sin.prompts = vec![3];
        assert_eq!(prompt_at(&sin, 60.0, 600.0), None);
    }

    #[test]
    fn la_vista_previa_no_se_sale_de_la_barra() {
        assert_eq!(preview_top(200.0, 600.0), 186.0);
        assert_eq!(preview_top(2.0, 600.0), 0.0);
        assert_eq!(preview_top(598.0, 600.0), 536.0);
        assert_eq!(preview_top(10.0, 40.0), 0.0);
    }
}
