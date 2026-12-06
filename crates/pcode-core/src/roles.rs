//! Contexto inicial de un subagente según su rol: cada rol recibe solo las secciones que le corresponden.

use pcode_models::Message;
use pcode_policy::Capabilities;
use pcode_tools::Effect;

/// Texto de sistema del explorador de código.
const SISTEMA_EXPLORER: &str = "Eres un explorador de código de solo lectura. Responde a la pregunta con rutas y líneas concretas; no propongas cambios ni edites nada.";

/// Texto de sistema del implementador.
const SISTEMA_IMPLEMENTER: &str = "Eres el implementador de una tarea. Haz solo lo que pide la tarea, respeta las notas de los archivos y comprueba el resultado antes de terminar.";

/// Texto de sistema del revisor.
const SISTEMA_REVIEWER: &str = "Eres un revisor independiente. Juzga el diff solo con la tarea y la rúbrica: no conoces la conversación de quien lo escribió. Responde a cada punto de la rúbrica y da un veredicto.";

/// Texto de sistema del crítico.
const SISTEMA_CRITIC: &str = "Eres un crítico de planes. Di qué restricción incumple el plan o qué caso deja sin cubrir; no reescribas el plan entero.";

/// Rol de un subagente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentRole {
    /// Explora el código y responde preguntas sin cambiarlo.
    Explorer,
    /// Implementa una tarea concreta.
    Implementer,
    /// Juzga un diff con la tarea y una rúbrica, sin conocer la conversación.
    Reviewer,
    /// Señala restricciones incumplidas o casos sin cubrir en un plan.
    Critic,
}

/// Lo que puede entrar en el contexto inicial de un subagente (cada rol usa solo lo suyo).
#[derive(Debug, Clone, Default)]
pub struct RoleInputs {
    /// Descripción de la tarea (la usan todos los roles).
    pub task: String,
    /// Pregunta concreta a responder (rol explorador).
    pub question: Option<String>,
    /// Relevo del trabajo anterior (rol implementador).
    pub handoff: Option<String>,
    /// Mapa del repositorio (rol explorador).
    pub repo_map: Option<String>,
    /// Notas de los archivos relevantes (rol implementador).
    pub facets: Option<String>,
    /// Índice de skills disponibles (rol implementador).
    pub skills_index: Option<String>,
    /// Diff a juzgar (rol revisor).
    pub diff: Option<String>,
    /// Puntos de la rúbrica de revisión (rol revisor).
    pub rubric: Vec<String>,
    /// Plan propuesto a criticar (rol crítico).
    pub plan: Option<String>,
    /// Restricciones que el plan debe cumplir (rol crítico).
    pub constraints: Vec<String>,
}

/// Mensajes iniciales (sistema y usuario) de un subagente con ese rol.
pub fn build_context(role: AgentRole, i: &RoleInputs) -> Vec<Message> {
    let sistema = match role {
        AgentRole::Explorer => SISTEMA_EXPLORER,
        AgentRole::Implementer => SISTEMA_IMPLEMENTER,
        AgentRole::Reviewer => SISTEMA_REVIEWER,
        AgentRole::Critic => SISTEMA_CRITIC,
    };
    let rubrica = lista(&i.rubric);
    let restricciones = lista(&i.constraints);
    let partes: Vec<Option<String>> = match role {
        AgentRole::Explorer => vec![
            seccion("Tarea", Some(i.task.as_str())),
            seccion("Mapa del repositorio", i.repo_map.as_deref()),
            seccion("Pregunta", i.question.as_deref()),
        ],
        AgentRole::Implementer => vec![
            seccion("Tarea", Some(i.task.as_str())),
            seccion("Relevo", i.handoff.as_deref()),
            seccion("Notas de los archivos", i.facets.as_deref()),
            seccion("Skills", i.skills_index.as_deref()),
        ],
        AgentRole::Reviewer => vec![
            seccion("Tarea", Some(i.task.as_str())),
            seccion("Diff", i.diff.as_deref()),
            seccion("Rúbrica", Some(rubrica.as_str())),
        ],
        AgentRole::Critic => vec![
            seccion("Tarea", Some(i.task.as_str())),
            seccion("Plan propuesto", i.plan.as_deref()),
            seccion("Restricciones", Some(restricciones.as_str())),
        ],
    };
    let usuario: Vec<String> = partes.into_iter().flatten().collect();
    vec![Message::system(sistema), Message::user(usuario.join("\n"))]
}

/// Capa de política del rol: los roles que solo leen no pueden escribir, ejecutar ni usar la red.
pub fn role_capabilities(role: AgentRole) -> Capabilities {
    match role {
        AgentRole::Implementer => Capabilities::default(),
        AgentRole::Explorer | AgentRole::Reviewer | AgentRole::Critic => Capabilities {
            deny_effects: vec![
                Effect::Write,
                Effect::Exec,
                Effect::Network,
                Effect::Irreversible,
            ],
            ..Default::default()
        },
    }
}

/// Construye una sección `# título\ncontenido\n`; se omite si el contenido está vacío tras recortar.
fn seccion(titulo: &str, contenido: Option<&str>) -> Option<String> {
    let texto = contenido?.trim();
    if texto.is_empty() {
        return None;
    }
    Some(format!("# {titulo}\n{texto}\n"))
}

/// Convierte una lista en líneas `- elemento`, descartando los elementos vacíos; cadena vacía si no hay ninguno.
fn lista(elementos: &[String]) -> String {
    elementos
        .iter()
        .map(|e| e.trim())
        .filter(|e| !e.is_empty())
        .map(|e| format!("- {e}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_models::Role;
    use pcode_policy::Policy;

    fn entrada_base() -> RoleInputs {
        RoleInputs {
            task: "Arregla el parser".into(),
            handoff: Some("secreto del implementador".into()),
            diff: Some("+ fn a() {}".into()),
            rubric: vec!["compila".into(), "tiene tests".into()],
            ..Default::default()
        }
    }

    #[test]
    fn revisor_no_ve_historial() {
        let i = entrada_base();
        let msgs = build_context(AgentRole::Reviewer, &i);
        assert_eq!(
            msgs[1].content,
            "# Tarea\nArregla el parser\n\n# Diff\n+ fn a() {}\n\n# Rúbrica\n- compila\n- tiene tests\n"
        );
        assert!(!msgs[1].content.contains("secreto del implementador"));
    }

    #[test]
    fn implementador_incluye_relevo() {
        let i = entrada_base();
        let msgs = build_context(AgentRole::Implementer, &i);
        assert_eq!(
            msgs[1].content,
            "# Tarea\nArregla el parser\n\n# Relevo\nsecreto del implementador\n"
        );
    }

    #[test]
    fn explorador_con_mapa_y_pregunta() {
        let i = RoleInputs {
            task: "Busca el parser".into(),
            repo_map: Some("crates/a\ncrates/b".into()),
            question: Some("¿Dónde se parsea?".into()),
            ..Default::default()
        };
        let msgs = build_context(AgentRole::Explorer, &i);
        let pos_tarea = msgs[1].content.find("# Tarea\n").expect("sección Tarea");
        let pos_mapa = msgs[1]
            .content
            .find("# Mapa del repositorio\n")
            .expect("sección Mapa del repositorio");
        let pos_pregunta = msgs[1]
            .content
            .find("# Pregunta\n")
            .expect("sección Pregunta");
        assert!(pos_tarea < pos_mapa && pos_mapa < pos_pregunta);
    }

    #[test]
    fn critico_lista_restricciones() {
        let i = RoleInputs {
            task: "Revisa el plan".into(),
            constraints: vec!["a".into(), "b".into()],
            ..Default::default()
        };
        let msgs = build_context(AgentRole::Critic, &i);
        assert!(msgs[1].content.ends_with("# Restricciones\n- a\n- b\n"));
    }

    #[test]
    fn siempre_sistema_y_usuario() {
        let i = entrada_base();
        let roles = [
            AgentRole::Explorer,
            AgentRole::Implementer,
            AgentRole::Reviewer,
            AgentRole::Critic,
        ];
        let mut sistemas = Vec::new();
        for role in roles {
            let msgs = build_context(role, &i);
            assert_eq!(msgs.len(), 2);
            assert_eq!(msgs[0].role, Role::System);
            assert_eq!(msgs[1].role, Role::User);
            sistemas.push(msgs[0].content.clone());
        }
        for (n, s) in sistemas.iter().enumerate() {
            for otro in &sistemas[n + 1..] {
                assert_ne!(s, otro);
            }
        }
    }

    #[test]
    fn explorador_sin_tools_de_escritura() {
        let policy = Policy::new(Capabilities::default());
        let explorador = policy.child(role_capabilities(AgentRole::Explorer));
        assert!(!explorador.tool_visible("escribir", &[Effect::Write]));
        let implementador = policy.child(role_capabilities(AgentRole::Implementer));
        assert!(implementador.tool_visible("escribir", &[Effect::Write]));
    }
}
