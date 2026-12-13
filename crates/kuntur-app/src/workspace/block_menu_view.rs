//! Menú de un bloque (un comando terminado, OSC 133): clic en la raya del margen de la terminal →
//! copiar el comando, copiar la salida o **enviar la salida al agente** de la sesión (como "blocks
//! as context" de Warp). El agente es el que corre en la otra terminal de la misma sesión
//! (principal ↔ acoplada): la salida se le pega sin Enter, para que el usuario agregue su pedido.

use std::fmt::Write as _;

use kuntur_term::BlockText;

use super::*;
use crate::dock::Slot;
use crate::i18n::{T, t};
use crate::menu::{self, Row};
use crate::terminal_view::{BlockAction, BlockActionEvent, BlockEvent, BlockFold};

const MENU_WIDTH: f32 = 250.0;
/// Líneas de salida que se le pasan al agente como máximo (las últimas: ahí suele estar el error).
const MAX_OUTPUT_LINES: usize = 400;

/// Menú abierto.
pub(super) struct BlockMenu {
    text: BlockText,
    pos: Point<Pixels>,
    session: u64,
    /// La terminal del bloque es la acoplada.
    docked: bool,
    /// Si tuvo salida: se puede plegar o desplegar.
    fold: Option<BlockFold>,
}

/// Texto del ítem de plegado: "Plegar salida" o "Desplegar salida"; ninguno si no tuvo salida.
fn fold_label(fold: Option<BlockFold>) -> Option<&'static str> {
    fold.map(|f| t(if f.folded { T::BlockUnfold } else { T::BlockFold }))
}

/// Mensaje para el agente: el comando, su código y la salida (las últimas líneas) en un bloque de
/// código de Markdown. Fase 2: con los secretos ocultos (claves de API, tokens, contraseñas).
pub(super) fn agent_message(text: &BlockText) -> String {
    let output = kuntur_audit::redact::redact_text(&text.output);
    let lines: Vec<&str> = output.lines().collect();
    let skipped = lines.len().saturating_sub(MAX_OUTPUT_LINES);
    let output = lines[skipped..].join("\n");
    // Una cerca más larga que cualquier ``` de la salida.
    let mut fence = String::from("```");
    while output.contains(fence.as_str()) {
        fence.push('`');
    }
    let exit = match text.exit {
        Some(code) => format!(" ({}: {code})", t(T::BlockExitCode)),
        None => String::new(),
    };
    let command = kuntur_audit::redact::redact_text(text.command.trim());
    let mut msg = format!("{} `{command}`{exit}:\n", t(T::BlockOutputOf));
    if skipped > 0 {
        let _ = writeln!(msg, "({skipped} {})", t(T::BlockLinesOmitted));
    }
    let _ = writeln!(msg, "{fence}\n{output}\n{fence}");
    msg
}

/// Pedido de ayuda con un comando que falló ("Pedir ayuda a …" de la barra del bloque): el mensaje
/// de [`agent_message`] y la pregunta.
pub(super) fn help_message(text: &BlockText) -> String {
    format!("{}{}", agent_message(text), t(T::BlockHelpRequest))
}

/// Cuánto tardó un comando, corto y legible: `850 ms`, `2,5 s`, `42 s`, `1 min 05 s`, `1 h 02 min`.
pub(super) fn duration_label(d: Duration) -> String {
    let ms = d.as_millis();
    let secs = d.as_secs();
    let decimal = if crate::i18n::current() == crate::i18n::Lang::Es {
        ","
    } else {
        "."
    };
    match secs {
        0 => format!("{ms} ms"),
        1..=9 => format!("{secs}{decimal}{} s", (ms % 1000) / 100),
        10..=59 => format!("{secs} s"),
        60..=3599 => format!("{} min {:02} s", secs / 60, secs % 60),
        _ => format!("{} h {:02} min", secs / 3600, (secs % 3600) / 60),
    }
}

impl Workspace {
    /// Escucha los bloques de una terminal (principal o acoplada).
    pub(super) fn watch_blocks(view: &Entity<TerminalView>, window: &mut Window, cx: &mut Context<Self>) {
        cx.subscribe_in(view, window, |this, view, ev: &BlockEvent, _window, cx| {
            let BlockEvent::Menu(text, pos, fold) = ev;
            if let Some((session, docked)) = this.locate_terminal(view) {
                this.menu_nav = crate::menu_nav::MenuNav::default();
                this.block_menu = Some(BlockMenu {
                    text: text.clone(),
                    pos: *pos,
                    session,
                    docked,
                    fold: *fold,
                });
                cx.notify();
            }
        })
        .detach();
        // Barra de acciones al pasar el mouse por un comando (ver `terminal_view/block_actions.rs`).
        cx.subscribe_in(view, window, |this, view, ev: &BlockActionEvent, window, cx| {
            if let Some((session, docked)) = this.locate_terminal(view) {
                this.block_action(ev.action, session, docked, &ev.text, ev.fold, window, cx);
            }
        })
        .detach();
    }

    /// Informa a cada terminal el agente al que le puede pasar salidas (barra de acciones).
    pub(super) fn sync_block_agents(&self, cx: &mut Context<Self>) {
        for e in self.sessions.iter() {
            for (docked, view) in [(false, Some(&e.value.view)), (true, e.value.dock.as_ref())] {
                let Some(view) = view else {
                    continue;
                };
                let agent = self
                    .agent_for_output(e.id, docked)
                    .map(|(_, name)| SharedString::from(name));
                view.update(cx, |v, cx| v.set_block_agent(agent, cx));
            }
        }
    }

    /// Sesión y ranura (¿acoplada?) de una terminal.
    fn locate_terminal(&self, view: &Entity<TerminalView>) -> Option<(u64, bool)> {
        self.sessions.iter().find_map(|e| {
            if &e.value.view == view {
                Some((e.id, false))
            } else if e.value.dock.as_ref() == Some(view) {
                Some((e.id, true))
            } else {
                None
            }
        })
    }

    /// Agente al que se le puede pasar la salida de un comando de la terminal `docked` de la
    /// sesión: el que corre en la otra terminal de la sesión (su ranura y su nombre).
    pub(super) fn agent_for_output(&self, session: u64, docked: bool) -> Option<(bool, String)> {
        self.running
            .iter()
            .find(|(s, d, _)| *s == session && *d != docked)
            .map(|(_, d, a)| (*d, self.agent_name(&a.agent)))
    }

    /// Pega la salida en el agente de la sesión (sin Enter) y le da el teclado.
    pub(super) fn send_output_to_agent(
        &mut self,
        session: u64,
        docked: bool,
        text: &BlockText,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let msg = agent_message(text);
        self.message_agent(session, docked, window, cx, move |v| v.paste_text(msg, Duration::ZERO));
    }

    /// Le escribe al agente de la sesión con `deliver` (pega, con o sin Enter) y le da el teclado.
    fn message_agent(
        &mut self,
        session: u64,
        docked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        deliver: impl FnOnce(&TerminalView),
    ) {
        let Some((agent_docked, _)) = self.agent_for_output(session, docked) else {
            self.show_notice(t(T::BlockNoAgent), cx);
            return;
        };
        let Some(target) = self.terminal(session, agent_docked).cloned() else {
            return;
        };
        deliver(target.read(cx));
        self.sessions.activate(session);
        if let Some(e) = self.sessions.get_mut(session) {
            e.value
                .dock_state
                .set_focus(if agent_docked { Slot::Dock } else { Slot::Main });
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    fn run_block_action(&mut self, action: BlockAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.block_menu.take() else {
            return;
        };
        self.block_action(action, menu.session, menu.docked, &menu.text, menu.fold, window, cx);
    }

    /// Una acción sobre un bloque de la terminal `docked` de `session` (menú del bloque o barra de
    /// acciones).
    #[expect(
        clippy::too_many_arguments,
        reason = "el bloque (sesión, ranura, texto, plegado) y el contexto de GPUI van juntos"
    )]
    fn block_action(
        &mut self,
        action: BlockAction,
        session: u64,
        docked: bool,
        text: &BlockText,
        fold: Option<BlockFold>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            BlockAction::CopyCommand => {
                cx.write_to_clipboard(ClipboardItem::new_string(text.command.clone()));
                self.show_toast(super::toast_view::Toast::confirm(t(T::ToastCommandCopied)), cx);
            }
            BlockAction::CopyOutput => self.copy_output(&text.output, cx),
            BlockAction::SendToAgent => {
                self.send_output_to_agent(session, docked, text, window, cx);
                return;
            }
            BlockAction::AskHelp => {
                let msg = help_message(text);
                self.message_agent(session, docked, window, cx, move |v| v.paste_and_submit(msg));
                return;
            }
            BlockAction::ToggleFold => {
                if let (Some(fold), Some(view)) = (fold, self.terminal(session, docked).cloned()) {
                    view.update(cx, |v, cx| v.toggle_fold(fold.start, cx));
                }
            }
            // Lo hace la terminal misma (escribe en su prompt); el menú no lo ofrece.
            BlockAction::Rerun => {}
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Copia la salida de un comando con los secretos ocultos (Fase 2); el aviso dice cuántos.
    fn copy_output(&mut self, output: &str, cx: &mut Context<Self>) {
        let (clean, hidden) = kuntur_audit::redact::redact(output);
        cx.write_to_clipboard(ClipboardItem::new_string(clean.into_owned()));
        let toast = if hidden > 0 {
            format!("{} · {hidden} {}", t(T::ToastOutputCopied), t(T::SecretsHidden))
        } else {
            t(T::ToastOutputCopied).to_string()
        };
        self.show_toast(super::toast_view::Toast::confirm(toast), cx);
    }

    /// Terminal con el teclado en la sesión activa (principal o acoplada) y su ranura.
    fn focused_terminal(&self) -> Option<(u64, bool, Entity<TerminalView>)> {
        let id = self.sessions.active_id()?;
        let docked = self.dock_has_focus(id);
        Some((id, docked, self.terminal(id, docked)?.clone()))
    }

    /// Paleta: copia la salida del último comando de la terminal con el teclado.
    pub(super) fn copy_last_output(&mut self, cx: &mut Context<Self>) {
        let text = self
            .focused_terminal()
            .and_then(|(_, _, v)| v.read(cx).last_block_text());
        match text {
            Some(text) => self.copy_output(&text.output, cx),
            None => self.show_notice(t(T::BlockNone), cx),
        }
    }

    /// Paleta: la salida del último comando de la terminal con el teclado, al agente de la sesión.
    pub(super) fn send_last_output_to_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, docked, view)) = self.focused_terminal() else {
            return;
        };
        match view.read(cx).last_block_text() {
            Some(text) => self.send_output_to_agent(id, docked, &text, window, cx),
            None => self.show_notice(t(T::BlockNone), cx),
        }
    }

    /// Esc con el menú abierto lo cierra. `true` si había menú.
    pub(super) fn close_block_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.block_menu.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    /// Opciones del menú abierto, en orden (las mismas para el mouse y el teclado).
    pub(super) fn block_menu_items(&self) -> Vec<(BlockAction, IconName, String)> {
        let Some(menu) = self.block_menu.as_ref() else {
            return Vec::new();
        };
        let agent = self.agent_for_output(menu.session, menu.docked);
        let mut items: Vec<(BlockAction, IconName, String)> = vec![
            (
                BlockAction::CopyCommand,
                IconName::Copy,
                t(T::BlockCopyCommand).to_string(),
            ),
            (
                BlockAction::CopyOutput,
                IconName::Copy,
                t(T::BlockCopyOutput).to_string(),
            ),
        ];
        if let Some(label) = fold_label(menu.fold) {
            items.push((BlockAction::ToggleFold, IconName::ChevronsUpDown, label.to_string()));
        }
        if let Some((_, name)) = &agent {
            items.push((
                BlockAction::SendToAgent,
                IconName::Bot,
                format!("{} {name}", t(T::BlockSendToAgent)),
            ));
        }
        items
    }

    /// Enter en la opción `n` del menú (con el teclado).
    pub(super) fn activate_block_item(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((action, _, _)) = self.block_menu_items().into_iter().nth(n) {
            self.run_block_action(action, window, cx);
        }
    }

    pub(super) fn render_block_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.block_menu.as_ref()?;
        let c = self.colors.clone();
        let items = self.block_menu_items();
        let rows: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .map(|(n, (action, icon, label))| {
                Row::new(("block-menu-item", n), label)
                    .icon(icon)
                    .tracked(self.menu_nav.is_selected(n))
                    .render(&c)
                    .on_hover(cx.listener(move |this, inside: &bool, _, cx| this.hover_menu_row(n, *inside, cx)))
                    .on_click(cx.listener(move |this, _, window, cx| this.run_block_action(action, window, cx)))
                    .into_any_element()
            })
            .collect();
        let mut status = String::new();
        if let Some(d) = menu.text.duration {
            let _ = write!(status, "  ·  {}", duration_label(d));
        }
        if let Some(code) = menu.text.exit.filter(|&c| c != 0) {
            let _ = write!(status, "  ·  {}: {code}", t(T::BlockExitCode));
        }
        let title = menu.text.command.lines().next().unwrap_or_default().to_string();
        let panel = menu::panel("block-menu", &c)
            .absolute()
            .left(menu.pos.x)
            .top(menu.pos.y)
            .w(px(MENU_WIDTH))
            // El comando se corta con elipsis; la duración y el código siempre se ven.
            .child(
                menu::header(&c)
                    .flex()
                    .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().child(title))
                    .child(div().flex_shrink_0().child(status)),
            )
            .children(rows);
        Some(
            deferred(
                div()
                    .id("block-menu-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                        this.block_menu = None;
                        cx.notify();
                    }))
                    .child(crate::motion::appear(panel, "block-menu-appear")),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{agent_message, duration_label, fold_label, help_message};
    use crate::i18n::{self, Lang};
    use crate::terminal_view::BlockFold;
    use kuntur_term::BlockText;

    /// El menú ofrece plegar la salida, o desplegarla si ya está plegada; nada si no tuvo salida.
    #[test]
    fn plegar_o_desplegar_desde_el_menu() {
        i18n::set(Lang::Es);
        let fold = |folded| Some(BlockFold { start: 4, folded });
        assert_eq!(fold_label(fold(false)), Some("Plegar salida"));
        assert_eq!(fold_label(fold(true)), Some("Desplegar salida"));
        assert_eq!(fold_label(None), None);
    }

    #[test]
    fn el_mensaje_lleva_comando_codigo_y_salida() {
        i18n::set(Lang::Es);
        let text = BlockText {
            command: "cargo test".into(),
            output: "error[E0308]: tipos\n```raro```".into(),
            exit: Some(101),
            duration: None,
        };
        let msg = agent_message(&text);
        assert!(
            msg.starts_with("Salida de `cargo test` (código: 101):\n````\n"),
            "{msg}"
        );
        assert!(
            msg.ends_with("```raro```\n````\n"),
            "la cerca es más larga que la de adentro"
        );
    }

    /// Fase 2: lo que se le pasa al agente no lleva secretos (ni en la salida ni en el comando).
    #[test]
    fn el_mensaje_al_agente_oculta_secretos() {
        i18n::set(Lang::Es);
        let text = BlockText {
            command: "psql postgres://admin:clave-secreta@db/x".into(),
            output: concat!("token: ", "gh", "p_EJEMPLOfalsoNOesUNtoken0123456789abcd\nlisto").into(),
            exit: Some(0),
            duration: None,
        };
        let msg = agent_message(&text);
        assert!(!msg.contains("clave-secreta") && !msg.contains("EJEMPLOfalso"), "{msg}");
        assert!(msg.contains("admin:…[oculto]@db/x"), "{msg}");
        assert!(msg.contains("ghp_…[oculto]\nlisto"), "{msg}");
    }

    /// "Pedir ayuda a …": el mismo mensaje que "Enviar la salida", con la pregunta al final.
    #[test]
    fn el_pedido_de_ayuda_termina_con_la_pregunta() {
        i18n::set(Lang::Es);
        let text = BlockText {
            command: "cargo test".into(),
            output: "test result: FAILED".into(),
            exit: Some(101),
            duration: None,
        };
        let msg = help_message(&text);
        assert!(msg.starts_with(&agent_message(&text)), "{msg}");
        assert!(msg.ends_with("¿Qué pasó y cómo lo arreglo?"), "{msg}");
    }

    #[test]
    fn duracion_legible() {
        i18n::set(Lang::Es);
        assert_eq!(duration_label(Duration::from_millis(850)), "850 ms");
        assert_eq!(duration_label(Duration::from_millis(2_540)), "2,5 s");
        assert_eq!(duration_label(Duration::from_secs(42)), "42 s");
        assert_eq!(duration_label(Duration::from_secs(65)), "1 min 05 s");
        assert_eq!(duration_label(Duration::from_secs(3_720)), "1 h 02 min");
    }

    #[test]
    fn la_salida_larga_se_recorta_al_final() {
        i18n::set(Lang::Es);
        let output = (1..=1000).map(|n| n.to_string()).collect::<Vec<_>>().join("\n");
        let msg = agent_message(&BlockText {
            command: "x".into(),
            output,
            exit: None,
            duration: None,
        });
        assert!(msg.contains("(600 líneas anteriores omitidas)"));
        assert!(msg.contains("\n1000\n"));
        assert!(!msg.contains("\n600\n"));
    }
}
