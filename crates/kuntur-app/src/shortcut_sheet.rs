//! Hoja de atajos (Fase 3, pulido; Ctrl+Shift+H): todos los atajos de Kuntur agrupados, con buscador.
//! Lógica pura (la lista y el filtro); la superposición está en `workspace/shortcuts_view.rs`.
//!
//! Al agregar un atajo en `Workspace::on_key` (o en la terminal), agregarlo aquí también.

use crate::i18n::{Lang, T, tr};

/// Grupo de la hoja.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Sessions,
    Panels,
    Terminal,
    Prompt,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Sessions, Group::Panels, Group::Terminal, Group::Prompt];

    pub fn title(self) -> T {
        match self {
            Group::Sessions => T::KeysGroupSessions,
            Group::Panels => T::KeysGroupPanels,
            Group::Terminal => T::KeysGroupTerminal,
            Group::Prompt => T::KeysGroupPrompt,
        }
    }
}

/// Las teclas: fijas o con nombre traducido (`RePág` / `PgUp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    Fixed(&'static str),
    Text(T),
}

impl Keys {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Keys::Fixed(k) => k,
            Keys::Text(t) => tr(lang, t),
        }
    }
}

/// Un atajo de la hoja.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub group: Group,
    pub what: T,
    pub keys: Keys,
}

const fn s(group: Group, what: T, keys: &'static str) -> Shortcut {
    Shortcut {
        group,
        what,
        keys: Keys::Fixed(keys),
    }
}

/// Todos los atajos, en el orden de la hoja.
pub const ALL: &[Shortcut] = &[
    s(Group::Sessions, T::KeyNewSession, "Ctrl+Shift+T"),
    s(Group::Sessions, T::KeyCloseSession, "Ctrl+Shift+W"),
    s(Group::Sessions, T::KeyReopenTab, "Ctrl+Shift+Z"),
    s(Group::Sessions, T::KeyRecentTab, "Ctrl+Tab"),
    s(Group::Sessions, T::KeyRecentTabBack, "Ctrl+Shift+Tab"),
    s(Group::Sessions, T::KeyTabN, "Ctrl+1…9"),
    Shortcut {
        group: Group::Sessions,
        what: T::TabMoveLeft,
        keys: Keys::Text(T::TabMoveLeftKey),
    },
    Shortcut {
        group: Group::Sessions,
        what: T::TabMoveRight,
        keys: Keys::Text(T::TabMoveRightKey),
    },
    Shortcut {
        group: Group::Sessions,
        what: T::WelcomeOverview,
        keys: Keys::Text(T::KeyOverviewKeys),
    },
    s(Group::Sessions, T::Inbox, "Ctrl+Shift+I"),
    s(Group::Sessions, T::ChatsTitle, "Ctrl+Shift+S"),
    s(Group::Sessions, T::KeyWelcomeFolder, "Alt+1…9"),
    s(Group::Panels, T::WelcomePalette, "Ctrl+Shift+P"),
    s(Group::Panels, T::KeyPaletteActions, "Ctrl+K"),
    s(Group::Panels, T::KeyShortcuts, "Ctrl+Shift+H"),
    s(Group::Panels, T::KeySidebar, "Ctrl+Shift+B"),
    s(Group::Panels, T::WelcomeFiles, "Ctrl+Shift+E"),
    s(Group::Panels, T::KeyUsage, "Ctrl+Shift+U"),
    s(Group::Panels, T::KeyAudit, "Ctrl+Shift+A"),
    s(Group::Panels, T::KeyDatabase, "Ctrl+Shift+D"),
    s(Group::Panels, T::KeyConnections, "Ctrl+Shift+O"),
    s(Group::Panels, T::KeyMcp, "Ctrl+Shift+M"),
    s(Group::Panels, T::Settings, "Ctrl+,"),
    s(Group::Terminal, T::WelcomeDock, "Ctrl+`"),
    s(Group::Terminal, T::WelcomeSearch, "Ctrl+Shift+F"),
    s(Group::Terminal, T::KeyTermCopy, "Ctrl+Shift+C"),
    s(Group::Terminal, T::KeyTermPaste, "Ctrl+Shift+V"),
    s(Group::Terminal, T::KeyPasteImage, "Alt+V"),
    s(Group::Terminal, T::KeyFontBigger, "Ctrl+="),
    s(Group::Terminal, T::KeyFontSmaller, "Ctrl+-"),
    s(Group::Terminal, T::KeyFontReset, "Ctrl+0"),
    s(Group::Terminal, T::KeyReconnect, "Ctrl+Shift+R"),
    s(Group::Prompt, T::KeyPromptEditor, "Ctrl+Shift+G"),
    s(Group::Prompt, T::KeyPromptSend, "Ctrl+Enter"),
    s(Group::Prompt, T::KeyPromptQueue, "Alt+Enter"),
];

/// Los atajos que coinciden con la búsqueda (en lo que hacen o en las teclas), agrupados en el
/// orden de [`Group::ALL`]; los grupos sin ninguno no aparecen.
pub fn filtered(query: &str, lang: Lang) -> Vec<(Group, Vec<Shortcut>)> {
    Group::ALL
        .into_iter()
        .filter_map(|g| {
            let items: Vec<Shortcut> = ALL
                .iter()
                .copied()
                .filter(|s| s.group == g)
                .filter(|s| {
                    let text = format!("{} {} {}", tr(lang, s.what), s.keys.label(lang), tr(lang, g.title()));
                    crate::command_palette::matches(query, &text)
                })
                .collect();
            (!items.is_empty()).then_some((g, items))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ALL, Group, filtered};
    use crate::i18n::Lang;

    #[test]
    fn sin_busqueda_estan_todos_agrupados() {
        let groups = filtered("", Lang::Es);
        assert_eq!(groups.len(), Group::ALL.len());
        let n: usize = groups.iter().map(|(_, v)| v.len()).sum();
        assert_eq!(n, ALL.len());
    }

    #[test]
    fn busca_por_lo_que_hace_y_por_las_teclas() {
        let por_texto = filtered("reabrir", Lang::Es);
        assert_eq!(por_texto.len(), 1);
        assert_eq!(por_texto[0].1[0].keys.label(Lang::Es), "Ctrl+Shift+Z");
        let por_teclas = filtered("ctrl+shift+g", Lang::En);
        assert!(por_teclas.iter().any(|(g, _)| *g == Group::Prompt));
        assert!(filtered("zzzz nada", Lang::Es).is_empty());
    }

    #[test]
    fn el_editor_de_prompt_va_con_ctrl_shift_g_y_no_se_repiten_teclas() {
        let editor = ALL.iter().find(|s| s.what == crate::i18n::T::KeyPromptEditor);
        assert_eq!(editor.map(|s| s.keys.label(Lang::Es)), Some("Ctrl+Shift+G"));
        let mut keys: Vec<&str> = ALL.iter().map(|s| s.keys.label(Lang::En)).collect();
        keys.sort_unstable();
        let before = keys.len();
        keys.dedup();
        assert_eq!(before, keys.len(), "dos atajos con las mismas teclas");
    }
}
