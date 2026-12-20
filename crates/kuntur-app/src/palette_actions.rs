//! Pie de la paleta y panel de acciones (Fase 2, mejora 17), como Raycast y la Command Palette de
//! `PowerToys`: abajo, una línea fija con lo que hace Enter (y Ctrl+Enter) sobre el elemento elegido y
//! "Ctrl+K Acciones"; Ctrl+K abre la lista de acciones de ese elemento (comando reciente, sesión,
//! carpeta, plantilla o acción), cada una con su atajo, que también funciona sin abrir la lista.
//!
//! Sin GPUI: el `Workspace` las dibuja (`workspace/palette_view.rs`) y las ejecuta
//! (`workspace/palette_actions_view.rs`).

use crate::i18n::T;

/// Tipo del elemento elegido en la paleta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// Comando terminado de la sesión activa.
    Recent,
    /// Acción de Kuntur ("Nueva sesión", "Tema: Blue"…).
    Action,
    /// Sesión abierta.
    Session,
    /// Carpeta favorita o reciente.
    Folder,
    /// Plantilla de sesión.
    Template,
    /// Archivo de la carpeta de la sesión (0.6.0).
    File,
}

/// Lo que se puede hacer con un elemento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemAction {
    /// Ejecutar (comando reciente o acción).
    Run,
    /// Pegar el comando sin ejecutarlo.
    Paste,
    /// Ejecutar el comando en una pestaña nueva.
    RunInNewTab,
    /// Copiar el comando, el nombre de la acción o la ruta.
    Copy,
    /// Ir a la sesión.
    GoTo,
    /// Abrir la carpeta (ir a la sesión que ya está ahí o abrir una nueva) o la plantilla.
    Open,
    /// Abrir la carpeta en una pestaña nueva.
    OpenInNewTab,
    /// `cd` a la carpeta en la sesión activa.
    CdHere,
    /// Mostrar la carpeta en el Explorador de archivos.
    Reveal,
    /// Agregar a favoritas o quitar.
    ToggleFavorite,
    Rename,
    SaveTemplate,
    MarkUnread,
    Close,
    EditTemplate,
    DeleteTemplate,
}

/// Modificadores de un atajo (Alt no se usa: con `AltGr` se escribe).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
}

/// Teclas de un atajo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub mods: Mods,
    /// Nombre de la tecla como lo da GPUI (`enter`, `c`, `f2`).
    pub key: &'static str,
}

const fn keys(mods: Mods, key: &'static str) -> Keys {
    Keys { mods, key }
}

const PLAIN: Mods = Mods {
    ctrl: false,
    shift: false,
};
const CTRL: Mods = Mods {
    ctrl: true,
    shift: false,
};
const SHIFT: Mods = Mods {
    ctrl: false,
    shift: true,
};
const CTRL_SHIFT: Mods = Mods {
    ctrl: true,
    shift: true,
};

const ENTER: Option<Keys> = Some(keys(PLAIN, "enter"));
const CTRL_ENTER: Option<Keys> = Some(keys(CTRL, "enter"));
const SHIFT_ENTER: Option<Keys> = Some(keys(SHIFT, "enter"));
const COPY: Option<Keys> = Some(keys(CTRL_SHIFT, "c"));
const REVEAL: Option<Keys> = Some(keys(CTRL, "o"));

impl Keys {
    /// Cómo se muestra ("↵", "Ctrl+↵", "Ctrl+Shift+C", "F2").
    pub fn label(self) -> String {
        let key = if self.key == "enter" {
            "↵".to_string()
        } else {
            self.key.to_ascii_uppercase()
        };
        let mut out = String::new();
        if self.mods.ctrl {
            out.push_str("Ctrl+");
        }
        if self.mods.shift {
            out.push_str("Shift+");
        }
        out.push_str(&key);
        out
    }
}

/// Lo que hace falta saber del elemento para armar su lista.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context {
    /// La sesión tiene una carpeta local conocida.
    pub has_dir: bool,
    /// La carpeta es favorita.
    pub favorite: bool,
}

/// Acciones del elemento, en orden (la primera es la de Enter), con su atajo.
pub fn actions(kind: ItemKind, ctx: Context) -> Vec<(ItemAction, Option<Keys>)> {
    use ItemAction as A;
    match kind {
        ItemKind::Recent => vec![
            (A::Run, ENTER),
            (A::Paste, CTRL_ENTER),
            (A::RunInNewTab, SHIFT_ENTER),
            (A::Copy, COPY),
        ],
        ItemKind::Action => vec![(A::Run, ENTER), (A::Copy, COPY)],
        ItemKind::Session => {
            let mut v = vec![(A::GoTo, ENTER), (A::Rename, Some(keys(PLAIN, "f2")))];
            if ctx.has_dir {
                v.push((A::Copy, COPY));
                v.push((A::Reveal, REVEAL));
            }
            v.extend([
                (A::SaveTemplate, Some(keys(CTRL, "s"))),
                (A::MarkUnread, Some(keys(CTRL, "u"))),
                (A::Close, Some(keys(CTRL_SHIFT, "w"))),
            ]);
            v
        }
        ItemKind::Folder => vec![
            (A::Open, ENTER),
            (A::OpenInNewTab, CTRL_ENTER),
            (A::CdHere, SHIFT_ENTER),
            (A::Copy, COPY),
            (A::Reveal, REVEAL),
            (A::ToggleFavorite, Some(keys(CTRL_SHIFT, "f"))),
        ],
        ItemKind::File => vec![(A::Open, ENTER), (A::Copy, COPY), (A::Reveal, REVEAL)],
        ItemKind::Template => vec![
            (A::Open, ENTER),
            (A::EditTemplate, Some(keys(CTRL, "e"))),
            // Borrar no tiene atajo: que no pase por error.
            (A::DeleteTemplate, None),
        ],
    }
}

/// Acción del atajo pulsado sobre el elemento, si tiene una.
pub fn by_keys(kind: ItemKind, ctx: Context, key: &str, mods: Mods) -> Option<ItemAction> {
    actions(kind, ctx)
        .into_iter()
        .find(|(_, k)| k.is_some_and(|k| k.key == key && k.mods == mods))
        .map(|(a, _)| a)
}

/// Texto de la acción.
pub fn label(action: ItemAction, kind: ItemKind, ctx: Context) -> T {
    use ItemAction as A;
    match action {
        A::Run => T::PaletteRun,
        A::Paste => T::PalettePaste,
        A::RunInNewTab => T::PaletteRunInNewTab,
        A::Copy => match kind {
            ItemKind::Recent => T::BlockCopyCommand,
            ItemKind::Action => T::PaletteCopyName,
            _ => T::MenuCopyPath,
        },
        A::GoTo => T::PaletteGoTo,
        A::Open => T::MenuOpen,
        A::OpenInNewTab => T::PaletteOpenInNewTab,
        A::CdHere => T::PaletteCdHere,
        A::Reveal => T::MenuRevealWindows,
        A::ToggleFavorite => {
            if ctx.favorite {
                T::SideUnfavorite
            } else {
                T::SideFavorite
            }
        }
        A::Rename => T::TabRename,
        A::SaveTemplate => T::TemplateSave,
        A::MarkUnread => T::InboxMarkUnread,
        A::Close => T::TabClose,
        A::EditTemplate => T::TemplateEdit,
        A::DeleteTemplate => T::TemplateDelete,
    }
}

/// Pie de la paleta para el elemento: lo de Enter y, si hay, lo de Ctrl+Enter (el resto, con
/// Ctrl+K).
pub fn footer(kind: ItemKind, ctx: Context) -> Vec<(Keys, T)> {
    actions(kind, ctx)
        .into_iter()
        .filter_map(|(a, k)| {
            let k = k?;
            (k.key == "enter" && !k.mods.shift).then(|| (k, label(a, kind, ctx)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_primera_accion_es_la_de_enter() {
        for kind in [
            ItemKind::Recent,
            ItemKind::Action,
            ItemKind::Session,
            ItemKind::Folder,
            ItemKind::Template,
            ItemKind::File,
        ] {
            let list = actions(kind, Context::default());
            assert_eq!(list[0].1, ENTER, "{kind:?}");
            // Sin atajos repetidos dentro de un mismo elemento.
            let shortcuts: Vec<Keys> = list.iter().filter_map(|(_, k)| *k).collect();
            for (i, k) in shortcuts.iter().enumerate() {
                assert!(!shortcuts[i + 1..].contains(k), "{kind:?}: {k:?} repetido");
            }
        }
    }

    #[test]
    fn la_sesion_sin_carpeta_no_ofrece_copiar_ni_explorador() {
        let sin = actions(ItemKind::Session, Context::default());
        assert!(!sin.iter().any(|(a, _)| *a == ItemAction::Reveal));
        let con = actions(
            ItemKind::Session,
            Context {
                has_dir: true,
                ..Context::default()
            },
        );
        assert!(con.iter().any(|(a, _)| *a == ItemAction::Reveal));
        assert!(con.iter().any(|(a, _)| *a == ItemAction::Copy));
    }

    #[test]
    fn atajos_sin_abrir_la_lista() {
        let ctx = Context::default();
        assert_eq!(by_keys(ItemKind::Recent, ctx, "enter", CTRL), Some(ItemAction::Paste));
        assert_eq!(by_keys(ItemKind::Recent, ctx, "c", CTRL_SHIFT), Some(ItemAction::Copy));
        assert_eq!(
            by_keys(ItemKind::Folder, ctx, "enter", CTRL),
            Some(ItemAction::OpenInNewTab)
        );
        assert_eq!(
            by_keys(ItemKind::Folder, ctx, "f", CTRL_SHIFT),
            Some(ItemAction::ToggleFavorite)
        );
        assert_eq!(by_keys(ItemKind::Action, ctx, "enter", CTRL), None);
        assert_eq!(
            by_keys(ItemKind::Template, ctx, "e", CTRL),
            Some(ItemAction::EditTemplate)
        );
    }

    #[test]
    fn el_pie_dice_que_hace_enter_y_ctrl_enter() {
        let ctx = Context::default();
        let recent = footer(ItemKind::Recent, ctx);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0], (ENTER.unwrap(), T::PaletteRun));
        assert_eq!(recent[1].1, T::PalettePaste);
        assert_eq!(footer(ItemKind::Action, ctx).len(), 1);
        assert_eq!(footer(ItemKind::Folder, ctx)[1].1, T::PaletteOpenInNewTab);
    }

    #[test]
    fn favorita_cambia_el_texto() {
        let fav = Context {
            favorite: true,
            ..Context::default()
        };
        assert_eq!(
            label(ItemAction::ToggleFavorite, ItemKind::Folder, fav),
            T::SideUnfavorite
        );
        assert_eq!(
            label(ItemAction::ToggleFavorite, ItemKind::Folder, Context::default()),
            T::SideFavorite
        );
    }

    #[test]
    fn como_se_ven_los_atajos() {
        assert_eq!(ENTER.map(Keys::label).as_deref(), Some("↵"));
        assert_eq!(CTRL_ENTER.map(Keys::label).as_deref(), Some("Ctrl+↵"));
        assert_eq!(COPY.map(Keys::label).as_deref(), Some("Ctrl+Shift+C"));
        assert_eq!(keys(PLAIN, "f2").label(), "F2");
    }
}
