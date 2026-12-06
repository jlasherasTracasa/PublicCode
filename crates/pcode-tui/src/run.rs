//! Bucle real de la TUI: terminal (modo raw y pantalla alternativa), teclado en un hilo, el agente
//! en una tarea y las aprobaciones por canal. Todo llega a [`App::update`] como [`Event`].
use crate::app::{App, Command, Event};
use crate::i18n::{Lang, t};
use crate::render::render;
use crate::theme::Theme;
use pcode_core::{Agent, Approver, Outcome, RunReport};
use pcode_models::Message;
use ratatui::crossterm::event::{self, Event as TermEvent, KeyEventKind};
use ratatui::layout::Rect;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::{Mutex, mpsc, oneshot};

/// Opciones de arranque.
pub struct TuiOptions {
    /// Modelo (solo para mostrarlo).
    pub model: String,
    /// Historial con el que empezar (p. ej. `--continuar`).
    pub history: Vec<Message>,
    /// Aprobar sin preguntar.
    pub approve_all: bool,
    /// Idioma.
    pub lang: Lang,
    /// Tema.
    pub theme: Theme,
    /// Avisos que se muestran al empezar (servidores MCP que fallaron…).
    pub notices: Vec<String>,
    /// Capturar el ratón (rueda y clic).
    pub mouse: bool,
    /// Modo vi en la entrada.
    pub vi: bool,
    /// Elementos de la línea de estado; vacío = la de siempre.
    pub status_items: Vec<crate::status::StatusItem>,
    /// Precio de entrada y de salida, en dólares por millón de tokens (para el elemento `coste`).
    pub prices: Option<(f64, f64)>,
    /// Raíz del proyecto (para `@archivo` y `!orden`).
    pub root: std::path::PathBuf,
    /// Conversaciones guardadas del proyecto.
    pub sessions: Vec<crate::tree::SessionItem>,
    /// Atajos.
    pub keymap: crate::keys::KeyMap,
    /// Modelos para `/modelos`.
    pub models: Vec<String>,
    /// Carga una conversación guardada (para `/sesiones`).
    pub load_session: LoadSession,
    /// Resuelve las órdenes externas.
    pub extras: Extras,
    /// Órdenes propias del proyecto
    pub custom: Vec<pcode_skills::CustomCommand>,
}

/// Respuesta a una orden externa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// Texto que se muestra como aviso.
    Info(String),
    /// Mensaje que se envía al agente: `label` es lo que se ve en la conversación y `text` lo que recibe el modelo.
    Prompt { label: String, text: String },
}

/// Resuelve una orden externa: recibe el nombre (en español) y el argumento.
pub type Extras = Box<dyn FnMut(&str, &str) -> Reply + Send>;

/// Aplica la respuesta al estado; devuelve `(label, text)` si hay que lanzar un turno con `text`.
pub fn apply_reply(app: &mut App, reply: Reply) -> Option<(String, String)> {
    match reply {
        Reply::Info(s) => {
            app.entries.push(crate::Entry::Info(s));
            None
        }
        Reply::Prompt { label, text } => {
            if app.busy {
                app.entries
                    .push(crate::Entry::Info(t(app.lang, "wait").into()));
                return None;
            }
            app.entries.push(crate::Entry::User(label.clone()));
            app.busy = true;
            app.scroll = 0;
            Some((label, text))
        }
    }
}

/// Rama actual del repositorio git de `root` (`None` si no es un repositorio).
pub fn git_branch(root: &std::path::Path) -> Option<String> {
    let salida = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()?;
    if !salida.status.success() {
        return None;
    }
    let rama = String::from_utf8_lossy(&salida.stdout).trim().to_string();
    (!rama.is_empty()).then_some(rama)
}

/// Archivos del proyecto: con git, los versionados y los nuevos no ignorados; si no, un recorrido
/// que salta `.git`, `target` y `node_modules` (como mucho 20 000).
pub fn project_files(root: &std::path::Path) -> Vec<String> {
    let git = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output();
    if let Ok(o) = git
        && o.status.success()
    {
        let mut v: Vec<String> = String::from_utf8_lossy(&o.stdout)
            .split('\0')
            .filter(|x| !x.is_empty())
            .map(String::from)
            .collect();
        v.sort();
        v.dedup();
        return v;
    }
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            match e.file_type() {
                Ok(t) if t.is_dir() => {
                    if !matches!(name.as_str(), ".git" | "target" | "node_modules" | ".pcode") {
                        stack.push(e.path());
                    }
                }
                Ok(t) if t.is_file() => {
                    if let Ok(r) = e.path().strip_prefix(root) {
                        out.push(r.to_string_lossy().replace('\\', "/"));
                    }
                    if out.len() >= 20_000 {
                        return out;
                    }
                }
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// Resumen de los archivos que tocó un turno: «✎ 2 archivos · a.rs +3 −1 · b.rs nuevo · /deshacer…».
pub fn changes_summary(lang: Lang, changes: &[pcode_core::FileChange]) -> Option<String> {
    if changes.is_empty() {
        return None;
    }
    let mut parts = vec![format!("✎ {} {}", changes.len(), t(lang, "files"))];
    for c in changes.iter().take(6) {
        let mut p = c.path.clone();
        if c.created {
            p.push_str(&format!(" {}", t(lang, "new_file")));
        } else if c.deleted {
            p.push_str(&format!(" {}", t(lang, "deleted_file")));
        }
        if c.added > 0 {
            p.push_str(&format!(" +{}", c.added));
        }
        if c.removed > 0 {
            p.push_str(&format!(" −{}", c.removed));
        }
        parts.push(p);
    }
    if changes.len() > 6 {
        parts.push("…".into());
    }
    parts.push(t(lang, "undo_hint").into());
    Some(parts.join(" · "))
}

/// `recuerda <texto>`, `memoria` y `olvida <n>` (sin la barra): ejecuta la orden sobre la memoria del
/// proyecto y devuelve el texto para mostrar; `None` si no es una orden de memoria.
pub fn memory_command(root: &std::path::Path, cmd: &str, lang: Lang) -> Option<String> {
    use pcode_core::memory;
    let (name, arg) = cmd.trim().split_once(' ').unwrap_or((cmd.trim(), ""));
    let arg = arg.trim();
    Some(match name {
        "recuerda" | "remember" if arg.is_empty() => t(lang, "memory_usage").into(),
        "recuerda" | "remember" => match memory::remember(root, arg, false) {
            Ok(n) => format!("{} {n}", t(lang, "remembered")),
            Err(e) => format!("✗ {e}"),
        },
        "memoria" | "memory" => {
            let notes = memory::notes(root);
            if notes.is_empty() {
                t(lang, "memory_empty").into()
            } else {
                let mut s = format!("{} ({}):", t(lang, "memory_title"), memory::MEMORY_FILE);
                for (i, n) in notes.iter().enumerate() {
                    s.push_str(&format!("\n  {}. {n}", i + 1));
                }
                s
            }
        }
        "olvida" | "forget" => match arg.parse::<usize>() {
            Ok(n) if n > 0 => match memory::forget(root, n) {
                Ok(Some(old)) => format!("{} {old}", t(lang, "forgotten")),
                Ok(None) => t(lang, "memory_usage").into(),
                Err(e) => format!("✗ {e}"),
            },
            _ => t(lang, "memory_usage").into(),
        },
        _ => return None,
    })
}

/// Deshace (o rehace) el último turno del agente en `root` y devuelve el texto para mostrar.
pub fn undo_redo(root: &std::path::Path, redo: bool, lang: Lang) -> String {
    let mut cp = pcode_core::Checkpoints::open(root);
    let r = if redo { cp.redo() } else { cp.undo() };
    match r {
        Ok(Some(turn)) => format!(
            "{} «{}» · {} {}: {}",
            t(lang, if redo { "redone" } else { "undone" }),
            turn.label,
            turn.files.len(),
            t(lang, "files"),
            turn.files.join(", ")
        ),
        Ok(None) => t(lang, if redo { "redo_none" } else { "undo_none" }).into(),
        Err(e) => format!("✗ {e}"),
    }
}

/// Revisión del último turno aplicado del proyecto (`Err` con el aviso si no cambió nada).
pub fn open_diff(root: &std::path::Path, lang: Lang) -> Result<crate::diff::DiffView, String> {
    let cp = pcode_core::Checkpoints::open(root);
    let Some(turno) = cp.list().into_iter().find(|x| !x.undone) else {
        return Err(t(lang, "no_changes").into());
    };
    let files = cp.changes(turno.turn);
    let Some(primero) = files.first() else {
        return Err(t(lang, "no_changes").into());
    };
    let diff = cp.file_diff(turno.turn, &primero.path).unwrap_or_default();
    let mut view = crate::diff::DiffView::new(turno.turn, files);
    view.diff = diff;
    Ok(view)
}

/// Añade al mensaje el contenido de los `@archivo` mencionados (hasta 100 KB cada uno) y las
/// salidas de `!orden` pendientes.
pub fn expand_message(root: &std::path::Path, text: &str, shell: &[String]) -> String {
    let mut out = text.to_string();
    for (cmd_out, i) in shell.iter().zip(1..) {
        if i == 1 {
            out.push_str("\n\n# Salidas de órdenes que ejecuté\n");
        }
        out.push_str(cmd_out);
        out.push('\n');
    }
    let mut seen = std::collections::BTreeSet::new();
    for m in crate::app::mentions(text) {
        if !seen.insert(m.clone()) {
            continue;
        }
        // Las imágenes no se pegan como texto: viajan como adjuntos (`mentioned_images`).
        if pcode_models::image::media_type_for(std::path::Path::new(&m)).is_some() {
            continue;
        }
        let Ok(p) = pcode_tools::resolve_in_root(root, &m) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let mut body = String::from_utf8_lossy(&bytes).into_owned();
        if body.len() > 100_000 {
            let mut cut = 100_000;
            while !body.is_char_boundary(cut) {
                cut -= 1;
            }
            body.truncate(cut);
            body.push_str("\n[… recortado]");
        }
        out.push_str(&format!("\n\n# Archivo {m}\n```\n{body}\n```"));
    }
    out
}

/// Imágenes mencionadas con `@ruta` (png, jpg, gif, webp) dentro de `root`.
pub fn mentioned_images(root: &std::path::Path, text: &str) -> Vec<pcode_models::ImagePart> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = vec![];
    for m in crate::app::mentions(text) {
        if !seen.insert(m.clone()) {
            continue;
        }
        let Some(media) = pcode_models::image::media_type_for(std::path::Path::new(&m)) else {
            continue;
        };
        let Ok(p) = pcode_tools::resolve_in_root(root, &m) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        if let Ok(img) = pcode_models::ImagePart::from_bytes(media, &bytes) {
            out.push(img);
        }
    }
    out
}

/// Se llama al terminar cada vuelta con el mensaje del usuario y la transcripción completa
/// (para guardarla). Con `None` se empieza una conversación nueva.
pub type OnTurn = Box<dyn FnMut(Option<(&str, &[Message])>) + Send>;

/// Carga los mensajes de una conversación guardada (y la deja como conversación en curso).
pub type LoadSession = Box<dyn FnMut(i64) -> Option<Vec<Message>> + Send>;

/// Entradas de la transcripción para un historial ya guardado.
pub fn entries_of(history: &[Message]) -> Vec<crate::Entry> {
    history
        .iter()
        .filter_map(|m| match m.role {
            pcode_models::Role::User => Some(crate::Entry::User(m.content.clone())),
            pcode_models::Role::Assistant if !m.content.is_empty() => {
                Some(crate::Entry::Assistant {
                    text: m.content.clone(),
                    done: true,
                })
            }
            _ => None,
        })
        .collect()
}

enum Msg {
    Ui(Event),
    Turn(String, RunReport),
    Compacted(Vec<Message>),
    Shell(String, String, bool),
}

/// Aprobador que pregunta en la TUI.
struct TuiApprover {
    tx: mpsc::UnboundedSender<Msg>,
    pending: Arc<std::sync::Mutex<Option<oneshot::Sender<bool>>>>,
    always: Arc<AtomicBool>,
}

#[async_trait::async_trait]
impl Approver for TuiApprover {
    async fn ask(&self, action: &str, reason: &str) -> bool {
        if self.always.load(Ordering::Relaxed) {
            return true;
        }
        let (tx, rx) = oneshot::channel();
        *self.pending.lock().unwrap() = Some(tx);
        let _ = self.tx.send(Msg::Ui(Event::Approval {
            action: action.to_string(),
            reason: reason.to_string(),
        }));
        rx.await.unwrap_or(false)
    }
}

fn problem(lang: Lang, r: &RunReport) -> Option<String> {
    match &r.outcome {
        Outcome::Done { .. } => None,
        Outcome::Failed(m) => Some(format!("✗ {m}")),
        Outcome::BudgetExhausted => Some(t(lang, "budget").into()),
        Outcome::Stuck(_) => Some(t(lang, "stuck").into()),
    }
}

/// Arranca la TUI con `agent` hasta que el usuario sale. Restaura la terminal al salir y también
/// si hay un pánico.
pub async fn run_tui(agent: Agent, opts: TuiOptions, mut on_turn: OnTurn) -> std::io::Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Msg>();
    let pending = Arc::new(std::sync::Mutex::new(None));
    let always = Arc::new(AtomicBool::new(opts.approve_all));
    let mouse = opts.mouse;
    let obs_tx = tx.clone();
    let agent = agent
        .with_observer(Arc::new(move |e| {
            let _ = obs_tx.send(Msg::Ui(Event::Agent(e.clone())));
        }))
        .with_approver(Arc::new(TuiApprover {
            tx: tx.clone(),
            pending: pending.clone(),
            always: always.clone(),
        }));
    let context_limit = agent.context_limit();
    let agent = Arc::new(Mutex::new(agent));

    let mut app = App::new(opts.lang, opts.theme, opts.model);
    app.context_limit = context_limit;
    app.sessions = opts.sessions;
    app.keymap = opts.keymap;
    app.models = opts.models;
    app.custom = opts.custom;
    app.status_items = opts.status_items;
    app.prices = opts.prices;
    app.branch = git_branch(&opts.root);
    if opts.vi {
        app.vi = Some(crate::vi::Vi::new());
    }
    let hist = opts.root.join(".pcode/historial.jsonl");
    app.history = crate::history::load(&hist);
    let mut load_session = opts.load_session;
    let mut extras = opts.extras;
    for n in opts.notices {
        app.entries.push(crate::Entry::Info(format!("· {n}")));
    }
    let mut history = opts.history;
    let root = opts.root.clone();
    let mut shell_context: Vec<String> = vec![];
    {
        let (tx, root) = (tx.clone(), root.clone());
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(Msg::Ui(Event::Files(project_files(&root))));
        });
    }
    if history.len() > 1 {
        app.entries.extend(entries_of(&history));
    }

    // Teclado y ticks en un hilo: `poll` con tiempo máximo y una bandera para parar.
    let stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let (key_tx, key_stop, key_paused) = (tx.clone(), stop.clone(), paused.clone());
    let input = std::thread::spawn(move || {
        while !key_stop.load(Ordering::Relaxed) {
            if key_paused.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            match event::poll(Duration::from_millis(120)) {
                Ok(true) => match event::read() {
                    Ok(TermEvent::Key(k)) if k.kind != KeyEventKind::Release => {
                        let _ = key_tx.send(Msg::Ui(Event::Key(k)));
                    }
                    Ok(TermEvent::Paste(s)) => {
                        let _ = key_tx.send(Msg::Ui(Event::Paste(s)));
                    }
                    Ok(TermEvent::Mouse(m)) => match m.kind {
                        event::MouseEventKind::ScrollUp => {
                            let _ = key_tx.send(Msg::Ui(Event::Scroll(3)));
                        }
                        event::MouseEventKind::ScrollDown => {
                            let _ = key_tx.send(Msg::Ui(Event::Scroll(-3)));
                        }
                        event::MouseEventKind::Down(event::MouseButton::Left) => {
                            let _ = key_tx.send(Msg::Ui(Event::Click {
                                col: m.column,
                                row: m.row,
                            }));
                        }
                        _ => {}
                    },
                    _ => {}
                },
                Ok(false) => {
                    let _ = key_tx.send(Msg::Ui(Event::Tick));
                }
                Err(_) => break,
            }
        }
    });

    let mut term = ratatui::init();
    let _ = ratatui::crossterm::execute!(std::io::stdout(), event::EnableBracketedPaste);
    if mouse {
        let _ = ratatui::crossterm::execute!(std::io::stdout(), event::EnableMouseCapture);
    }
    let mut turn: Option<tokio::task::JoinHandle<()>> = None;
    let lang = app.lang;
    let result: std::io::Result<()> = async {
        term.draw(|f| render(&app, f))?;
        'outer: while let Some(msg) = rx.recv().await {
            let mut note: Option<String> = None;
            let ev = match msg {
                Msg::Ui(ev) => ev,
                Msg::Turn(user, report) => {
                    turn = None;
                    app.branch = git_branch(&root);
                    if let Ok(a) = agent.try_lock() {
                        let ch = a.turn_changes();
                        note = changes_summary(lang, &ch);
                        crate::side::merge_changes(&mut app.changes, &ch);
                        app.context_used = a.context_tokens();
                        app.context_limit = a.context_limit();
                    }
                    let ev = Event::TurnDone {
                        problem: problem(lang, &report),
                        usage: report.usage,
                    };
                    history = report.transcript;
                    on_turn(Some((&user, &history)));
                    ev
                }
                Msg::Shell(cmd, output, ok) => {
                    let cut: String = output.chars().take(20_000).collect();
                    shell_context.push(format!("$ {cmd}\n```\n{cut}\n```"));
                    Event::ShellDone {
                        command: cmd,
                        output,
                        ok,
                    }
                }
                Msg::Compacted(h) => {
                    turn = None;
                    if h.len() == history.len() {
                        app.entries
                            .push(crate::Entry::Info(t(lang, "nothing_to_compact").into()));
                    } else {
                        history = h;
                        on_turn(None);
                        on_turn(Some(("(compactada)", &history)));
                    }
                    Event::TurnDone {
                        problem: None,
                        usage: Default::default(),
                    }
                }
            };
            // Un clic se traduce a desplegar o plegar la tool que hay bajo el cursor (si hay una).
            let ev = match ev {
                Event::Click { col, row } => {
                    let size = term.size()?;
                    match crate::render::entry_at(
                        &app,
                        Rect::new(0, 0, size.width, size.height),
                        col,
                        row,
                    ) {
                        Some(i) => Event::ToggleEntry(i),
                        None => Event::Click { col, row },
                    }
                }
                otro => otro,
            };
            let n = app.history.len();
            for cmd in app.update(ev) {
                match cmd {
                    Command::Quit => break 'outer,
                    Command::EditInput => {
                        // El hilo de teclado se calla antes de soltar la terminal.
                        paused.store(true, Ordering::Relaxed);
                        tokio::time::sleep(Duration::from_millis(150)).await;
                        if mouse {
                            let _ = ratatui::crossterm::execute!(
                                std::io::stdout(),
                                event::DisableMouseCapture
                            );
                        }
                        ratatui::restore();
                        let argv = crate::editor::editor_argv(
                            std::env::var("VISUAL").ok().as_deref(),
                            std::env::var("EDITOR").ok().as_deref(),
                        );
                        let r = tokio::task::block_in_place(|| {
                            crate::editor::edit_text(&argv, &root.join(".pcode"), &app.input)
                        });
                        term = ratatui::init();
                        let _ = ratatui::crossterm::execute!(
                            std::io::stdout(),
                            event::EnableBracketedPaste
                        );
                        if mouse {
                            let _ = ratatui::crossterm::execute!(
                                std::io::stdout(),
                                event::EnableMouseCapture
                            );
                        }
                        term.clear()?;
                        paused.store(false, Ordering::Relaxed);
                        match r {
                            Ok(text) => {
                                app.update(Event::InputEdited(text));
                            }
                            Err(e) => app.entries.push(crate::Entry::Info(format!("✗ {e}"))),
                        }
                    }
                    Command::Copy(text) => {
                        use std::io::Write;
                        let mut out = std::io::stdout();
                        let _ = write!(out, "{}", crate::osc::osc52(&text));
                        let _ = out.flush();
                    }
                    Command::Resume(id) => {
                        if turn.is_some() {
                            app.entries.push(crate::Entry::Info(t(lang, "wait").into()));
                        } else {
                            match load_session(id) {
                                Some(msgs) => {
                                    history = msgs;
                                    app.entries = entries_of(&history);
                                    app.expanded.clear();
                                    app.title.clear();
                                    for s in app.sessions.iter_mut() {
                                        s.current = s.id == id;
                                    }
                                }
                                None => app
                                    .entries
                                    .push(crate::Entry::Info(t(lang, "unknown").into())),
                            }
                        }
                    }
                    Command::Send(text) => {
                        let full = expand_message(&root, &text, &shell_context);
                        shell_context.clear();
                        let imgs = mentioned_images(&root, &text);
                        let (agent, tx, h) = (agent.clone(), tx.clone(), history.clone());
                        turn = Some(tokio::spawn(async move {
                            let r = agent
                                .lock()
                                .await
                                .run_turn_with_images(h, &full, imgs)
                                .await;
                            let _ = tx.send(Msg::Turn(text, r));
                        }));
                    }
                    Command::Extra { name, arg } => {
                        if let Some((label, text)) = apply_reply(&mut app, extras(&name, &arg)) {
                            let (agent, tx, h) = (agent.clone(), tx.clone(), history.clone());
                            turn = Some(tokio::spawn(async move {
                                let r = agent.lock().await.run_turn(h, &text).await;
                                let _ = tx.send(Msg::Turn(label, r));
                            }));
                        }
                    }
                    Command::SetPlan(on) => {
                        if let Ok(mut a) = agent.try_lock() {
                            a.set_read_only(on);
                        }
                    }
                    Command::Custom { name, args } => {
                        if let Some(orden) = app.custom.iter().find(|c| c.name == name).cloned() {
                            // Una orden `plan` deja el agente en solo lectura, como `Command::SetPlan(true)`.
                            // Se aplica dentro del turno, con el agente ya bloqueado: así no hay forma
                            // de que el turno empiece sin el modo puesto.
                            let plan = orden.plan;
                            if plan {
                                app.plan = true;
                            }
                            let text = orden.expand(&args);
                            let full = expand_message(&root, &text, &shell_context);
                            shell_context.clear();
                            let (agent, tx, h) = (agent.clone(), tx.clone(), history.clone());
                            turn = Some(tokio::spawn(async move {
                                let mut a = agent.lock().await;
                                if plan {
                                    a.set_read_only(true);
                                }
                                let r = a.run_turn(h, &full).await;
                                drop(a);
                                let _ = tx.send(Msg::Turn(text, r));
                            }));
                        }
                    }
                    Command::Shell(cmd) => {
                        let (tx, root) = (tx.clone(), root.clone());
                        tokio::spawn(async move {
                            let mut c = pcode_tools::shell_command(&cmd);
                            c.current_dir(&root)
                                .stdin(std::process::Stdio::null())
                                .kill_on_drop(true);
                            let (output, ok) =
                                match tokio::time::timeout(Duration::from_secs(300), c.output())
                                    .await
                                {
                                    Ok(Ok(o)) => (
                                        format!(
                                            "{}{}",
                                            String::from_utf8_lossy(&o.stdout),
                                            String::from_utf8_lossy(&o.stderr)
                                        ),
                                        o.status.success(),
                                    ),
                                    Ok(Err(e)) => (e.to_string(), false),
                                    Err(_) => ("tiempo máximo (300 s) agotado".into(), false),
                                };
                            let _ = tx.send(Msg::Shell(cmd, output, ok));
                        });
                    }
                    Command::Cancel => {
                        if let Some(h) = turn.take() {
                            h.abort();
                        }
                        pending.lock().unwrap().take();
                        app.update(Event::Cancelled);
                    }
                    Command::Approve { allow, remember } => {
                        if remember {
                            always.store(true, Ordering::Relaxed);
                        }
                        if let Some(s) = pending.lock().unwrap().take() {
                            let _ = s.send(allow);
                        }
                    }
                    Command::SetModel(m) => {
                        if let Ok(mut a) = agent.try_lock() {
                            a.set_model(m);
                        }
                    }
                    Command::Compact => {
                        let (agent, tx, h) = (agent.clone(), tx.clone(), history.clone());
                        turn = Some(tokio::spawn(async move {
                            let out = agent.lock().await.compact(h).await;
                            let _ = tx.send(Msg::Compacted(out));
                        }));
                    }
                    Command::New => {
                        history.clear();
                        on_turn(None);
                    }
                    Command::Memory(cmd) => {
                        let text = memory_command(&root, &cmd, lang).unwrap_or_default();
                        app.entries.push(crate::Entry::Info(text));
                    }
                    Command::Undo { redo } => {
                        app.entries
                            .push(crate::Entry::Info(undo_redo(&root, redo, lang)));
                    }
                    Command::OpenDiff => match open_diff(&root, lang) {
                        Ok(view) => app.diff = Some(view),
                        Err(m) => app.entries.push(crate::Entry::Info(m)),
                    },
                    Command::LoadDiff { turn, path } => {
                        if let Some(view) = app.diff.as_mut() {
                            view.diff = pcode_core::Checkpoints::open(&root)
                                .file_diff(turn, &path)
                                .unwrap_or_default();
                        }
                    }
                    Command::RevertFile { turn, path } => {
                        let mut cp = pcode_core::Checkpoints::open(&root);
                        match cp.revert_file(turn, &path) {
                            Ok(true) => {
                                app.entries.push(crate::Entry::Info(format!(
                                    "{} {path}",
                                    t(lang, "reverted")
                                )));
                                if let Some(view) = app.diff.as_mut() {
                                    view.files = cp.changes(turn);
                                    view.selected =
                                        view.selected.min(view.files.len().saturating_sub(1));
                                    view.diff = view
                                        .files
                                        .get(view.selected)
                                        .and_then(|c| cp.file_diff(turn, &c.path))
                                        .unwrap_or_default();
                                }
                            }
                            Ok(false) => {}
                            Err(e) => app.entries.push(crate::Entry::Info(format!("✗ {e}"))),
                        }
                    }
                }
            }
            if app.history.len() > n {
                let _ = crate::history::append(&hist, app.history.last().unwrap());
            }
            if let Some(n) = note.take() {
                app.entries.push(crate::Entry::Info(n));
            }
            term.draw(|f| render(&app, f))?;
        }
        Ok(())
    }
    .await;

    if let Some(h) = turn.take() {
        h.abort();
    }
    stop.store(true, Ordering::Relaxed);
    let _ = ratatui::crossterm::execute!(std::io::stdout(), event::DisableBracketedPaste);
    if mouse {
        let _ = ratatui::crossterm::execute!(std::io::stdout(), event::DisableMouseCapture);
    }
    ratatui::restore();
    let _ = input.join();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rama_de_git_sin_repositorio_es_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(git_branch(dir.path()), None);
    }

    #[test]
    fn rama_de_git_de_un_repositorio() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git = |args: &[&str]| {
            let st = std::process::Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .status()
                .unwrap();
            assert!(st.success(), "git {args:?} falló");
        };
        git(&["init", "-q", "-b", "tema"]);
        git(&["config", "user.email", "prueba@ejemplo.invalido"]);
        git(&["config", "user.name", "prueba"]);
        git(&["commit", "-q", "--allow-empty", "-m", "inicial"]);
        assert_eq!(git_branch(root), Some("tema".to_string()));
    }

    #[test]
    fn selector_retomar_carga_historial() {
        let h = [
            Message::system("s"),
            Message::user("hola"),
            Message::assistant(""),
            Message::assistant("qué tal"),
        ];
        assert_eq!(
            entries_of(&h),
            vec![
                crate::Entry::User("hola".into()),
                crate::Entry::Assistant {
                    text: "qué tal".into(),
                    done: true,
                },
            ]
        );
    }

    #[test]
    fn memoria_recuerda_lista_y_olvida() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        assert_eq!(
            memory_command(r, "memoria", Lang::Es).unwrap(),
            "La memoria del proyecto está vacía. Añade notas con /recuerda <texto>."
        );
        let g = memory_command(r, "recuerda los commits en inglés", Lang::Es).unwrap();
        assert!(
            g.starts_with("🧠 Guardado en la memoria del proyecto: [")
                && g.ends_with("] los commits en inglés"),
            "{g}"
        );
        memory_command(r, "recuerda usa tabs", Lang::Es);
        let l = memory_command(r, "memoria", Lang::Es).unwrap();
        assert!(
            l.contains("  1. [") && l.contains("  2. [") && l.contains("usa tabs"),
            "{l}"
        );
        assert!(
            memory_command(r, "olvida 1", Lang::Es)
                .unwrap()
                .starts_with("Olvidado:")
        );
        assert_eq!(pcode_core::memory::notes(r).len(), 1);
        assert!(
            memory_command(r, "olvida x", Lang::Es)
                .unwrap()
                .starts_with("Uso:")
        );
        assert!(memory_command(r, "otra cosa", Lang::Es).is_none());
    }

    #[test]
    fn resumen_de_cambios_y_deshacer() {
        let c = vec![
            pcode_core::FileChange {
                path: "src/a.rs".into(),
                added: 3,
                removed: 1,
                created: false,
                deleted: false,
            },
            pcode_core::FileChange {
                path: "b.rs".into(),
                added: 2,
                removed: 0,
                created: true,
                deleted: false,
            },
        ];
        assert_eq!(
            changes_summary(Lang::Es, &c).unwrap(),
            "✎ 2 archivos · src/a.rs +3 −1 · b.rs nuevo +2 · /deshacer lo revierte"
        );
        assert!(changes_summary(Lang::Es, &[]).is_none());

        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "antes").unwrap();
        assert_eq!(
            undo_redo(d.path(), false, Lang::Es),
            "No hay ningún turno del agente que deshacer."
        );
        let mut cp = pcode_core::Checkpoints::open(d.path());
        cp.begin_turn("cambia a");
        cp.save("a.txt").unwrap();
        std::fs::write(d.path().join("a.txt"), "después").unwrap();
        assert_eq!(
            undo_redo(d.path(), false, Lang::Es),
            "↶ Deshecho «cambia a» · 1 archivos: a.txt"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.txt")).unwrap(),
            "antes"
        );
        assert!(undo_redo(d.path(), true, Lang::Es).starts_with("↷ Rehecho"));
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.txt")).unwrap(),
            "después"
        );
    }

    #[test]
    fn diff_sin_cambios_no_abre() {
        let d = tempfile::tempdir().unwrap();
        let err = open_diff(d.path(), Lang::Es).unwrap_err();
        assert_eq!(err, "El último turno no cambió ningún archivo.");
    }

    #[test]
    fn diff_abre_el_ultimo_turno() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "uno\n").unwrap();
        let mut cp = pcode_core::Checkpoints::open(d.path());
        cp.begin_turn("cambia a");
        cp.save("a.txt").unwrap();
        std::fs::write(d.path().join("a.txt"), "dos\n").unwrap();
        let v = open_diff(d.path(), Lang::Es).unwrap();
        assert_eq!(v.files.len(), 1);
        assert!(v.diff.contains("+dos"), "{}", v.diff);
    }

    #[test]
    fn expandir_adjunta_menciones_y_salidas() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("src")).unwrap();
        std::fs::write(d.path().join("src/a.rs"), "fn a() {}").unwrap();
        let out = expand_message(
            d.path(),
            "revisa @src/a.rs y @no-existe.rs",
            &["$ cargo test\n```\nok\n```".into()],
        );
        assert!(out.starts_with("revisa @src/a.rs"));
        assert!(out.contains("# Archivo src/a.rs\n```\nfn a() {}"));
        assert!(out.contains("$ cargo test"));
        assert!(!out.contains("# Archivo no-existe"));
        assert!(!expand_message(d.path(), "@../../etc/passwd", &[]).contains("root:"));
    }

    #[test]
    fn image_mencion_se_adjunta() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("c.png"), b"\x89PNG").unwrap();
        let imgs = mentioned_images(d.path(), "mira @c.png");
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].media_type, "image/png");
    }

    #[test]
    fn image_mencion_no_se_pega_como_texto() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("c.png"), b"\x89PNG").unwrap();
        let out = expand_message(d.path(), "mira @c.png", &[]);
        assert!(!out.contains("# Archivo c.png"), "{out}");
    }

    #[test]
    fn archivos_sin_git_saltan_target() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("target")).unwrap();
        std::fs::write(d.path().join("target/x"), "").unwrap();
        std::fs::write(d.path().join("a.txt"), "").unwrap();
        assert_eq!(project_files(d.path()), vec!["a.txt"]);
    }

    fn app_de_prueba() -> App {
        App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m")
    }

    #[test]
    fn extra_reply_info_se_muestra() {
        let mut a = app_de_prueba();
        assert_eq!(apply_reply(&mut a, Reply::Info("hola".into())), None);
        assert_eq!(a.entries.last(), Some(&crate::Entry::Info("hola".into())));
    }

    #[test]
    fn extra_reply_prompt_lanza_turno() {
        let mut a = app_de_prueba();
        let r = Reply::Prompt {
            label: "/init".into(),
            text: "T".into(),
        };
        assert_eq!(
            apply_reply(&mut a, r),
            Some(("/init".to_string(), "T".to_string()))
        );
        assert_eq!(a.entries.last(), Some(&crate::Entry::User("/init".into())));
        assert!(a.busy);
    }

    #[test]
    fn extra_reply_prompt_ocupado_espera() {
        let mut a = app_de_prueba();
        a.busy = true;
        let r = Reply::Prompt {
            label: "/init".into(),
            text: "T".into(),
        };
        assert_eq!(apply_reply(&mut a, r), None);
        assert_eq!(
            a.entries.last(),
            Some(&crate::Entry::Info(t(Lang::Es, "wait").into()))
        );
    }
}
