//! Router axum, sesiones (procesos `pcode run`) y SSE.
use crate::approvals::ApprovalBroker;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use pcode_protocol::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{broadcast, oneshot};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;

/// Estado compartido.
pub struct AppState {
    /// Directorio del proyecto.
    pub repo: PathBuf,
    /// Binario `pcode` con el que se lanzan las sesiones.
    pub pcode_bin: PathBuf,
    /// Token de acceso (None = sin autenticación, solo para loopback).
    pub token: Option<String>,
    sessions: Mutex<Vec<SessionInfo>>,
    transcripts: Mutex<HashMap<i64, Vec<TranscriptEntry>>>,
    cancels: Mutex<HashMap<i64, oneshot::Sender<()>>>,
    next_id: AtomicI64,
    events: broadcast::Sender<Event>,
    /// Aprobaciones.
    pub approvals: Arc<ApprovalBroker>,
    terminals: Mutex<HashMap<u64, oneshot::Sender<()>>>,
    next_terminal: std::sync::atomic::AtomicU64,
    inputs: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<tokio::process::ChildStdin>>>>,
    /// Servidores de lenguaje del proyecto.
    pub lsp: pcode_lsp::LspManager,
    /// Depuración (DAP) del proyecto.
    pub debug: crate::debug::DebugManager,
    /// Archivo de configuración global (se puede cambiar en las pruebas).
    global_config: Mutex<Option<PathBuf>>,
    /// Con qué se lanzó cada conversación con un agente externo, para poder continuarla.
    agent_params: Mutex<HashMap<i64, SessionCreateParams>>,
}

impl AppState {
    /// Crea el estado.
    pub fn new(repo: PathBuf, pcode_bin: PathBuf, token: Option<String>) -> Arc<AppState> {
        let (events, _) = broadcast::channel(1024);
        let ev = events.clone();
        let lsp = pcode_lsp::LspManager::new(
            &repo,
            HashMap::new(),
            Arc::new(move |path, items| {
                let items = items
                    .into_iter()
                    .map(|d| DiagnosticDto {
                        line: d.line,
                        character: d.character,
                        end_line: d.end_line,
                        end_character: d.end_character,
                        severity: d.severity,
                        message: d.message,
                        source: d.source,
                    })
                    .collect();
                let _ = ev.send(Event::Diagnostics { path, items });
            }),
        );
        Arc::new(AppState {
            global_config: Mutex::new(pcode_config::user_config_path()),
            agent_params: Mutex::new(HashMap::new()),
            lsp,
            debug: crate::debug::DebugManager::default(),
            repo,
            pcode_bin,
            token,
            sessions: Mutex::new(vec![]),
            transcripts: Mutex::new(HashMap::new()),
            cancels: Mutex::new(HashMap::new()),
            next_id: AtomicI64::new(1),
            approvals: ApprovalBroker::new(events.clone(), Duration::from_secs(1800)),
            events,
            terminals: Mutex::new(HashMap::new()),
            next_terminal: std::sync::atomic::AtomicU64::new(1),
            inputs: Mutex::new(HashMap::new()),
        })
    }
    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
    }
    fn set_state(&self, id: i64, st: SessionState) {
        let mut g = self.sessions.lock().unwrap();
        if let Some(s) = g.iter_mut().find(|s| s.id == id) {
            s.state = st;
            let s = s.clone();
            drop(g);
            self.emit(Event::SessionUpdated { session: s });
        }
    }
    fn push(&self, id: i64, entry: TranscriptEntry) {
        self.transcripts
            .lock()
            .unwrap()
            .entry(id)
            .or_default()
            .push(entry.clone());
        self.emit(Event::Transcript { session: id, entry });
    }

    /// Archivos de configuración (global y del proyecto) que editan los Ajustes.
    pub fn config_paths(&self) -> crate::settings::ConfigPaths {
        crate::settings::ConfigPaths {
            global: self.global_config.lock().unwrap().clone(),
            project: self.repo.join("pcode.toml"),
        }
    }

    /// Cambia el archivo de configuración global (para las pruebas).
    pub fn set_global_config(&self, p: Option<PathBuf>) {
        *self.global_config.lock().unwrap() = p;
    }

    fn create_session(self: &Arc<Self>, p: SessionCreateParams) -> SessionInfo {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let info = SessionInfo {
            id,
            title: p
                .task
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(60)
                .collect(),
            backend: p.backend.clone().unwrap_or_else(|| "propio".into()),
            model: p.model.clone(),
            state: SessionState::Running,
            parent: None,
            created_ms: now,
        };
        self.sessions.lock().unwrap().insert(0, info.clone());
        self.push(
            id,
            TranscriptEntry::User {
                text: p.task.clone(),
            },
        );
        self.emit(Event::SessionUpdated {
            session: info.clone(),
        });
        let (ctx, crx) = oneshot::channel();
        self.cancels.lock().unwrap().insert(id, ctx);
        if p.backend.is_some() {
            self.agent_params.lock().unwrap().insert(id, p.clone());
        }
        let me = self.clone();
        if p.backend.is_none() && p.accept.is_none() {
            tokio::spawn(async move { me.run_chat_session(id, p, crx).await });
        } else {
            tokio::spawn(async move { me.run_session(id, p, crx).await });
        }
        info
    }

    /// Sesión que ejecuta `pcode <args>` (p. ej. un paso de una especificación): su salida llega
    /// como bloque de salida y se puede cancelar como cualquier otra.
    fn create_command_session(
        self: &Arc<Self>,
        title: String,
        label: &str,
        args: Vec<String>,
    ) -> SessionInfo {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let info = SessionInfo {
            id,
            title: title.chars().take(60).collect(),
            backend: label.into(),
            model: None,
            state: SessionState::Running,
            parent: None,
            created_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0),
        };
        self.sessions.lock().unwrap().insert(0, info.clone());
        self.push(id, TranscriptEntry::User { text: title });
        self.emit(Event::SessionUpdated {
            session: info.clone(),
        });
        let (ctx, crx) = oneshot::channel();
        self.cancels.lock().unwrap().insert(id, ctx);
        let mut cmd = tokio::process::Command::new(&self.pcode_bin);
        cmd.args(&args)
            .current_dir(&self.repo)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let me = self.clone();
        tokio::spawn(async move { me.run_process(id, cmd, true, crx).await });
        info
    }

    fn state_of(&self, id: i64) -> Option<SessionState> {
        self.sessions
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.state)
    }

    /// ¿Hay un flujo lanzado desde el demonio que sigue en marcha?
    fn flow_running(&self) -> bool {
        self.sessions
            .lock()
            .unwrap()
            .iter()
            .any(|s| s.backend == "flow" && s.state == SessionState::Running)
    }

    /// Vigila el estado del flujo mientras dure la sesión `session` y emite `TaskUpdated` con cada cambio.
    fn watch_flow(self: &Arc<Self>, session: i64) {
        let me = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            let mut prev: Vec<TaskDto> = vec![];
            // Cota: como mucho 86 400 vueltas (una al segundo, un día).
            for _ in 0..86_400 {
                tick.tick().await;
                let root = me.repo.clone();
                if let Ok(now) = blocking(move || crate::flow_api::flow_status(&root, true)).await {
                    for task in crate::flow_api::changed(&prev, &now.tasks) {
                        me.emit(Event::TaskUpdated { task });
                    }
                    prev = now.tasks;
                }
                if me.state_of(session) != Some(SessionState::Running) {
                    break;
                }
            }
        });
    }

    async fn write_input(&self, id: i64, v: serde_json::Value) -> bool {
        use tokio::io::AsyncWriteExt;
        let Some(stdin) = self.inputs.lock().unwrap().get(&id).cloned() else {
            return false;
        };
        let mut w = stdin.lock().await;
        w.write_all(format!("{v}\n").as_bytes()).await.is_ok() && w.flush().await.is_ok()
    }

    /// Manda otro mensaje a una sesión de conversación.
    async fn send(self: &Arc<Self>, id: i64, text: String) -> Result<(), String> {
        if !self.inputs.lock().unwrap().contains_key(&id) {
            let params = self.agent_params.lock().unwrap().get(&id).cloned();
            return match params {
                Some(p) => self.continue_agent(id, p, text),
                None => Err("esta sesión ya no admite mensajes".into()),
            };
        }
        if matches!(
            self.state_of(id),
            Some(SessionState::Running | SessionState::WaitingApproval)
        ) {
            return Err("el agente sigue trabajando: espera a que termine".into());
        }
        self.push(id, TranscriptEntry::User { text: text.clone() });
        self.set_state(id, SessionState::Running);
        if self
            .write_input(id, serde_json::json!({"mensaje": text}))
            .await
        {
            Ok(())
        } else {
            self.set_state(id, SessionState::Failed);
            Err("no se pudo mandar el mensaje al agente".into())
        }
    }

    /// Sigue una conversación con un agente externo (Copilot, Claude Code…): cada mensaje es una
    /// ejecución nueva del agente, con lo hablado hasta ahora como contexto.
    fn continue_agent(
        self: &Arc<Self>,
        id: i64,
        mut p: SessionCreateParams,
        text: String,
    ) -> Result<(), String> {
        if matches!(
            self.state_of(id),
            Some(SessionState::Running | SessionState::WaitingApproval)
        ) {
            return Err("el agente sigue trabajando: espera a que termine".into());
        }
        let history = self
            .transcripts
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .unwrap_or_default();
        p.task = follow_up_task(&history, &text);
        self.push(id, TranscriptEntry::User { text });
        self.set_state(id, SessionState::Running);
        let (ctx, crx) = oneshot::channel();
        self.cancels.lock().unwrap().insert(id, ctx);
        let me = self.clone();
        tokio::spawn(async move { me.run_session(id, p, crx).await });
        Ok(())
    }

    /// Sesión de conversación: `pcode chat --formato jsonl`, que admite más mensajes con
    /// `session.send` y pide las aprobaciones a la cola del demonio.
    async fn run_chat_session(
        self: Arc<Self>,
        id: i64,
        p: SessionCreateParams,
        mut cancel: oneshot::Receiver<()>,
    ) {
        let mut cmd = tokio::process::Command::new(&self.pcode_bin);
        cmd.args(["chat", "--formato", "jsonl"])
            .current_dir(&self.repo)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        if let Some(m) = p.model.as_deref().filter(|m| !m.is_empty()) {
            cmd.args(["--modelo", m]);
        }
        if let Some(pr) = p.provider.as_deref().filter(|p| !p.is_empty()) {
            cmd.args(["--proveedor", pr]);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.push(
                    id,
                    TranscriptEntry::System {
                        text: format!("no se pudo lanzar pcode: {e}"),
                    },
                );
                self.set_state(id, SessionState::Failed);
                return;
            }
        };
        if let Some(stdin) = child.stdin.take() {
            self.inputs
                .lock()
                .unwrap()
                .insert(id, Arc::new(tokio::sync::Mutex::new(stdin)));
        }
        self.write_input(id, serde_json::json!({"mensaje": p.task}))
            .await;
        let out = child.stdout.take().map(BufReader::new);
        let err = child.stderr.take().map(BufReader::new);
        let me = self.clone();
        let t1 = tokio::spawn(async move {
            let Some(mut r) = out else { return };
            let mut buf = String::new();
            while r.read_line(&mut buf).await.unwrap_or(0) > 0 {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(buf.trim()) {
                    me.on_chat_event(id, v);
                }
                buf.clear();
            }
        });
        let me2 = self.clone();
        let t2 = tokio::spawn(async move {
            let Some(mut r) = err else { return };
            let mut buf = String::new();
            while r.read_line(&mut buf).await.unwrap_or(0) > 0 {
                let line = buf.trim_end();
                if !line.is_empty() {
                    me2.push(
                        id,
                        TranscriptEntry::System {
                            text: line.to_string(),
                        },
                    );
                }
                buf.clear();
            }
        });
        let cancelled = tokio::select! {
            _ = child.wait() => false,
            _ = &mut cancel => { kill_tree(&mut child).await; true }
        };
        join_readers(t1, t2).await;
        self.inputs.lock().unwrap().remove(&id);
        self.cancels.lock().unwrap().remove(&id);
        let st = if cancelled {
            SessionState::Cancelled
        } else if matches!(
            self.state_of(id),
            Some(SessionState::Running | SessionState::WaitingApproval)
        ) {
            SessionState::Failed
        } else {
            self.state_of(id).unwrap_or(SessionState::Done)
        };
        self.set_state(id, st);
        self.emit(Event::FilesChanged {});
    }

    fn on_chat_event(self: &Arc<Self>, id: i64, v: serde_json::Value) {
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        match v["tipo"].as_str().unwrap_or_default() {
            "delta" => self.emit(Event::AssistantDelta {
                session: id,
                text: text("texto"),
            }),
            "texto" => self.push(
                id,
                TranscriptEntry::Assistant {
                    text: text("texto"),
                },
            ),
            "info" => self.push(
                id,
                TranscriptEntry::System {
                    text: text("texto"),
                },
            ),
            "tool" => {
                let a = &v["argumentos"];
                let brief = ["command", "path", "pattern", "query"]
                    .iter()
                    .find_map(|k| a.get(*k).and_then(|x| x.as_str()))
                    .map(String::from)
                    .unwrap_or_else(|| a.to_string());
                self.push(
                    id,
                    TranscriptEntry::Output {
                        text: format!("⏺ {} {}", text("nombre"), brief),
                    },
                );
            }
            "resultado" => {
                let c = text("contenido");
                let mut lines: Vec<&str> = c.lines().take(20).collect();
                if lines.is_empty() {
                    lines.push("(sin salida)");
                }
                let more = c.lines().count().saturating_sub(20);
                let mark = if v["error"].as_bool().unwrap_or(false) {
                    "✗"
                } else {
                    "✓"
                };
                let mut t = format!("{mark} {}", lines.join("\n"));
                if more > 0 {
                    t.push_str(&format!("\n… +{more} líneas"));
                }
                self.push(id, TranscriptEntry::Output { text: t });
            }
            "aprobacion" => {
                self.set_state(id, SessionState::WaitingApproval);
                let me = self.clone();
                let (action, reason, aid) = (text("accion"), text("motivo"), v["id"].clone());
                tokio::spawn(async move {
                    let allowed = me
                        .approvals
                        .request(id, &action, &reason, &format!("sesión {id}"))
                        .await;
                    me.write_input(
                        id,
                        serde_json::json!({"aprobacion": aid, "permitir": allowed}),
                    )
                    .await;
                    if me.state_of(id) == Some(SessionState::WaitingApproval) {
                        me.set_state(id, SessionState::Running);
                    }
                });
            }
            "fin" => {
                let problem = v["problema"].as_str().map(String::from);
                if let Some(pm) = &problem {
                    self.push(
                        id,
                        TranscriptEntry::System {
                            text: format!("✗ {pm}"),
                        },
                    );
                }
                self.set_state(
                    id,
                    if problem.is_some() {
                        SessionState::Failed
                    } else {
                        SessionState::Done
                    },
                );
                let changes: Vec<pcode_protocol::TurnChangeDto> = v["cambios"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| pcode_protocol::TurnChangeDto {
                        path: c["ruta"].as_str().unwrap_or_default().to_string(),
                        added: c["mas"].as_u64().unwrap_or(0) as u32,
                        removed: c["menos"].as_u64().unwrap_or(0) as u32,
                        created: c["creado"].as_bool().unwrap_or(false),
                        deleted: c["borrado"].as_bool().unwrap_or(false),
                    })
                    .collect();
                self.emit(Event::TurnFinished {
                    session: id,
                    changes,
                });
                self.emit(Event::FilesChanged {});
            }
            _ => {}
        }
    }

    async fn run_session(
        self: Arc<Self>,
        id: i64,
        p: SessionCreateParams,
        cancel: oneshot::Receiver<()>,
    ) {
        let mut cmd = tokio::process::Command::new(&self.pcode_bin);
        cmd.arg("run")
            .arg(&p.task)
            .current_dir(&self.repo)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        if let Some(b) = &p.backend {
            // Un agente externo trabaja en una sandbox: sus cambios se aplican al terminar (si
            // pasa la aceptación, cuando la hay), con punto de control para deshacerlos.
            cmd.args(["--backend", b, "--aplicar"]);
        }
        if let Some(m) = p.model.as_deref().filter(|m| !m.is_empty()) {
            cmd.args(["--modelo", m]);
        }
        if let Some(pr) = p.provider.as_deref().filter(|p| !p.is_empty()) {
            cmd.args(["--proveedor", pr]);
        }
        if let Some(a) = &p.accept {
            cmd.args(["--acepta", a]);
        }
        self.run_process(id, cmd, false, cancel).await;
    }

    /// Lanza `cmd` como el proceso de la sesión `id`: cada línea de stdout llega como mensaje del
    /// asistente (o como salida, con `stdout_as_output`) y cada una de stderr como mensaje del
    /// sistema. Termina con el estado según el código de salida.
    async fn run_process(
        self: Arc<Self>,
        id: i64,
        mut cmd: tokio::process::Command,
        stdout_as_output: bool,
        mut cancel: oneshot::Receiver<()>,
    ) {
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.push(
                    id,
                    TranscriptEntry::System {
                        text: format!("no se pudo lanzar pcode: {e}"),
                    },
                );
                self.set_state(id, SessionState::Failed);
                return;
            }
        };
        let out = child.stdout.take().map(BufReader::new);
        let err = child.stderr.take().map(BufReader::new);
        let (me1, me2) = (self.clone(), self.clone());
        let t1 = tokio::spawn(async move {
            if let Some(mut r) = out {
                let mut buf = String::new();
                while r.read_line(&mut buf).await.unwrap_or(0) > 0 {
                    let text = buf.trim_end().to_string();
                    me1.push(
                        id,
                        if stdout_as_output {
                            TranscriptEntry::Output { text }
                        } else {
                            TranscriptEntry::Assistant { text }
                        },
                    );
                    buf.clear();
                }
            }
        });
        let t2 = tokio::spawn(async move {
            if let Some(mut r) = err {
                let mut buf = String::new();
                while r.read_line(&mut buf).await.unwrap_or(0) > 0 {
                    me2.push(
                        id,
                        TranscriptEntry::System {
                            text: buf.trim_end().to_string(),
                        },
                    );
                    buf.clear();
                }
            }
        });
        let state = tokio::select! {
            st = child.wait() => match st.ok().and_then(|s| s.code()) {
                Some(0) => SessionState::Done,
                Some(4) => SessionState::Stuck,
                _ => SessionState::Failed,
            },
            _ = &mut cancel => { kill_tree(&mut child).await; SessionState::Cancelled }
        };
        join_readers(t1, t2).await;
        self.cancels.lock().unwrap().remove(&id);
        self.set_state(id, state);
        self.emit(Event::FilesChanged {});
    }

    /// Lanza una orden en la terminal integrada; la salida llega como eventos `terminalOutput`.
    /// Se deniega lo catastrófico (`rm -rf /`, `mkfs`…) con la misma capa que el agente.
    fn run_terminal(self: &Arc<Self>, command: String) -> Result<u64, String> {
        use pcode_policy::{Capabilities, Decision, Policy};
        if let Decision::Deny(why) =
            Policy::new(Capabilities::interactive_defaults()).check_command(&command)
        {
            return Err(why);
        }
        let id = self.next_terminal.fetch_add(1, Ordering::SeqCst);
        let (tx, mut cancel) = oneshot::channel();
        self.terminals.lock().unwrap().insert(id, tx);
        let me = self.clone();
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut cmd = pcode_tools::shell_command(&command);
            cmd.current_dir(&me.repo)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true);
            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    me.emit(Event::TerminalOutput {
                        id,
                        text: format!("no se pudo lanzar la orden: {e}\n"),
                    });
                    me.emit(Event::TerminalExit { id, code: None });
                    me.terminals.lock().unwrap().remove(&id);
                    return;
                }
            };
            let pump = |r: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>, me: Arc<Self>| {
                tokio::spawn(async move {
                    let Some(mut r) = r else { return };
                    let mut buf = vec![0u8; 8192];
                    while let Ok(n) = r.read(&mut buf).await {
                        if n == 0 {
                            break;
                        }
                        me.emit(Event::TerminalOutput {
                            id,
                            text: String::from_utf8_lossy(&buf[..n]).into_owned(),
                        });
                    }
                })
            };
            let out = pump(
                child
                    .stdout
                    .take()
                    .map(|x| Box::new(x) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
                me.clone(),
            );
            let err = pump(
                child
                    .stderr
                    .take()
                    .map(|x| Box::new(x) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
                me.clone(),
            );
            // Tiempo máximo: 30 minutos.
            let code = tokio::select! {
                st = child.wait() => st.ok().and_then(|s| s.code()),
                _ = &mut cancel => { kill_tree(&mut child).await; None }
                _ = tokio::time::sleep(Duration::from_secs(1800)) => { kill_tree(&mut child).await; None }
            };
            join_readers(out, err).await;
            me.terminals.lock().unwrap().remove(&id);
            me.emit(Event::TerminalExit { id, code });
            me.emit(Event::FilesChanged {});
        });
        Ok(id)
    }
}

/// Ejecuta una operación del espacio de trabajo fuera del hilo async.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

/// Para `child` y sus descendientes: en Linux los busca en `/proc` (antes de matar al padre, para
/// no perder el árbol); en Windows usa `taskkill /T`. Así una orden que lanza otras (`npm run dev`,
/// un agente externo) no deja procesos ni tuberías abiertas al cancelarla.
async fn kill_tree(child: &mut tokio::process::Child) {
    if let Some(pid) = child.id() {
        #[cfg(target_os = "linux")]
        {
            let pids = descendants(pid);
            if !pids.is_empty() {
                let _ = tokio::process::Command::new("kill")
                    .arg("-KILL")
                    .args(pids.iter().map(|p| p.to_string()))
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .await;
            }
        }
        #[cfg(windows)]
        {
            let _ = tokio::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .await;
        }
    }
    let _ = child.kill().await;
}

/// Descendientes de `root` (hijos, nietos…) según `/proc/<pid>/stat`.
#[cfg(target_os = "linux")]
fn descendants(root: u32) -> Vec<u32> {
    let mut parent: Vec<(u32, u32)> = vec![];
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else {
            continue;
        };
        // «pid (nombre) estado ppid …»: el nombre puede tener espacios y paréntesis.
        if let Some(ppid) = stat
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().nth(1))
            .and_then(|s| s.parse::<u32>().ok())
        {
            parent.push((pid, ppid));
        }
    }
    let mut out: Vec<u32> = vec![];
    let mut frontier = vec![root];
    while let Some(p) = frontier.pop() {
        for (c, pp) in &parent {
            if *pp == p && !out.contains(c) {
                out.push(*c);
                frontier.push(*c);
            }
        }
    }
    out
}

/// Espera a que terminen de leerse stdout y stderr, como mucho 3 s (un nieto que siga vivo puede
/// mantener abiertas las tuberías); después deja de leer.
async fn join_readers(a: tokio::task::JoinHandle<()>, b: tokio::task::JoinHandle<()>) {
    let (ha, hb) = (a.abort_handle(), b.abort_handle());
    let both = async {
        let _ = tokio::join!(a, b);
    };
    if tokio::time::timeout(Duration::from_secs(3), both)
        .await
        .is_err()
    {
        ha.abort();
        hb.abort();
    }
}

/// Un turno con puntos de control para el cliente.
fn turn_json(t: &pcode_core::TurnInfo, changes: &[pcode_core::FileChange]) -> serde_json::Value {
    serde_json::json!({
        "turn": t.turn,
        "time": t.time,
        "label": t.label,
        "undone": t.undone,
        "changes": changes.iter().map(|c| serde_json::json!({
            "path": c.path,
            "added": c.added,
            "removed": c.removed,
            "created": c.created,
            "deleted": c.deleted,
        })).collect::<Vec<_>>(),
    })
}

/// Prompt del asistente según `kind` (`commit`, `revisar`, `arreglar`, `concretar`, `explicar`,
/// `tests`, `orden`).
fn assist_prompt(root: &std::path::Path, p: &serde_json::Value) -> Result<String, String> {
    let path = str_param(p, "path");
    let lines = p.get("lines").and_then(|v| {
        let a = v.get(0)?.as_u64()? as u32;
        let b = v.get(1)?.as_u64()? as u32;
        (a >= 1 && b >= a).then_some((a, b))
    });
    match str_param(p, "kind").as_str() {
        "commit" => crate::assist::commit_prompt(root),
        "revisar" => crate::assist::review_prompt(root),
        "concretar" => crate::assist::refine_prompt(root, &str_param(p, "text")),
        "arreglar" => {
            let diags: Vec<crate::assist::Diag> = p
                .get("diagnostics")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            crate::assist::fix_prompt(root, &path, &diags)
        }
        k @ ("explicar" | "tests") => crate::assist::file_prompt(root, &path, k, lines),
        "orden" => crate::assist::command_prompt(
            &str_param(p, "command"),
            p.get("code").and_then(|v| v.as_i64()).map(|c| c as i32),
            &str_param(p, "output"),
        ),
        k => Err(format!("tipo de ayuda desconocido: {k}")),
    }
}

fn str_param(p: &serde_json::Value, k: &str) -> String {
    p.get(k)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

/// Rechaza rutas que empiezan por `-`, para que no se confundan con opciones de git.
fn ruta_sin_guion(rel: &str) -> Result<(), String> {
    if rel.starts_with('-') {
        return Err(format!("ruta no permitida: {rel}"));
    }
    Ok(())
}

fn ws_reply<T: serde::Serialize>(id: u64, r: Result<T, String>) -> Json<RpcResponse> {
    match r {
        Ok(v) => rpc_ok(id, serde_json::to_value(v).unwrap_or_default()),
        Err(e) => rpc_err(id, -32000, e),
    }
}

fn rpc_ok(id: u64, v: serde_json::Value) -> Json<RpcResponse> {
    Json(RpcResponse {
        jsonrpc: "2.0".into(),
        id,
        result: Some(v),
        error: None,
    })
}
fn rpc_err(id: u64, code: i32, m: impl Into<String>) -> Json<RpcResponse> {
    Json(RpcResponse {
        jsonrpc: "2.0".into(),
        id,
        result: None,
        error: Some(RpcError {
            code,
            message: m.into(),
        }),
    })
}

fn authorized(st: &AppState, h: &HeaderMap) -> bool {
    let Some(t) = &st.token else { return true };
    let bearer = h
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|v| v == t);
    let cookie = h
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.split(';').any(|p| p.trim() == format!("pcode_token={t}")));
    bearer || cookie
}

async fn rpc(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<RpcRequest>,
) -> Response {
    if !authorized(&st, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let p = req.params.clone();
    let id = req.id;
    let r = match req.method.as_str() {
        methods::SERVER_INFO => rpc_ok(
            id,
            serde_json::json!({"version": PROTOCOL_VERSION, "repo": st.repo}),
        ),
        methods::SESSION_CREATE => match serde_json::from_value::<SessionCreateParams>(p) {
            Ok(p) => rpc_ok(
                id,
                serde_json::to_value(st.create_session(p)).unwrap_or_default(),
            ),
            Err(e) => rpc_err(id, -32602, format!("parámetros inválidos: {e}")),
        },
        methods::SESSION_LIST => rpc_ok(
            id,
            serde_json::to_value(st.sessions.lock().unwrap().clone()).unwrap_or_default(),
        ),
        methods::SESSION_TRANSCRIPT => {
            let sid = p.get("session").and_then(|v| v.as_i64()).unwrap_or(-1);
            rpc_ok(
                id,
                serde_json::to_value(
                    st.transcripts
                        .lock()
                        .unwrap()
                        .get(&sid)
                        .cloned()
                        .unwrap_or_default(),
                )
                .unwrap_or_default(),
            )
        }
        methods::SESSION_CANCEL => {
            let sid = p.get("session").and_then(|v| v.as_i64()).unwrap_or(-1);
            let tx = st.cancels.lock().unwrap().remove(&sid);
            rpc_ok(
                id,
                serde_json::json!(tx.map(|t| t.send(()).is_ok()).unwrap_or(false)),
            )
        }
        methods::FS_LIST => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            ws_reply(
                id,
                blocking(move || crate::workspace::list(&root, &rel)).await,
            )
        }
        methods::FS_READ => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            ws_reply(
                id,
                blocking(move || crate::workspace::read(&root, &rel)).await,
            )
        }
        methods::FS_WRITE => {
            let (root, rel, content) = (
                st.repo.clone(),
                str_param(&p, "path"),
                str_param(&p, "content"),
            );
            let r = blocking(move || crate::workspace::write(&root, &rel, &content)).await;
            if r.is_ok() {
                st.emit(Event::FilesChanged {});
            }
            ws_reply(id, r.map(|_| true))
        }
        methods::FS_RENAME => {
            let (root, from, to) = (st.repo.clone(), str_param(&p, "from"), str_param(&p, "to"));
            let r = blocking(move || crate::workspace::rename(&root, &from, &to)).await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r.map(|_| true))
        }
        methods::FS_DELETE => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            let r = blocking(move || crate::workspace::delete(&root, &rel)).await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r.map(|_| true))
        }
        methods::WORKSPACE_TASKS => {
            let root = st.repo.clone();
            ws_reply(
                id,
                blocking(move || Ok(crate::workspace::tasks(&root))).await,
            )
        }
        methods::TESTS_RUNNERS => {
            let root = st.repo.clone();
            ws_reply(
                id,
                blocking(move || Ok(crate::test_runners::detect_runners(&root))).await,
            )
        }
        methods::TESTS_COMMAND => {
            let test = p.get("test").and_then(|v| v.as_str());
            ws_reply(
                id,
                crate::test_runners::run_command(&str_param(&p, "runner"), test),
            )
        }
        methods::TESTS_PARSE => {
            let (runner, output) = (str_param(&p, "runner"), str_param(&p, "output"));
            match str_param(&p, "mode").as_str() {
                "list" => ws_reply(id, crate::test_discovery::parse_list(&runner, &output)),
                "run" => ws_reply(id, crate::test_results::parse_results(&runner, &output)),
                _ => rpc_err(id, -32602, "mode debe ser list o run"),
            }
        }
        methods::FLOW_STATUS => {
            let root = st.repo.clone();
            let running = st.flow_running();
            ws_reply(
                id,
                blocking(move || crate::flow_api::flow_status(&root, running)).await,
            )
        }
        methods::FLOW_RUN => {
            let backend = p
                .get("backend")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            if backend.is_empty() {
                rpc_err(id, -32602, "se esperaba {backend}")
            } else if st.flow_running() {
                rpc_err(id, -32000, "ya hay un flujo en marcha")
            } else {
                let mut args = vec![
                    "flow".to_string(),
                    "run".to_string(),
                    "--backend".to_string(),
                    backend,
                ];
                if let Some(n) = p.get("paralelo").and_then(|v| v.as_u64()) {
                    args.push("--paralelo".to_string());
                    args.push(n.to_string());
                }
                let info = st.create_command_session("Flujo de tareas".into(), "flow", args);
                st.watch_flow(info.id);
                rpc_ok(id, serde_json::to_value(info).unwrap_or_default())
            }
        }
        methods::FLOW_STOP => ws_reply(id, crate::flow_api::request_stop(&st.repo).map(|_| true)),
        methods::FS_FILES => {
            let root = st.repo.clone();
            ws_reply(id, blocking(move || crate::workspace::files(&root)).await)
        }
        methods::SEARCH_TEXT => {
            let (root, q) = (st.repo.clone(), str_param(&p, "query"));
            let is_regex = p.get("regex").and_then(|v| v.as_bool()).unwrap_or(false);
            let case = p
                .get("caseSensitive")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ws_reply(
                id,
                blocking(move || crate::workspace::search(&root, &q, is_regex, case)).await,
            )
        }
        methods::GIT_STATUS => {
            let root = st.repo.clone();
            ws_reply(
                id,
                blocking(move || crate::workspace::git_status(&root))
                    .await
                    .map(|(branch, files)| serde_json::json!({"branch": branch, "files": files})),
            )
        }
        methods::GIT_DIFF => {
            let root = st.repo.clone();
            let rel = p.get("path").and_then(|v| v.as_str()).map(String::from);
            let staged = p.get("staged").and_then(|v| v.as_bool()).unwrap_or(false);
            ws_reply(
                id,
                blocking(move || crate::workspace::git_diff(&root, rel.as_deref(), staged)).await,
            )
        }
        methods::GIT_STAGE | methods::GIT_UNSTAGE => {
            let root = st.repo.clone();
            let stage = req.method == methods::GIT_STAGE;
            let paths: Vec<String> = p
                .get("paths")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let r = blocking(move || crate::workspace::git_stage(&root, &paths, stage)).await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r.map(|_| true))
        }
        methods::GIT_COMMIT => {
            let (root, msg) = (st.repo.clone(), str_param(&p, "message"));
            let r = blocking(move || crate::workspace::git_commit(&root, &msg)).await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r)
        }
        methods::GIT_DISCARD => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            let hunk = p.get("hunk").and_then(|v| v.as_u64());
            let r = blocking(move || match hunk {
                Some(h) => crate::discard::discard_hunk(&root, &rel, h as usize),
                None => crate::discard::discard_file(&root, &rel),
            })
            .await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r.map(|_| true))
        }
        methods::GIT_STASH => {
            let (root, msg) = (st.repo.clone(), str_param(&p, "message"));
            let r = blocking(move || crate::stash::stash_push(&root, &msg)).await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r)
        }
        methods::GIT_STASH_LIST => {
            let root = st.repo.clone();
            ws_reply(id, blocking(move || crate::stash::stash_list(&root)).await)
        }
        methods::GIT_STASH_POP => {
            let root = st.repo.clone();
            let index = p.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let r = blocking(move || crate::stash::stash_pop(&root, index)).await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r)
        }
        methods::GIT_CONFLICT => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            let r = blocking(move || {
                ruta_sin_guion(&rel)?;
                let f = crate::workspace::read(&root, &rel)?;
                let segs = crate::conflicts::parse_conflicts(&f.content);
                Ok(serde_json::json!({
                    "conflicts": crate::conflicts::count_conflicts(&segs),
                    "segments": segs
                }))
            })
            .await;
            ws_reply(id, r)
        }
        methods::GIT_RESOLVE_CONFLICT => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            let choices: Vec<String> = p
                .get("choices")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let r = blocking(move || {
                ruta_sin_guion(&rel)?;
                let f = crate::workspace::read(&root, &rel)?;
                let texto = crate::conflicts::resolve(&f.content, &choices)?;
                crate::workspace::write(&root, &rel, &texto)?;
                crate::workspace::git_stage(&root, std::slice::from_ref(&rel), true)
            })
            .await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r.map(|_| true))
        }
        methods::SESSION_SEND => {
            let sid = p.get("session").and_then(|v| v.as_i64()).unwrap_or(-1);
            ws_reply(id, st.send(sid, str_param(&p, "text")).await.map(|_| true))
        }
        methods::LSP_SYNC | methods::LSP_SAVED => {
            let (rel, content) = (str_param(&p, "path"), str_param(&p, "content"));
            if let Err(e) = crate::workspace::safe_path(&st.repo, &rel) {
                return rpc_err(id, -32000, e).into_response();
            }
            let r = match st.lsp.client_for(&rel).await {
                Ok(c) if req.method == methods::LSP_SYNC => c.sync(&rel, &content).await,
                Ok(c) => c.saved(&rel).await,
                Err(e) => Err(e),
            };
            ws_reply(id, r.map(|_| true))
        }
        methods::LSP_DEFINITION | methods::LSP_REFERENCES | methods::LSP_HOVER => {
            let rel = str_param(&p, "path");
            let line = p.get("line").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let ch = p.get("character").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let r = match st.lsp.client_for(&rel).await {
                Err(e) => Err(e),
                Ok(c) => match req.method.as_str() {
                    methods::LSP_DEFINITION => c
                        .definition(&rel, line, ch)
                        .await
                        .map(|v| serde_json::to_value(v).unwrap_or_default()),
                    methods::LSP_REFERENCES => c
                        .references(&rel, line, ch)
                        .await
                        .map(|v| serde_json::to_value(v).unwrap_or_default()),
                    _ => c.hover(&rel, line, ch).await.map(serde_json::Value::String),
                },
            };
            ws_reply(id, r)
        }
        methods::LSP_STATUS => rpc_ok(
            id,
            serde_json::to_value(st.lsp.status().await).unwrap_or_default(),
        ),
        methods::FS_OUTLINE => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            let content = p.get("content").and_then(|v| v.as_str()).map(String::from);
            ws_reply(
                id,
                blocking(move || {
                    let text = match content {
                        Some(c) => {
                            crate::workspace::safe_path(&root, &rel)?;
                            c
                        }
                        None => crate::workspace::read(&root, &rel)?.content,
                    };
                    Ok(crate::outline::outline(
                        &text,
                        crate::outline::language_of(&rel),
                    ))
                })
                .await,
            )
        }
        methods::SEARCH_SYMBOLS => {
            let (root, q) = (st.repo.clone(), str_param(&p, "query"));
            ws_reply(
                id,
                blocking(move || {
                    let files = crate::workspace::files(&root)?;
                    Ok(crate::outline::workspace_symbols(&root, &files, &q, 100))
                })
                .await,
            )
        }
        methods::GIT_LINE_CHANGES => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            ws_reply(
                id,
                blocking(move || crate::workspace::git_line_changes(&root, &rel)).await,
            )
        }
        methods::GIT_BLAME => {
            let (root, rel) = (st.repo.clone(), str_param(&p, "path"));
            ws_reply(
                id,
                blocking(move || crate::history::git_blame(&root, &rel)).await,
            )
        }
        methods::GIT_LOG => {
            let root = st.repo.clone();
            let rel = p.get("path").and_then(|v| v.as_str()).map(String::from);
            let limit = p
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(50)
                .min(200) as usize;
            ws_reply(
                id,
                blocking(move || crate::history::git_log(&root, rel.as_deref(), limit)).await,
            )
        }
        methods::GIT_SHOW => {
            let root = st.repo.clone();
            let sha = str_param(&p, "sha");
            let rel = p.get("path").and_then(|v| v.as_str()).map(String::from);
            ws_reply(
                id,
                blocking(move || crate::history::git_show(&root, &sha, rel.as_deref())).await,
            )
        }
        methods::GIT_COMMIT_INFO => {
            let (root, sha) = (st.repo.clone(), str_param(&p, "sha"));
            ws_reply(
                id,
                blocking(move || crate::commit_view::git_commit_info(&root, &sha)).await,
            )
        }
        methods::CHECKPOINT_LIST => {
            let root = st.repo.clone();
            ws_reply(
                id,
                blocking(move || {
                    let cp = pcode_core::Checkpoints::open(&root);
                    Ok(cp
                        .list()
                        .into_iter()
                        .take(30)
                        .map(|t| turn_json(&t, &cp.changes(t.turn)))
                        .collect::<Vec<_>>())
                })
                .await,
            )
        }
        methods::CHECKPOINT_UNDO | methods::CHECKPOINT_REDO => {
            let root = st.repo.clone();
            let redo = req.method == methods::CHECKPOINT_REDO;
            let r = blocking(move || {
                let mut cp = pcode_core::Checkpoints::open(&root);
                let t = if redo { cp.redo() } else { cp.undo() }.map_err(|e| e.to_string())?;
                Ok(t.map(|t| turn_json(&t, &cp.changes(t.turn))))
            })
            .await;
            st.emit(Event::FilesChanged {});
            ws_reply(id, r)
        }
        methods::WORKSPACE_ACTIVITY => {
            let root = st.repo.clone();
            let n = p.get("limit").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
            ws_reply(
                id,
                blocking(move || {
                    let (items, intact) = crate::workspace::activity(&root, n.min(2000));
                    Ok(serde_json::json!({"items": items, "intact": intact}))
                })
                .await,
            )
        }
        methods::SKILLS_LIST => {
            let root = st.repo.clone();
            ws_reply(id, blocking(move || crate::skills_api::list(&root)).await)
        }
        methods::SKILLS_EXPORT => {
            let (root, target) = (st.repo.clone(), str_param(&p, "target"));
            let r = blocking(move || crate::skills_api::export(&root, &target)).await;
            if r.is_ok() {
                st.emit(Event::FilesChanged {});
            }
            ws_reply(id, r)
        }
        methods::BENCH_SUMMARY => {
            let root = st.repo.clone();
            ws_reply(id, blocking(move || crate::bench_api::summary(&root)).await)
        }
        methods::ASSIST_PROMPT | methods::ASSIST_RUN => {
            let root = st.repo.clone();
            let run = req.method == methods::ASSIST_RUN;
            let pp = p.clone();
            let prompt = blocking(move || assist_prompt(&root, &pp)).await;
            match prompt {
                Err(e) => rpc_err(id, -32000, e),
                Ok(prompt) if !run => rpc_ok(id, serde_json::Value::String(prompt)),
                Ok(prompt) => ws_reply(
                    id,
                    crate::assist::ask(&st.pcode_bin, &st.repo, &prompt)
                        .await
                        .map(|t| serde_json::json!({"text": t})),
                ),
            }
        }
        methods::ASSIST_INLINE => {
            if st.lsp.limits().light {
                rpc_err(
                    id,
                    -32000,
                    "el completado con el modelo está desactivado en el perfil ligero",
                )
            } else {
                let rel = str_param(&p, "path");
                match crate::workspace::safe_path(&st.repo, &rel) {
                    Err(e) => rpc_err(id, -32000, e),
                    Ok(_) => {
                        let content = str_param(&p, "content");
                        let offset = p.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        match crate::inline::split_at_utf16(&content, offset) {
                            None => rpc_err(id, -32602, "posición fuera del texto"),
                            Some((before, after)) => {
                                let prompt = crate::inline::inline_prompt(&rel, before, after);
                                let r = crate::assist::ask(&st.pcode_bin, &st.repo, &prompt).await;
                                ws_reply(
                                    id,
                                    r.map(|t| {
                                        serde_json::json!({"text": crate::inline::clean_completion(&t, before)})
                                    }),
                                )
                            }
                        }
                    }
                }
            }
        }
        methods::SPEC_LIST => {
            let repo = st.repo.clone();
            ws_reply(
                id,
                blocking(move || Ok::<_, String>(pcode_spec::list(&repo))).await,
            )
        }
        methods::SPEC_GET => {
            let (repo, name) = (st.repo.clone(), str_param(&p, "name"));
            ws_reply(id, blocking(move || pcode_spec::status(&repo, &name)).await)
        }
        methods::SPEC_CREATE => {
            let (repo, name) = (st.repo.clone(), str_param(&p, "name"));
            let title = Some(str_param(&p, "title"))
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| name.replace(['-', '_'], " "));
            ws_reply(
                id,
                blocking(move || {
                    pcode_spec::status::create(&repo, &name, &pcode_spec::template(title.trim()))
                        .map(|_| {
                            serde_json::json!({"path": format!("{}/{name}/{}", pcode_spec::SPECS_DIR, pcode_spec::SPEC_FILE)})
                        })
                })
                .await,
            )
        }
        methods::SPEC_RUN => match spec_args(&p) {
            Ok((title, args)) => rpc_ok(
                id,
                serde_json::to_value(st.create_command_session(title, "spec", args))
                    .unwrap_or_default(),
            ),
            Err(e) => rpc_err(id, -32602, e),
        },
        methods::SETTINGS_GET => rpc_ok(
            id,
            serde_json::to_value(crate::settings::get(&st.config_paths())).unwrap_or_default(),
        ),
        methods::SETTINGS_SAVE_PROVIDER => {
            let paths = st.config_paths();
            let scope = str_param(&p, "scope");
            let make_default = p
                .get("makeDefault")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let input = p.get("provider").cloned().unwrap_or_default();
            let input = pcode_config::edit::ProviderInput {
                name: str_param(&input, "name"),
                kind: str_param(&input, "kind"),
                url: str_param(&input, "url"),
                key_env: str_param(&input, "keyEnv"),
                model: str_param(&input, "model"),
            };
            ws_reply(
                id,
                blocking(move || {
                    crate::settings::save_provider(&paths, &scope, &input, make_default)
                })
                .await,
            )
        }
        methods::SETTINGS_DELETE_PROVIDER => {
            let (paths, scope, name) = (
                st.config_paths(),
                str_param(&p, "scope"),
                str_param(&p, "name"),
            );
            ws_reply(
                id,
                blocking(move || crate::settings::delete_provider(&paths, &scope, &name)).await,
            )
        }
        methods::SETTINGS_SET_DEFAULT => {
            let (paths, scope) = (st.config_paths(), str_param(&p, "scope"));
            let provider = p.get("provider").and_then(|v| v.as_str()).map(String::from);
            let model = p.get("model").and_then(|v| v.as_str()).map(String::from);
            let ctx = p.get("contextMax").and_then(|v| v.as_u64());
            ws_reply(
                id,
                blocking(move || {
                    crate::settings::set_default(
                        &paths,
                        &scope,
                        provider.as_deref(),
                        model.as_deref(),
                        ctx,
                    )
                })
                .await,
            )
        }
        methods::SETTINGS_SET_DEVELOPMENT => {
            let paths = st.config_paths();
            let on = p.get("specs").and_then(|v| v.as_bool()).unwrap_or(false);
            ws_reply(
                id,
                blocking(move || crate::settings::set_development(&paths, on)).await,
            )
        }
        methods::SETTINGS_TEST => rpc_ok(
            id,
            serde_json::to_value(
                crate::settings::test_provider(
                    &str_param(&p, "kind"),
                    &str_param(&p, "url"),
                    &str_param(&p, "keyEnv"),
                )
                .await,
            )
            .unwrap_or_default(),
        ),
        methods::SETTINGS_DETECT => rpc_ok(
            id,
            serde_json::to_value(
                pcode_models::discover::detect_local(
                    pcode_models::discover::LOCAL_CANDIDATES,
                    Duration::from_millis(900),
                )
                .await,
            )
            .unwrap_or_default(),
        ),
        methods::TERMINAL_RUN => ws_reply(
            id,
            st.run_terminal(str_param(&p, "command"))
                .map(|t| serde_json::json!({"id": t})),
        ),
        methods::DEBUG_START => {
            let ev = st.events.clone();
            let emit: crate::debug::Emit = Arc::new(move |e| {
                let _ = ev.send(e);
            });
            let none = serde_json::Value::Null;
            ws_reply(
                id,
                st.debug
                    .start(
                        &st.repo,
                        &str_param(&p, "program"),
                        p.get("breakpoints").unwrap_or(&none),
                        emit,
                    )
                    .await
                    .map(|()| true),
            )
        }
        methods::DEBUG_SET_BREAKPOINTS => {
            let lines: Vec<i64> = p
                .get("lines")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|l| l.as_i64())
                .collect();
            ws_reply(
                id,
                st.debug
                    .set_breakpoints(&st.repo, &str_param(&p, "path"), &lines)
                    .await,
            )
        }
        methods::DEBUG_CONTINUE
        | methods::DEBUG_NEXT
        | methods::DEBUG_STEP_IN
        | methods::DEBUG_STEP_OUT => {
            // El método es `debug.<orden DAP>`.
            let command = req.method.trim_start_matches("debug.");
            ws_reply(id, st.debug.step(command).await.map(|()| true))
        }
        methods::DEBUG_VARIABLES => {
            let frame = p.get("frameId").and_then(|v| v.as_i64()).unwrap_or(0);
            ws_reply(id, st.debug.variables(frame).await)
        }
        methods::DEBUG_STOP => rpc_ok(id, serde_json::json!(st.debug.stop().await)),
        methods::TERMINAL_KILL => {
            let t = p.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let tx = st.terminals.lock().unwrap().remove(&t);
            rpc_ok(
                id,
                serde_json::json!(tx.map(|c| c.send(()).is_ok()).unwrap_or(false)),
            )
        }
        methods::APPROVALS_LIST => rpc_ok(
            id,
            serde_json::to_value(st.approvals.pending()).unwrap_or_default(),
        ),
        methods::APPROVALS_DECIDE => {
            let (a, ok) = (
                p.get("id").and_then(|v| v.as_u64()),
                p.get("allowed").and_then(|v| v.as_bool()),
            );
            match (a, ok) {
                (Some(a), Some(ok)) => rpc_ok(id, serde_json::json!(st.approvals.decide(a, ok))),
                _ => rpc_err(id, -32602, "se esperaba {id, allowed}"),
            }
        }
        m => rpc_err(id, -32601, format!("método desconocido: {m}")),
    };
    r.into_response()
}

async fn eventos(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if !authorized(&st, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let stream = BroadcastStream::new(st.events.subscribe())
        .filter_map(|e| e.ok())
        .map(|e| {
            Ok::<_, std::convert::Infallible>(
                SseEvent::default().data(serde_json::to_string(&e).unwrap_or_default()),
            )
        });
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

async fn index(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>,
) -> Response {
    let mut resp = if authorized(&st, &headers) || q.get("t") == st.token.as_ref() {
        Html(include_str!("../web/index.html")).into_response()
    } else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let h = resp.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src 'self'"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if let (Some(t), true) = (&st.token, q.contains_key("t"))
        && let Ok(v) = HeaderValue::from_str(&format!(
            "pcode_token={t}; HttpOnly; SameSite=Strict; Path=/"
        ))
    {
        h.insert(header::SET_COOKIE, v);
    }
    resp
}

/// Sirve un módulo JavaScript de Studio (`/studio/<nombre>`), si está registrado en `web_assets`.
async fn studio_asset(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Response {
    if !authorized(&st, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some((mime, cuerpo)) = crate::web_assets::asset(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut resp = cuerpo.into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    resp
}

/// Construye el router.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/studio/{name}", get(studio_asset))
        .route("/rpc", post(rpc))
        .route("/eventos", get(eventos))
        .with_state(state)
}

/// Sirve en TCP en la dirección indicada (loopback por defecto en la CLI).
pub async fn serve(state: Arc<AppState>, addr: std::net::SocketAddr) -> anyhow::Result<()> {
    let l = tokio::net::TcpListener::bind(addr).await?;
    serve_listener(state, l).await
}

/// Sirve en un socket ya abierto (p. ej. en un puerto libre elegido por el sistema).
pub async fn serve_listener(
    state: Arc<AppState>,
    l: tokio::net::TcpListener,
) -> anyhow::Result<()> {
    tracing::info!("pcoded escuchando en http://{}", l.local_addr()?);
    tokio::spawn(reap_idle_lsp(Arc::downgrade(&state)));
    axum::serve(l, router(state)).await?;
    Ok(())
}

/// Cada minuto para los servidores de lenguaje inactivos (`[recursos] lsp_inactivo_min`); termina
/// cuando se suelta el estado del demonio.
async fn reap_idle_lsp(st: std::sync::Weak<AppState>) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
    tick.tick().await;
    loop {
        tick.tick().await;
        let Some(st) = st.upgrade() else { return };
        let stopped = st.lsp.reap_idle(std::time::Instant::now()).await;
        if !stopped.is_empty() {
            tracing::info!("servidores de lenguaje parados por inactividad: {stopped:?}");
        }
    }
}

/// Título y argumentos de `pcode spec …` para un paso pedido por `spec.run`.
pub fn spec_args(p: &serde_json::Value) -> Result<(String, Vec<String>), String> {
    let s = |k: &str| {
        p.get(k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
    };
    let name = s("name").unwrap_or_default();
    if !pcode_spec::status::valid_name(&name) {
        return Err(format!("nombre no válido: «{name}»"));
    }
    let mut args: Vec<String> = vec!["spec".into()];
    let title = match s("action").as_deref() {
        Some("draft") => {
            let d = s("description").ok_or("falta la descripción")?;
            args.extend(["nueva".into(), name.clone(), "--desde".into(), d]);
            format!("✦ Borrador de la especificación {name}")
        }
        Some("plan") => {
            args.extend(["planificar".into(), name.clone()]);
            if p.get("fresh").and_then(|v| v.as_bool()).unwrap_or(false) {
                args.push("--desde-cero".into());
            }
            format!("✦ Planificar {name}")
        }
        Some("implement") => {
            args.extend(["implementar".into(), name.clone()]);
            let mut t = format!("▶ Implementar {name}");
            if let Some(task) = s("task") {
                t.push_str(&format!(" · {task}"));
                args.extend(["--tarea".into(), task]);
            }
            if let Some(b) = s("backend") {
                t.push_str(&format!(" con {b}"));
                args.extend(["--backend".into(), b]);
            }
            t
        }
        Some("verify") => {
            args.extend(["verificar".into(), name.clone()]);
            return Ok((format!("✓ Verificar {name}"), args));
        }
        other => return Err(format!("acción desconocida: {}", other.unwrap_or(""))),
    };
    if let Some(m) = s("model") {
        args.extend(["--modelo".into(), m]);
    }
    if let Some(pr) = s("provider") {
        args.extend(["--proveedor".into(), pr]);
    }
    Ok((title, args))
}

/// Contexto máximo (en caracteres) de lo hablado que se pasa al continuar con un agente externo.
const FOLLOW_UP_CONTEXT: usize = 6000;

/// La tarea de un mensaje de seguimiento a un agente externo: lo hablado (los mensajes del
/// usuario y las respuestas del agente, los más recientes si no cabe todo) y lo que se pide ahora.
pub fn follow_up_task(history: &[TranscriptEntry], text: &str) -> String {
    let mut lines: Vec<String> = vec![];
    let mut used = 0;
    for e in history.iter().rev() {
        let line = match e {
            TranscriptEntry::User { text } => format!("Usuario: {text}"),
            TranscriptEntry::Assistant { text } if !text.trim().is_empty() => {
                format!("Agente: {text}")
            }
            _ => continue,
        };
        if used + line.len() > FOLLOW_UP_CONTEXT {
            lines.push("(…)".into());
            break;
        }
        used += line.len();
        lines.push(line);
    }
    lines.reverse();
    format!(
        "Seguimos con la misma conversación. Lo hablado hasta ahora:\n\n{}\n\nLo que te pido ahora:\n{text}",
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[test]
    fn pasos_de_una_especificacion() {
        let (t, a) =
            spec_args(&serde_json::json!({"name": "pagos", "action": "plan", "fresh": true}))
                .unwrap();
        assert_eq!(t, "✦ Planificar pagos");
        assert_eq!(a, ["spec", "planificar", "pagos", "--desde-cero"]);
        let (t, a) = spec_args(&serde_json::json!({
            "name": "pagos", "action": "implement", "task": "T2", "backend": "copilot", "model": "m"
        }))
        .unwrap();
        assert_eq!(t, "▶ Implementar pagos · T2 con copilot");
        assert_eq!(
            a,
            [
                "spec",
                "implementar",
                "pagos",
                "--tarea",
                "T2",
                "--backend",
                "copilot",
                "--modelo",
                "m"
            ]
        );
        let (_, a) = spec_args(
            &serde_json::json!({"name": "pagos", "action": "draft", "description": "cobrar"}),
        )
        .unwrap();
        assert_eq!(a, ["spec", "nueva", "pagos", "--desde", "cobrar"]);
        assert!(spec_args(&serde_json::json!({"name": "../x", "action": "plan"})).is_err());
        assert!(spec_args(&serde_json::json!({"name": "x", "action": "borrar"})).is_err());
        assert!(spec_args(&serde_json::json!({"name": "x", "action": "draft"})).is_err());
    }

    #[test]
    fn seguimiento_con_agente_lleva_lo_hablado() {
        let h = vec![
            TranscriptEntry::User {
                text: "crea un saludo".into(),
            },
            TranscriptEntry::Assistant {
                text: "He creado saludo.txt".into(),
            },
            TranscriptEntry::System {
                text: "backend: copilot · código: 0".into(),
            },
        ];
        let t = follow_up_task(&h, "ponlo en inglés");
        assert!(t.contains("Usuario: crea un saludo\nAgente: He creado saludo.txt"));
        assert!(t.ends_with("Lo que te pido ahora:\nponlo en inglés"));
        assert!(
            !t.contains("backend: copilot"),
            "la salida del sistema no entra"
        );
        // Si no cabe todo, se quedan los mensajes más recientes.
        let largo: Vec<TranscriptEntry> = (0..40)
            .map(|i| TranscriptEntry::User {
                text: format!("mensaje {i} {}", "x".repeat(300)),
            })
            .collect();
        let t = follow_up_task(&largo, "y ahora");
        assert!(t.contains("(…)") && t.contains("mensaje 39") && !t.contains("mensaje 0 "));
        assert!(t.len() < FOLLOW_UP_CONTEXT + 400);
    }

    fn app(token: Option<&str>, bin: &str) -> (Arc<AppState>, Router) {
        let st = AppState::new(std::env::temp_dir(), bin.into(), token.map(String::from));
        (st.clone(), router(st))
    }
    async fn call(
        app: &Router,
        method: &str,
        params: serde_json::Value,
        hdr: Option<(&str, &str)>,
    ) -> (StatusCode, serde_json::Value) {
        let mut rq = Request::post("/rpc").header("content-type", "application/json");
        if let Some((k, v)) = hdr {
            rq = rq.header(k, v);
        }
        let body =
            serde_json::json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string();
        let r = app
            .clone()
            .oneshot(rq.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let st = r.status();
        let b = r.into_body().collect().await.unwrap().to_bytes();
        (st, serde_json::from_slice(&b).unwrap_or_default())
    }

    #[tokio::test]
    async fn rpc_descartar_y_guardar_aparte() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_path_buf();
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(args)
                .current_dir(&root)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "t@t"]);
        git(&["config", "user.name", "t"]);
        std::fs::write(root.join("a.txt"), "uno\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "inicio"]);
        let a = router(AppState::new(root.clone(), "/bin/true".into(), None));
        // Un cambio sin preparar se descarta y el archivo vuelve al commit.
        std::fs::write(root.join("a.txt"), "dos\n").unwrap();
        let (_, v) = call(
            &a,
            "git.discard",
            serde_json::json!({"path": "a.txt"}),
            None,
        )
        .await;
        assert_eq!(v["result"], true, "{v}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "uno\n"
        );
        // Otro cambio se guarda aparte, la lista tiene una entrada y se recupera.
        std::fs::write(root.join("a.txt"), "tres\n").unwrap();
        let (_, v) = call(
            &a,
            "git.stash",
            serde_json::json!({"message": "prueba"}),
            None,
        )
        .await;
        assert!(v["error"].is_null(), "{v}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "uno\n"
        );
        let (_, v) = call(&a, "git.stashList", serde_json::json!({}), None).await;
        assert_eq!(v["result"].as_array().map(Vec::len), Some(1), "{v}");
        let (_, v) = call(&a, "git.stashPop", serde_json::json!({"index": 0}), None).await;
        assert!(v["error"].is_null(), "{v}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "tres\n"
        );
        // Una ruta que sale del repositorio da error.
        let (_, v) = call(&a, "git.discard", serde_json::json!({"path": "../x"}), None).await;
        assert!(v["error"].is_object(), "{v}");
    }

    #[tokio::test]
    async fn rpc_skills_y_banco() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("proyecto");
        std::fs::create_dir_all(root.join("bench/resultados")).unwrap();
        std::fs::write(
            root.join("bench/resultados/2026-11-01-glm.jsonl"),
            "{\"ok_primera\":true,\"ok_final\":true,\"tokens\":5,\"ms\":1}\n",
        )
        .unwrap();
        let a = router(AppState::new(root, "/bin/true".into(), None));
        // Sin skills en el proyecto, la lista está vacía.
        let (_, v) = call(&a, "skills.list", serde_json::json!({}), None).await;
        assert_eq!(v["result"], serde_json::json!([]), "{v}");
        // Un destino que no existe da un error claro.
        let (_, v) = call(
            &a,
            "skills.export",
            serde_json::json!({"target": "x"}),
            None,
        )
        .await;
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("destino desconocido"),
            "{v}"
        );
        // El resumen del banco sale del nombre del archivo y de sus líneas.
        let (_, v) = call(&a, "bench.summary", serde_json::json!({}), None).await;
        assert_eq!(v["result"][0]["backend"], "glm", "{v}");
        assert_eq!(v["result"][0]["okFirst"], 1, "{v}");
    }

    #[tokio::test]
    async fn rpc_historial_blame_log_y_show() {
        let d = tempfile::tempdir().unwrap();
        let raiz = d.path();
        let sh = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(args)
                .current_dir(raiz)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        sh(&["init", "-q"]);
        sh(&["config", "user.email", "t@t"]);
        sh(&["config", "user.name", "t"]);
        std::fs::write(raiz.join("a.txt"), "uno\ndos\n").unwrap();
        sh(&["add", "."]);
        sh(&["commit", "-qm", "inicio"]);
        let a = router(AppState::new(raiz.to_path_buf(), "/bin/true".into(), None));
        // git.log de un archivo: un commit con el asunto "inicio".
        let (_, v) = call(&a, "git.log", serde_json::json!({"path": "a.txt"}), None).await;
        let log = v["result"].as_array().unwrap();
        assert_eq!(log.len(), 1, "{v}");
        assert_eq!(log[0]["subject"], "inicio", "{v}");
        let sha = log[0]["sha"].as_str().unwrap().to_string();
        // git.blame: una entrada por línea del archivo.
        let (_, v) = call(&a, "git.blame", serde_json::json!({"path": "a.txt"}), None).await;
        assert_eq!(v["result"].as_array().unwrap().len(), 2, "{v}");
        // git.show: el diff del commit menciona el archivo; un sha no hexadecimal da error.
        let (_, v) = call(
            &a,
            "git.show",
            serde_json::json!({"sha": sha, "path": "a.txt"}),
            None,
        )
        .await;
        assert!(v["result"].as_str().unwrap().contains("+++ b/a.txt"), "{v}");
        let (_, v) = call(&a, "git.show", serde_json::json!({"sha": "--x"}), None).await;
        assert!(v["error"].is_object(), "{v}");
    }

    #[tokio::test]
    async fn rpc_commit_info_de_un_commit() {
        let d = tempfile::tempdir().unwrap();
        let raiz = d.path();
        let sh = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(args)
                .current_dir(raiz)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        sh(&["init", "-q"]);
        sh(&["config", "user.email", "t@t"]);
        sh(&["config", "user.name", "t"]);
        std::fs::write(raiz.join("a.txt"), "uno\n").unwrap();
        sh(&["add", "."]);
        sh(&["commit", "-qm", "inicio"]);
        let a = router(AppState::new(raiz.to_path_buf(), "/bin/true".into(), None));
        let (_, v) = call(&a, "git.log", serde_json::json!({}), None).await;
        let sha = v["result"][0]["sha"].as_str().unwrap().to_string();
        // git.commitInfo: asunto y archivo del commit.
        let (_, v) = call(&a, "git.commitInfo", serde_json::json!({"sha": sha}), None).await;
        assert_eq!(v["result"]["subject"], "inicio", "{v}");
        assert_eq!(v["result"]["files"][0]["path"], "a.txt", "{v}");
        // Una revisión que empieza por guion se rechaza.
        let (_, v) = call(
            &a,
            "git.commitInfo",
            serde_json::json!({"sha": "--x"}),
            None,
        )
        .await;
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("revisión no válida"),
            "{v}"
        );
    }

    #[tokio::test]
    async fn rpc_server_info() {
        let (_s, a) = app(None, "/bin/true");
        let (st, v) = call(&a, "server.info", serde_json::json!({}), None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v["result"]["version"], PROTOCOL_VERSION);
    }
    #[tokio::test]
    async fn rpc_metodo_desconocido() {
        let (_s, a) = app(None, "/bin/true");
        assert_eq!(
            call(&a, "x.y", serde_json::json!({}), None).await.1["error"]["code"],
            -32601
        );
    }
    #[tokio::test]
    async fn rpc_depuracion_sin_sesion_y_fuera_del_proyecto() {
        let (_s, a) = app(None, "/bin/true");
        // Sin depuración en marcha: parar dice que no había y un paso da un error claro.
        let (_, v) = call(&a, "debug.stop", serde_json::json!({}), None).await;
        assert_eq!(v["result"], false);
        for m in [
            "debug.continue",
            "debug.next",
            "debug.stepIn",
            "debug.stepOut",
        ] {
            let (_, v) = call(&a, m, serde_json::json!({}), None).await;
            assert_eq!(v["error"]["code"], -32000, "{m}");
        }
        let (_, v) = call(
            &a,
            "debug.variables",
            serde_json::json!({"frameId": 1}),
            None,
        )
        .await;
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("no hay ninguna depuración")
        );
        // El programa tiene que estar dentro del proyecto.
        let p = serde_json::json!({"program": "../../etc/passwd"});
        let (_, v) = call(&a, "debug.start", p, None).await;
        assert_eq!(v["error"]["code"], -32000);
    }
    #[tokio::test]
    async fn rpc_fantasma_desactivado_en_perfil_ligero() {
        let (st, a) = app(None, "/bin/true");
        st.lsp.set_limits(pcode_lsp::LspLimits {
            light: true,
            ..Default::default()
        });
        let (_, v) = call(
            &a,
            methods::ASSIST_INLINE,
            serde_json::json!({"path": "x.rs", "content": "ab", "offset": 1}),
            None,
        )
        .await;
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("perfil ligero")
        );
    }
    #[tokio::test]
    async fn rpc_fantasma_posicion_fuera_del_texto() {
        let (_s, a) = app(None, "/bin/true");
        let (_, v) = call(
            &a,
            methods::ASSIST_INLINE,
            serde_json::json!({"path": "x.rs", "content": "ab", "offset": 9}),
            None,
        )
        .await;
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("fuera del texto")
        );
    }
    #[tokio::test]
    async fn rpc_fantasma_ruta_fuera_de_la_raiz() {
        let (_s, a) = app(None, "/bin/true");
        let (_, v) = call(
            &a,
            methods::ASSIST_INLINE,
            serde_json::json!({"path": "../x.rs", "content": "ab", "offset": 1}),
            None,
        )
        .await;
        assert!(v["error"]["message"].as_str().unwrap().contains("fuera"));
    }
    #[tokio::test]
    async fn rpc_parametros_invalidos() {
        let (_s, a) = app(None, "/bin/true");
        assert_eq!(
            call(&a, "session.create", serde_json::json!({"nada":1}), None)
                .await
                .1["error"]["code"],
            -32602
        );
    }
    #[tokio::test]
    async fn rpc_pruebas_ejecutores_orden_y_resultados() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Cargo.toml"), "").unwrap();
        let a = router(AppState::new(
            d.path().to_path_buf(),
            "/bin/true".into(),
            None,
        ));
        // Detecta cargo en la raíz del proyecto.
        let (_, v) = call(&a, "tests.runners", serde_json::json!({}), None).await;
        assert_eq!(v["result"][0]["id"], "cargo", "{v}");
        // Orden de un test concreto; un nombre con `;` se rechaza.
        let p = serde_json::json!({"runner": "cargo", "test": "a::uno"});
        let (_, v) = call(&a, "tests.command", p, None).await;
        assert_eq!(v["result"], "cargo test -- --exact a::uno", "{v}");
        let p = serde_json::json!({"runner": "cargo", "test": "x; ls"});
        let (_, v) = call(&a, "tests.command", p, None).await;
        assert!(v["error"].is_object(), "{v}");
        // En modo `run` marca el test fallido; un modo desconocido da error.
        let salida = "test a::uno ... ok\ntest a::dos ... FAILED\n";
        let p = serde_json::json!({"runner": "cargo", "mode": "run", "output": salida});
        let (_, v) = call(&a, "tests.parse", p, None).await;
        assert_eq!(
            v["result"][1],
            serde_json::json!({"id": "a::dos", "ok": false}),
            "{v}"
        );
        let p = serde_json::json!({"runner": "cargo", "mode": "otro", "output": salida});
        let (_, v) = call(&a, "tests.parse", p, None).await;
        assert_eq!(v["error"]["code"], -32602, "{v}");
    }

    #[tokio::test]
    async fn rpc_sin_token_401() {
        let (_s, a) = app(Some("secreto"), "/bin/true");
        assert_eq!(
            call(&a, "server.info", serde_json::json!({}), None).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(
                &a,
                "server.info",
                serde_json::json!({}),
                Some(("authorization", "Bearer secreto"))
            )
            .await
            .0,
            StatusCode::OK
        );
    }
    // Usa `/bin/echo` como binario de pcode: solo existe en Unix.
    #[cfg(unix)]
    #[tokio::test]
    async fn sesion_con_proceso_emite_eventos_y_termina() {
        // `echo` hace de pcode: imprime sus argumentos y sale con 0.
        let (s, a) = app(None, "/bin/echo");
        let mut rx = s.events.subscribe();
        let (_, v) = call(
            &a,
            "session.create",
            serde_json::json!({"task":"haz algo","accept":"true"}),
            None,
        )
        .await;
        let sid = v["result"]["id"].as_i64().unwrap();
        let mut done = false;
        for _ in 0..50 {
            if let Ok(Ok(Event::SessionUpdated { session })) =
                tokio::time::timeout(Duration::from_millis(200), rx.recv()).await
                && session.state == SessionState::Done
            {
                done = true;
                break;
            }
        }
        assert!(done);
        let (_, t) = call(
            &a,
            "session.transcript",
            serde_json::json!({"session": sid}),
            None,
        )
        .await;
        let text = t["result"].to_string();
        assert!(text.contains("haz algo") && text.contains("run"), "{text}");
        let (_, l) = call(&a, "session.list", serde_json::json!({}), None).await;
        assert_eq!(l["result"][0]["state"], "done");
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn sesion_cancelable() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let script = d.path().join("lento.sh");
        std::fs::write(&script, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (s, a) = app(None, script.to_str().unwrap());
        let mut rx = s.events.subscribe();
        let (_, v) = call(&a, "session.create", serde_json::json!({"task":"x"}), None).await;
        let sid = v["result"]["id"].as_i64().unwrap();
        assert_eq!(
            call(
                &a,
                "session.cancel",
                serde_json::json!({"session": sid}),
                None
            )
            .await
            .1["result"],
            true
        );
        let mut cancelled = false;
        for _ in 0..50 {
            if let Ok(Ok(Event::SessionUpdated { session })) =
                tokio::time::timeout(Duration::from_millis(200), rx.recv()).await
                && session.state == SessionState::Cancelled
            {
                cancelled = true;
                break;
            }
        }
        assert!(cancelled);
        assert_eq!(
            call(
                &a,
                "session.cancel",
                serde_json::json!({"session": 999}),
                None
            )
            .await
            .1["result"],
            false
        );
    }
    #[tokio::test]
    async fn rpc_conflictos_lee_y_resuelve() {
        let dir = std::env::temp_dir().join(format!("pcode-conflictos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let s = std::process::Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(args)
                .status()
                .unwrap();
            assert!(s.success(), "git {args:?} falló");
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "t@t"]);
        git(&["config", "user.name", "t"]);
        std::fs::write(dir.join("a.txt"), "base\n").unwrap();
        git(&["add", "--", "a.txt"]);
        git(&["commit", "-q", "-m", "inicial"]);
        let con_marcas = "a\n<<<<<<< HEAD\nuno\n=======\ndos\n>>>>>>> rama\nz\n";
        std::fs::write(dir.join("a.txt"), con_marcas).unwrap();

        let a = router(AppState::new(dir.clone(), "/bin/true".into(), None));
        let (_, l) = call(
            &a,
            "git.conflict",
            serde_json::json!({"path": "a.txt"}),
            None,
        )
        .await;
        assert_eq!(l["result"]["conflicts"], 1);
        assert_eq!(l["result"]["segments"][1]["oursLabel"], "HEAD");
        assert_eq!(l["result"]["segments"][1]["theirsLabel"], "rama");

        let (_, l) = call(
            &a,
            "git.resolveConflict",
            serde_json::json!({"path": "a.txt", "choices": []}),
            None,
        )
        .await;
        assert!(
            l["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("se esperaban")
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            con_marcas
        );

        let (_, l) = call(
            &a,
            "git.resolveConflict",
            serde_json::json!({"path": "a.txt", "choices": ["theirs"]}),
            None,
        )
        .await;
        assert_eq!(l["result"], true);
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt")).unwrap(),
            "a\ndos\nz\n"
        );
        let (_, l) = call(
            &a,
            "git.resolveConflict",
            serde_json::json!({"path": "-x", "choices": []}),
            None,
        )
        .await;
        assert!(l["error"].is_object());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn aprobaciones_por_rpc() {
        let (s, a) = app(None, "/bin/true");
        let b = s.approvals.clone();
        let h =
            tokio::spawn(
                async move { b.request(1, "git push", "irreversible", "agente:s-1").await },
            );
        let mut id = 0;
        for _ in 0..100 {
            let (_, l) = call(&a, "approvals.list", serde_json::json!({}), None).await;
            if let Some(x) = l["result"][0]["id"].as_u64() {
                id = x;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(id > 0);
        assert_eq!(
            call(
                &a,
                "approvals.decide",
                serde_json::json!({"id": id, "allowed": true}),
                None
            )
            .await
            .1["result"],
            true
        );
        assert!(h.await.unwrap());
    }
    #[tokio::test]
    async fn web_sirve_index_con_cabeceras() {
        let (_s, a) = app(None, "/bin/true");
        let r = a
            .oneshot(Request::get("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(
            r.headers()
                .get("content-security-policy")
                .unwrap()
                .to_str()
                .unwrap()
                .contains("default-src 'self'")
        );
        assert_eq!(
            r.headers().get("x-content-type-options").unwrap(),
            "nosniff"
        );
        let b = r.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&b).contains("<title>PublicCode</title>"));
    }
    #[tokio::test]
    async fn web_modulo_desconocido_404() {
        let (_s, a) = app(None, "/bin/true");
        let r = a
            .oneshot(
                Request::get("/studio/no_existe.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
    }
    #[tokio::test]
    async fn web_modulo_sin_token_401() {
        let (_s, a) = app(Some("tk"), "/bin/true");
        let r = a
            .oneshot(
                Request::get("/studio/no_existe.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    }
    #[tokio::test]
    async fn web_con_token_pone_cookie() {
        let (_s, a) = app(Some("tk"), "/bin/true");
        let r = a
            .clone()
            .oneshot(Request::get("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        let r = a
            .oneshot(Request::get("/?t=tk").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(
            r.headers()
                .get("set-cookie")
                .unwrap()
                .to_str()
                .unwrap()
                .contains("HttpOnly")
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn workspace_por_rpc_y_terminal_con_eventos() {
        let d = tempfile::tempdir().unwrap();
        let st = AppState::new(d.path().to_path_buf(), "/bin/true".into(), None);
        let a = router(st.clone());
        let mut rx = st.events.subscribe();
        let (_, v) = call(
            &a,
            "fs.write",
            serde_json::json!({"path": "a/b.txt", "content": "hola"}),
            None,
        )
        .await;
        assert_eq!(v["result"], true);
        let (_, v) = call(&a, "fs.read", serde_json::json!({"path": "a/b.txt"}), None).await;
        assert_eq!(v["result"]["content"], "hola");
        let (_, v) = call(&a, "fs.read", serde_json::json!({"path": "../x"}), None).await;
        assert!(v["error"]["message"].as_str().unwrap().contains("fuera"));
        let (_, v) = call(
            &a,
            "terminal.run",
            serde_json::json!({"command": "rm -rf /"}),
            None,
        )
        .await;
        assert!(v["error"]["message"].as_str().unwrap().contains("denegada"));
        let (_, v) = call(
            &a,
            "terminal.run",
            serde_json::json!({"command": "echo desde-terminal; exit 3"}),
            None,
        )
        .await;
        let tid = v["result"]["id"].as_u64().unwrap();
        let (mut out, mut code) = (String::new(), None);
        for _ in 0..100 {
            match tokio::time::timeout(Duration::from_millis(100), rx.recv()).await {
                Ok(Ok(Event::TerminalOutput { id, text })) if id == tid => out.push_str(&text),
                Ok(Ok(Event::TerminalExit { id, code: c })) if id == tid => {
                    code = c;
                    break;
                }
                _ => {}
            }
        }
        assert!(out.contains("desde-terminal"), "{out}");
        assert_eq!(code, Some(3));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sesion_de_conversacion_con_aprobacion_y_segundo_mensaje() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        // Un `pcode chat --formato jsonl` falso: responde, pide una aprobación, repite lo que
        // recibe y atiende un segundo mensaje.
        let fake = d.path().join("pcode-falso");
        std::fs::write(
            &fake,
            r#"#!/bin/sh
read primero
echo '{"tipo":"delta","texto":"ho"}'
echo '{"tipo":"texto","texto":"hola"}'
echo '{"tipo":"tool","nombre":"bash","argumentos":{"command":"git push"}}'
echo '{"tipo":"aprobacion","id":1,"accion":"bash git push","motivo":"orden con efectos"}'
read respuesta
echo "{\"tipo\":\"info\",\"texto\":$(printf '%s' "$respuesta" | sed 's/"/\\"/g; s/^/"/; s/$/"/')}"
echo '{"tipo":"resultado","nombre":"bash","error":false,"contenido":"ok"}'
echo '{"tipo":"fin","problema":null}'
read segundo
echo '{"tipo":"texto","texto":"segunda"}'
echo '{"tipo":"fin","problema":null}'
"#,
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let st = AppState::new(d.path().to_path_buf(), fake, None);
        let a = router(st.clone());
        let mut rx = st.events.subscribe();
        let (_, v) = call(
            &a,
            "session.create",
            serde_json::json!({"task": "sube"}),
            None,
        )
        .await;
        let sid = v["result"]["id"].as_i64().unwrap();
        async fn wait_for(
            rx: &mut broadcast::Receiver<Event>,
            mut f: impl FnMut(&Event) -> bool,
        ) -> bool {
            for _ in 0..100 {
                if let Ok(Ok(e)) = tokio::time::timeout(Duration::from_millis(100), rx.recv()).await
                    && f(&e)
                {
                    return true;
                }
            }
            false
        }
        let mut aid = 0;
        assert!(
            wait_for(&mut rx, |e| match e {
                Event::ApprovalRequested { approval } => {
                    aid = approval.id;
                    true
                }
                _ => false,
            })
            .await
        );
        assert_eq!(st.state_of(sid), Some(SessionState::WaitingApproval));
        call(
            &a,
            "approvals.decide",
            serde_json::json!({"id": aid, "allowed": true}),
            None,
        )
        .await;
        let done = |e: &Event| matches!(e, Event::SessionUpdated { session } if session.state == SessionState::Done);
        assert!(wait_for(&mut rx, done).await);
        let (_, v) = call(
            &a,
            "session.send",
            serde_json::json!({"session": sid, "text": "más"}),
            None,
        )
        .await;
        assert_eq!(v["result"], true, "{v}");
        assert!(wait_for(&mut rx, done).await);
        let (_, t) = call(
            &a,
            "session.transcript",
            serde_json::json!({"session": sid}),
            None,
        )
        .await;
        let t = t["result"].to_string();
        assert!(
            t.contains("hola") && t.contains("⏺ bash git push") && t.contains("segunda"),
            "{t}"
        );
        assert!(
            t.contains(r#"\"permitir\":true"#),
            "la decisión llegó al agente: {t}"
        );
    }

    #[tokio::test]
    async fn rpc_esquema_simbolos_puntos_de_control_actividad_y_asistente() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        std::fs::write(
            root.join("lib.rs"),
            "pub struct Caja;\nimpl Caja {\n    pub fn abre(&self) {}\n}\n",
        )
        .unwrap();
        let st = AppState::new(root.clone(), "/bin/true".into(), None);
        let a = router(st);
        let (_, v) = call(
            &a,
            "fs.outline",
            serde_json::json!({"path": "lib.rs"}),
            None,
        )
        .await;
        assert_eq!(v["result"][2]["name"], "abre", "{v}");
        assert_eq!(v["result"][2]["depth"], 1);
        let (_, v) = call(
            &a,
            "fs.outline",
            serde_json::json!({"path": "x.py", "content": "def f():\n    pass\n"}),
            None,
        )
        .await;
        assert_eq!(v["result"][0]["name"], "f", "contenido sin guardar: {v}");
        let (_, v) = call(
            &a,
            "search.symbols",
            serde_json::json!({"query": "abr"}),
            None,
        )
        .await;
        assert_eq!(v["result"][0]["path"], "lib.rs", "{v}");

        // Un turno del agente con punto de control, y deshacerlo por RPC.
        let mut cp = pcode_core::Checkpoints::open(&root);
        cp.begin_turn("renombra");
        cp.save("lib.rs").unwrap();
        std::fs::write(root.join("lib.rs"), "pub struct Cofre;\n").unwrap();
        let (_, v) = call(&a, "checkpoint.list", serde_json::json!({}), None).await;
        assert_eq!(v["result"][0]["label"], "renombra", "{v}");
        assert_eq!(v["result"][0]["changes"][0]["path"], "lib.rs");
        let (_, v) = call(&a, "checkpoint.undo", serde_json::json!({}), None).await;
        assert_eq!(v["result"]["undone"], true, "{v}");
        assert!(
            std::fs::read_to_string(root.join("lib.rs"))
                .unwrap()
                .contains("Caja")
        );
        let (_, v) = call(&a, "checkpoint.undo", serde_json::json!({}), None).await;
        assert!(v["result"].is_null());
        let (_, v) = call(&a, "checkpoint.redo", serde_json::json!({}), None).await;
        assert_eq!(v["result"]["undone"], false);

        let (_, v) = call(&a, "workspace.activity", serde_json::json!({}), None).await;
        assert_eq!(v["result"]["intact"], true, "{v}");
        let (_, v) = call(
            &a,
            "assist.prompt",
            serde_json::json!({"kind": "arreglar", "path": "lib.rs",
                "diagnostics": [{"line": 0, "message": "nombre raro", "severity": 2}]}),
            None,
        )
        .await;
        assert!(v["result"].as_str().unwrap().contains("nombre raro"), "{v}");
        let (_, v) = call(
            &a,
            "assist.prompt",
            serde_json::json!({"kind": "otro"}),
            None,
        )
        .await;
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("desconocido")
        );
        let (_, v) = call(
            &a,
            "git.lineChanges",
            serde_json::json!({"path": "lib.rs"}),
            None,
        )
        .await;
        assert_eq!(v["result"], serde_json::json!([]), "sin git, sin marcas");
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn cancelar_mata_tambien_a_los_nietos() {
        let mut child = tokio::process::Command::new("sh")
            .args(["-c", "sleep 30 & sleep 30; true"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id().unwrap();
        let mut found = vec![];
        for _ in 0..50 {
            found = descendants(pid);
            if found.len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(found.len() >= 2, "{found:?}");
        let out = child.stdout.take().unwrap();
        let reader = tokio::spawn(async move {
            let mut r = BufReader::new(out);
            let mut s = String::new();
            while r.read_line(&mut s).await.unwrap_or(0) > 0 {}
        });
        let t0 = std::time::Instant::now();
        kill_tree(&mut child).await;
        join_readers(reader, tokio::spawn(async {})).await;
        assert!(t0.elapsed() < Duration::from_secs(5));
        for p in found {
            let alive = std::fs::read_to_string(format!("/proc/{p}/stat"))
                .map(|s| !s.contains(") Z "))
                .unwrap_or(false);
            assert!(!alive, "el proceso {p} sigue vivo");
        }
    }

    #[tokio::test]
    async fn rpc_ajustes_de_modelos() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("proyecto");
        std::fs::create_dir_all(&root).unwrap();
        let st = AppState::new(root.clone(), "/bin/true".into(), None);
        st.set_global_config(Some(d.path().join("usuario/pcode.toml")));
        let a = router(st);
        let (_, v) = call(&a, "settings.get", serde_json::json!({}), None).await;
        assert!(v["result"]["presets"].as_array().unwrap().len() >= 6, "{v}");
        let (_, v) = call(
            &a,
            "settings.saveProvider",
            serde_json::json!({"scope": "global", "makeDefault": true,
                "provider": {"name": "ollama", "kind": "openai-compatible",
                    "url": "http://127.0.0.1:11434/v1", "keyEnv": "", "model": "qwen3"}}),
            None,
        )
        .await;
        assert_eq!(v["result"]["defaultProvider"], "ollama", "{v}");
        assert_eq!(v["result"]["providers"][0]["model"], "qwen3");
        let (_, v) = call(
            &a,
            "settings.saveProvider",
            serde_json::json!({"scope": "global", "provider": {"name": "x", "kind": "anthropic", "keyEnv": "sk-ant-123"}}),
            None,
        )
        .await;
        assert!(
            v["error"]["message"].as_str().unwrap().contains("variable"),
            "{v}"
        );
        let (_, v) = call(
            &a,
            "settings.setDefault",
            serde_json::json!({"scope": "proyecto", "provider": "ollama", "model": "llama3.3"}),
            None,
        )
        .await;
        assert_eq!(
            v["result"]["defaultModel"], "llama3.3",
            "el proyecto manda: {v}"
        );
        assert!(
            std::fs::read_to_string(root.join("pcode.toml"))
                .unwrap()
                .contains("llama3.3")
        );
        let (_, v) = call(
            &a,
            "settings.deleteProvider",
            serde_json::json!({"scope": "global", "name": "ollama"}),
            None,
        )
        .await;
        assert_eq!(v["result"]["providers"].as_array().unwrap().len(), 0, "{v}");
        let (_, v) = call(&a, "settings.detect", serde_json::json!({}), None).await;
        assert!(v["result"].is_array(), "{v}");
    }

    /// Estado del demonio con un proyecto propio (`repo`), no el directorio temporal del sistema.
    fn app_en(repo: &std::path::Path, bin: &str) -> (Arc<AppState>, Router) {
        let st = AppState::new(repo.to_path_buf(), bin.into(), None);
        (st.clone(), router(st))
    }

    /// Proyecto temporal con una única tarea `a` que acepta siempre.
    fn proyecto_con_tarea() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("tareas")).unwrap();
        std::fs::write(
            d.path().join("tareas").join("a.md"),
            "<!-- acepta: true -->\n# a\n",
        )
        .unwrap();
        d
    }

    #[tokio::test]
    async fn flujo_rpc_status_lista_tareas() {
        let d = proyecto_con_tarea();
        let (_, a) = app_en(d.path(), "/bin/true");
        let (code, v) = call(&a, "flow.status", serde_json::json!({}), None).await;
        assert_eq!(code, StatusCode::OK, "{v}");
        assert_eq!(
            v["result"]["tasks"],
            serde_json::json!([{"id": "a", "state": "pending", "attempts": 0}]),
            "{v}"
        );
        assert_eq!(v["result"]["running"], false, "{v}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn flujo_rpc_run_lanza_sesion_y_emite_task_updated() {
        // `/bin/true` hace de pcode: sale con 0 sin hacer nada.
        let d = proyecto_con_tarea();
        let (st, a) = app_en(d.path(), "/bin/true");
        // Nos suscribimos antes de lanzar: el primer aviso puede salir enseguida.
        let mut rx = st.events.subscribe();
        let (_, v) = call(
            &a,
            "flow.run",
            serde_json::json!({"backend": "modelo"}),
            None,
        )
        .await;
        assert_eq!(v["result"]["backend"], "flow", "{v}");
        let visto = tokio::time::timeout(Duration::from_secs(5), async {
            while let Ok(e) = rx.recv().await {
                if let Event::TaskUpdated { task } = e
                    && task.id == "a"
                {
                    return true;
                }
            }
            false
        })
        .await;
        assert!(visto.unwrap_or(false), "no llegó TaskUpdated de a");
    }

    #[tokio::test]
    async fn flujo_rpc_run_sin_backend() {
        let d = proyecto_con_tarea();
        let (_, a) = app_en(d.path(), "/bin/true");
        let (_, v) = call(&a, "flow.run", serde_json::json!({}), None).await;
        assert_eq!(v["error"]["code"], -32602, "{v}");
    }

    #[tokio::test]
    async fn flujo_rpc_stop_crea_el_archivo() {
        let d = proyecto_con_tarea();
        let (_, a) = app_en(d.path(), "/bin/true");
        let (_, v) = call(&a, "flow.stop", serde_json::json!({}), None).await;
        assert_eq!(v["result"], true, "{v}");
        assert!(d.path().join(".pcode").join("STOP").is_file());
    }
}
