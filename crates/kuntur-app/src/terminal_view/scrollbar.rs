//! Barra de desplazamiento de la terminal con una marca por comando (como VS Code y Warp): una raya
//! por cada inicio de comando (OSC 133), roja si falló. Clic en una marca lleva ese comando arriba
//! de la pantalla; clic en otro lugar (o arrastrar) centra esa parte del historial. Solo aparece
//! cuando hay historial.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;
use kuntur_term::ScrollMap;

use super::TerminalView;

/// Ancho de la barra.
pub(super) const WIDTH: f32 = 8.0;
/// Alto mínimo del pulgar, para poder agarrarlo con un historial largo.
const MIN_THUMB: f32 = 18.0;
/// Distancia (px) a la que un clic "acierta" una marca.
const MARK_HIT: f32 = 4.0;

/// Dónde dibujar el pulgar y las marcas en una barra de `height` px.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Geometry {
    /// Arriba y alto del pulgar.
    pub thumb: (f32, f32),
    /// Alto de cada marca y si el comando falló.
    pub marks: Vec<(f32, bool)>,
}

/// `None` si no hay historial (todo entra en la pantalla).
pub(super) fn geometry(map: &ScrollMap, height: f32) -> Option<Geometry> {
    if map.total <= map.rows || height <= 0.0 {
        return None;
    }
    let total = map.total as f32;
    let y_of = |line: usize| line as f32 / total * height;
    let thumb_h = (map.rows as f32 / total * height).max(MIN_THUMB).min(height);
    // Con el alto mínimo, el pulgar recorre lo que queda de la barra.
    let scrollable = (map.total - map.rows) as f32;
    let thumb_y = map.top as f32 / scrollable * (height - thumb_h);
    let marks = map
        .marks
        .iter()
        .map(|&(line, exit)| (y_of(line), exit.is_some_and(|c| c != 0)))
        .collect();
    Some(Geometry {
        thumb: (thumb_y, thumb_h),
        marks,
    })
}

/// Línea a llevar arriba de la pantalla al hacer clic a `y` px de la barra: la de la marca si se
/// acertó una; si no, la que deja esa parte del historial centrada.
pub(super) fn target_line(map: &ScrollMap, y: f32, height: f32) -> usize {
    let total = map.total as f32;
    let hit = map
        .marks
        .iter()
        .map(|&(line, _)| (line, (line as f32 / total * height - y).abs()))
        .filter(|&(_, d)| d <= MARK_HIT)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let max_top = map.total.saturating_sub(map.rows);
    if let Some((line, _)) = hit {
        return line.min(max_top);
    }
    let center = (y / height).clamp(0.0, 1.0) * total;
    let top = (center - map.rows as f32 / 2.0).max(0.0);
    crate::num::floor_usize(top).min(max_top)
}

impl TerminalView {
    /// La barra (si hay historial), sobre el borde derecho de la terminal.
    pub(super) fn render_scrollbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let map = self.pane.scroll_map();
        if map.total <= map.rows {
            return None;
        }
        let ok = super::to_color(self.palette.fg).opacity(0.4);
        let failed = super::to_color(self.palette.ansi[1]);
        let thumb_color = super::to_color(self.palette.fg).opacity(0.22);
        let track: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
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
                    if ev.pressed_button == Some(MouseButton::Left) && move_track.get().contains(&ev.position) {
                        cx.stop_propagation();
                        scroll_to(this, ev.position, &move_track);
                        cx.notify();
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
                        },
                    )
                    .size_full(),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    // Sin `use super::*`: gpui-kit exporta su propio `test`.
    use super::{MIN_THUMB, geometry, target_line};
    use kuntur_term::ScrollMap;

    fn map(total: usize, top: usize, rows: usize, marks: Vec<(usize, Option<i32>)>) -> ScrollMap {
        ScrollMap {
            total,
            top,
            rows,
            marks,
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
}
