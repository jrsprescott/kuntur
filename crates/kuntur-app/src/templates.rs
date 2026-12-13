//! Plantillas de sesión (Fase 2, mejora 13): nombre + carpeta + shell + agente (con argumentos) +
//! comandos de arranque + "en worktree nuevo" + perfil MCP. Se guardan en `config.toml`
//! (`[[plantillas]]`) y se usan desde "+", la paleta ("Plantilla: <nombre>") y la bienvenida.
//!
//! Aquí solo la lógica pura (limpiar, nombrar, armar los pasos de arranque y sus demoras); el
//! `Workspace` abre la sesión y escribe los pasos (ver `workspace/templates_view.rs`).

use std::time::Duration;

use kuntur_config::SessionTemplate;

/// Plantillas que se guardan como mucho.
pub const MAX_TEMPLATES: usize = 30;
/// Comandos de arranque por plantilla.
pub const MAX_COMMANDS: usize = 12;
/// Largo máximo del nombre (como el de una sesión).
pub const MAX_NAME: usize = crate::command_palette::MAX_NAME;
/// Plantillas que se muestran en la bienvenida (las demás, en "+" y la paleta).
pub const WELCOME_MAX: usize = 5;

/// Espera antes del primer paso: que el shell de la sesión nueva arranque.
const FIRST_DELAY: Duration = Duration::from_millis(1_500);
/// Separación entre pasos (el shell guarda lo escrito mientras corre el anterior).
const STEP_DELAY: Duration = Duration::from_millis(400);

/// Un paso del arranque, en orden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Escribir el comando y Enter.
    Run(String),
    /// Abrir el agente del catálogo con estos argumentos extra (la línea la arma el `Workspace`, con
    /// el MCP y el perfil de la sesión).
    Agent { id: String, args: Vec<String> },
}

/// Pasos de arranque: los comandos (sin vacíos) y, al final, el agente si hay uno.
pub fn steps(t: &SessionTemplate) -> Vec<Step> {
    let mut out: Vec<Step> = t
        .commands
        .iter()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .map(|c| Step::Run(c.to_string()))
        .collect();
    if let Some(id) = non_empty(t.agent.as_deref()) {
        out.push(Step::Agent {
            id: id.to_string(),
            args: t.agent_args.clone(),
        });
    }
    out
}

/// Cuándo se escribe cada paso, contando desde que se abre la sesión.
pub fn schedule(steps: Vec<Step>) -> Vec<(Duration, Step)> {
    steps
        .into_iter()
        .enumerate()
        .map(|(i, step)| (FIRST_DELAY + STEP_DELAY * u32::try_from(i).unwrap_or(u32::MAX), step))
        .collect()
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|t| !t.is_empty())
}

/// La plantilla lista para guardar: nombre recortado (o "Plantilla"), sin campos vacíos, y comandos y
/// argumentos sin espacios sobrantes (como mucho [`MAX_COMMANDS`]).
pub fn clean(t: &SessionTemplate) -> SessionTemplate {
    let name: String = t.name.trim().chars().take(MAX_NAME).collect();
    let opt = |v: &Option<String>| non_empty(v.as_deref()).map(str::to_string);
    SessionTemplate {
        name: if name.is_empty() { "Plantilla".into() } else { name },
        dir: opt(&t.dir),
        shell: opt(&t.shell),
        agent: opt(&t.agent),
        agent_args: t
            .agent_args
            .iter()
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty())
            .collect(),
        commands: t
            .commands
            .iter()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .take(MAX_COMMANDS)
            .collect(),
        worktree: t.worktree,
        profile: opt(&t.profile),
        sandbox: t.sandbox,
    }
}

/// `base` si ningún nombre existente es igual (sin distinguir mayúsculas); si no, "base 2", "base 3"…
pub fn unique_name(base: &str, existing: &[&str]) -> String {
    let base = base.trim();
    let taken = |n: &str| existing.iter().any(|e| e.trim().eq_ignore_ascii_case(n));
    if !taken(base) {
        return base.to_string();
    }
    (2..=existing.len() + 2)
        .map(|n| format!("{base} {n}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| base.to_string())
}

/// Plantilla con lo de una sesión abierta ("Guardar como plantilla").
pub fn from_session(
    name: &str,
    existing: &[&str],
    dir: Option<String>,
    shell: Option<String>,
    agent: Option<String>,
    profile: Option<String>,
    worktree: bool,
) -> SessionTemplate {
    let t = clean(&SessionTemplate {
        name: name.to_string(),
        dir,
        shell,
        agent,
        agent_args: Vec::new(),
        commands: Vec::new(),
        worktree,
        profile,
        sandbox: false,
    });
    SessionTemplate {
        name: unique_name(&t.name, existing),
        ..t
    }
}

/// Nombre para el worktree de la plantilla (carpeta hermana y rama `kuntur/<nombre>-N`): el id del
/// agente o, si no hay, el nombre de la plantilla en minúsculas ASCII con guiones.
pub fn worktree_slug(t: &SessionTemplate) -> String {
    let source = non_empty(t.agent.as_deref()).unwrap_or(&t.name);
    let mut slug = String::new();
    for c in source.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-').chars().take(24).collect::<String>();
    if slug.is_empty() { "plantilla".into() } else { slug }
}

/// Argumentos escritos en un campo ("--model opus \"dos palabras\""): separados por espacios,
/// respetando las comillas dobles.
pub fn parse_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut current));
                    any = false;
                }
            }
            c => {
                current.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(current);
    }
    out
}

/// Los argumentos en una línea, con comillas donde hay espacios (lo contrario de [`parse_args`]).
pub fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.is_empty() || a.chars().any(char::is_whitespace) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plantilla() -> SessionTemplate {
        SessionTemplate {
            name: "  API con Claude  ".into(),
            dir: Some(r"C:\proy\api".into()),
            shell: Some("  ".into()),
            agent: Some("claude".into()),
            agent_args: vec!["--model".into(), " opus ".into(), String::new()],
            commands: vec!["git pull".into(), "   ".into(), " npm install ".into()],
            worktree: true,
            profile: Some(String::new()),
            sandbox: true,
        }
    }

    #[test]
    fn pasos_comandos_y_despues_el_agente() {
        let t = clean(&plantilla());
        assert_eq!(
            steps(&t),
            vec![
                Step::Run("git pull".into()),
                Step::Run("npm install".into()),
                Step::Agent {
                    id: "claude".into(),
                    args: vec!["--model".into(), "opus".into()],
                },
            ]
        );
    }

    #[test]
    fn sin_agente_ni_comandos_no_hay_pasos() {
        let t = SessionTemplate {
            name: "Vacía".into(),
            agent: Some("  ".into()),
            commands: vec![" ".into()],
            ..SessionTemplate::default()
        };
        assert!(steps(&t).is_empty());
    }

    #[test]
    fn los_pasos_se_escriben_espaciados_despues_de_arrancar_el_shell() {
        let plan = schedule(vec![
            Step::Run("a".into()),
            Step::Run("b".into()),
            Step::Run("c".into()),
        ]);
        let delays: Vec<u128> = plan.iter().map(|(d, _)| d.as_millis()).collect();
        assert_eq!(delays, vec![1_500, 1_900, 2_300]);
        assert_eq!(plan[2].1, Step::Run("c".into()));
    }

    #[test]
    fn limpiar_quita_vacios_y_espacios() {
        let t = clean(&plantilla());
        assert_eq!(t.name, "API con Claude");
        assert_eq!(t.shell, None);
        assert_eq!(t.profile, None);
        assert_eq!(t.commands, vec!["git pull", "npm install"]);
        assert!(t.sandbox, "limpiar conserva el modo aislado");
        assert!(t.worktree);
        let sin_nombre = clean(&SessionTemplate::default());
        assert_eq!(sin_nombre.name, "Plantilla");
        let muchos = SessionTemplate {
            commands: (0..40).map(|i| format!("echo {i}")).collect(),
            ..SessionTemplate::default()
        };
        assert_eq!(clean(&muchos).commands.len(), MAX_COMMANDS);
    }

    #[test]
    fn nombres_sin_repetir() {
        assert_eq!(unique_name("web", &[]), "web");
        assert_eq!(unique_name("web", &["Web"]), "web 2");
        assert_eq!(unique_name("web", &["web", "web 2"]), "web 3");
    }

    #[test]
    fn guardar_la_sesion_como_plantilla() {
        let t = from_session(
            "api",
            &["api"],
            Some(r"C:\proy\api".into()),
            None,
            Some("codex".into()),
            Some("web".into()),
            false,
        );
        assert_eq!(t.name, "api 2");
        assert_eq!(t.dir.as_deref(), Some(r"C:\proy\api"));
        assert_eq!(t.agent.as_deref(), Some("codex"));
        assert_eq!(t.profile.as_deref(), Some("web"));
        assert!(t.commands.is_empty());
    }

    #[test]
    fn nombre_del_worktree() {
        let mut t = clean(&plantilla());
        assert_eq!(worktree_slug(&t), "claude");
        t.agent = None;
        assert_eq!(worktree_slug(&t), "api-con-claude");
        t.name = "¡¡¡".into();
        assert_eq!(worktree_slug(&t), "plantilla");
        t.agent = Some("extra:Mi Agente".into());
        assert_eq!(worktree_slug(&t), "extra-mi-agente");
    }

    #[test]
    fn argumentos_con_comillas_ida_y_vuelta() {
        let args = parse_args(r#"--model opus  --name "dos palabras" """#);
        assert_eq!(args, vec!["--model", "opus", "--name", "dos palabras", ""]);
        assert_eq!(join_args(&args), r#"--model opus --name "dos palabras" """#);
        assert!(parse_args("   ").is_empty());
    }
}
