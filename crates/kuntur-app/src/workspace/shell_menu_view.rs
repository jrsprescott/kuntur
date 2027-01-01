//! Elegir el shell de una sesión nueva: clic derecho en "+" (o la flecha de al lado) abre la lista de
//! los shells instalados (PowerShell 7, Windows PowerShell, cmd, Git Bash, cada distribución de
//! WSL). También en la paleta: "Nueva sesión: <shell>". La detección (`kuntur_term::shells`) corre
//! en segundo plano al abrir Kuntur: puede ejecutar `wsl.exe -l -q`.

use kuntur_term::shells::{ShellChoice, detect_shells};

use super::*;
use crate::menu::{self, Row};

impl Workspace {
    /// Busca los shells instalados sin frenar la apertura de la ventana.
    pub(super) fn detect_shells(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let shells = cx.background_executor().spawn(async move { detect_shells() }).await;
            let _ = this.update(cx, |w, cx| {
                w.shells = shells;
                cx.notify();
            });
        })
        .detach();
    }

    /// Nombre y línea de comando de cada shell, para la paleta.
    pub(super) fn shell_items(&self) -> Vec<(String, String)> {
        self.shells
            .iter()
            .map(|s| (s.label.clone(), s.command.clone()))
            .collect()
    }

    pub(super) fn open_shell_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.shell_menu = Some(position);
        self.menu_nav = crate::menu_nav::MenuNav::default();
        cx.notify();
    }

    /// Esc con el menú abierto lo cierra. `true` si había menú.
    pub(super) fn close_shell_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.shell_menu.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    /// Filas del menú para el teclado: los shells y, si hay plantillas (Fase 2), un separador y
    /// cada plantilla.
    pub(super) fn shell_menu_nav_items(&self) -> Vec<crate::menu_nav::NavItem> {
        use crate::menu_nav::NavItem;
        let mut items: Vec<NavItem> = self
            .shells
            .iter()
            .map(|s| NavItem::new(s.label.clone(), true))
            .collect();
        items.push(NavItem::separator());
        items.push(NavItem::new(crate::i18n::t(crate::i18n::T::CompareMenu), true));
        if self.shell_menu_template_count() > 0 {
            items.push(NavItem::separator());
            items.extend(self.template_names().into_iter().map(|n| NavItem::new(n, true)));
        }
        items
    }

    /// Enter en la fila `n` del menú (con el teclado): sesión nueva con ese shell o con esa plantilla.
    pub(super) fn activate_shell_item(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(command) = self.shells.get(n).map(|s| s.command.clone()) {
            self.shell_menu = None;
            self.new_session_with(Some(command), window, cx);
        } else if n == self.shells.len() + 1 {
            self.shell_menu = None;
            self.open_compare(window, cx);
        } else if let Some(t) = n.checked_sub(self.shells.len() + 3) {
            self.open_template(t, window, cx);
        }
    }

    pub(super) fn render_shell_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = self.shell_menu?;
        let c = &self.colors;
        let row = |n: usize, shell: &ShellChoice| {
            let command = shell.command.clone();
            Row::new(("shell-menu-item", n), shell.label.clone())
                .icon(IconName::Terminal)
                .tracked(self.menu_nav.is_selected(n))
                .render(c)
                .on_hover(cx.listener(move |this, inside: &bool, _, cx| this.hover_menu_row(n, *inside, cx)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.shell_menu = None;
                    this.new_session_welcome(Some(command.clone()), window, cx);
                }))
        };
        let compare = self.shells.len() + 1;
        let list = menu::panel("shell-menu", c)
            .min_w(px(220.))
            .font_family(self.ui_font.clone())
            .child(menu::section(c, crate::i18n::t(crate::i18n::T::ShellMenuTitle)))
            .children(self.shells.iter().enumerate().map(|(n, s)| row(n, s)))
            .when(self.shells.is_empty(), |this| {
                this.child(
                    Row::new(
                        "shell-menu-searching",
                        crate::i18n::t(crate::i18n::T::ShellMenuSearching),
                    )
                    .enabled(false)
                    .render(c),
                )
            })
            .child(menu::separator(c))
            .child(
                Row::new("shell-menu-compare", crate::i18n::t(crate::i18n::T::CompareMenu))
                    .icon(IconName::Columns3)
                    .tracked(self.menu_nav.is_selected(compare))
                    .render(c)
                    .on_hover(cx.listener(move |this, inside: &bool, _, cx| this.hover_menu_row(compare, *inside, cx)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.shell_menu = None;
                        this.open_compare(window, cx);
                    })),
            )
            // Fase 2: las plantillas de sesión, debajo de los shells.
            .children(self.shell_menu_templates(compare + 2, cx));
        Some(
            deferred(
                div()
                    .id("shell-menu-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                        this.close_shell_menu(cx);
                    }))
                    .child(
                        anchored()
                            .position(position)
                            .snap_to_window_with_margin(px(8.))
                            .child(crate::motion::appear(list, "shell-menu-appear")),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
