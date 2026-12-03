//! Elegir el shell de una sesión nueva: clic derecho en "+" (o la flecha de al lado) abre la lista de
//! los shells instalados (PowerShell 7, Windows PowerShell, cmd, Git Bash, cada distribución de
//! WSL). También en la paleta: "Nueva sesión: <shell>". La detección (`kuntur_term::shells`) corre
//! en segundo plano al abrir Kuntur: puede ejecutar `wsl.exe -l -q`.

use kuntur_term::shells::{ShellChoice, detect_shells};

use super::*;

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

    pub(super) fn render_shell_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = self.shell_menu?;
        let c = &self.colors;
        let hover = c.hover;
        let row = |n: usize, shell: &ShellChoice| {
            let command = shell.command.clone();
            h_flex()
                .id(("shell-menu-item", n))
                .h(px(28.))
                .px(px(10.))
                .gap(px(8.))
                .items_center()
                .rounded(px(6.))
                .text_size(px(12.5))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.shell_menu = None;
                    this.new_session_with(Some(command.clone()), window, cx);
                }))
                .child(Icon::new(IconName::SquareTerminal).size(px(14.)).text_color(c.muted))
                .child(shell.label.clone())
        };
        let list = v_flex()
            .id("shell-menu")
            .min_w(px(220.))
            .p(px(4.))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(8.))
            .shadow(crate::motion::popover_shadow(c.light))
            .occlude()
            .text_color(c.text)
            .font_family(self.ui_font.clone())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px(px(10.))
                    .py(px(4.))
                    .text_size(px(11.))
                    .text_color(c.muted)
                    .child(crate::i18n::t(crate::i18n::T::ShellMenuTitle)),
            )
            .children(self.shells.iter().enumerate().map(|(n, s)| row(n, s)))
            .when(self.shells.is_empty(), |this| {
                this.child(
                    div()
                        .px(px(10.))
                        .py(px(6.))
                        .text_size(px(12.))
                        .text_color(c.muted)
                        .child(crate::i18n::t(crate::i18n::T::ShellMenuSearching)),
                )
            });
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
