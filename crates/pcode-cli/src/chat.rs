//! `pcode chat` (y `pcode` sin argumentos en una terminal): conversación con el agente.
use crate::provider::{build_provider, pick_model, system_prompt};
use anyhow::Context;
use pcode_config::Config;
use pcode_core::{Agent, AgentConfig, AgentEvent, Approver, Budget, Outcome};
use pcode_models::pricing::{BudgetState, budget_state};
use pcode_models::{Message, Price, Role, Usage, cost_usd};
use pcode_policy::{AuditLog, Policy};
use pcode_store::Store;
use pcode_tools::ToolContext;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Argumentos de `pcode chat`.
#[derive(Debug, clap::Args)]
pub struct ChatArgs {
    /// Primer mensaje (si falta, se pide en el prompt; si stdin no es una terminal, se leen
    /// los mensajes de stdin, uno por línea).
    pub prompt: Vec<String>,
    /// Modelo.
    #[arg(long = "modelo")]
    pub model: Option<String>,
    /// Proveedor de `pcode.toml`.
    #[arg(long = "proveedor")]
    pub provider: Option<String>,
    /// Retoma la última conversación de este directorio.
    #[arg(long = "continuar")]
    pub resume: bool,
    /// Retoma la conversación con ese número (ver `pcode sesiones`).
    #[arg(long = "sesion", conflicts_with = "resume")]
    pub session: Option<i64>,
    /// Aprueba sin preguntar las acciones que la política pide confirmar (las denegadas siguen
    /// denegadas).
    #[arg(long = "aprobar-todo")]
    pub approve_all: bool,
    /// Pasos máximos por mensaje.
    #[arg(long = "max-pasos", default_value_t = 100)]
    pub max_steps: u32,
    /// Archivo de configuración.
    #[arg(long = "config", default_value = "pcode.toml")]
    pub config: PathBuf,
    /// `texto` (por defecto) o `jsonl`: protocolo de líneas JSON por stdin y stdout para que otro
    /// programa (el demonio, un IDE) maneje la conversación.
    #[arg(long = "formato", default_value = "texto")]
    pub format: String,
    /// Tema de la TUI: `azul`, `oscuro`, `claro`, `alto-contraste` u `opencode`.
    #[arg(long = "tema")]
    pub theme: Option<String>,
}

impl ChatArgs {
    /// Valores por defecto (los mismos que daría `pcode chat` sin opciones).
    pub fn default_args() -> ChatArgs {
        ChatArgs {
            prompt: vec![],
            model: None,
            provider: None,
            resume: false,
            session: None,
            approve_all: false,
            max_steps: 100,
            config: PathBuf::from("pcode.toml"),
            format: "texto".into(),
            theme: None,
        }
    }
}

/// Estilo de salida: colores solo en una terminal y sin `NO_COLOR`; los símbolos van siempre.
#[derive(Clone, Copy)]
struct Style(bool);

impl Style {
    fn detect() -> Style {
        Style(std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none())
    }
    fn dim(self, s: &str) -> String {
        if self.0 {
            format!("\x1b[2m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn red(self, s: &str) -> String {
        if self.0 {
            format!("\x1b[31m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn bold(self, s: &str) -> String {
        if self.0 {
            format!("\x1b[1m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
}

fn shorten(s: &str, max: usize) -> String {
    let one: String = s.lines().next().unwrap_or("").chars().take(max).collect();
    if s.lines().count() > 1 || s.chars().count() > max {
        format!("{one}…")
    } else {
        one
    }
}

/// Resumen de los argumentos de una tool para una línea.
fn brief(args: &serde_json::Value) -> String {
    for k in ["command", "path", "pattern", "query"] {
        if let Some(v) = args.get(k).and_then(|v| v.as_str()) {
            return shorten(v, 100);
        }
    }
    shorten(&args.to_string(), 100)
}

/// Muestra un evento del agente.
fn render(st: Style, e: &AgentEvent) {
    match e {
        AgentEvent::TextDelta(t) => {
            print!("{t}");
            let _ = std::io::stdout().flush();
        }
        AgentEvent::Text(_) => println!("\n"),
        AgentEvent::Info(m) => println!("{}", st.dim(&format!("· {m}"))),
        AgentEvent::ToolCall { name, arguments } => {
            println!(
                "{} {}",
                st.bold(&format!("⏺ {name}")),
                st.dim(&brief(arguments))
            );
        }
        AgentEvent::ToolResult {
            is_error, content, ..
        } => {
            let lines: Vec<&str> = content.lines().collect();
            let mut shown: Vec<String> = lines.iter().take(3).map(|l| shorten(l, 110)).collect();
            if lines.len() > 3 {
                shown.push(format!("… (+{} líneas)", lines.len() - 3));
            }
            if shown.is_empty() {
                shown.push("(sin salida)".into());
            }
            let head = if *is_error { "✗" } else { "⎿" };
            let text = format!("  {head} {}", shown.join("\n    "));
            println!(
                "{}",
                if *is_error {
                    st.red(&text)
                } else {
                    st.dim(&text)
                }
            );
        }
    }
}

fn read_line() -> Option<String> {
    let mut s = String::new();
    match std::io::stdin().read_line(&mut s) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(s.trim_end_matches(['\r', '\n']).to_string()),
    }
}

async fn read_line_async() -> Option<String> {
    tokio::task::spawn_blocking(read_line).await.ok().flatten()
}

/// Pregunta en la terminal antes de una acción que la política marca como `Ask`.
struct TerminalApprover {
    always: AtomicBool,
    interactive: bool,
    style: Style,
}

#[async_trait::async_trait]
impl Approver for TerminalApprover {
    async fn ask(&self, action: &str, reason: &str) -> bool {
        if self.always.load(Ordering::Relaxed) {
            return true;
        }
        if !self.interactive {
            return false;
        }
        println!(
            "{}",
            self.style
                .bold(&format!("⚠ {reason}: {}", shorten(action, 160)))
        );
        print!("  ¿Permitir? [s = sí, t = sí y no volver a preguntar, N = no] ");
        let _ = std::io::stdout().flush();
        match read_line_async().await.as_deref().map(str::trim) {
            Some("s") | Some("S") | Some("y") => true,
            Some("t") | Some("T") => {
                self.always.store(true, Ordering::Relaxed);
                true
            }
            _ => false,
        }
    }
}

const AYUDA: &str = "Comandos:\n  /ayuda          esta ayuda\n  /nuevo          empieza otra conversación (olvida el historial)\n  /modelo [m]     muestra o cambia el modelo\n  /uso            tokens gastados en esta sesión\n  /coste          coste en dólares de esta sesión y presupuesto\n  /compactar      resume la conversación para liberar contexto\n  /deshacer       revierte los archivos del último turno del agente (/rehacer lo reaplica)\n  /recuerda <t>   guarda una decisión en la memoria del proyecto (/memoria la muestra, /olvida <n> borra)\n  /plan           modo plan: solo lee y propone (/construir vuelve)\n  @archivo        adjunta un archivo al mensaje\n  !orden          ejecuta una orden y adjunta su salida al próximo mensaje\n  /salir          termina (también Ctrl-D)\nUna línea que acaba en \\ continúa en la siguiente. Ctrl-C interrumpe al agente.";

/// Persiste en SQLite los mensajes nuevos de cada vuelta.
struct Persist {
    store: Store,
    session: Option<i64>,
    saved: usize,
    model: String,
}

impl Persist {
    fn save(&mut self, title: &str, transcript: &[Message]) {
        let sid = match self.session {
            Some(s) => s,
            None => match self.store.create_session(&self.model, &shorten(title, 80)) {
                Ok(s) => {
                    self.session = Some(s);
                    s
                }
                Err(e) => {
                    tracing::warn!("no se pudo guardar la sesión: {e}");
                    return;
                }
            },
        };
        for m in transcript.iter().skip(self.saved) {
            if let Ok(v) = serde_json::to_value(m)
                && let Err(e) = self.store.append_event(sid, "mensaje", &v)
            {
                tracing::warn!("no se pudo guardar un mensaje: {e}");
            }
        }
        self.saved = transcript.len();
    }
}

/// Mensajes de la última sesión del directorio.
fn load_last(store: &Store) -> Option<(i64, Vec<Message>)> {
    let row = store.sessions(1).ok()?.into_iter().next()?;
    Some((row.id, load_session(store, row.id)?))
}

/// Mensajes de una sesión guardada; `None` si no tiene ninguno.
fn load_session(store: &Store, id: i64) -> Option<Vec<Message>> {
    let msgs: Vec<Message> = store
        .events(id)
        .ok()?
        .into_iter()
        .filter(|e| e.kind == "mensaje")
        .filter_map(|e| serde_json::from_value(e.payload).ok())
        .collect();
    (!msgs.is_empty()).then_some(msgs)
}

/// Modelos para `/modelos`: el actual primero, luego los de las preferencias y los de cada
/// proveedor, sin vacíos ni repetidos y en orden alfabético.
fn model_choices(cfg: &Config, current: &str) -> Vec<String> {
    let mut rest: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let candidatos = std::iter::once(cfg.preferences.model.as_deref())
        .chain(cfg.providers.values().map(|p| p.model.as_deref()));
    for m in candidatos.flatten() {
        if !m.is_empty() && m != current {
            rest.insert(m.to_string());
        }
    }
    let mut out = vec![];
    if !current.is_empty() {
        out.push(current.to_string());
    }
    out.extend(rest);
    out
}

/// Lo común a `pcode chat` y `pcode tui`: agente (sin observador ni aprobador), modelo,
/// historial (si `--continuar`) y persistencia.
struct Prepared {
    agent: Agent,
    model: String,
    history: Vec<Message>,
    persist: Persist,
    resumed: Option<(i64, usize)>,
    theme: Option<String>,
    /// Capturar el ratón en la TUI (`[preferencias] raton`).
    mouse: bool,
    /// Modo vi en la entrada de la TUI (`[preferencias] modo_vi`).
    vi: bool,
    /// Avisos al arrancar (servidores MCP que no se pudieron usar…).
    notices: Vec<String>,
    /// Nombres de los agentes propios de `.pcode/agentes` (para `@agente tarea`).
    agents: Vec<String>,
    /// Precio del modelo (`[precios.<modelo>]`), si está configurado.
    price: Option<Price>,
    /// Presupuesto de la sesión en dólares (`[preferencias] presupuesto`), si está configurado.
    budget_usd: Option<f64>,
    /// Elementos de la línea de estado (`[preferencias] estado`), sin interpretar.
    status: Vec<String>,
    /// Precios de entrada y de salida por millón de tokens (`[preferencias] precio_entrada` y `precio_salida`).
    prices: Option<(f64, f64)>,
}

/// Línea de `/coste`.
fn cost_line(spent: f64, price: Option<&pcode_models::Price>, budget: Option<f64>) -> String {
    if price.is_none() {
        return "Sin precio para este modelo: añade [precios.<modelo>] (entrada, salida y cache en $ por millón)".to_string();
    }
    match budget {
        None => format!("Coste de la sesión: ${spent:.4}"),
        Some(b) => {
            let pct = if b > 0.0 {
                (spent / b * 100.0).round() as i64
            } else {
                0
            };
            format!("Coste de la sesión: ${spent:.4} de ${b:.2} ({pct} %)")
        }
    }
}

async fn prepare(a: &ChatArgs) -> anyhow::Result<Prepared> {
    let (cfg, _) = Config::load_layered(&a.config)?;
    let sel = build_provider(&cfg, a.provider.as_deref())?;
    let model = pick_model(a.model.as_deref(), &cfg, &sel);
    let root = std::env::current_dir()?;
    let sys = system_prompt(&cfg, &root);
    crate::run::ensure_state_dir(&root).context("no se pudo crear .pcode")?;
    let audit = AuditLog::open(&root.join(".pcode/audit.jsonl"))?;
    let store = Store::open(&root.join(".pcode/pcode.db"))?;
    let mut persist = Persist {
        store,
        session: None,
        saved: 0,
        model: model.clone(),
    };
    let mut history: Vec<Message> = vec![];
    let mut resumed = None;
    let mut retomada = None;
    if let Some(id) = a.session {
        match load_session(&persist.store, id) {
            Some(msgs) => retomada = Some((id, msgs)),
            None => {
                anyhow::bail!("no existe la sesión {id} en este proyecto (mira `pcode sesiones`)")
            }
        }
    } else if a.resume {
        retomada = load_last(&persist.store);
    }
    if let Some((sid, mut msgs)) = retomada
        && !msgs.is_empty()
    {
        if msgs.first().is_some_and(|m| m.role == Role::System) {
            msgs[0] = Message::system(sys.clone());
        }
        persist.session = Some(sid);
        persist.saved = msgs.len();
        resumed = Some((sid, msgs.len()));
        history = msgs;
    }
    let mut tools = pcode_tools::native_registry();
    tools
        .register(std::sync::Arc::new(pcode_tools::web::WebTool::default()))
        .expect("nombre de tool `web` único");
    // Las tools del LSP: los servidores arrancan la primera vez que se usan, no aquí.
    let lsp_overrides: std::collections::HashMap<String, Vec<String>> = cfg
        .lsp
        .iter()
        .filter(|(_, l)| !l.command.is_empty())
        .map(|(k, l)| (k.clone(), l.command.clone()))
        .collect();
    for t in pcode_tools::lsp_tools::lsp_tools_for(&root, lsp_overrides) {
        tools.register(t).expect("nombre único");
    }
    let (extra, mut notices) = crate::provider::mcp_tools(&cfg).await;
    let n_mcp = extra.len();
    let mcp_tokens: usize = extra
        .iter()
        .map(|t| pcode_tools::schema_tokens(&t.spec()))
        .sum();
    for t in extra {
        if let Err(e) = tools.register(t) {
            notices.push(format!("MCP: {e}"));
        }
    }
    if n_mcp > 0 {
        notices.push(format!(
            "{n_mcp} tools de MCP disponibles (~{mcp_tokens} tokens de esquema por petición{})",
            if mcp_tokens > crate::doctor::MCP_SCHEMA_WARN {
                "; son muchos: revisa `pcode mcp`"
            } else {
                ""
            }
        ));
    }
    let agentes = pcode_skills::load_agents(&agent_dirs(&root));
    let agent_names: Vec<String> = agentes.iter().map(|a| a.name.clone()).collect();
    if !agentes.is_empty() {
        let specs: Vec<pcode_core::SubagentSpec> = agentes
            .iter()
            .map(|a| pcode_core::SubagentSpec {
                name: a.name.clone(),
                description: a.description.clone(),
                model: a.model.clone(),
                tools: a.tools.clone(),
                read_only: a.read_only,
                prompt: a.prompt.clone(),
            })
            .collect();
        let delegar = pcode_core::DelegateTool::new(
            sel.provider.clone(),
            &tools,
            interactive_policy(&a.config),
            model.clone(),
            specs,
        );
        if let Err(e) = tools.register(Arc::new(delegar)) {
            notices.push(format!("delegar: {e}"));
        }
        notices.push(format!(
            "{} agentes propios: {}",
            agent_names.len(),
            agent_names.join(", ")
        ));
    }
    let price = cfg.price_for(&model).map(|p| Price {
        input: p.input,
        output: p.output,
        cache_read: p.cache_read,
    });
    let budget_usd = cfg.preferences.budget_usd;
    let agent = Agent::new(
        sel.provider.clone(),
        tools,
        interactive_policy(&a.config),
        Some(audit),
        AgentConfig {
            agent_id: "chat".into(),
            model: model.clone(),
            system_prompt: sys,
            budget: Budget {
                max_steps: a.max_steps,
                max_context_tokens: cfg
                    .preferences
                    .max_context_tokens
                    .unwrap_or(sel.context_limit),
                price,
                max_cost_usd: budget_usd,
                ..Default::default()
            },
            stop_hook: None,
        },
        ToolContext {
            root,
            timeout: Duration::from_secs(600),
        },
    )
    .with_checkpoints()
    .with_questions(pcode_core::AskMode::Interactive)
    .with_memory()
    .with_context_tool()
    .with_tool_search(pcode_tools::catalog::DEFAULT_MAX_VISIBLE)
    .with_verify_reminder()
    .with_script_tool();
    Ok(Prepared {
        agent,
        model,
        history,
        persist,
        resumed,
        theme: cfg.preferences.theme.clone(),
        mouse: cfg.preferences.mouse.unwrap_or(false),
        vi: cfg.preferences.vi_mode.unwrap_or(false),
        notices,
        agents: agent_names,
        price,
        budget_usd,
        status: cfg.preferences.status.clone().unwrap_or_default(),
        prices: cfg.preferences.price_in.zip(cfg.preferences.price_out),
    })
}

/// Política del uso interactivo: la capa segura por defecto, la `[politica]` global del usuario y
/// la del proyecto (cada capa solo puede endurecer la anterior).
fn interactive_policy(project: &std::path::Path) -> Policy {
    let mut p = Policy::new(pcode_policy::Capabilities::interactive_defaults());
    if let Some(user) = pcode_config::user_config_path().filter(|u| u.is_file()) {
        p = p.child(crate::run::load_capabilities(&user));
    }
    p.child(crate::run::load_capabilities(project))
}

/// Conversaciones guardadas del proyecto para la barra lateral (las 20 últimas). Si la consulta
/// falla, lista vacía; si no se pueden leer los mensajes de una, cuenta cero.
fn saved_sessions(store: &Store, current: Option<i64>) -> Vec<pcode_tui::tree::SessionItem> {
    store
        .sessions(20)
        .unwrap_or_default()
        .into_iter()
        .map(|row| {
            let messages = store
                .events(row.id)
                .map(|evs| evs.iter().filter(|e| e.kind == "mensaje").count())
                .unwrap_or(0);
            pcode_tui::tree::SessionItem {
                id: row.id,
                title: row.task,
                messages,
                current: current == Some(row.id),
            }
        })
        .collect()
}

/// `pcode tui`: la interfaz a pantalla completa.
pub async fn tui(a: ChatArgs) -> anyhow::Result<i32> {
    let p = prepare(&a).await?;
    let sessions = saved_sessions(&p.persist.store, p.resumed.map(|r| r.0));
    let root = std::env::current_dir()?;
    let mut notices = p.notices;
    let status_items = match pcode_tui::status::parse_items(&p.status) {
        Ok(items) => items,
        Err(e) => {
            notices.push(e);
            Vec::new()
        }
    };
    let mut rutas = vec![root.join(".pcode/keybindings.toml")];
    if let Some(ruta) = pcode_config::user_config_path()
        .and_then(|u| u.parent().map(|c| c.join("keybindings.toml")))
    {
        rutas.push(ruta);
    }
    let keymap = match pcode_tui::keys::load_keymap(&rutas) {
        Ok(mapa) => mapa,
        Err(e) => {
            notices.push(format!("keybindings.toml: {e}"));
            pcode_tui::KeyMap::default_map()
        }
    };
    let (cfg, _) = Config::load_layered(&a.config)?;
    let ctx = crate::tui_extras::ExtraCtx {
        root: root.clone(),
        cfg: Config::load_layered(&a.config)?.0,
        config_path: a.config.clone(),
    };
    let models = model_choices(&cfg, &p.model);
    let persist = Arc::new(std::sync::Mutex::new(p.persist));
    let persist_turno = persist.clone();
    let on_turn: pcode_tui::OnTurn = Box::new(move |turn| {
        let mut persist = persist_turno.lock().unwrap();
        match turn {
            Some((user, transcript)) => persist.save(user, transcript),
            None => {
                if let Some(sid) = persist.session.take() {
                    let _ = persist.store.finish_session(sid, "chat");
                }
                persist.saved = 0;
            }
        }
    });
    let load_cb: pcode_tui::run::LoadSession = Box::new(move |id| {
        let mut persist = persist.lock().unwrap();
        let msgs = load_session(&persist.store, id)?;
        persist.session = Some(id);
        persist.saved = msgs.len();
        Some(msgs)
    });
    let custom = pcode_skills::load_commands(&command_dirs(&root));
    pcode_tui::run_tui(
        p.agent,
        pcode_tui::TuiOptions {
            custom,
            model: p.model,
            history: p.history,
            approve_all: a.approve_all,
            lang: pcode_tui::Lang::from_env(),
            theme: a
                .theme
                .as_deref()
                .and_then(|t| pcode_tui::Theme::by_name(t, std::env::var_os("NO_COLOR").is_some()))
                .or_else(|| {
                    p.theme.as_deref().and_then(|t| {
                        pcode_tui::Theme::by_name(t, std::env::var_os("NO_COLOR").is_some())
                    })
                })
                .unwrap_or_else(pcode_tui::Theme::from_env),
            notices,
            mouse: p.mouse,
            vi: p.vi,
            status_items,
            prices: p.prices,
            root,
            sessions,
            keymap,
            models,
            load_session: load_cb,
            extras: Box::new(move |name: &str, arg: &str| {
                crate::tui_extras::reply(&ctx, name, arg)
            }),
        },
        on_turn,
    )
    .await?;
    Ok(0)
}

/// Escribe una línea JSON en stdout (protocolo `--formato jsonl`).
fn emit_json(v: serde_json::Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

/// Traduce un evento del agente a una línea del protocolo `jsonl`.
fn agent_json(e: &AgentEvent) -> serde_json::Value {
    use serde_json::json;
    match e {
        AgentEvent::TextDelta(t) => json!({"tipo": "delta", "texto": t}),
        AgentEvent::Text(t) => json!({"tipo": "texto", "texto": t}),
        AgentEvent::Info(t) => json!({"tipo": "info", "texto": t}),
        AgentEvent::ToolCall { name, arguments } => {
            json!({"tipo": "tool", "nombre": name, "argumentos": arguments})
        }
        AgentEvent::ToolResult {
            name,
            is_error,
            content,
        } => {
            let cut: String = content.chars().take(8000).collect();
            json!({"tipo": "resultado", "nombre": name, "error": is_error, "contenido": cut})
        }
    }
}

/// Aprobaciones por el protocolo `jsonl`: emite `{"tipo":"aprobacion",…}` y espera en stdin
/// `{"aprobacion": id, "permitir": bool}`.
struct JsonApprover {
    next: std::sync::atomic::AtomicU64,
    answers: Arc<std::sync::Mutex<Answers>>,
    always: AtomicBool,
}

/// Respuestas de aprobación: las que esperan respuesta y las que llegaron antes de preguntarse
/// (un cliente rápido o un guion pueden adelantarse).
#[derive(Default)]
struct Answers {
    waiting: std::collections::HashMap<u64, tokio::sync::oneshot::Sender<bool>>,
    early: std::collections::HashMap<u64, bool>,
}

#[async_trait::async_trait]
impl Approver for JsonApprover {
    async fn ask(&self, action: &str, reason: &str) -> bool {
        if self.always.load(Ordering::Relaxed) {
            return true;
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = tokio::sync::oneshot::channel();
        {
            let mut a = self.answers.lock().unwrap();
            match a.early.remove(&id) {
                Some(allow) => {
                    let _ = tx.send(allow);
                }
                None => {
                    a.waiting.insert(id, tx);
                }
            }
        }
        emit_json(
            serde_json::json!({"tipo": "aprobacion", "id": id, "accion": action, "motivo": reason}),
        );
        // Sin respuesta en 30 minutos, se deniega.
        matches!(
            tokio::time::timeout(Duration::from_secs(1800), rx).await,
            Ok(Ok(true))
        )
    }
}

/// `pcode chat --formato jsonl`: cada línea de stdin es un mensaje (`{"mensaje": "…"}` o texto) o
/// una respuesta de aprobación; cada vuelta termina con `{"tipo":"fin",…}`.
async fn chat_jsonl(a: ChatArgs) -> anyhow::Result<i32> {
    let Prepared {
        agent,
        mut history,
        mut persist,
        notices,
        agents,
        ..
    } = prepare(&a).await?;
    for n in notices {
        emit_json(serde_json::json!({"tipo": "info", "texto": n}));
    }
    let answers = Arc::new(std::sync::Mutex::new(Answers::default()));
    let approver = Arc::new(JsonApprover {
        next: std::sync::atomic::AtomicU64::new(1),
        answers: answers.clone(),
        always: AtomicBool::new(a.approve_all),
    });
    let mut agent = agent
        .with_approver(approver)
        .with_observer(Arc::new(|e| emit_json(agent_json(e))));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    // Lector de stdin: reparte mensajes y respuestas de aprobación. Termina con EOF.
    std::thread::spawn(move || {
        while let Some(line) = read_line() {
            let line = line.trim().to_string();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<serde_json::Value>(&line) {
                Ok(v) if v.get("aprobacion").is_some() => {
                    let id = v["aprobacion"].as_u64().unwrap_or(0);
                    let allow = v["permitir"].as_bool().unwrap_or(false);
                    let mut a = answers.lock().unwrap();
                    match a.waiting.remove(&id) {
                        Some(s) => {
                            let _ = s.send(allow);
                        }
                        None => {
                            a.early.insert(id, allow);
                        }
                    }
                }
                Ok(v) if v.get("mensaje").is_some() => {
                    let _ = tx.send(v["mensaje"].as_str().unwrap_or_default().to_string());
                }
                _ => {
                    let _ = tx.send(line);
                }
            }
        }
    });
    let root = std::env::current_dir()?;
    if !a.prompt.is_empty() {
        let first = a.prompt.join(" ");
        if !local_json_command(&root, &first) {
            let texto = texto_con_mencion(&first, &agents);
            let imgs = pcode_tui::run::mentioned_images(&root, &texto);
            let r = agent
                .run_turn_with_images(history.clone(), &texto, imgs)
                .await;
            history = finish_json_turn(&first, r, &agent, &mut persist);
        }
    }
    while let Some(msg) = rx.recv().await {
        if local_json_command(&root, &msg) {
            continue;
        }
        let texto = texto_con_mencion(&msg, &agents);
        let full = pcode_tui::run::expand_message(&root, &texto, &[]);
        let imgs = pcode_tui::run::mentioned_images(&root, &texto);
        let r = agent
            .run_turn_with_images(history.clone(), &full, imgs)
            .await;
        history = finish_json_turn(&msg, r, &agent, &mut persist);
    }
    if let Some(sid) = persist.session {
        let _ = persist.store.finish_session(sid, "chat");
    }
    Ok(0)
}

/// Órdenes que se resuelven sin el modelo en el protocolo JSONL (Studio): memoria del proyecto y
/// deshacer/rehacer. Si `msg` es una, emite su texto y un `fin`, y devuelve `true`.
fn local_json_command(root: &std::path::Path, msg: &str) -> bool {
    let Some(cmd) = msg.trim().strip_prefix('/') else {
        return false;
    };
    let lang = pcode_tui::i18n::Lang::Es;
    let local = pcode_tui::run::memory_command(root, cmd, lang).or_else(|| match cmd.trim() {
        "deshacer" | "undo" => Some(pcode_tui::run::undo_redo(root, false, lang)),
        "rehacer" | "redo" => Some(pcode_tui::run::undo_redo(root, true, lang)),
        _ => None,
    });
    let Some(text) = local else {
        return false;
    };
    emit_json(serde_json::json!({"tipo": "texto", "texto": text}));
    emit_json(
        serde_json::json!({"tipo": "fin", "problema": null, "entrada": 0, "salida": 0, "cambios": []}),
    );
    true
}

fn finish_json_turn(
    user: &str,
    r: pcode_core::RunReport,
    agent: &Agent,
    persist: &mut Persist,
) -> Vec<Message> {
    let problem = match &r.outcome {
        Outcome::Done { .. } => None,
        Outcome::Failed(m) => Some(m.clone()),
        Outcome::BudgetExhausted => Some("presupuesto del mensaje agotado".to_string()),
        Outcome::Stuck(m) => Some(format!("atascado: {m}")),
    };
    emit_json(serde_json::json!({
        "tipo": "fin",
        "problema": problem,
        "entrada": r.usage.input_tokens,
        "salida": r.usage.output_tokens,
        "cambios": changes_json(&agent.turn_changes()),
    }));
    persist.save(user, &r.transcript);
    r.transcript
}

/// Cambios de un turno para el protocolo JSON (`ruta`, `mas`, `menos`, `creado`, `borrado`).
fn changes_json(c: &[pcode_core::FileChange]) -> serde_json::Value {
    c.iter()
        .map(|f| {
            serde_json::json!({
                "ruta": f.path,
                "mas": f.added,
                "menos": f.removed,
                "creado": f.created,
                "borrado": f.deleted,
            })
        })
        .collect()
}

/// Carpetas de órdenes propias: la global y la del proyecto (la del proyecto manda).
fn command_dirs(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(cfg) = pcode_config::user_config_path()
        && let Some(dir) = cfg.parent()
    {
        dirs.push(dir.join("ordenes"));
    }
    dirs.push(root.join(".pcode").join("ordenes"));
    dirs
}

/// Carpetas de agentes propios: la global y la del proyecto (la del proyecto manda).
fn agent_dirs(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(cfg) = pcode_config::user_config_path()
        && let Some(dir) = cfg.parent()
    {
        dirs.push(dir.join("agentes"));
    }
    dirs.push(root.join(".pcode").join("agentes"));
    dirs
}

/// `@agente tarea` al principio del mensaje: devuelve el agente (si existe en `names`) y la tarea.
fn agent_mention(msg: &str, names: &[String]) -> Option<(String, String)> {
    let resto = msg.strip_prefix('@')?;
    let (nombre, tarea) = resto.split_once(' ')?;
    if !names.iter().any(|n| n == nombre) {
        return None;
    }
    Some((nombre.to_string(), tarea.trim().to_string()))
}

/// Texto que se envía al agente: si el mensaje menciona a un agente propio, le encarga la tarea
/// con la tool `delegar`; si no, el mensaje tal cual.
fn texto_con_mencion(msg: &str, names: &[String]) -> String {
    match agent_mention(msg, names) {
        Some((n, t)) => {
            format!("Delega esta tarea en el agente «{n}» con la tool `delegar`: {t}")
        }
        None => msg.to_string(),
    }
}

/// Texto de `/ayuda` con las órdenes propias.
fn custom_help(custom: &[pcode_skills::CustomCommand]) -> String {
    if custom.is_empty() {
        return String::new();
    }
    let lineas: Vec<String> = custom
        .iter()
        .map(|c| format!("  /{}  {}", c.name, c.description))
        .collect();
    format!("Órdenes del proyecto:\n{}", lineas.join("\n"))
}

/// Ejecuta el chat y devuelve el código de salida.
pub async fn chat(a: ChatArgs) -> anyhow::Result<i32> {
    if a.format == "jsonl" {
        return chat_jsonl(a).await;
    }
    let style = Style::detect();
    let interactive = std::io::stdin().is_terminal();
    let Prepared {
        agent,
        model,
        mut history,
        mut persist,
        resumed,
        notices,
        agents,
        price,
        budget_usd,
        ..
    } = prepare(&a).await?;
    // Coste acumulado de la sesión y si ya se dio el aviso del 80 %.
    let mut spent = 0.0_f64;
    let mut avisado = false;
    for n in &notices {
        eprintln!("{}", style.dim(&format!("· {n}")));
    }
    if a.resume || a.session.is_some() {
        match resumed {
            Some((sid, n)) => println!(
                "{}",
                style.dim(&format!("Retomando la sesión {sid} ({n} mensajes)"))
            ),
            None => println!(
                "{}",
                style.dim("No hay conversación previa: empiezo una nueva.")
            ),
        }
    }
    let approver = Arc::new(TerminalApprover {
        always: AtomicBool::new(a.approve_all),
        interactive,
        style,
    });
    let observer_style = style;
    let mut agent = agent
        .with_approver(approver)
        .with_observer(Arc::new(move |e| render(observer_style, e)));

    if interactive {
        println!(
            "{}",
            style.bold(&format!(
                "PublicCode · {model} · /ayuda para ver los comandos"
            ))
        );
    }
    let mut total = Usage::default();
    let mut current_model = model;
    let mut first = if a.prompt.is_empty() {
        None
    } else {
        Some(a.prompt.join(" "))
    };
    let mut exit_code = 0;
    let root = std::env::current_dir()?;
    let custom = pcode_skills::load_commands(&command_dirs(&root));
    let mut shell_context: Vec<String> = vec![];
    loop {
        let input = match first.take() {
            Some(p) => p,
            None => {
                if interactive {
                    print!("{} ", style.bold("›"));
                    let _ = std::io::stdout().flush();
                }
                let Some(mut line) = read_line_async().await else {
                    break;
                };
                while line.ends_with('\\') {
                    line.pop();
                    line.push('\n');
                    let Some(next) = read_line_async().await else {
                        break;
                    };
                    line.push_str(&next);
                }
                line
            }
        };
        let input = input.trim().to_string();
        if input.is_empty() {
            continue;
        }
        if let Some(cmd) = input.strip_prefix('!') {
            let cmd = cmd.trim();
            let out = pcode_tools::shell_command(cmd)
                .current_dir(&root)
                .stdin(std::process::Stdio::null())
                .output()
                .await;
            let text = match out {
                Ok(o) => format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                ),
                Err(e) => e.to_string(),
            };
            print!("{text}");
            println!(
                "{}",
                style.dim("· La salida irá como contexto en tu próximo mensaje.")
            );
            let cut: String = text.chars().take(20_000).collect();
            shell_context.push(format!("$ {cmd}\n```\n{cut}\n```"));
            continue;
        }
        // Texto que va al agente si el comando es una orden propia.
        let mut texto_orden: Option<String> = None;
        // Si la orden fija un modelo, solo vale para esta vuelta.
        let mut modelo_orden = false;
        if let Some(cmd) = input.strip_prefix('/') {
            let (name, arg) = cmd.split_once(' ').unwrap_or((cmd, ""));
            match name {
                "salir" | "exit" | "quit" => break,
                "ayuda" | "help" => {
                    println!("{AYUDA}");
                    let propias = custom_help(&custom);
                    if !propias.is_empty() {
                        println!("{propias}");
                    }
                }
                "nuevo" | "new" => {
                    history.clear();
                    persist.session = None;
                    persist.saved = 0;
                    println!("{}", style.dim("Conversación nueva."));
                }
                "modelo" | "model" => {
                    if arg.trim().is_empty() {
                        println!("{current_model}");
                    } else {
                        current_model = arg.trim().to_string();
                        agent.set_model(current_model.clone());
                        println!("{}", style.dim(&format!("Modelo: {current_model}")));
                    }
                }
                "plan" => {
                    agent.set_read_only(true);
                    println!(
                        "{}",
                        style.bold(
                            "◆ Modo plan: el agente solo lee y propone. /construir para volver."
                        )
                    );
                }
                "construir" | "build" | "normal" => {
                    agent.set_read_only(false);
                    println!("{}", style.dim("▶ Modo normal."));
                }
                "compactar" | "compact" => {
                    let before = history.len();
                    history = agent.compact(history).await;
                    if history.len() == before {
                        println!(
                            "{}",
                            style.dim("No hay bastante conversación para compactar.")
                        );
                    }
                    persist.saved = 0;
                    persist.session = None;
                    persist.save("(compactada)", &history);
                }
                "uso" | "usage" => println!(
                    "{} tokens de entrada ({} de caché) · {} de salida",
                    total.input_tokens, total.cached_input_tokens, total.output_tokens
                ),
                "coste" | "cost" => println!("{}", cost_line(spent, price.as_ref(), budget_usd)),
                "recuerda" | "remember" | "memoria" | "memory" | "olvida" | "forget" => println!(
                    "{}",
                    pcode_tui::run::memory_command(&root, cmd, pcode_tui::i18n::Lang::Es)
                        .unwrap_or_default()
                ),
                "deshacer" | "undo" => println!(
                    "{}",
                    pcode_tui::run::undo_redo(&root, false, pcode_tui::i18n::Lang::Es)
                ),
                "rehacer" | "redo" => println!(
                    "{}",
                    pcode_tui::run::undo_redo(&root, true, pcode_tui::i18n::Lang::Es)
                ),
                _ => match custom.iter().find(|c| c.name == name) {
                    Some(c) => {
                        if c.plan {
                            agent.set_read_only(true);
                            println!(
                                "{}",
                                style.bold(
                                    "◆ Modo plan: el agente solo lee y propone. /construir para volver."
                                )
                            );
                        }
                        if let Some(m) = &c.model {
                            agent.set_model(m.clone());
                            modelo_orden = true;
                        }
                        texto_orden = Some(c.expand(arg));
                    }
                    None => println!("Comando desconocido: /{name}. Prueba /ayuda."),
                },
            }
            if texto_orden.is_none() {
                continue;
            }
        }
        if let Some(b) = budget_usd
            && budget_state(spent, b) == BudgetState::Stop
        {
            println!(
                "{}",
                style.red(&format!(
                    "Presupuesto de la sesión agotado (${spent:.4} de ${b:.2}): sube `[preferencias] presupuesto` o empieza otra sesión"
                ))
            );
            continue;
        }
        let base = texto_orden.as_deref().unwrap_or(input.as_str());
        let texto = texto_con_mencion(base, &agents);
        let full = pcode_tui::run::expand_message(&root, &texto, &shell_context);
        shell_context.clear();
        let imgs = pcode_tui::run::mentioned_images(&root, &texto);
        let turn = agent.run_turn_with_images(history.clone(), &full, imgs);
        let report = tokio::select! {
            r = turn => r,
            _ = tokio::signal::ctrl_c() => {
                if modelo_orden {
                    agent.set_model(current_model.clone());
                }
                println!("{}", style.red("\n✗ interrumpido"));
                continue;
            }
        };
        if modelo_orden {
            agent.set_model(current_model.clone());
        }
        total.add(&report.usage);
        if let Some(p) = &price {
            spent += cost_usd(&report.usage, p);
        }
        if let Some(b) = budget_usd
            && !avisado
            && budget_state(spent, b) == BudgetState::Warn
        {
            avisado = true;
            println!(
                "{}",
                style.red(&format!(
                    "Llevas el 80 % del presupuesto (${spent:.4} de ${b:.2})"
                ))
            );
        }
        match &report.outcome {
            Outcome::Done { .. } => {}
            Outcome::Failed(m) => {
                println!("{}", style.red(&format!("✗ {m}")));
                exit_code = 2;
            }
            Outcome::BudgetExhausted => {
                println!(
                    "{}",
                    style.red("✗ presupuesto del mensaje agotado: escribe «sigue» para continuar")
                );
                exit_code = 3;
            }
            Outcome::Stuck(m) => {
                println!(
                    "{}",
                    style.red(&format!("✗ atascado ({m}): prueba a darle otra pista"))
                );
                exit_code = 4;
            }
        }
        if !matches!(report.outcome, Outcome::Failed(_)) {
            exit_code = if matches!(report.outcome, Outcome::Done { .. }) {
                0
            } else {
                exit_code
            };
        }
        if interactive
            && let Some(n) =
                pcode_tui::run::changes_summary(pcode_tui::i18n::Lang::Es, &agent.turn_changes())
        {
            println!("{}", style.dim(&n));
        }
        history = report.transcript;
        persist.save(&input, &history);
    }
    if let Some(sid) = persist.session {
        let _ = persist.store.finish_session(sid, "chat");
    }
    Ok(exit_code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coste_linea_sin_precio() {
        assert!(cost_line(0.0, None, None).contains("[precios."));
    }

    #[test]
    fn coste_linea_con_presupuesto() {
        let p = Price {
            input: 3.0,
            output: 15.0,
            cache_read: None,
        };
        assert!(cost_line(1.0, Some(&p), Some(4.0)).contains("$1.0000 de $4.00 (25 %)"));
    }

    fn orden(name: &str, description: &str) -> pcode_skills::CustomCommand {
        pcode_skills::CustomCommand {
            name: name.to_string(),
            description: description.to_string(),
            model: None,
            plan: false,
            template: "plantilla".to_string(),
        }
    }

    #[test]
    fn custom_help_vacia_sin_ordenes() {
        assert_eq!(custom_help(&[]), "");
    }

    #[test]
    fn custom_help_lista_las_ordenes() {
        let texto = custom_help(&[orden("revisar", "Revisa")]);
        assert!(texto.contains("/revisar  Revisa"), "{texto}");
    }

    #[test]
    fn selector_modelos_sin_repetidos_y_actual_primero() {
        let cfg: Config = toml::from_str(
            "[preferencias]\nmodelo = \"p\"\n[proveedores.a]\ntipo = \"openai\"\nurl = \"http://x\"\nmodelo = \"m1\"\n[proveedores.b]\ntipo = \"openai\"\nurl = \"http://x\"\nmodelo = \"m0\"\n",
        )
        .unwrap();
        assert_eq!(model_choices(&cfg, "actual"), ["actual", "m0", "m1", "p"]);
        assert_eq!(model_choices(&cfg, "m1"), ["m1", "m0", "p"]);
    }

    #[test]
    fn selector_carga_una_sesion_guardada() {
        let store = Store::open_in_memory().unwrap();
        let sid = store.create_session("m", "tarea").unwrap();
        let v1 = serde_json::to_value(Message::user("hola")).unwrap();
        let v2 = serde_json::to_value(Message::assistant("qué tal")).unwrap();
        store.append_event(sid, "mensaje", &v1).unwrap();
        store.append_event(sid, "mensaje", &v2).unwrap();
        store
            .append_event(sid, "otro", &serde_json::json!({"x": 1}))
            .unwrap();
        assert_eq!(load_session(&store, sid).unwrap().len(), 2);
        assert!(load_session(&store, 9999).is_none());
    }

    #[test]
    fn agent_mention_reconoce_el_agente() {
        assert_eq!(
            agent_mention("@rev mira a.rs", &["rev".to_string()]),
            Some(("rev".to_string(), "mira a.rs".to_string()))
        );
    }

    #[test]
    fn agent_mention_ignora_archivos() {
        assert_eq!(
            agent_mention("@src/a.rs explica", &["rev".to_string()]),
            None
        );
    }

    #[test]
    fn agent_mention_sin_tarea() {
        assert_eq!(agent_mention("@rev", &["rev".to_string()]), None);
    }
}
