//! Fase 3 · Color propio por carpeta o sesión: sale del nombre de la carpeta (o de la sesión, si no
//! tiene carpeta) y se cambia desde el menú de la pestaña ("Color de la carpeta…": una fila de
//! muestras, ←/→ y Enter, o clic). Se ve en la pestaña (raya a la izquierda), en la fila de la
//! barra lateral y en la bienvenida, siempre con contraste ≥ 3:1 contra el fondo. Se guarda en
//! `colores_carpetas`. La lógica pura está en `crate::folder_color`.

use super::*;
use crate::folder_color::{self, PALETTE};
use crate::i18n::{T, t};
use crate::menu;

/// Selector abierto.
pub(super) struct ColorPick {
    key: String,
    label: String,
    /// 0 = automático; 1… = `PALETTE[i - 1]`.
    selected: usize,
    position: Point<Pixels>,
}

#[derive(Default)]
pub(super) struct ColorPickState {
    open: Option<ColorPick>,
    /// Prueba de humo: carpeta SINTÉTICA de cada sesión (todas arrancan en la carpeta personal).
    smoke_folders: HashMap<u64, String>,
}

impl ColorPickState {
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// `Hsla` → `0xRRGGBB` (para medir el contraste).
fn rgb_of(color: Hsla) -> u32 {
    let c = color.to_rgb();
    let ch = |v: f32| u32::from(crate::num::round_u8(v.clamp(0., 1.) * 255.));
    (ch(c.r) << 16) | (ch(c.g) << 8) | ch(c.b)
}

impl Workspace {
    /// Clave del color de la sesión: su carpeta (local) o su nombre.
    fn color_key_of(&self, id: u64, cx: &App) -> String {
        let Some(e) = self.sessions.get(id) else {
            return String::new();
        };
        if let Some(folder) = self.color_pick.smoke_folders.get(&id) {
            return folder_color::key(Some(folder), &e.name);
        }
        let folder = e
            .value
            .remote
            .is_none()
            .then(|| e.value.view.read(cx).cwd())
            .flatten()
            .map(|p| p.to_string_lossy().into_owned());
        folder_color::key(folder.as_deref(), &e.name)
    }

    /// Color de la clave, legible sobre el fondo del panel.
    fn color_of_key(&self, key: &str) -> Hsla {
        let raw = folder_color::color_for(key, &self.settings.folder_colors);
        rgb(folder_color::readable(raw, rgb_of(self.colors.surface))).into()
    }

    /// Color de la sesión (pestaña, fila de Sesiones, nota).
    pub(super) fn session_color(&self, id: u64, cx: &App) -> Hsla {
        self.color_of_key(&self.color_key_of(id, cx))
    }

    /// Color de una carpeta (barra lateral y bienvenida).
    pub(super) fn folder_color(&self, path: &str) -> Hsla {
        self.color_of_key(&folder_color::key(Some(path), ""))
    }

    /// "Color de la carpeta…" en el menú de la pestaña.
    pub(super) fn open_color_pick(&mut self, id: u64, position: Point<Pixels>, cx: &mut Context<Self>) {
        let key = self.color_key_of(id, cx);
        let selected = self
            .settings
            .folder_colors
            .get(&key)
            .and_then(|c| folder_color::parse_hex(c))
            .and_then(|c| PALETTE.iter().position(|&p| p == c))
            .map_or(0, |i| i + 1);
        let label = self
            .sessions
            .get(id)
            .and_then(|e| e.value.view.read(cx).cwd())
            .map_or_else(
                || self.tab_label(id, cx),
                |p| crate::welcome::folder_name(&p.to_string_lossy()),
            );
        self.color_pick.open = Some(ColorPick {
            key,
            label,
            selected,
            position,
        });
        cx.notify();
    }

    /// Aplica la muestra `choice` (0 = automático) y cierra.
    fn apply_color(&mut self, choice: usize, cx: &mut Context<Self>) {
        let Some(pick) = self.color_pick.open.take() else {
            return;
        };
        match choice.checked_sub(1).and_then(|i| PALETTE.get(i)) {
            Some(&color) => {
                self.settings
                    .folder_colors
                    .insert(pick.key, folder_color::to_hex(color));
            }
            None => {
                self.settings.folder_colors.remove(&pick.key);
            }
        }
        self.persist();
        cx.notify();
    }

    /// Teclado con el selector abierto: ←/→ eligen, Enter aplica, Esc cierra. Se queda con todo.
    pub(super) fn color_pick_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(pick) = self.color_pick.open.as_mut() else {
            return false;
        };
        let count = PALETTE.len() + 1;
        match ev.keystroke.key.as_str() {
            "escape" => self.color_pick.open = None,
            "left" | "up" => pick.selected = (pick.selected + count - 1) % count,
            "right" | "down" | "tab" => pick.selected = (pick.selected + 1) % count,
            "enter" | "space" => {
                let choice = pick.selected;
                self.apply_color(choice, cx);
            }
            _ => {}
        }
        cx.notify();
        true
    }

    pub(super) fn render_color_pick(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pick = self.color_pick.open.as_ref()?;
        let c = &self.colors;
        let surface = rgb_of(c.surface);
        let auto = rgb(folder_color::readable(folder_color::auto_color(&pick.key), surface));
        let swatch = |i: usize, color: Rgba, auto_mark: bool| {
            let on = pick.selected == i;
            div()
                .id(("color-swatch", i))
                .size(px(22.))
                .flex_shrink_0()
                .rounded_full()
                .bg(color)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .border_2()
                .border_color(if on { c.text } else { transparent_black() })
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(c.on_accent)
                .when(auto_mark, |d| d.child("A"))
                .on_click(cx.listener(move |this, _, _, cx| this.apply_color(i, cx)))
        };
        let swatches = h_flex()
            .gap(px(6.))
            .px(px(9.))
            .py(px(6.))
            .child(swatch(0, auto, true))
            .child(div().w(px(1.)).h(px(18.)).bg(c.border))
            .children(
                PALETTE
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| swatch(i + 1, rgb(folder_color::readable(p, surface)), false)),
            );
        let picked_label = if pick.selected == 0 {
            t(T::ColorAuto).to_string()
        } else {
            folder_color::to_hex(PALETTE.get(pick.selected - 1).copied().unwrap_or(0))
        };
        let panel = menu::panel("color-pick", c)
            .font_family(self.ui_font.clone())
            .child(menu::header(c).child(format!("{} «{}»", t(T::ColorTitle), pick.label)))
            .child(swatches)
            .child(
                h_flex()
                    .px(px(9.))
                    .pb(px(3.))
                    .gap(px(8.))
                    .text_size(px(11.))
                    .text_color(c.muted)
                    .child(div().text_color(c.text).child(picked_label))
                    .child(div().flex_1())
                    .child(t(T::ColorHint)),
            );
        Some(
            deferred(
                div()
                    .id("color-pick-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.color_pick.open = None;
                            cx.notify();
                        }),
                    )
                    .child(
                        anchored()
                            .position(pick.position)
                            .snap_to_window_with_margin(px(8.))
                            .child(crate::motion::appear(panel, "color-pick-appear")),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// Prueba de humo (`KUNTUR_SMOKE_COLORS`): cada sesión en una carpeta SINTÉTICA
    /// (`C:\demo\…`, solo para el color) y la tercera con un color elegido a mano; con "pick",
    /// el selector abierto sobre la pestaña activa.
    pub(super) fn smoke_colors(&mut self, cx: &mut Context<Self>) {
        // `KUNTUR_SMOKE_DENSITY=compacta`: la densidad compacta (sin guardar).
        if std::env::var("KUNTUR_SMOKE_DENSITY").is_ok_and(|v| v == "compacta") {
            self.config_path = None;
            self.settings.density = kuntur_config::Density::Compact;
            crate::density::set(self.settings.density);
        }
        let Ok(mode) = std::env::var("KUNTUR_SMOKE_COLORS") else {
            return;
        };
        self.config_path = None;
        let ids: Vec<u64> = self.sessions.iter().map(|e| e.id).collect();
        let demo = ["api", "tienda-web", "docs", "kuntur", "blog", "infra"];
        for (id, name) in ids.iter().zip(demo) {
            self.color_pick.smoke_folders.insert(*id, format!(r"C:\demo\{name}"));
        }
        self.settings.folder_colors.insert(
            folder_color::key(Some(r"C:\demo\docs"), ""),
            folder_color::to_hex(PALETTE[6]),
        );
        if mode == "pick"
            && let Some(id) = self.sessions.active_id()
        {
            let at = point(px(self.panel_width() + 60.), title_bar::TITLE_BAR_HEIGHT + px(2.));
            self.open_color_pick(id, at, cx);
            if let Some(p) = self.color_pick.open.as_mut() {
                p.selected = 5;
            }
        }
    }
}
