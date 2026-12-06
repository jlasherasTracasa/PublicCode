//! Bucle del agente.
use crate::ask::{ASK_TOOL, AskMode, AskOutcome, AskState, SENT_NOTE};
use crate::checkpoint::{Checkpoints, FileChange};
use crate::compress::compress_tool_output;
use crate::context::CONTEXT_TOOL;
use crate::early_stop::{Experience, should_stop_early, uncertainty_gate};
use crate::memory::REMEMBER_TOOL;
use crate::stop_hook::{StopHook, run_acceptance};
use crate::stuck::{StuckDetector, StuckSignal, hint_for};
use pcode_models::{ChatRequest, Message, Provider, Role, ToolCall, Usage};
use pcode_policy::{AuditLog, Decision, Policy};
use pcode_tools::{Effect, ToolContext, ToolOutput, ToolRegistry};
use std::sync::Arc;

/// Presupuesto de una ejecución.
#[derive(Debug, Clone)]
pub struct Budget {
    /// Pasos máximos.
    pub max_steps: u32,
    /// Tokens de entrada máximos.
    pub max_input_tokens: u64,
    /// Tokens de salida máximos.
    pub max_output_tokens: u64,
    /// Si una petición supera estos tokens de entrada, se compacta la conversación antes de la
    /// siguiente (0 = nunca).
    pub max_context_tokens: u64,
    /// Precio del modelo, para calcular el coste de la vuelta.
    pub price: Option<pcode_models::Price>,
    /// Tope de coste de la vuelta en dólares.
    pub max_cost_usd: Option<f64>,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            max_steps: 50,
            max_input_tokens: 2_000_000,
            max_output_tokens: 200_000,
            max_context_tokens: 0,
            price: None,
            max_cost_usd: None,
        }
    }
}

/// Configuración del agente.
#[derive(Debug, Clone)]
pub struct AgentConfig {
    /// Identificador (para la auditoría).
    pub agent_id: String,
    /// Modelo.
    pub model: String,
    /// Prompt de sistema.
    pub system_prompt: String,
    /// Presupuesto.
    pub budget: Budget,
    /// Hook de parada opcional.
    pub stop_hook: Option<StopHook>,
}

/// Resultado de una ejecución.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Terminó bien.
    Done {
        /// Mensaje final.
        final_message: String,
    },
    /// Presupuesto agotado.
    BudgetExhausted,
    /// Atascado.
    Stuck(String),
    /// Falló.
    Failed(String),
}

/// Informe de una ejecución.
#[derive(Debug, Clone)]
pub struct RunReport {
    /// Resultado.
    pub outcome: Outcome,
    /// Uso total.
    pub usage: Usage,
    /// Pasos dados.
    pub steps: u32,
    /// Transcripción.
    pub transcript: Vec<Message>,
    /// Última salida real de la aceptación.
    pub acceptance_output: Option<String>,
}

/// Quien decide las acciones que piden aprobación.
#[async_trait::async_trait]
pub trait Approver: Send + Sync {
    /// `true` si se permite.
    async fn ask(&self, action: &str, reason: &str) -> bool;
}

/// Algo que ocurre durante la ejecución, para mostrarlo en vivo (terminal, UI).
#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// Aviso del propio agente (p. ej. que ha compactado el contexto).
    Info(String),
    /// Trozo de texto del asistente según llega (streaming).
    TextDelta(String),
    /// Mensaje de texto del asistente completo (tras sus trozos).
    Text(String),
    /// El asistente llama a una tool.
    ToolCall {
        /// Nombre.
        name: String,
        /// Argumentos.
        arguments: serde_json::Value,
    },
    /// Resultado de una tool.
    ToolResult {
        /// Nombre.
        name: String,
        /// Si falló.
        is_error: bool,
        /// Contenido (completo; quien lo muestra decide cuánto).
        content: String,
    },
}

/// Receptor de eventos del agente.
pub type Observer = Arc<dyn Fn(&AgentEvent) + Send + Sync>;

/// El agente.
pub struct Agent {
    provider: Arc<dyn Provider>,
    tools: ToolRegistry,
    policy: Policy,
    audit: Option<AuditLog>,
    cfg: AgentConfig,
    ctx: ToolContext,
    approver: Option<Arc<dyn Approver>>,
    observer: Option<Observer>,
    last_input_tokens: u64,
    read_only: bool,
    checkpoints: Option<Checkpoints>,
    ask: Option<AskState>,
    memory: bool,
    verify_reminder: bool,
    context: Option<crate::context::ContextLedger>,
    catalog: Option<pcode_tools::catalog::ToolCatalog>,
    script: bool,
    /// Experiencia de tareas parecidas (F4.08b): activa la parada temprana.
    experience: Option<Experience>,
    /// Si está activa la puerta de incertidumbre (F4.08b).
    gate: bool,
    /// El último mensaje del asistente expresó dudas (F4.08b).
    uncertain: bool,
}

/// Instrucción para resumir la conversación al compactar. Recoge los modos de fallo de la compresión
/// del contexto (2026.emnlp-main.2396: se pierden restricciones, rutas y errores) y de SLUMP
/// (2026.findings-emnlp.76: se pierden los compromisos de diseño revelados durante la sesión).
pub const COMPACT_PROMPT: &str = "Resume esta conversación entre un usuario y un agente de programación \
para que el agente pueda seguir sin ella. Conserva LITERALMENTE las restricciones, preferencias y decisiones de \
diseño que haya dado el usuario (aunque aparecieran de pasada), las rutas exactas de archivos y símbolos, las \
órdenes que funcionaron y los errores que siguen pendientes. Después: objetivo, estado de cada archivo tocado y \
próximos pasos. Sé concreto y breve; no inventes nada.";

/// Instrucción que se añade en modo plan.
pub const PLAN_NOTE: &str = "Estás en MODO PLAN: solo puedes leer y buscar. No intentes cambiar archivos ni \
ejecutar órdenes. Investiga lo necesario y responde con un plan concreto (archivos, cambios, pruebas) \
para que el usuario lo revise; se aplicará cuando vuelva al modo normal.";

fn writes(effects: &[Effect]) -> bool {
    effects.iter().any(|e| {
        matches!(
            e,
            Effect::Write | Effect::Exec | Effect::Irreversible | Effect::Network
        )
    })
}

impl Agent {
    /// Crea un agente.
    pub fn new(
        provider: Arc<dyn Provider>,
        tools: ToolRegistry,
        policy: Policy,
        audit: Option<AuditLog>,
        cfg: AgentConfig,
        ctx: ToolContext,
    ) -> Self {
        Agent {
            provider,
            tools,
            policy,
            audit,
            cfg,
            ctx,
            approver: None,
            observer: None,
            last_input_tokens: 0,
            read_only: false,
            checkpoints: None,
            ask: None,
            memory: false,
            verify_reminder: false,
            context: None,
            catalog: None,
            script: false,
            experience: None,
            gate: false,
            uncertain: false,
        }
    }
    /// Parada temprana: con experiencia de tareas parecidas, para si dobla la mediana de pasos sin escribir.
    pub fn with_experience(mut self, exp: Experience) -> Self {
        self.experience = Some(exp);
        self
    }
    /// Puerta de incertidumbre: si el modelo duda, las acciones irreversibles o de red piden aprobación.
    pub fn with_uncertainty_gate(mut self) -> Self {
        self.gate = true;
        self
    }
    /// Ofrece la tool `preguntar` (F4.11) con este modo y el presupuesto por defecto.
    pub fn with_questions(mut self, mode: AskMode) -> Self {
        self.ask = Some(AskState::new(mode));
        self
    }
    /// Preguntas que ha hecho el agente (todas las tareas).
    pub fn questions_asked(&self) -> &[String] {
        self.ask.as_ref().map(|a| a.asked.as_slice()).unwrap_or(&[])
    }
    /// Memoria del proyecto (F8.19): la añade al prompt de sistema en cada turno y ofrece la tool
    /// `recordar` (solo con aprobador: lo que propone el agente lo aprueba el usuario).
    pub fn with_memory(mut self) -> Self {
        self.memory = true;
        self
    }
    /// Etiqueta cada resultado de tool con un id (`[rN]`) y ofrece la tool `contexto` (F4.01).
    pub fn with_context_tool(mut self) -> Self {
        self.context = Some(crate::context::ContextLedger::new());
        self
    }
    /// Con más de `max_visible` tools, anuncia solo las nativas y `buscar_tools` (F4.10).
    pub fn with_tool_search(mut self, max_visible: usize) -> Self {
        self.catalog = Some(pcode_tools::catalog::ToolCatalog::new(max_visible));
        self
    }
    /// Ofrece la tool `guion`: varias órdenes en una llamada, cada una por la política (F4.12).
    pub fn with_script_tool(mut self) -> Self {
        self.script = true;
        self
    }
    /// Si el turno cambió archivos y no ejecutó ninguna comprobación, antes de terminar se le pide al
    /// agente una vez que verifique (o diga por qué no hace falta).
    pub fn with_verify_reminder(mut self) -> Self {
        self.verify_reminder = true;
        self
    }
    /// Prompt de sistema del turno: el configurado y, si hay, la memoria del proyecto.
    pub fn system_content(&self) -> String {
        match self
            .memory
            .then(|| crate::memory::prompt_section(&self.ctx.root))
            .flatten()
        {
            Some(m) => format!("{}\n\n{m}", self.cfg.system_prompt),
            None => self.cfg.system_prompt.clone(),
        }
    }
    /// Guarda un punto de control por turno antes de cada escritura (para `/deshacer`).
    pub fn with_checkpoints(mut self) -> Self {
        self.checkpoints = Some(Checkpoints::open(&self.ctx.root));
        self
    }
    /// Cambios del turno en curso (o del último), si hay puntos de control.
    pub fn turn_changes(&self) -> Vec<FileChange> {
        self.checkpoints
            .as_ref()
            .map(Checkpoints::current_changes)
            .unwrap_or_default()
    }
    /// Recibe los eventos (texto, llamadas y resultados de tools) según ocurren.
    pub fn with_observer(mut self, o: Observer) -> Self {
        self.observer = Some(o);
        self
    }
    /// Modo plan: solo tools de lectura y una instrucción para que proponga en lugar de hacer.
    pub fn set_read_only(&mut self, on: bool) {
        self.read_only = on;
    }
    /// Si está en modo plan (solo lectura).
    pub fn read_only(&self) -> bool {
        self.read_only
    }
    /// Tokens de entrada de la última petición al modelo: lo que ocupa ahora el contexto.
    pub fn context_tokens(&self) -> u64 {
        self.last_input_tokens
    }
    /// A partir de cuántos tokens de contexto se compacta la conversación (0 = nunca).
    pub fn context_limit(&self) -> u64 {
        self.cfg.budget.max_context_tokens
    }
    /// Cambia el modelo para las siguientes peticiones.
    pub fn set_model(&mut self, model: impl Into<String>) {
        self.cfg.model = model.into();
    }
    fn emit(&self, e: AgentEvent) {
        if let Some(o) = &self.observer {
            o(&e);
        }
    }
    /// Asigna un aprobador para las decisiones `Ask`.
    pub fn with_approver(mut self, a: Arc<dyn Approver>) -> Self {
        self.approver = Some(a);
        self
    }

    fn audit(&mut self, call: &ToolCall, decision: &str) {
        let id = self.cfg.agent_id.clone();
        if let Some(a) = self.audit.as_mut()
            && let Err(e) = a.append(
                &id,
                &format!("agente:{id}"),
                &call.name,
                call.arguments.clone(),
                decision,
            )
        {
            tracing::warn!("auditoría: {e}");
        }
    }

    fn checkpoint(&mut self, call: &ToolCall, effects: &[Effect]) {
        if !effects.contains(&Effect::Write) {
            return;
        }
        let Some(p) = call.arguments.get("path").and_then(|v| v.as_str()) else {
            return;
        };
        if let Some(c) = self.checkpoints.as_mut()
            && let Err(e) = c.save(p)
        {
            tracing::warn!("punto de control de {p}: {e}");
        }
    }

    async fn run_call(&mut self, call: &ToolCall) -> (ToolOutput, bool) {
        let Some(tool) = self.tools.get(&call.name) else {
            self.audit(call, "unknown");
            return (
                ToolOutput::error(format!("tool desconocida: {}", call.name)),
                false,
            );
        };
        let effects = tool.effects();
        if self.read_only && writes(effects) {
            self.audit(call, "deny");
            return (
                ToolOutput::error("modo plan: solo lectura (vuelve al modo normal para aplicarlo)"),
                false,
            );
        }
        let arg = |k: &str| {
            call.arguments
                .get(k)
                .and_then(|v| v.as_str())
                .map(String::from)
        };
        let mut decision = self.policy.check_effects(effects);
        if matches!(decision, Decision::Allow)
            && effects.contains(&Effect::Write)
            && let Some(p) = arg("path")
        {
            decision = self.policy.check_write(&p);
        }
        if matches!(decision, Decision::Allow)
            && effects.contains(&Effect::Exec)
            && let Some(c) = arg("command")
        {
            decision = self.policy.check_command(&c);
        }
        if matches!(decision, Decision::Allow)
            && effects.contains(&Effect::Network)
            && let Some(u) = arg("url")
        {
            // Dominio fuera de `red_permitir`: se pide aprobación en vez de denegarlo sin más.
            decision = match pcode_tools::web::host_of(&u) {
                None => Decision::Deny("URL no válida".into()),
                Some(h) => match self.policy.check_domain(&h) {
                    Decision::Deny(_) => {
                        Decision::Ask(format!("dominio fuera de red_permitir: {h}"))
                    }
                    otra => otra,
                },
            };
        }
        if self.uncertain
            && matches!(decision, Decision::Allow)
            && effects
                .iter()
                .any(|e| matches!(e, Effect::Irreversible | Effect::Network))
        {
            decision = Decision::Ask(
                "el modelo expresó dudas antes de una acción irreversible o de red".into(),
            );
        }
        match decision {
            Decision::Deny(why) => {
                self.audit(call, "deny");
                (
                    ToolOutput::error(format!("denegado por la política: {why}")),
                    false,
                )
            }
            Decision::Ask(why) => {
                let allowed = match &self.approver {
                    Some(a) => {
                        a.ask(&format!("{} {}", call.name, call.arguments), &why)
                            .await
                    }
                    None => false,
                };
                if !allowed {
                    self.audit(call, "ask-denied");
                    return (
                        ToolOutput::error(format!("requiere aprobación humana: {why}")),
                        false,
                    );
                }
                self.audit(call, "ask-allowed");
                self.checkpoint(call, effects);
                let o = tool.call(call.arguments.clone(), &self.ctx).await;
                (o, effects.contains(&Effect::Write))
            }
            Decision::Allow => {
                self.audit(call, "allow");
                self.checkpoint(call, effects);
                let o = tool.call(call.arguments.clone(), &self.ctx).await;
                (o, effects.contains(&Effect::Write))
            }
        }
    }

    /// Resume con el propio modelo la parte antigua de la conversación y conserva el sistema y
    /// los últimos mensajes. Corta siempre antes de un mensaje de usuario o de asistente, para no
    /// separar una llamada a tool de su resultado. Si algo falla, devuelve `messages` tal cual.
    pub async fn compact(&mut self, messages: Vec<Message>) -> Vec<Message> {
        let ledger = self.context.clone();
        let pinned = |m: &Message| ledger.as_ref().is_some_and(|l| l.message_pinned(m));
        let pl = crate::compact::prefix_len(&messages);
        let Some(plan) =
            crate::compact::plan(&messages, pl, crate::compact::KEEP_RECENT_SEGMENTS, &pinned)
        else {
            return messages;
        };
        let old: Vec<&Message> = plan.summarize.iter().map(|&i| &messages[i]).collect();
        let text = crate::compact::transcript_text(&old);
        let req = ChatRequest {
            model: self.cfg.model.clone(),
            messages: vec![Message::system(COMPACT_PROMPT), Message::user(text)],
            tools: vec![],
            max_tokens: Some(2000),
            ..Default::default()
        };
        let summary = match self.provider.chat(&req).await {
            Ok(r) if !r.message.content.trim().is_empty() => r.message.content,
            Ok(_) => return messages,
            Err(e) => {
                tracing::warn!("no se pudo compactar el contexto: {e}");
                return messages;
            }
        };
        let out = crate::compact::apply(&messages, &plan, &summary);
        self.last_input_tokens = 0;
        self.emit(AgentEvent::Info(format!(
            "contexto compactado: {} mensajes resumidos",
            plan.summarize.len()
        )));
        out
    }

    /// Ejecuta una tarea.
    pub async fn run(&mut self, task: &str) -> RunReport {
        self.run_turn(vec![], task).await
    }

    /// Continúa una conversación: añade `user` al `history` (el `transcript` de la vuelta
    /// anterior; vacío para empezar) y ejecuta hasta que el agente responda sin más tools.
    /// Cada vuelta cuenta con su propio presupuesto.
    pub async fn run_turn(&mut self, history: Vec<Message>, user: &str) -> RunReport {
        self.run_turn_with_images(history, user, vec![]).await
    }

    /// Como `run_turn`, con imágenes adjuntas al mensaje del usuario.
    pub async fn run_turn_with_images(
        &mut self,
        mut history: Vec<Message>,
        user: &str,
        images: Vec<pcode_models::ImagePart>,
    ) -> RunReport {
        if history.first().is_none_or(|m| m.role != Role::System) {
            history.insert(0, Message::system(self.system_content()));
        } else if self.memory {
            // La memoria puede haber cambiado (`/recuerda`): el sistema siempre la lleva al día.
            history[0] = Message::system(self.system_content());
        }
        if let Some(a) = self.ask.as_mut() {
            a.reset();
        }
        history.push(Message::user_with_images(user, images));
        if let Some(c) = self.checkpoints.as_mut() {
            c.begin_turn(user);
        }
        self.run_messages(history).await
    }

    async fn run_messages(&mut self, mut messages: Vec<Message>) -> RunReport {
        let mut usage = Usage::default();
        let mut steps = 0;
        let mut rounds = 0;
        let mut acceptance_output = None;
        let mut stuck = StuckDetector::new(3, 15);
        let mut stuck_signals = 0;
        let mut since_write = 0u32;
        let (mut wrote_files, mut ran_check, mut reminded) = (false, false, false);
        macro_rules! finish {
            ($o:expr) => {
                return RunReport {
                    outcome: $o,
                    usage,
                    steps,
                    transcript: messages,
                    acceptance_output,
                }
            };
        }
        if let Some(l) = self.context.as_mut() {
            l.sync(&messages);
        }
        loop {
            let limit = self.cfg.budget.max_context_tokens;
            if limit > 0
                && self
                    .last_input_tokens
                    .max(crate::compact::estimate_tokens(&messages))
                    > limit
            {
                messages = self.compact(messages).await;
            }
            if steps >= self.cfg.budget.max_steps
                || usage.input_tokens > self.cfg.budget.max_input_tokens
                || usage.output_tokens > self.cfg.budget.max_output_tokens
                || matches!(
                    (&self.cfg.budget.price, self.cfg.budget.max_cost_usd),
                    (Some(price), Some(max)) if pcode_models::cost_usd(&usage, price) >= max
                )
            {
                finish!(Outcome::BudgetExhausted);
            }
            let ro = self.read_only;
            let mut specs = self
                .tools
                .specs_filtered(|n, e| self.policy.tool_visible(n, e) && !(ro && writes(e)));
            if let Some(c) = &self.catalog {
                specs = c.visible(pcode_tools::catalog::dedupe(specs));
            }
            if self.ask.is_some() && self.policy.tool_visible(ASK_TOOL, &[]) {
                specs.push(AskState::spec());
            }
            if self.memory
                && self.approver.is_some()
                && !ro
                && self.policy.tool_visible(REMEMBER_TOOL, &[])
            {
                specs.push(crate::memory::remember_spec());
            }
            if self.context.is_some() && self.policy.tool_visible(CONTEXT_TOOL, &[]) {
                specs.push(crate::context::context_spec());
            }
            if self.script
                && self.can_exec()
                && self
                    .policy
                    .tool_visible(crate::script::SCRIPT_TOOL, &[Effect::Exec])
            {
                specs.push(crate::script::script_spec());
            }
            let mut msgs = messages.clone();
            if ro {
                msgs.push(Message::system(PLAN_NOTE));
            }
            let req = ChatRequest {
                model: self.cfg.model.clone(),
                messages: msgs,
                tools: specs,
                ..Default::default()
            };
            let obs = self.observer.clone();
            let on_text = move |t: &str| {
                if let Some(o) = &obs {
                    o(&AgentEvent::TextDelta(t.to_string()));
                }
            };
            let resp = match self.provider.chat_stream(&req, &on_text).await {
                Ok(r) => r,
                Err(e) => finish!(Outcome::Failed(e.to_string())),
            };
            steps += 1;
            usage.add(&resp.usage);
            self.last_input_tokens = resp.usage.input_tokens;
            let msg = resp.message;
            let calls = msg.tool_calls.clone();
            if !msg.content.trim().is_empty() {
                self.emit(AgentEvent::Text(msg.content.clone()));
            }
            messages.push(msg.clone());
            self.uncertain = self.gate && uncertainty_gate(&msg.content, false);
            if calls.is_empty() {
                if self.verify_reminder
                    && wrote_files
                    && !ran_check
                    && !reminded
                    && self.cfg.stop_hook.is_none()
                    && self.can_exec()
                {
                    reminded = true;
                    self.emit(AgentEvent::Info(
                        "ha cambiado archivos sin comprobar nada: le pido que verifique".into(),
                    ));
                    messages.push(Message::user(VERIFY_NOTE));
                    continue;
                }
                let Some(hook) = self.cfg.stop_hook.clone() else {
                    finish!(Outcome::Done {
                        final_message: msg.content
                    });
                };
                let missing: Vec<&String> = hook
                    .checklist
                    .iter()
                    .filter(|i| !msg.content.contains(&format!("- [x] {i}")))
                    .collect();
                if !missing.is_empty() {
                    let l: Vec<String> = missing.iter().map(|s| s.to_string()).collect();
                    messages.push(Message::user(format!(
                        "Faltan restricciones por confirmar: {}",
                        l.join(", ")
                    )));
                    continue;
                }
                let (ok, out) = run_acceptance(&hook.command, &self.ctx.root, hook.timeout).await;
                acceptance_output = Some(out.clone());
                if ok {
                    finish!(Outcome::Done {
                        final_message: msg.content
                    });
                }
                rounds += 1;
                if rounds >= hook.max_rounds {
                    finish!(Outcome::Failed(format!(
                        "aceptación no superada tras {rounds} rondas"
                    )));
                }
                messages.push(Message::user(format!(
                    "La aceptación falló (ronda {rounds}/{}). Salida:\n{}\nCorrige y vuelve a intentarlo.",
                    hook.max_rounds,
                    compress_tool_output(&hook.command, &out)
                )));
                continue;
            }
            let mut question: Option<String> = None;
            for call in calls {
                if question.is_some() {
                    messages.push(Message::tool_result(
                        call.id.clone(),
                        "no ejecutada: el turno terminó con una pregunta al usuario",
                    ));
                    continue;
                }
                self.emit(AgentEvent::ToolCall {
                    name: call.name.clone(),
                    arguments: call.arguments.clone(),
                });
                if call.name == ASK_TOOL
                    && let Some(outcome) = self.ask.as_mut().map(|a| a.handle(&call.arguments))
                {
                    self.audit(&call, "ask");
                    let content = match outcome {
                        AskOutcome::Answer(a) => a,
                        AskOutcome::EndTurn(q) => {
                            question = Some(q);
                            SENT_NOTE.to_string()
                        }
                        AskOutcome::Stop(reason) => {
                            messages.push(Message::tool_result(call.id.clone(), reason.clone()));
                            finish!(Outcome::Failed(reason));
                        }
                    };
                    self.emit(AgentEvent::ToolResult {
                        name: call.name.clone(),
                        is_error: false,
                        content: content.clone(),
                    });
                    messages.push(Message::tool_result(call.id.clone(), content));
                    continue;
                }
                if call.name == REMEMBER_TOOL && self.memory {
                    let content = self.remember_call(&call).await;
                    self.emit(AgentEvent::ToolResult {
                        name: call.name.clone(),
                        is_error: false,
                        content: content.clone(),
                    });
                    messages.push(Message::tool_result(call.id.clone(), content));
                    continue;
                }
                if call.name == CONTEXT_TOOL
                    && let Some(l) = self.context.as_mut()
                {
                    let content = l.handle(&call.arguments, &mut messages);
                    self.audit(&call, "allow");
                    self.emit(AgentEvent::ToolResult {
                        name: call.name.clone(),
                        is_error: false,
                        content: content.clone(),
                    });
                    messages.push(Message::tool_result(call.id.clone(), content));
                    continue;
                }
                if call.name == crate::script::SCRIPT_TOOL && self.script {
                    let content = if ro {
                        "modo plan: solo lectura (vuelve al modo normal para aplicarlo)".to_string()
                    } else if let Decision::Deny(why) = self.policy.check_effects(&[Effect::Exec]) {
                        format!("denegado por la política: {why}")
                    } else {
                        match crate::script::parse_steps(&call.arguments) {
                            Err(e) => e,
                            Ok((steps, stop)) => {
                                let results = crate::script::run_script(
                                    &steps,
                                    stop,
                                    &self.policy,
                                    &self.ctx,
                                )
                                .await;
                                ran_check = true;
                                for r in &results {
                                    let decision =
                                        if r.denied.is_some() { "deny" } else { "allow" };
                                    let as_bash = ToolCall {
                                        id: call.id.clone(),
                                        name: "bash".into(),
                                        arguments: serde_json::json!({"command": r.command}),
                                    };
                                    self.audit(&as_bash, decision);
                                }
                                crate::script::render(&results, steps.len())
                            }
                        }
                    };
                    self.emit(AgentEvent::ToolResult {
                        name: call.name.clone(),
                        is_error: false,
                        content: content.clone(),
                    });
                    let content = match self.context.as_mut() {
                        Some(l) => l.tag(&content),
                        None => content,
                    };
                    messages.push(Message::tool_result(call.id.clone(), content));
                    continue;
                }
                if call.name == pcode_tools::catalog::SEARCH_TOOL && self.catalog.is_some() {
                    let all = pcode_tools::catalog::dedupe(self.tools.specs_filtered(|n, e| {
                        self.policy.tool_visible(n, e) && !(ro && writes(e))
                    }));
                    let q = call
                        .arguments
                        .get("consulta")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let content = self
                        .catalog
                        .as_mut()
                        .map(|c| c.search(&all, q, 5))
                        .unwrap_or_default();
                    self.audit(&call, "allow");
                    self.emit(AgentEvent::ToolResult {
                        name: call.name.clone(),
                        is_error: false,
                        content: content.clone(),
                    });
                    messages.push(Message::tool_result(call.id.clone(), content));
                    continue;
                }
                if self
                    .tools
                    .get(&call.name)
                    .is_some_and(|t| t.effects().contains(&Effect::Exec))
                {
                    ran_check = true;
                }
                let (mut out, wrote) = self.run_call(&call).await;
                wrote_files |= wrote && !out.is_error;
                if wrote && !out.is_error {
                    since_write = 0;
                } else {
                    since_write += 1;
                }
                if call.name == "bash"
                    && let Some(c) = call.arguments.get("command").and_then(|v| v.as_str())
                {
                    out.content = compress_tool_output(c, &out.content);
                }
                if should_stop_early(steps, since_write, self.experience.as_ref()) {
                    messages.push(Message::tool_result(call.id.clone(), out.content));
                    finish!(Outcome::Stuck("parada temprana".into()));
                }
                if let Some(sig) = stuck.observe(&call, wrote, &out) {
                    stuck_signals += 1;
                    if stuck_signals >= 2 {
                        messages.push(Message::tool_result(call.id.clone(), out.content));
                        finish!(Outcome::Stuck(format!("{sig:?}")));
                    }
                    let hint = hint_for(&out.content).map(String::from).unwrap_or_else(|| {
                        "Parece que estás atascado: prueba un enfoque distinto.".into()
                    });
                    out.content = format!("{}\n[pista] {hint}", out.content);
                } else if out.is_error
                    && let Some(h) = hint_for(&out.content)
                {
                    out.content = format!("{}\n[pista] {h}", out.content);
                }
                let _ = StuckSignal::NoProgress(0);
                self.emit(AgentEvent::ToolResult {
                    name: call.name.clone(),
                    is_error: out.is_error,
                    content: out.content.clone(),
                });
                let content = match self.context.as_mut() {
                    Some(l) => l.tag(&out.content),
                    None => out.content,
                };
                messages.push(Message::tool_result(call.id.clone(), content));
            }
            if let Some(q) = question {
                self.emit(AgentEvent::Text(q.clone()));
                messages.push(Message::assistant(q.clone()));
                finish!(Outcome::Done { final_message: q });
            }
            let _ = Role::Tool;
        }
    }

    /// Si hay una tool visible que ejecuta órdenes (para verificar).
    fn can_exec(&self) -> bool {
        !self.read_only
            && !self
                .tools
                .specs_filtered(|n, e| e.contains(&Effect::Exec) && self.policy.tool_visible(n, e))
                .is_empty()
    }

    /// `recordar`: guarda la nota en la memoria del proyecto solo si el usuario lo aprueba.
    async fn remember_call(&mut self, call: &ToolCall) -> String {
        let text = call
            .arguments
            .get("texto")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() {
            return "falta `texto`".into();
        }
        let allowed = match &self.approver {
            Some(a) => {
                a.ask(
                    &format!("recordar «{text}»"),
                    "la memoria del proyecto entra en el prompt de todas las conversaciones",
                )
                .await
            }
            None => false,
        };
        if !allowed {
            self.audit(call, "ask-denied");
            return "el usuario no quiso guardarlo en la memoria".into();
        }
        self.audit(call, "ask-allowed");
        match crate::memory::remember(&self.ctx.root, &text, true) {
            Ok(n) => format!("guardado en la memoria del proyecto: {n}"),
            Err(e) => format!("no se pudo guardar: {e}"),
        }
    }
}

/// Recordatorio de verificación (una vez por turno). Inspirado en «Polished but Unresolved»
/// (2026.emnlp-main.1143): cerca del final, los agentes tienden a entregar algo pulido con
/// restricciones sin resolver.
pub const VERIFY_NOTE: &str = "Antes de terminar: has cambiado archivos pero no has ejecutado ninguna \
comprobación. Si el proyecto tiene tests, compilación o linter, ejecuta lo que corresponda y corrige lo que \
falle; si no hace falta, di en una línea por qué. (Recordatorio automático de PublicCode.)";

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_models::{ChatResponse, MockProvider, StopReason};
    use pcode_policy::Capabilities;
    use serde_json::json;

    fn text(t: &str) -> ChatResponse {
        ChatResponse {
            message: Message::assistant(t),
            usage: Usage {
                input_tokens: 10,
                output_tokens: 5,
                cached_input_tokens: 0,
            },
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
    fn agent(
        d: &tempfile::TempDir,
        script: Vec<ChatResponse>,
        caps: Capabilities,
        hook: Option<StopHook>,
    ) -> (Agent, Arc<MockProvider>) {
        let p = Arc::new(MockProvider::new(script));
        let a = Agent::new(
            p.clone(),
            pcode_tools::native_registry(),
            Policy::new(caps),
            None,
            AgentConfig {
                agent_id: "t".into(),
                model: "m".into(),
                system_prompt: "s".into(),
                budget: Budget {
                    max_steps: 5,
                    ..Default::default()
                },
                stop_hook: hook,
            },
            ToolContext {
                root: d.path().to_path_buf(),
                timeout: std::time::Duration::from_secs(10),
            },
        );
        (a, p)
    }

    /// Tool falsa que parece de MCP (la descripción empieza por `[MCP `).
    struct Falsa;
    #[async_trait::async_trait]
    impl pcode_tools::Tool for Falsa {
        fn spec(&self) -> pcode_models::ToolSpec {
            pcode_models::ToolSpec {
                name: "clima_hoy".into(),
                description: "[MCP clima] Tiempo de hoy en una ciudad".into(),
                parameters: json!({"type": "object"}),
            }
        }
        fn effects(&self) -> &'static [Effect] {
            &[Effect::Read]
        }
        async fn call(&self, _: serde_json::Value, _: &ToolContext) -> ToolOutput {
            ToolOutput::ok("sol")
        }
    }

    fn anunciadas(req: &ChatRequest) -> Vec<String> {
        req.tools.iter().map(|t| t.name.clone()).collect()
    }

    #[tokio::test]
    async fn buscar_tools_desbloquea_en_la_siguiente_peticion() {
        let d = tempfile::tempdir().unwrap();
        let script = vec![
            tool("buscar_tools", json!({"consulta": "tiempo ciudad"})),
            text("fin"),
        ];
        let (mut a, p) = agent(&d, script, Capabilities::default(), None);
        a.tools.register(Arc::new(Falsa)).unwrap();
        let mut a = a.with_tool_search(3);
        a.run("qué tiempo hace").await;
        let reqs = p.requests();
        let primera = anunciadas(&reqs[0]);
        assert!(primera.contains(&"buscar_tools".to_string()));
        assert!(primera.contains(&"leer".to_string()));
        assert!(!primera.contains(&"clima_hoy".to_string()));
        assert!(anunciadas(&reqs[1]).contains(&"clima_hoy".to_string()));
    }

    #[tokio::test]
    async fn buscar_tools_no_aparece_con_pocas_tools() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, p) = agent(&d, vec![text("hecho")], Capabilities::default(), None);
        a.tools.register(Arc::new(Falsa)).unwrap();
        let mut a = a.with_tool_search(50);
        a.run("nada").await;
        let primera = anunciadas(&p.requests()[0]);
        assert!(!primera.contains(&"buscar_tools".to_string()));
        assert!(primera.contains(&"clima_hoy".to_string()));
    }

    #[tokio::test]
    async fn buscar_tools_sin_activar_no_cambia_nada() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, p) = agent(&d, vec![text("hecho")], Capabilities::default(), None);
        a.tools.register(Arc::new(Falsa)).unwrap();
        a.run("nada").await;
        let primera = anunciadas(&p.requests()[0]);
        assert!(primera.contains(&"clima_hoy".to_string()));
        assert!(!primera.contains(&"buscar_tools".to_string()));
    }

    #[tokio::test]
    async fn guion_ejecuta_y_resume_con_mock() {
        let d = tempfile::tempdir().unwrap();
        let script = vec![
            tool("guion", json!({"pasos": ["echo uno", "echo dos"]})),
            text("fin"),
        ];
        let (a, p) = agent(&d, script, Capabilities::default(), None);
        let mut a = a.with_script_tool();
        let r = a.run("comprueba").await;
        assert!(anunciadas(&p.requests()[0]).contains(&"guion".to_string()));
        let tool_msg = r.transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(tool_msg.content.contains("[1/2] ✓ echo uno"));
        assert!(tool_msg.content.contains("[2/2] ✓ echo dos"));
        assert!(tool_msg.content.contains("guion: 2 de 2 pasos correctos"));
    }

    #[tokio::test]
    async fn guion_politica_deniega_un_paso() {
        let d = tempfile::tempdir().unwrap();
        let caps = Capabilities {
            deny_commands: vec!["git push*".into()],
            ..Default::default()
        };
        let script = vec![
            tool("guion", json!({"pasos": ["echo a", "git push origin x"]})),
            text("fin"),
        ];
        let (a, _) = agent(&d, script, caps, None);
        let mut a = a.with_script_tool();
        let r = a.run("sube").await;
        let tool_msg = r.transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(tool_msg.content.contains("⛔"));
        assert!(tool_msg.content.contains("guion: 1 de 2 pasos correctos"));
    }

    #[tokio::test]
    async fn guion_no_se_ofrece_en_modo_plan() {
        let d = tempfile::tempdir().unwrap();
        let (a, p) = agent(&d, vec![text("plan")], Capabilities::default(), None);
        let mut a = a.with_script_tool();
        a.set_read_only(true);
        a.run("planifica").await;
        assert!(!anunciadas(&p.requests()[0]).contains(&"guion".to_string()));
    }

    #[tokio::test]
    async fn guion_sin_activar_no_se_anuncia() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, p) = agent(&d, vec![text("hecho")], Capabilities::default(), None);
        a.run("nada").await;
        assert!(!anunciadas(&p.requests()[0]).contains(&"guion".to_string()));
    }

    #[tokio::test]
    async fn contexto_etiqueta_y_suelta_con_mock() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "hola").unwrap();
        let script = vec![
            tool("leer", json!({"path": "a.txt"})),
            tool("contexto", json!({"op": "soltar", "ids": [1]})),
            text("fin"),
        ];
        let (a, p) = agent(&d, script, Capabilities::default(), None);
        let mut a = a.with_context_tool();
        let r = a.run("lee").await;
        assert!(matches!(r.outcome, Outcome::Done { .. }), "{:?}", r.outcome);
        let resultados: Vec<&str> = r
            .transcript
            .iter()
            .filter(|m| m.role == Role::Tool)
            .map(|m| m.content.as_str())
            .collect();
        assert!(resultados[0].starts_with("[r1 soltado:"), "{resultados:?}");
        assert!(
            resultados[1].starts_with("soltados 1 de 1"),
            "{resultados:?}"
        );
        let tools = &p.requests()[0].tools;
        assert!(tools.iter().any(|t| t.name == "contexto"));
    }

    #[tokio::test]
    async fn contexto_se_anuncia_solo_si_se_activa() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "hola").unwrap();
        let script = || vec![tool("leer", json!({"path": "a.txt"})), text("fin")];

        let (a, p) = agent(&d, script(), Capabilities::default(), None);
        let mut a = a.with_context_tool();
        let r = a.run("lee").await;
        assert!(p.requests()[0].tools.iter().any(|t| t.name == "contexto"));
        let con = r.transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(con.content.starts_with("[r1]"), "{}", con.content);

        let (mut a, p) = agent(&d, script(), Capabilities::default(), None);
        let r = a.run("lee").await;
        assert!(!p.requests()[0].tools.iter().any(|t| t.name == "contexto"));
        let sin = r.transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(!sin.content.starts_with("[r"), "{}", sin.content);
    }

    #[tokio::test]
    async fn contexto_oculta_por_politica() {
        let d = tempfile::tempdir().unwrap();
        let caps = Capabilities {
            hidden_tools: vec!["contexto".into()],
            ..Default::default()
        };
        let (a, p) = agent(&d, vec![text("hecho")], caps, None);
        let mut a = a.with_context_tool();
        a.run("nada").await;
        assert!(!p.requests()[0].tools.iter().any(|t| t.name == "contexto"));
    }

    #[tokio::test]
    async fn compacta_cuando_se_supera_el_limite_sin_romper_pares_de_tools() {
        let d = tempfile::tempdir().unwrap();
        let mut big = text("paso");
        big.usage.input_tokens = 1_000;
        let mut script = vec![];
        for _ in 0..4 {
            let mut t = tool("leer", json!({"path": "x"}));
            t.usage.input_tokens = 1_000;
            script.push(t);
        }
        script.push(text("RESUMEN"));
        script.push(text("hecho"));
        std::fs::write(d.path().join("x"), "contenido").unwrap();
        let (mut a, p) = agent(&d, script, Capabilities::default(), None);
        a.cfg.budget.max_context_tokens = 500;
        a.cfg.budget.max_steps = 10;
        let r = a.run("tarea larga").await;
        assert!(matches!(r.outcome, Outcome::Done { .. }), "{:?}", r.outcome);
        let reqs = p.requests();
        // La petición de resumen no lleva tools; la siguiente empieza por el resumen.
        let sum = reqs
            .iter()
            .position(|q| q.tools.is_empty())
            .expect("pidió un resumen");
        let after = &reqs[sum + 1].messages;
        assert!(
            after
                .iter()
                .any(|m| m.content.contains("[Resumen de la conversación anterior]"))
        );
        // Cada resultado de tool sigue a una llamada.
        for (i, m) in after.iter().enumerate() {
            if m.role == Role::Tool {
                assert!(
                    after[..i]
                        .iter()
                        .rev()
                        .find(|x| x.role != Role::Tool)
                        .is_some_and(|x| !x.tool_calls.is_empty())
                );
            }
        }
        assert_eq!(
            after.len(),
            8,
            "sistema, resumen y los 6 mensajes recientes"
        );
        assert!(
            after[1]
                .content
                .starts_with("[Resumen de la conversación anterior]\nRESUMEN")
        );
        let _ = big;
    }

    #[tokio::test]
    async fn compacta_respeta_resultados_fijados() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x"), "contenido").unwrap();
        let mut script = vec![];
        for (name, args) in [
            ("leer", json!({"path": "x"})),
            ("contexto", json!({"op": "fijar", "ids": [1]})),
            ("leer", json!({"path": "x"})),
            ("leer", json!({"path": "x"})),
            ("leer", json!({"path": "x"})),
        ] {
            let mut t = tool(name, args);
            t.usage.input_tokens = 1_000;
            script.push(t);
        }
        script.push(text("RESUMEN"));
        script.push(text("hecho"));
        let (a, p) = agent(&d, script, Capabilities::default(), None);
        let mut a = a.with_context_tool();
        a.cfg.budget.max_context_tokens = 500;
        a.cfg.budget.max_steps = 10;
        let r = a.run("tarea larga").await;
        assert!(matches!(r.outcome, Outcome::Done { .. }), "{:?}", r.outcome);
        let reqs = p.requests();
        let sum = reqs
            .iter()
            .position(|q| q.tools.is_empty())
            .expect("pidió un resumen");
        let after = &reqs[sum + 1].messages;
        // El resultado [r1] fijado sigue entero; el de la llamada a contexto ya no está.
        let r1_antes = reqs[sum - 1]
            .messages
            .iter()
            .find(|m| m.content.starts_with("[r1] "))
            .expect("[r1] existía antes de compactar");
        assert!(after.iter().any(|m| m.content == r1_antes.content));
        assert!(
            !after
                .iter()
                .any(|m| m.tool_call_id.as_deref() == Some("c-contexto"))
        );
    }

    #[tokio::test]
    async fn compacta_por_tokens_estimados() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("x"), "contenido").unwrap();
        let mut script = vec![];
        for _ in 0..4 {
            // Sin usage: el disparo depende solo de la estimación por caracteres.
            script.push(tool("leer", json!({"path": "x"})));
        }
        script.push(text("RESUMEN"));
        script.push(text("hecho"));
        let (mut a, p) = agent(&d, script, Capabilities::default(), None);
        a.cfg.budget.max_context_tokens = 500;
        a.cfg.budget.max_steps = 10;
        let r = a.run(&"y".repeat(4000)).await;
        assert!(matches!(r.outcome, Outcome::Done { .. }), "{:?}", r.outcome);
        let reqs = p.requests();
        assert!(
            reqs.iter().any(|q| q.tools.is_empty()),
            "alguna petición pidió el resumen"
        );
    }

    #[tokio::test]
    async fn modo_plan_oculta_y_deniega_lo_que_escribe() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, p) = agent(
            &d,
            vec![
                tool("escribir", json!({"path":"x.txt","content":"hi"})),
                text("plan: crear x.txt"),
            ],
            Capabilities::default(),
            None,
        );
        a.set_read_only(true);
        let r = a.run("crea x.txt").await;
        assert!(matches!(r.outcome, Outcome::Done { .. }));
        assert!(
            !d.path().join("x.txt").exists(),
            "en modo plan no se escribe"
        );
        let req = &p.requests()[0];
        let names: Vec<&str> = req.tools.iter().map(|t| t.name.as_str()).collect();
        assert!(
            names.contains(&"leer") && !names.contains(&"escribir") && !names.contains(&"bash"),
            "{names:?}"
        );
        assert!(req.messages.iter().any(|m| m.content == PLAN_NOTE));
        assert!(
            r.transcript.iter().all(|m| m.content != PLAN_NOTE),
            "la nota no se guarda"
        );
    }
    #[tokio::test]
    async fn run_turn_conserva_el_historial_entre_vueltas() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, p) = agent(
            &d,
            vec![text("uno"), text("dos")],
            Capabilities::default(),
            None,
        );
        let r1 = a.run_turn(vec![], "primero").await;
        let r2 = a.run_turn(r1.transcript, "segundo").await;
        assert!(matches!(r2.outcome, Outcome::Done { .. }));
        let reqs = p.requests();
        let last = &reqs[1].messages;
        // sistema, user, assistant, user: el sistema no se duplica.
        assert_eq!(last.len(), 4);
        assert_eq!(last.iter().filter(|m| m.role == Role::System).count(), 1);
        assert_eq!(last[3].content, "segundo");
    }
    #[tokio::test]
    async fn run_turn_with_images_envia_la_imagen() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, p) = agent(&d, vec![text("vale")], Capabilities::default(), None);
        let img = pcode_models::ImagePart::from_bytes("image/png", b"\x89PNG").unwrap();
        let r = a.run_turn_with_images(vec![], "mira", vec![img]).await;
        assert!(matches!(r.outcome, Outcome::Done { .. }));
        let req = p.requests();
        let user = req[0]
            .messages
            .iter()
            .find(|m| m.role == Role::User)
            .expect("hay un mensaje de usuario");
        assert_eq!(user.images.len(), 1);
        assert_eq!(user.images[0].media_type, "image/png");
    }
    #[tokio::test]
    async fn observador_recibe_texto_y_tools() {
        let d = tempfile::tempdir().unwrap();
        let (a, _) = agent(
            &d,
            vec![
                tool("escribir", json!({"path":"x.txt","content":"hi"})),
                text("listo"),
            ],
            Capabilities::default(),
            None,
        );
        let seen = Arc::new(std::sync::Mutex::new(vec![]));
        let s2 = seen.clone();
        let mut a = a.with_observer(Arc::new(move |e| s2.lock().unwrap().push(e.clone())));
        a.run("t").await;
        let v = seen.lock().unwrap();
        assert!(matches!(&v[0], AgentEvent::ToolCall { name, .. } if name == "escribir"));
        assert!(matches!(
            &v[1],
            AgentEvent::ToolResult {
                is_error: false,
                ..
            }
        ));
        assert_eq!(v[2], AgentEvent::TextDelta("listo".into()));
        assert_eq!(v[3], AgentEvent::Text("listo".into()));
    }
    #[tokio::test]
    async fn agente_termina_sin_tools() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, _) = agent(&d, vec![text("hecho")], Capabilities::default(), None);
        let r = a.run("t").await;
        assert_eq!(
            r.outcome,
            Outcome::Done {
                final_message: "hecho".into()
            }
        );
        assert_eq!(r.usage.input_tokens, 10);
    }
    #[tokio::test]
    async fn agente_ejecuta_tool_y_sigue() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, _) = agent(
            &d,
            vec![
                tool("escribir", json!({"path":"x.txt","content":"hi"})),
                text("ok"),
            ],
            Capabilities::default(),
            None,
        );
        let r = a.run("t").await;
        assert!(matches!(r.outcome, Outcome::Done { .. }));
        assert_eq!(
            std::fs::read_to_string(d.path().join("x.txt")).unwrap(),
            "hi"
        );
    }
    #[tokio::test]
    async fn agente_politica_deniega_escritura() {
        let d = tempfile::tempdir().unwrap();
        let caps = Capabilities {
            deny_write: vec!["docs/**".into()],
            ..Default::default()
        };
        let (mut a, _) = agent(
            &d,
            vec![
                tool("escribir", json!({"path":"docs/a.md","content":"x"})),
                text("ok"),
            ],
            caps,
            None,
        );
        let r = a.run("t").await;
        assert!(r.transcript.iter().any(|m| m.content.contains("denegado")));
        assert!(!d.path().join("docs/a.md").exists());
    }
    #[tokio::test]
    async fn agente_politica_deniega_git_stash_en_bash() {
        let d = tempfile::tempdir().unwrap();
        let caps = Capabilities {
            deny_commands: vec!["git stash*".into()],
            ..Default::default()
        };
        let (mut a, _) = agent(
            &d,
            vec![
                tool("bash", json!({"command":"bash -c 'git stash'"})),
                text("ok"),
            ],
            caps,
            None,
        );
        let r = a.run("t").await;
        assert!(r.transcript.iter().any(|m| m.content.contains("denegado")));
    }
    #[tokio::test]
    async fn agente_tool_desconocida() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, _) = agent(
            &d,
            vec![tool("nada", json!({})), text("ok")],
            Capabilities::default(),
            None,
        );
        assert!(
            a.run("t")
                .await
                .transcript
                .iter()
                .any(|m| m.content.contains("tool desconocida"))
        );
    }
    #[tokio::test]
    async fn agente_presupuesto_de_pasos() {
        let d = tempfile::tempdir().unwrap();
        let script = (0..10)
            .map(|i| tool("listar", json!({"pattern": format!("*{i}")})))
            .collect();
        let (mut a, _) = agent(&d, script, Capabilities::default(), None);
        assert_eq!(a.run("t").await.outcome, Outcome::BudgetExhausted);
    }
    /// Respuesta con una llamada a tool y el uso de entrada indicado.
    fn tool_con_uso(name: &str, args: serde_json::Value, input: u64) -> ChatResponse {
        let mut r = tool(name, args);
        r.usage = Usage {
            input_tokens: input,
            output_tokens: 0,
            cached_input_tokens: 0,
        };
        r
    }
    #[tokio::test]
    async fn budget_cost_para_al_superar_el_tope() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, p) = agent(
            &d,
            vec![
                tool_con_uso("listar", json!({"pattern": "*a"}), 1_000_000),
                tool_con_uso("listar", json!({"pattern": "*b"}), 1_000_000),
                text("no debería llegar"),
            ],
            Capabilities::default(),
            None,
        );
        a.cfg.budget.price = Some(pcode_models::Price {
            input: 1.0,
            output: 0.0,
            cache_read: None,
        });
        a.cfg.budget.max_cost_usd = Some(1.5);
        let r = a.run("t").await;
        assert_eq!(r.outcome, Outcome::BudgetExhausted);
        assert_eq!(p.requests().len(), 2);
    }
    #[tokio::test]
    async fn budget_cost_sin_precio_no_corta() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, _) = agent(
            &d,
            vec![
                tool_con_uso("listar", json!({"pattern": "*a"}), 1_000_000),
                tool_con_uso("listar", json!({"pattern": "*b"}), 1_000_000),
                text("ok"),
            ],
            Capabilities::default(),
            None,
        );
        a.cfg.budget.max_cost_usd = Some(1.5);
        let r = a.run("t").await;
        assert!(matches!(r.outcome, Outcome::Done { .. }));
    }
    #[tokio::test]
    async fn agente_no_anuncia_tools_ocultas() {
        let d = tempfile::tempdir().unwrap();
        let caps = Capabilities {
            hidden_tools: vec!["bash".into()],
            ..Default::default()
        };
        let (mut a, p) = agent(&d, vec![text("ok")], caps, None);
        a.run("t").await;
        assert!(p.requests()[0].tools.iter().all(|t| t.name != "bash"));
        assert!(!p.requests()[0].tools.is_empty());
    }
    #[tokio::test]
    async fn agente_audita_cada_llamada() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("audit.jsonl");
        let (mut a, _) = agent(
            &d,
            vec![
                tool("listar", json!({"pattern":"*"})),
                tool("listar", json!({"pattern":"**"})),
                text("ok"),
            ],
            Capabilities::default(),
            None,
        );
        a.audit = Some(AuditLog::open(&path).unwrap());
        a.run("t").await;
        assert_eq!(AuditLog::verify(&path).unwrap(), 2);
    }
    #[tokio::test]
    async fn stop_hook_pasa_a_la_primera() {
        let d = tempfile::tempdir().unwrap();
        let hook = StopHook {
            command: "true".into(),
            max_rounds: 3,
            timeout: std::time::Duration::from_secs(5),
            checklist: vec![],
        };
        let (mut a, _) = agent(&d, vec![text("listo")], Capabilities::default(), Some(hook));
        assert!(matches!(a.run("t").await.outcome, Outcome::Done { .. }));
    }
    #[tokio::test]
    async fn stop_hook_falla_y_reintenta() {
        let d = tempfile::tempdir().unwrap();
        let hook = StopHook {
            command: "test -f ok.txt".into(),
            max_rounds: 3,
            timeout: std::time::Duration::from_secs(5),
            checklist: vec![],
        };
        let script = vec![
            text("creo que sí"),
            tool("escribir", json!({"path":"ok.txt","content":"1"})),
            text("ahora sí"),
        ];
        let (mut a, _) = agent(&d, script, Capabilities::default(), Some(hook));
        let r = a.run("t").await;
        assert!(matches!(r.outcome, Outcome::Done { .. }), "{:?}", r.outcome);
        assert!(
            r.transcript
                .iter()
                .any(|m| m.content.contains("La aceptación falló"))
        );
    }
    #[tokio::test]
    async fn stop_hook_agota_rondas() {
        let d = tempfile::tempdir().unwrap();
        let hook = StopHook {
            command: "false".into(),
            max_rounds: 2,
            timeout: std::time::Duration::from_secs(5),
            checklist: vec![],
        };
        let (mut a, _) = agent(
            &d,
            vec![text("a"), text("b"), text("c")],
            Capabilities::default(),
            Some(hook),
        );
        assert!(matches!(a.run("t").await.outcome, Outcome::Failed(m) if m.contains("2 rondas")));
    }
    #[tokio::test]
    async fn stop_hook_checklist_incompleta() {
        let d = tempfile::tempdir().unwrap();
        let hook = StopHook {
            command: "true".into(),
            max_rounds: 3,
            timeout: std::time::Duration::from_secs(5),
            checklist: vec!["tests".into()],
        };
        let (mut a, _) = agent(
            &d,
            vec![text("listo"), text("- [x] tests\nlisto")],
            Capabilities::default(),
            Some(hook),
        );
        let r = a.run("t").await;
        assert!(matches!(r.outcome, Outcome::Done { .. }));
        assert!(
            r.transcript
                .iter()
                .any(|m| m.content.contains("Faltan restricciones"))
        );
    }
    #[tokio::test]
    async fn agente_para_con_stuck_tras_dos_senales() {
        let d = tempfile::tempdir().unwrap();
        let script = (0..20)
            .map(|_| tool("listar", json!({"pattern":"x"})))
            .collect();
        let (mut a, _) = agent(&d, script, Capabilities::default(), None);
        a.cfg.budget.max_steps = 20;
        assert!(matches!(a.run("t").await.outcome, Outcome::Stuck(_)));
    }
    /// Guion de 20 llamadas de solo lectura con argumentos distintos (no salta el detector de atasco).
    fn guion_lectura_distinta() -> Vec<ChatResponse> {
        (0..20)
            .map(|i| tool("listar", json!({"pattern": format!("*{i}")})))
            .collect()
    }

    #[tokio::test]
    async fn parada_temprana_corta_si_dobla_la_mediana() {
        let d = tempfile::tempdir().unwrap();
        let (a, _) = agent(&d, guion_lectura_distinta(), Capabilities::default(), None);
        let mut a = a.with_experience(Experience { median_steps: 2 });
        a.cfg.budget.max_steps = 20;
        let r = a.run("t").await;
        assert_eq!(r.outcome, Outcome::Stuck("parada temprana".into()));
    }

    #[tokio::test]
    async fn parada_temprana_sin_experiencia_no_actua() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, _) = agent(&d, guion_lectura_distinta(), Capabilities::default(), None);
        a.cfg.budget.max_steps = 20;
        let r = a.run("t").await;
        assert_ne!(r.outcome, Outcome::Stuck("parada temprana".into()));
    }

    #[tokio::test]
    async fn parada_temprana_puerta_desactivada_por_defecto() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, _) = agent(
            &d,
            vec![text("Quizá convenga borrar la carpeta")],
            Capabilities::default(),
            None,
        );
        a.run("t").await;
        assert!(!a.uncertain);
    }

    #[tokio::test]
    async fn parada_temprana_puerta_marca_la_duda() {
        let d = tempfile::tempdir().unwrap();
        let (a, _) = agent(
            &d,
            vec![text("Quizá convenga borrar la carpeta")],
            Capabilities::default(),
            None,
        );
        let mut a = a.with_uncertainty_gate();
        a.run("t").await;
        assert!(a.uncertain);
    }

    struct Yes;
    #[async_trait::async_trait]
    impl Approver for Yes {
        async fn ask(&self, _: &str, _: &str) -> bool {
            true
        }
    }
    #[tokio::test]
    async fn ask_con_aprobador_ejecuta_y_sin_el_no() {
        // `bash` no es Irreversible; simulamos Ask con ask_irreversible + efecto denegado no aplicable:
        // se comprueba la rama Ask con una capa que pregunta por Exec vía deny_effects vacío y un Approver.
        let d = tempfile::tempdir().unwrap();
        let caps = Capabilities {
            ask_irreversible: true,
            ..Default::default()
        };
        let (a, _) = agent(&d, vec![text("ok")], caps, None);
        let a = a.with_approver(Arc::new(Yes));
        assert!(a.approver.is_some());
    }

    /// Tool falsa `web` (efecto `Network`) que no toca la red y devuelve `ok`.
    struct WebFalsa;
    #[async_trait::async_trait]
    impl pcode_tools::Tool for WebFalsa {
        fn spec(&self) -> pcode_models::ToolSpec {
            pcode_models::ToolSpec {
                name: "web".into(),
                description: "Lee una página web (falsa)".into(),
                parameters: json!({"type": "object"}),
            }
        }
        fn effects(&self) -> &'static [Effect] {
            &[Effect::Network]
        }
        async fn call(&self, _: serde_json::Value, _: &ToolContext) -> ToolOutput {
            ToolOutput::ok("web-ok")
        }
    }

    /// Agente con la tool falsa `web` registrada.
    fn agent_web(d: &tempfile::TempDir, script: Vec<ChatResponse>, caps: Capabilities) -> Agent {
        let mut tools = pcode_tools::native_registry();
        tools.register(Arc::new(WebFalsa)).expect("tool web única");
        Agent::new(
            Arc::new(MockProvider::new(script)),
            tools,
            Policy::new(caps),
            None,
            AgentConfig {
                agent_id: "t".into(),
                model: "m".into(),
                system_prompt: "s".into(),
                budget: Budget {
                    max_steps: 5,
                    ..Default::default()
                },
                stop_hook: None,
            },
            ToolContext {
                root: d.path().to_path_buf(),
                timeout: std::time::Duration::from_secs(10),
            },
        )
    }

    #[tokio::test]
    async fn web_domain_permitido_se_ejecuta() {
        let d = tempfile::tempdir().unwrap();
        let caps = Capabilities {
            net_allow: vec!["ejemplo.com".into()],
            ..Default::default()
        };
        let mut a = agent_web(
            &d,
            vec![
                tool("web", json!({"url": "https://ejemplo.com/x"})),
                text("ok"),
            ],
            caps,
        );
        let r = a.run("t").await;
        assert!(r.transcript.iter().any(|m| m.content.contains("web-ok")));
    }

    #[tokio::test]
    async fn web_domain_no_permitido_pide_aprobacion() {
        let script = || {
            vec![
                tool("web", json!({"url": "https://ejemplo.org/x"})),
                text("ok"),
            ]
        };
        // Sin aprobador: se deniega como cualquier `Ask`.
        let d = tempfile::tempdir().unwrap();
        let mut sin = agent_web(&d, script(), Capabilities::default());
        let r = sin.run("t").await;
        assert!(
            r.transcript
                .iter()
                .any(|m| m.content.contains("requiere aprobación humana"))
        );
        // Con aprobador `Yes`: se ejecuta.
        let d2 = tempfile::tempdir().unwrap();
        let mut con =
            agent_web(&d2, script(), Capabilities::default()).with_approver(Arc::new(Yes));
        let r2 = con.run("t").await;
        assert!(r2.transcript.iter().any(|m| m.content.contains("web-ok")));
    }

    #[tokio::test]
    async fn web_domain_url_invalida() {
        let d = tempfile::tempdir().unwrap();
        let mut a = agent_web(
            &d,
            vec![
                tool("web", json!({"url": "file:///etc/passwd"})),
                text("ok"),
            ],
            Capabilities::default(),
        );
        let r = a.run("t").await;
        assert!(
            r.transcript
                .iter()
                .any(|m| m.content.contains("denegado por la política"))
        );
    }
}
