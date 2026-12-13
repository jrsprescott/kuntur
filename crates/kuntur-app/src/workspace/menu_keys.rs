//! Los menús con el teclado (ver `crate::menu_nav`): comando, shells (+), pestaña, archivos y
//! enlaces. Hay un solo menú abierto a la vez, así que comparten la fila elegida
//! (`Workspace::menu_nav`), que se reinicia al abrir cada uno.
//!
//! `KUNTUR_SMOKE_MENU_KEYS=down,down,right,enter` (prueba de humo) manda esas teclas al menú que
//! esté abierto, por el mismo camino que el teclado, a los `KUNTUR_SMOKE_MENU_KEYS_MS` ms (4000).

use std::time::Instant;

use super::*;
use crate::menu_nav::{NavItem, NavKey, NavOutcome};

/// El menú abierto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenMenu {
    Tab,
    Shell,
    Block,
    Link,
    File,
}

impl Workspace {
    fn open_menu(&self) -> Option<OpenMenu> {
        if self.tab_menu.is_some() {
            Some(OpenMenu::Tab)
        } else if self.shell_menu.is_some() {
            Some(OpenMenu::Shell)
        } else if self.block_menu.is_some() {
            Some(OpenMenu::Block)
        } else if self.link_menu_open() {
            Some(OpenMenu::Link)
        } else if self.file_menu_open() {
            Some(OpenMenu::File)
        } else {
            None
        }
    }

    /// Filas del menú abierto y del submenú de la fila elegida.
    fn menu_nav_items(&self, menu: OpenMenu) -> (Vec<NavItem>, Vec<NavItem>) {
        let main = match menu {
            OpenMenu::Tab => self
                .tab_menu_items()
                .into_iter()
                .map(|i| {
                    i.map_or_else(NavItem::separator, |i| {
                        let (label, _, _, enabled) = self.tab_item_look(i);
                        NavItem::new(label, enabled)
                    })
                })
                .collect(),
            OpenMenu::Shell => self
                .shells
                .iter()
                .map(|s| NavItem::new(s.label.clone(), true))
                .collect(),
            OpenMenu::Block => self
                .block_menu_items()
                .into_iter()
                .map(|(_, _, label)| NavItem::new(label, true))
                .collect(),
            OpenMenu::Link => self
                .link_menu_labels()
                .into_iter()
                .map(|label| NavItem::new(label, true))
                .collect(),
            OpenMenu::File => return self.file_menu_nav_items(),
        };
        (main, Vec::new())
    }

    fn close_menu(&mut self, menu: OpenMenu, cx: &mut Context<Self>) {
        match menu {
            OpenMenu::Tab => self.close_tab_menu(cx),
            OpenMenu::Shell => {
                self.close_shell_menu(cx);
            }
            OpenMenu::Block => {
                self.close_block_menu(cx);
            }
            OpenMenu::Link => {
                self.close_link_menu(cx);
            }
            OpenMenu::File => self.close_file_menu(cx),
        }
    }

    /// Teclado con un menú abierto. `true` si la tecla era para el menú (no sigue a la terminal).
    pub(super) fn menu_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let ks = &ev.keystroke;
        if self.open_menu().is_none() {
            return false;
        }
        match NavKey::from_key(&ks.key, ks.key_char.as_deref(), ks.modifiers) {
            Some(key) => self.menu_nav_key(&key, window, cx),
            None => false,
        }
    }

    /// Aplica una tecla al menú abierto. `true` si había menú.
    fn menu_nav_key(&mut self, key: &NavKey, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = self.open_menu() else {
            return false;
        };
        let (main, sub) = self.menu_nav_items(menu);
        match self.menu_nav.key(&main, &sub, key, Instant::now()) {
            NavOutcome::Changed => {}
            NavOutcome::Close => self.close_menu(menu, cx),
            NavOutcome::Activate(n) => match menu {
                OpenMenu::Tab => {
                    if let Some(Some(item)) = self.tab_menu_items().get(n).copied() {
                        self.run_tab_item(item, window, cx);
                    }
                }
                OpenMenu::Shell => self.activate_shell_item(n, window, cx),
                OpenMenu::Block => self.activate_block_item(n, window, cx),
                OpenMenu::Link => self.activate_link_item(n, window, cx),
                OpenMenu::File => self.activate_file_item(n, false, window, cx),
            },
            NavOutcome::ActivateSub(n) => {
                if menu == OpenMenu::File {
                    self.activate_file_item(n, true, window, cx);
                }
            }
        }
        cx.notify();
        true
    }

    /// El mouse entra (`inside`) o sale de la fila `n` de un menú sin submenús.
    pub(super) fn hover_menu_row(&mut self, n: usize, inside: bool, cx: &mut Context<Self>) {
        let changed = if inside {
            self.menu_nav.enter(n, false)
        } else {
            self.menu_nav.leave(n)
        };
        if changed {
            cx.notify();
        }
    }

    /// Prueba de humo: teclas para el menú abierto (ver el comentario del módulo).
    pub(super) fn smoke_menu_keys(window: &mut Window, cx: &mut Context<Self>) {
        let Ok(keys) = std::env::var("KUNTUR_SMOKE_MENU_KEYS") else {
            return;
        };
        let delay = Duration::from_millis(
            std::env::var("KUNTUR_SMOKE_MENU_KEYS_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(4_000),
        );
        let keys: Vec<NavKey> = keys.split(',').filter_map(smoke_key).collect();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |w, window, cx| {
                for key in &keys {
                    w.menu_nav_key(key, window, cx);
                }
            });
        })
        .detach();
    }
}

/// Una tecla de `KUNTUR_SMOKE_MENU_KEYS`: `up`, `down`, `left`, `right`, `enter`, `escape` o texto.
fn smoke_key(name: &str) -> Option<NavKey> {
    let name = name.trim();
    Some(match name {
        "" => return None,
        "up" => NavKey::Up,
        "down" => NavKey::Down,
        "left" => NavKey::Left,
        "right" => NavKey::Right,
        "enter" => NavKey::Enter,
        "escape" | "esc" => NavKey::Escape,
        text => NavKey::Char(text.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::smoke_key;
    use crate::menu_nav::NavKey;

    #[test]
    fn teclas_de_la_prueba_de_humo() {
        assert_eq!(smoke_key(" down "), Some(NavKey::Down));
        assert_eq!(smoke_key("esc"), Some(NavKey::Escape));
        assert_eq!(smoke_key("cop"), Some(NavKey::Char("cop".into())));
        assert_eq!(smoke_key(""), None);
    }
}
