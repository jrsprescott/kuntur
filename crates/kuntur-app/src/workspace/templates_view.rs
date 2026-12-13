//! Plantillas de sesión (Fase 2, mejora 13): abrir una ("+", la paleta, la bienvenida), guardar la
//! sesión como plantilla (menú de la pestaña) y editarlas en Configuración → Plantillas.
//!
//! Abrir una plantilla: sesión nueva con su shell en su carpeta (o en un `git worktree` nuevo de
//! esa carpeta, preparado con `.worktreeinclude`), su perfil MCP, y después sus comandos de arranque
//! y su agente, escritos con una pequeña separación (ver `crate::templates::schedule`). Nada corre
//! en segundo plano salvo crear el worktree (que ya era así).
//!
//! La edición en Configuración es en el mismo panel: un campo de una línea (nombre, carpeta,
//! argumentos, cada comando) que toma el teclado mientras se escribe (Enter guarda, Esc cancela);
//! shell, agente y perfil se eligen con un clic (pasan al siguiente), y "en worktree nuevo" es un
//! interruptor.

use kuntur_config::SessionTemplate;

use super::*;
use crate::i18n::{T, t};
use crate::menu::{self, Row};
use crate::templates::{self, Step};

/// Campo de una plantilla que se está escribiendo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Name,
    Folder,
    Args,
    Command(usize),
    NewCommand,
}

/// Texto que se está escribiendo en Configuración → Plantillas.
pub(super) struct TemplateEdit {
    index: usize,
    field: Field,
    text: String,
}

#[derive(Default)]
pub(super) struct TemplatesState {
    pub(super) edit: Option<TemplateEdit>,
}

/// Largo máximo de un campo (rutas y comandos largos caben).
const MAX_FIELD: usize = 400;

impl Workspace {
    /// Nombres de las plantillas, en orden (para la paleta).
    pub(super) fn template_names(&self) -> Vec<String> {
        self.settings.plantillas.iter().map(|t| t.name.clone()).collect()
    }

    // ── Abrir ───────────────────────────────────────────────────────────────

    /// Abre una sesión con la plantilla `index`.
    pub(super) fn open_template(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(template) = self.settings.plantillas.get(index).cloned() else {
            return;
        };
        self.shell_menu = None;
        let dir = template.dir.as_deref().map(PathBuf::from);
        // Como "Carpetas" de la barra lateral: comprobar la carpeta es una sola lectura.
        if dir.as_deref().is_some_and(|d| !d.is_dir()) {
            self.show_notice(format!("{}: {}", t(T::TemplateNoFolder), template.name), cx);
            return;
        }
        if !template.worktree {
            self.start_template_session(&template, dir, window, cx);
            return;
        }
        let Some(base) = dir.or_else(|| self.active_cwd(cx)) else {
            self.show_notice("Todavía no se conoce la carpeta de la sesión", cx);
            return;
        };
        let slug = templates::worktree_slug(&template);
        self.show_notice(format!("Creando un worktree para {}…", template.name), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    kuntur_agents::worktree::create_for(&base, &slug).map(|plan| {
                        let prep = super::worktree_setup::prepare(&plan);
                        (plan, prep)
                    })
                })
                .await;
            let _ = this.update_in(cx, |w, window, cx| match result {
                Ok((plan, prep)) => {
                    w.start_template_session(&template, Some(plan.path.clone()), window, cx);
                    if let Some(sid) = w.sessions.active_id() {
                        w.note_worktree(sid, plan.path.clone());
                    }
                    w.finish_worktree_setup(&plan, &prep, window, cx);
                }
                Err(e) => w.show_notice(e, cx),
            });
        })
        .detach();
    }

    /// La sesión de la plantilla: shell, carpeta, nombre, perfil MCP y los pasos de arranque.
    fn start_template_session(
        &mut self,
        template: &SessionTemplate,
        dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Fase 3: `aislada = true` abre la sesión en modo aislado en la carpeta de la plantilla.
        self.sandbox_for_template(template.sandbox, dir.as_deref(), cx);
        let previous = std::mem::replace(&mut self.exact.next_session_dir, dir);
        self.new_session_with(template.shell.clone(), window, cx);
        self.exact.next_session_dir = previous;
        let Some(sid) = self.sessions.active_id() else {
            return;
        };
        self.sessions.rename(sid, template.name.clone());
        if let Some(profile) = &template.profile {
            self.mcp_apply_profile_to(sid, profile);
        }
        let shell = ShellFlavor::from_program(template.shell.as_deref());
        let plan = templates::schedule(templates::steps(template));
        let busy = !plan.is_empty();
        for (delay, step) in plan {
            let line = match step {
                Step::Run(command) => Some(command),
                Step::Agent { id, args } => {
                    if let Some(mut def) = self.catalog.get(&id).cloned() {
                        def.args.extend(args);
                        Some(self.agent_launch_line(sid, &def, shell, cx))
                    } else {
                        self.show_notice(format!("{}: {id}", t(T::TemplateAgentMissing)), cx);
                        None
                    }
                }
            };
            if let (Some(line), Some(view)) = (line, self.terminal(sid, false)) {
                view.read(cx).send_line(line, delay);
            }
        }
        if busy {
            // Hasta la próxima lectura, la terminal cuenta como ocupada (nadie más le escribe).
            self.busy.insert((sid, false));
        }
        self.persist();
        cx.notify();
    }

    // ── Guardar y borrar ────────────────────────────────────────────────────

    /// "Guardar como plantilla": carpeta, shell, agente de la terminal principal, perfil MCP y si es
    /// un worktree de la sesión `id`.
    pub(super) fn save_session_as_template(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.settings.plantillas.len() >= templates::MAX_TEMPLATES {
            self.show_notice(t(T::TemplateMax), cx);
            return;
        }
        let Some(entry) = self.sessions.get(id) else {
            return;
        };
        if entry.value.remote.is_some() {
            self.show_notice(t(T::LocalRemoteTab), cx);
            return;
        }
        let dir = entry
            .value
            .view
            .read(cx)
            .cwd()
            .map(|p| p.to_string_lossy().into_owned());
        let shell = entry.value.shell.clone();
        let agent = self
            .running
            .iter()
            .find(|(sid, docked, _)| *sid == id && !docked)
            .map(|(_, _, a)| a.agent.clone());
        let profile = self.mcp_saved(id).1;
        let worktree = self.session_worktree(id).is_some();
        let label = self.tab_label(id, cx);
        let existing: Vec<&str> = self.settings.plantillas.iter().map(|t| t.name.as_str()).collect();
        let mut template = templates::from_session(&label, &existing, dir, shell, agent, profile, worktree);
        // Fase 3: la plantilla de una sesión aislada también abre aislada.
        template.sandbox = self.is_isolated(id);
        let name = template.name.clone();
        self.settings.plantillas.push(template);
        self.persist();
        self.show_notice(format!("{} · {name}", t(T::TemplateSaved)), cx);
    }

    pub(super) fn delete_template(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.settings.plantillas.len() {
            return;
        }
        let gone = self.settings.plantillas.remove(index);
        self.templates.edit = None;
        self.persist();
        self.show_notice(format!("{} · {}", t(T::TemplateDeleted), gone.name), cx);
    }

    /// Cambia la plantilla `index` (y la guarda limpia).
    fn update_template(&mut self, index: usize, cx: &mut Context<Self>, f: impl FnOnce(&mut SessionTemplate)) {
        if let Some(template) = self.settings.plantillas.get_mut(index) {
            f(template);
            *template = templates::clean(template);
            self.persist();
            cx.notify();
        }
    }

    // ── Menú "+" ────────────────────────────────────────────────────────────

    /// Filas del menú "+" después de los shells: un separador y las plantillas (para el teclado,
    /// ver `menu_keys.rs`).
    pub(super) fn shell_menu_template_count(&self) -> usize {
        self.settings.plantillas.len()
    }

    /// Las plantillas en el menú "+", con su título. `first` es el número de la primera fila (los
    /// shells y el separador van antes).
    pub(super) fn shell_menu_templates(&self, first: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.settings.plantillas.is_empty() {
            return Vec::new();
        }
        let c = &self.colors;
        let mut out = vec![
            menu::separator(c).into_any_element(),
            menu::section(c, t(T::Templates)).into_any_element(),
        ];
        for (i, template) in self.settings.plantillas.iter().enumerate() {
            let n = first + i;
            let summary = self.template_agent_name(template);
            out.push(
                Row::new(("shell-menu-template", i), template.name.clone())
                    .icon(IconName::LayoutTemplate)
                    .hint(summary)
                    .tracked(self.menu_nav.is_selected(n))
                    .render(c)
                    .on_hover(cx.listener(move |this, inside: &bool, _, cx| this.hover_menu_row(n, *inside, cx)))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_template(i, window, cx)))
                    .into_any_element(),
            );
        }
        out
    }

    /// Nombre del agente de la plantilla ("" si no tiene).
    fn template_agent_name(&self, template: &SessionTemplate) -> String {
        template
            .agent
            .as_deref()
            .map(|id| self.catalog.get(id).map_or_else(|| id.to_string(), |a| a.name.clone()))
            .unwrap_or_default()
    }

    /// Resumen de una línea: carpeta · shell · agente · worktree · perfil · N comandos.
    fn template_summary(&self, template: &SessionTemplate) -> String {
        let mut parts = vec![
            template
                .dir
                .as_deref()
                .map_or_else(|| t(T::TemplateHome).to_string(), crate::sidebar::folder_label),
            crate::sessions::shell_label(template.shell.as_deref()),
        ];
        let agent = self.template_agent_name(template);
        if !agent.is_empty() {
            parts.push(agent);
        }
        if template.worktree {
            parts.push("worktree".into());
        }
        if let Some(p) = &template.profile {
            parts.push(format!("MCP {p}"));
        }
        if !template.commands.is_empty() {
            parts.push(format!("{} {}", template.commands.len(), t(T::TemplateCommandsN)));
        }
        parts.join(" · ")
    }

    // ── Bienvenida ──────────────────────────────────────────────────────────

    /// Sección chica "Plantillas" bajo los agentes de la bienvenida (solo si hay alguna).
    pub(super) fn welcome_templates(&self, id: u64, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.settings.plantillas.is_empty() {
            return Vec::new();
        }
        let c = &self.colors;
        let hover = c.hover;
        let mut out = vec![
            div()
                .px(px(6.))
                .pt(px(10.))
                .pb(px(4.))
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.muted)
                .child(t(T::Templates))
                .into_any_element(),
        ];
        for (i, template) in self.settings.plantillas.iter().take(templates::WELCOME_MAX).enumerate() {
            let tip: SharedString = format!("{}\n{}", self.template_summary(template), t(T::TemplateOpenTip)).into();
            out.push(
                h_flex()
                    .id(("welcome-template", i))
                    .h(px(30.))
                    .gap(px(10.))
                    .px(px(8.))
                    .items_center()
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.dismiss_welcome(id, cx);
                        this.open_template(i, window, cx);
                    }))
                    .child(
                        Icon::new(IconName::LayoutTemplate)
                            .size(px(15.))
                            .flex_shrink_0()
                            .text_color(c.accent),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(template.name.clone()),
                    )
                    .into_any_element(),
            );
        }
        out
    }

    // ── Configuración → Plantillas ──────────────────────────────────────────

    /// La lista de plantillas en Configuración, cada una en su tarjeta.
    pub(super) fn templates_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        if self.settings.plantillas.is_empty() {
            return div()
                .px(px(16.))
                .py(px(14.))
                .text_color(c.muted)
                .child(t(T::TemplatesNone))
                .into_any_element();
        }
        v_flex()
            .children(
                self.settings
                    .plantillas
                    .iter()
                    .enumerate()
                    .map(|(i, template)| self.template_card(i, template, cx)),
            )
            .into_any_element()
    }

    fn template_card(&self, index: usize, template: &SessionTemplate, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let delete = div()
            .id(("template-delete", index))
            .size(px(24.))
            .flex_shrink_0()
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(c.muted)
            .hover(move |s| s.bg(hover))
            .tooltip(|window, cx| Tooltip::new(t(T::TemplateDelete)).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.delete_template(index, cx)))
            .child(Icon::new(IconName::Trash).size(px(14.)));
        let title = h_flex()
            .gap(px(10.))
            .items_center()
            .child(
                Icon::new(IconName::LayoutTemplate)
                    .size(px(16.))
                    .flex_shrink_0()
                    .text_color(c.accent),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.template_text(index, Field::Name, &template.name, true, cx)),
            )
            .child(delete);
        let shell = crate::sessions::shell_label(template.shell.as_deref());
        let shell = if template.shell.is_none() {
            format!("{shell} ({})", t(T::TemplateShellDefault).to_lowercase())
        } else {
            shell
        };
        let agent = match self.template_agent_name(template) {
            a if a.is_empty() => t(T::TemplateNoAgent).to_string(),
            a => a,
        };
        let profile = template
            .profile
            .clone()
            .unwrap_or_else(|| t(T::TemplateProfileDefault).to_string());
        let mut rows: Vec<AnyElement> = vec![
            self.template_line(
                T::TemplateFolder,
                self.template_text(
                    index,
                    Field::Folder,
                    template.dir.as_deref().unwrap_or(t(T::TemplateHome)),
                    false,
                    cx,
                ),
            ),
            self.template_line(
                T::TemplateShell,
                self.template_choice(("template-shell", index), shell, cx, move |w, cx| {
                    w.cycle_template_shell(index, cx);
                }),
            ),
            self.template_line(
                T::TemplateAgent,
                self.template_choice(("template-agent", index), agent, cx, move |w, cx| {
                    w.cycle_template_agent(index, cx);
                }),
            ),
        ];
        if template.agent.is_some() {
            let args = templates::join_args(&template.agent_args);
            rows.push(self.template_line(
                T::TemplateArgs,
                self.template_text(index, Field::Args, &args, false, cx),
            ));
        }
        rows.push(self.template_line(T::TemplateWorktree, self.template_switch(index, template.worktree, cx)));
        if !self.settings.mcp_perfiles.is_empty() || template.profile.is_some() {
            rows.push(self.template_line(
                T::TemplateProfile,
                self.template_choice(("template-profile", index), profile, cx, move |w, cx| {
                    w.cycle_template_profile(index, cx);
                }),
            ));
        }
        rows.push(self.template_commands(index, template, cx));
        v_flex()
            .px(px(16.))
            .py(px(12.))
            .gap(px(6.))
            .when(index > 0, |d| d.border_t_1().border_color(c.border))
            .child(title)
            .child(
                div()
                    .pl(px(26.))
                    .text_size(px(11.5))
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(self.template_summary(template)),
            )
            .child(v_flex().pl(px(26.)).gap(px(2.)).children(rows))
            .into_any_element()
    }

    /// Una línea "Etiqueta …… control".
    fn template_line(&self, label: T, control: AnyElement) -> AnyElement {
        h_flex()
            .min_h(px(28.))
            .gap(px(12.))
            .items_center()
            .child(
                div()
                    .w(px(150.))
                    .flex_shrink_0()
                    .text_size(px(12.5))
                    .text_color(self.colors.muted)
                    .child(t(label)),
            )
            .child(div().flex_1().min_w_0().child(control))
            .into_any_element()
    }

    /// Texto que se edita con un clic (o el campo, si se está escribiendo).
    fn template_text(
        &self,
        index: usize,
        field: Field,
        value: &str,
        strong: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.colors;
        if let Some(edit) = self
            .templates
            .edit
            .as_ref()
            .filter(|e| e.index == index && e.field == field)
        {
            return self.template_field(&edit.text);
        }
        let hover = c.hover;
        let shown = if value.trim().is_empty() {
            t(T::TemplateEmpty).to_string()
        } else {
            value.to_string()
        };
        let initial = value.to_string();
        h_flex()
            .id(SharedString::from(format!("template-text-{index}-{field:?}")))
            .min_w_0()
            .h(px(26.))
            .px(px(6.))
            .gap(px(6.))
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.start_template_edit(index, field, &initial, cx);
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .when(strong, |d| d.font_weight(FontWeight::SEMIBOLD).text_size(px(13.5)))
                    .when(!strong, |d| d.text_size(px(12.5)))
                    .child(shown),
            )
            .child(
                Icon::new(IconName::Pencil)
                    .size(px(12.))
                    .flex_shrink_0()
                    .text_color(c.muted),
            )
            .into_any_element()
    }

    /// Campo de una línea con el texto y el cursor (el teclado lo maneja `template_edit_key`).
    fn template_field(&self, text: &str) -> AnyElement {
        let c = &self.colors;
        v_flex()
            .gap(px(2.))
            .child(
                h_flex()
                    .h(px(26.))
                    .px(px(6.))
                    .items_center()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(c.accent)
                    .bg(c.popover)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.5))
                    .child(div().text_color(c.text).child(text.to_string()))
                    .child(div().w(px(1.5)).h(px(15.)).flex_shrink_0().bg(c.accent)),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(c.muted)
                    .child(t(T::TemplateEditHint)),
            )
            .into_any_element()
    }

    /// Valor que se cambia con un clic (pasa al siguiente).
    fn template_choice(
        &self,
        id: impl Into<ElementId>,
        label: String,
        cx: &mut Context<Self>,
        next: impl Fn(&mut Workspace, &mut Context<Workspace>) + 'static,
    ) -> AnyElement {
        let c = &self.colors;
        let (track, _) = super::settings_view::segmented_colors(c);
        let hover = c.hover;
        h_flex()
            .id(id)
            .max_w_full()
            .h(px(24.))
            .px(px(8.))
            .gap(px(6.))
            .items_center()
            .rounded(px(6.))
            .bg(track)
            .border_1()
            .border_color(c.border)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .text_size(px(12.))
            .on_click(cx.listener(move |this, _, _, cx| next(this, cx)))
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(label),
            )
            .child(
                Icon::new(IconName::ChevronsUpDown)
                    .size(px(12.))
                    .flex_shrink_0()
                    .text_color(c.muted),
            )
            .into_any_element()
    }

    fn template_switch(&self, index: usize, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        div()
            .id(("template-worktree", index))
            .w(px(34.))
            .h(px(20.))
            .flex_shrink_0()
            .rounded_full()
            .bg(if on { c.accent } else { c.text.opacity(0.2) })
            .p(px(2.))
            .flex()
            .items_center()
            .when(on, gpui_kit::Styled::justify_end)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.update_template(index, cx, |t| t.worktree = !t.worktree);
            }))
            .child(div().size(px(16.)).rounded_full().bg(gpui_kit::white()))
            .into_any_element()
    }

    /// Los comandos de arranque, cada uno editable y con ×, y "Agregar comando".
    fn template_commands(&self, index: usize, template: &SessionTemplate, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let mut list = v_flex().gap(px(2.));
        for (n, command) in template.commands.iter().enumerate() {
            list = list.child(
                h_flex()
                    .gap(px(4.))
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(self.mono_font.clone())
                            .child(self.template_text(index, Field::Command(n), command, false, cx)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("template-cmd-x-{index}-{n}")))
                            .size(px(22.))
                            .flex_shrink_0()
                            .rounded(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(c.muted)
                            .hover(move |s| s.bg(hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.update_template(index, cx, |t| {
                                    if n < t.commands.len() {
                                        t.commands.remove(n);
                                    }
                                });
                            }))
                            .child(Icon::new(IconName::Close).size(px(12.))),
                    ),
            );
        }
        let adding = self
            .templates
            .edit
            .as_ref()
            .is_some_and(|e| e.index == index && e.field == Field::NewCommand);
        if adding {
            list = list.child(self.template_text(index, Field::NewCommand, "", false, cx));
        } else if template.commands.len() < templates::MAX_COMMANDS {
            list = list.child(
                h_flex()
                    .id(("template-add-command", index))
                    .h(px(26.))
                    .px(px(6.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(c.accent)
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.start_template_edit(index, Field::NewCommand, "", cx);
                    }))
                    .child(Icon::new(IconName::Plus).size(px(12.)))
                    .child(t(T::TemplateAddCommand)),
            );
        }
        v_flex()
            .pt(px(4.))
            .gap(px(2.))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(c.muted)
                    .child(t(T::TemplateCommands)),
            )
            .child(list)
            .into_any_element()
    }

    // ── Edición ─────────────────────────────────────────────────────────────

    fn start_template_edit(&mut self, index: usize, field: Field, initial: &str, cx: &mut Context<Self>) {
        self.templates.edit = Some(TemplateEdit {
            index,
            field,
            text: initial.to_string(),
        });
        cx.notify();
    }

    /// Guarda el campo que se estaba escribiendo.
    fn commit_template_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.templates.edit.take() else {
            return;
        };
        let text = edit.text.trim().to_string();
        self.update_template(edit.index, cx, |t| match edit.field {
            Field::Name => {
                if !text.is_empty() {
                    t.name = text;
                }
            }
            Field::Folder => t.dir = (!text.is_empty()).then_some(text),
            Field::Args => t.agent_args = templates::parse_args(&text),
            Field::Command(n) => {
                if n < t.commands.len() {
                    if text.is_empty() {
                        t.commands.remove(n);
                    } else {
                        t.commands[n] = text;
                    }
                }
            }
            Field::NewCommand => {
                if !text.is_empty() {
                    t.commands.push(text);
                }
            }
        });
        cx.notify();
    }

    /// Teclado de Configuración mientras se escribe un campo de una plantilla. `true` si la tecla
    /// era para el campo.
    pub(super) fn template_edit_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.templates.edit.as_mut() else {
            return false;
        };
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        match ks.key.to_ascii_lowercase().as_str() {
            "escape" => self.templates.edit = None,
            "enter" => {
                self.commit_template_edit(cx);
                return true;
            }
            "backspace" if m.control => edit.text.clear(),
            "backspace" => {
                edit.text.pop();
            }
            "v" if m.control && !m.alt => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    push_field(&mut edit.text, text.lines().next().unwrap_or_default());
                }
            }
            _ if (m.control && !m.alt) || m.platform => return true,
            _ => {
                if let Some(text) = ks.key_char.as_deref() {
                    push_field(&mut edit.text, text);
                }
            }
        }
        cx.notify();
        true
    }

    /// Shell siguiente: el predeterminado y después los instalados.
    fn cycle_template_shell(&mut self, index: usize, cx: &mut Context<Self>) {
        let mut options: Vec<Option<String>> = vec![None];
        options.extend(self.shells.iter().map(|s| Some(s.command.clone())));
        self.update_template(index, cx, |t| t.shell = next_option(&options, t.shell.as_ref()));
    }

    /// Agente siguiente: ninguno y después los instalados.
    fn cycle_template_agent(&mut self, index: usize, cx: &mut Context<Self>) {
        let mut options: Vec<Option<String>> = vec![None];
        options.extend(self.installed.iter().map(|id| Some(id.clone())));
        self.update_template(index, cx, |t| t.agent = next_option(&options, t.agent.as_ref()));
    }

    /// Perfil MCP siguiente: el inicial y después los de la configuración.
    fn cycle_template_profile(&mut self, index: usize, cx: &mut Context<Self>) {
        let mut options: Vec<Option<String>> = vec![None];
        options.extend(self.settings.mcp_perfiles.iter().map(|p| Some(p.name.clone())));
        self.update_template(index, cx, |t| t.profile = next_option(&options, t.profile.as_ref()));
    }

    // ── Prueba de humo ──────────────────────────────────────────────────────

    /// `KUNTUR_SMOKE_TEMPLATES`: plantillas SINTÉTICAS en memoria (nunca se guardan) y, con
    /// `menu`, el menú "+" abierto; con `settings`, Configuración → Plantillas.
    pub(super) fn smoke_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(mode) = std::env::var("KUNTUR_SMOKE_TEMPLATES") else {
            return;
        };
        self.config_path = None;
        self.settings.plantillas = vec![
            SessionTemplate {
                name: "API con Claude".into(),
                dir: Some(r"C:\demo\api".into()),
                agent: Some("claude".into()),
                agent_args: vec!["--model".into(), "opus".into()],
                commands: vec!["git pull".into(), "npm install".into()],
                worktree: true,
                ..SessionTemplate::default()
            },
            SessionTemplate {
                name: "Web · Codex".into(),
                dir: Some(r"C:\demo\web".into()),
                agent: Some("codex".into()),
                commands: vec!["npm run dev".into()],
                ..SessionTemplate::default()
            },
            SessionTemplate {
                name: "Servidor de prueba".into(),
                dir: Some(r"C:\demo\sitio".into()),
                shell: Some("cmd.exe".into()),
                commands: vec!["python -m http.server 8080".into()],
                ..SessionTemplate::default()
            },
        ];
        match mode.as_str() {
            "settings" => {
                self.open_settings(Some(super::settings_view::Row::Templates), window, cx);
            }
            "menu" => {
                self.shell_menu = Some(point(px(self.panel_width() + 160.), px(36.)));
            }
            _ => {}
        }
    }

    /// Para "Guardar como plantilla" desde la paleta: la sesión activa.
    pub(super) fn save_active_as_template(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.sessions.active_id() {
            self.save_session_as_template(id, cx);
        }
    }
}

/// La opción que sigue a `current` (dando la vuelta); si no está, la primera.
fn next_option(options: &[Option<String>], current: Option<&String>) -> Option<String> {
    let i = options
        .iter()
        .position(|o| o.as_ref() == current)
        .map_or(0, |i| (i + 1) % options.len().max(1));
    options.get(i).cloned().flatten()
}

/// Agrega texto escrito o pegado al campo (sin caracteres de control y sin pasarse del largo).
fn push_field(field: &mut String, text: &str) {
    for c in text.chars().filter(|c| !c.is_control()) {
        if field.chars().count() >= MAX_FIELD {
            break;
        }
        field.push(c);
    }
}

#[cfg(test)]
mod tests {
    use super::{next_option, push_field};

    #[test]
    fn opciones_dan_la_vuelta() {
        let options = vec![None, Some("a".to_string()), Some("b".to_string())];
        let (b, zzz) = ("b".to_string(), "zzz".to_string());
        assert_eq!(next_option(&options, None), Some("a".into()));
        assert_eq!(next_option(&options, Some(&b)), None);
        assert_eq!(next_option(&options, Some(&zzz)), None);
    }

    #[test]
    fn el_campo_no_acepta_controles() {
        let mut s = String::new();
        push_field(&mut s, "git\tpull\n");
        assert_eq!(s, "gitpull");
    }
}
