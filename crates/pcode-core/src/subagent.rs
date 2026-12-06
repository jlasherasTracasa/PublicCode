//! Subagentes: la tool `delegar` lanza un agente propio con capacidades atenuadas.
use crate::agent::{Agent, AgentConfig, Budget, Outcome};
use pcode_models::{Provider, ToolSpec};
use pcode_policy::Policy;
use pcode_tools::{Effect, Tool, ToolContext, ToolOutput, ToolRegistry};
use std::sync::Arc;

/// Lo que necesita saber `delegar` de un agente propio.
#[derive(Debug, Clone, PartialEq)]
pub struct SubagentSpec {
    /// Nombre con el que se le encarga una tarea.
    pub name: String,
    /// Para qué sirve (se muestra al modelo padre).
    pub description: String,
    /// Modelo propio; si no hay, el modelo por defecto.
    pub model: Option<String>,
    /// Tools que puede usar; vacía = todas menos `delegar`.
    pub tools: Vec<String>,
    /// Si solo puede leer (modo plan).
    pub read_only: bool,
    /// Prompt de sistema del agente.
    pub prompt: String,
}

/// Tool `delegar`.
pub struct DelegateTool {
    provider: Arc<dyn Provider>,
    tools: Vec<Arc<dyn Tool>>,
    policy: Policy,
    default_model: String,
    agents: Vec<SubagentSpec>,
}

impl DelegateTool {
    /// Crea la tool a partir del registro del padre, su política y los agentes disponibles.
    pub fn new(
        provider: Arc<dyn Provider>,
        registry: &ToolRegistry,
        policy: Policy,
        default_model: String,
        agents: Vec<SubagentSpec>,
    ) -> DelegateTool {
        let tools = registry
            .specs_filtered(|_, _| true)
            .into_iter()
            .filter_map(|s| registry.get(&s.name))
            .collect();
        DelegateTool {
            provider,
            tools,
            policy,
            default_model,
            agents,
        }
    }
}

#[async_trait::async_trait]
impl Tool for DelegateTool {
    fn spec(&self) -> ToolSpec {
        let lista = self
            .agents
            .iter()
            .map(|a| format!("{}: {}", a.name, a.description))
            .collect::<Vec<_>>()
            .join("; ");
        ToolSpec {
            name: "delegar".into(),
            description: format!(
                "Encarga una tarea a un agente especializado y devuelve su informe. Agentes: {lista}"
            ),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "agente": {"type": "string"},
                    "tarea": {"type": "string"}
                },
                "required": ["agente", "tarea"]
            }),
        }
    }

    fn effects(&self) -> &'static [Effect] {
        &[Effect::Write]
    }

    async fn call(&self, args: serde_json::Value, ctx: &ToolContext) -> ToolOutput {
        let nombre = args.get("agente").and_then(|v| v.as_str()).unwrap_or("");
        let tarea = args.get("tarea").and_then(|v| v.as_str()).unwrap_or("");
        let Some(spec) = self.agents.iter().find(|a| a.name == nombre) else {
            let hay = self
                .agents
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return ToolOutput::error(format!("agente desconocido: {nombre}; hay: {hay}"));
        };

        // Solo las tools de la lista (todas si está vacía); nunca `delegar`, para evitar recursión.
        let mut registro = ToolRegistry::new();
        for t in &self.tools {
            let name = t.spec().name;
            if name == "delegar" {
                continue;
            }
            if spec.tools.is_empty() || spec.tools.contains(&name) {
                let _ = registro.register(t.clone());
            }
        }

        let cfg = AgentConfig {
            agent_id: format!("sub:{}", spec.name),
            model: spec
                .model
                .clone()
                .unwrap_or_else(|| self.default_model.clone()),
            system_prompt: spec.prompt.clone(),
            budget: Budget {
                max_steps: 20,
                ..Default::default()
            },
            stop_hook: None,
        };
        // Sin aprobador: lo que pida aprobación se deniega.
        let mut agente = Agent::new(
            self.provider.clone(),
            registro,
            self.policy.clone(),
            None,
            cfg,
            ctx.clone(),
        );
        agente.set_read_only(spec.read_only);

        let report = agente.run(tarea).await;
        match report.outcome {
            Outcome::Done { final_message } => {
                ToolOutput::ok(format!("Informe de {}:\n{}", spec.name, final_message))
            }
            otro => ToolOutput::error(format!("{} no terminó: {:?}", spec.name, otro)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_models::{
        ChatRequest, ChatResponse, Message, MockProvider, StopReason, ToolCall, Usage,
    };
    use pcode_policy::Capabilities;
    use serde_json::json;

    fn text(t: &str) -> ChatResponse {
        ChatResponse {
            message: Message::assistant(t),
            usage: Usage::default(),
            stop_reason: StopReason::EndTurn,
        }
    }

    fn tool(name: &str, args: serde_json::Value) -> ChatResponse {
        let mut m = Message::assistant("");
        m.tool_calls = vec![ToolCall {
            id: format!("c-{name}"),
            name: name.into(),
            arguments: args,
        }];
        ChatResponse {
            message: m,
            usage: Usage::default(),
            stop_reason: StopReason::ToolUse,
        }
    }

    fn spec(nombre: &str, tools: Vec<&str>, read_only: bool) -> SubagentSpec {
        SubagentSpec {
            name: nombre.into(),
            description: "pruebas".into(),
            model: None,
            tools: tools.into_iter().map(String::from).collect(),
            read_only,
            prompt: "eres un subagente de pruebas".into(),
        }
    }

    /// Crea la tool `delegar` sobre el registro nativo y devuelve también el proveedor simulado.
    fn delegar(
        script: Vec<ChatResponse>,
        caps: Capabilities,
        agentes: Vec<SubagentSpec>,
    ) -> (DelegateTool, Arc<MockProvider>) {
        let p = Arc::new(MockProvider::new(script));
        let tool = DelegateTool::new(
            p.clone(),
            &pcode_tools::native_registry(),
            Policy::new(caps),
            "m".into(),
            agentes,
        );
        (tool, p)
    }

    fn contexto(d: &tempfile::TempDir) -> ToolContext {
        ToolContext {
            root: d.path().to_path_buf(),
            timeout: std::time::Duration::from_secs(10),
        }
    }

    fn anunciadas(req: &ChatRequest) -> Vec<String> {
        req.tools.iter().map(|t| t.name.clone()).collect()
    }

    #[tokio::test]
    async fn subagent_informe_vuelve_al_padre() {
        let d = tempfile::tempdir().unwrap();
        let (t, _p) = delegar(
            vec![text("listo")],
            Capabilities::default(),
            vec![spec("revisor", vec![], false)],
        );
        let r = t
            .call(json!({"agente": "revisor", "tarea": "mira"}), &contexto(&d))
            .await;
        assert!(!r.is_error);
        assert!(r.content.contains("listo"));
    }

    #[tokio::test]
    async fn subagent_no_amplia_capacidades() {
        let d = tempfile::tempdir().unwrap();
        let caps = Capabilities {
            deny_write: vec!["**".into()],
            ..Default::default()
        };
        let (t, _p) = delegar(
            vec![
                tool("escribir", json!({"path": "x.txt", "content": "hi"})),
                text("fin"),
            ],
            caps,
            vec![spec("escritor", vec![], false)],
        );
        t.call(
            json!({"agente": "escritor", "tarea": "escribe"}),
            &contexto(&d),
        )
        .await;
        assert!(!d.path().join("x.txt").exists());
    }

    #[tokio::test]
    async fn subagent_agente_de_solo_lectura() {
        let d = tempfile::tempdir().unwrap();
        let (t, _p) = delegar(
            vec![
                tool("escribir", json!({"path": "x.txt", "content": "hi"})),
                text("fin"),
            ],
            Capabilities::default(),
            vec![spec("lector", vec![], true)],
        );
        t.call(
            json!({"agente": "lector", "tarea": "escribe"}),
            &contexto(&d),
        )
        .await;
        assert!(!d.path().join("x.txt").exists());
    }

    #[tokio::test]
    async fn subagent_solo_sus_tools() {
        let d = tempfile::tempdir().unwrap();
        let (t, p) = delegar(
            vec![text("ok")],
            Capabilities::default(),
            vec![spec("solo_leer", vec!["leer"], false)],
        );
        t.call(
            json!({"agente": "solo_leer", "tarea": "lee"}),
            &contexto(&d),
        )
        .await;
        let reqs = p.requests();
        assert_eq!(anunciadas(&reqs[0]), vec!["leer".to_string()]);
    }

    #[tokio::test]
    async fn subagent_desconocido() {
        let d = tempfile::tempdir().unwrap();
        let (t, _p) = delegar(
            vec![],
            Capabilities::default(),
            vec![spec("revisor", vec![], false)],
        );
        let r = t
            .call(json!({"agente": "x", "tarea": "algo"}), &contexto(&d))
            .await;
        assert!(r.is_error);
        assert!(r.content.contains("agente desconocido"));
    }
}
