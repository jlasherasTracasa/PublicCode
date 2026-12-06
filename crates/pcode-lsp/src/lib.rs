//! Cliente LSP (Language Server Protocol) para el editor: ir a la definición, referencias, hover y
//! diagnósticos, con los servidores de cada lenguaje (rust-analyzer, typescript-language-server,
//! pyright, gopls, clangd…). Las posiciones van en unidades UTF-16, como en el navegador.
pub mod completion;
pub mod edits;
pub mod workspace_edit;

use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, oneshot};

/// Tiempo máximo de las peticiones normales (`initialize` puede tardar más).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const INIT_TIMEOUT: Duration = Duration::from_secs(60);

/// Una posición en un archivo del proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// Ruta relativa a la raíz (con `/`), o absoluta si está fuera del proyecto.
    pub path: String,
    /// Línea (desde 0).
    pub line: u32,
    /// Columna en unidades UTF-16 (desde 0).
    pub character: u32,
}

/// Un diagnóstico (error, aviso…).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    /// Línea inicial (desde 0).
    pub line: u32,
    /// Columna inicial.
    pub character: u32,
    /// Línea final.
    pub end_line: u32,
    /// Columna final.
    pub end_character: u32,
    /// 1 error, 2 aviso, 3 información, 4 pista.
    pub severity: u8,
    /// Mensaje.
    pub message: String,
    /// Origen (rustc, pyright…).
    pub source: String,
}

/// Recibe los diagnósticos publicados: `(ruta relativa, diagnósticos)`.
pub type DiagnosticsSink = Arc<dyn Fn(String, Vec<Diagnostic>) + Send + Sync>;

/// `file://` URI de una ruta absoluta (también para rutas de Windows).
pub fn path_to_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Ruta de una `file://` URI.
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut dec = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&rest[i + 1..i + 3], 16)
        {
            dec.push(v);
            i += 3;
            continue;
        }
        dec.push(bytes[i]);
        i += 1;
    }
    let s = String::from_utf8_lossy(&dec).into_owned();
    // `/C:/x` → `C:/x` en Windows.
    let s = if s.len() > 2 && s.as_bytes()[0] == b'/' && s.as_bytes()[2] == b':' {
        s[1..].to_string()
    } else {
        s
    };
    Some(PathBuf::from(s))
}

/// Identificador de lenguaje LSP según la extensión.
pub fn language_id(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "rs" => "rust",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "typescriptreact",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "py" | "pyi" => "python",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "cpp",
        _ => return None,
    })
}

/// Servidor por defecto para un lenguaje (grupo, orden). Los de JS/TS comparten servidor.
pub fn default_server(lang: &str) -> Option<(&'static str, Vec<&'static str>)> {
    Some(match lang {
        "rust" => ("rust", vec!["rust-analyzer"]),
        "typescript" | "typescriptreact" | "javascript" | "javascriptreact" => {
            ("typescript", vec!["typescript-language-server", "--stdio"])
        }
        "python" => ("python", vec!["pyright-langserver", "--stdio"]),
        "go" => ("go", vec!["gopls"]),
        "c" | "cpp" => ("c", vec!["clangd"]),
        _ => return None,
    })
}

/// Servidores posibles para un lenguaje, en orden de preferencia: (grupo, órdenes). Con `light`
/// van primero los que gastan menos memoria (para Python, `jedi-language-server` y `pylsp`
/// antes que `pyright`, que necesita Node y varios cientos de MB).
pub fn server_candidates(
    lang: &str,
    light: bool,
) -> Option<(&'static str, Vec<Vec<&'static str>>)> {
    let (group, first) = default_server(lang)?;
    let mut c = vec![first];
    if group == "python" {
        c.push(vec!["basedpyright-langserver", "--stdio"]);
        c.push(vec!["pylsp"]);
        c.push(vec!["jedi-language-server"]);
        if light {
            c.reverse();
        }
    }
    Some((group, c))
}

/// La primera orden cuyo programa existe según `exists`; si no hay ninguna, la primera (así el
/// error dice qué instalar).
pub fn pick_command(candidates: &[Vec<&str>], exists: impl Fn(&str) -> bool) -> Vec<String> {
    candidates
        .iter()
        .find(|c| c.first().is_some_and(|p| exists(p)))
        .or(candidates.first())
        .map(|c| c.iter().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

/// Si `prog` se puede ejecutar: una ruta que existe, o un nombre que está en el `PATH`.
pub fn on_path(prog: &str) -> bool {
    if prog.contains('/') || prog.contains('\\') {
        return Path::new(prog).is_file();
    }
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    let exts: &[&str] = if cfg!(windows) {
        &["", ".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(&path)
        .any(|d| exts.iter().any(|e| d.join(format!("{prog}{e}")).is_file()))
}

/// Límites del gestor de servidores de lenguaje (de `[recursos]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LspLimits {
    /// Servidores vivos a la vez (al menos 1).
    pub max: usize,
    /// Tiempo sin usarse tras el que se para un servidor (None = nunca).
    pub idle: Option<Duration>,
    /// Perfil ligero: elige primero los servidores que gastan menos.
    pub light: bool,
}

impl Default for LspLimits {
    fn default() -> Self {
        LspLimits {
            max: 4,
            idle: Some(Duration::from_secs(30 * 60)),
            light: false,
        }
    }
}

type Pending = Arc<std::sync::Mutex<HashMap<u64, oneshot::Sender<Value>>>>;

/// Conexión con un servidor LSP.
pub struct LspClient {
    root: PathBuf,
    writer: Mutex<Box<dyn AsyncWrite + Unpin + Send>>,
    pending: Pending,
    next: AtomicU64,
    versions: std::sync::Mutex<HashMap<String, i64>>,
    _child: Option<std::sync::Mutex<tokio::process::Child>>,
}

async fn write_msg(w: &mut (dyn AsyncWrite + Unpin + Send), v: &Value) -> std::io::Result<()> {
    let body = v.to_string();
    w.write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
        .await?;
    w.write_all(body.as_bytes()).await?;
    w.flush().await
}

/// Lee un mensaje con cabeceras `Content-Length`; `None` al cerrarse el flujo.
pub async fn read_msg<R: AsyncRead + Unpin>(r: &mut BufReader<R>) -> Option<Value> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some(v) = l.to_ascii_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let n = len?;
    if n > 64 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf).await.ok()?;
    serde_json::from_slice(&buf).ok()
}

/// Una acción de código con las ediciones que aplica.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CodeAction {
    /// Título que muestra el editor.
    pub title: String,
    /// Tipo de acción (`quickfix`, `refactor`…); vacío si el servidor no lo dice.
    pub kind: String,
    /// Ediciones por archivo que aplica la acción.
    pub edits: Vec<workspace_edit::FileEdits>,
}

impl LspClient {
    /// Cliente sobre un par de flujos (pruebas o transportes propios).
    pub fn from_streams(
        root: &Path,
        reader: impl AsyncRead + Unpin + Send + 'static,
        writer: impl AsyncWrite + Unpin + Send + 'static,
        sink: DiagnosticsSink,
    ) -> Arc<LspClient> {
        Self::build(root, reader, writer, None, sink)
    }

    fn build(
        root: &Path,
        reader: impl AsyncRead + Unpin + Send + 'static,
        writer: impl AsyncWrite + Unpin + Send + 'static,
        child: Option<tokio::process::Child>,
        sink: DiagnosticsSink,
    ) -> Arc<LspClient> {
        let pending: Pending = Arc::default();
        let c = Arc::new(LspClient {
            root: root.to_path_buf(),
            writer: Mutex::new(Box::new(writer)),
            pending: pending.clone(),
            next: AtomicU64::new(1),
            versions: std::sync::Mutex::new(HashMap::new()),
            _child: child.map(std::sync::Mutex::new),
        });
        let weak = Arc::downgrade(&c);
        let root = root.to_path_buf();
        tokio::spawn(async move {
            let mut r = BufReader::new(reader);
            while let Some(v) = read_msg(&mut r).await {
                let method = v.get("method").and_then(Value::as_str);
                match (v.get("id"), method) {
                    (Some(id), None) => {
                        if let Some(id) = id.as_u64()
                            && let Some(tx) = pending.lock().unwrap().remove(&id)
                        {
                            let _ = tx.send(v);
                        }
                    }
                    (Some(_), Some(m)) => {
                        // Peticiones del servidor: se contesta lo mínimo para que no se bloquee.
                        let result = match m {
                            "workspace/configuration" => {
                                let n = v["params"]["items"]
                                    .as_array()
                                    .map(|a| a.len())
                                    .unwrap_or(1);
                                Value::Array(vec![Value::Null; n])
                            }
                            "workspace/workspaceFolders" => json!([]),
                            _ => Value::Null,
                        };
                        if let Some(c) = weak.upgrade() {
                            let resp = json!({"jsonrpc": "2.0", "id": v["id"], "result": result});
                            let _ = write_msg(&mut **c.writer.lock().await, &resp).await;
                        }
                    }
                    (None, Some("textDocument/publishDiagnostics")) => {
                        let p = &v["params"];
                        let Some(path) = p["uri"].as_str().and_then(uri_to_path) else {
                            continue;
                        };
                        let rel = rel_path(&root, &path);
                        let diags = p["diagnostics"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|d| Diagnostic {
                                line: d["range"]["start"]["line"].as_u64().unwrap_or(0) as u32,
                                character: d["range"]["start"]["character"].as_u64().unwrap_or(0)
                                    as u32,
                                end_line: d["range"]["end"]["line"].as_u64().unwrap_or(0) as u32,
                                end_character: d["range"]["end"]["character"].as_u64().unwrap_or(0)
                                    as u32,
                                severity: d["severity"].as_u64().unwrap_or(1) as u8,
                                message: d["message"].as_str().unwrap_or_default().to_string(),
                                source: d["source"].as_str().unwrap_or_default().to_string(),
                            })
                            .collect();
                        sink(rel, diags);
                    }
                    _ => {}
                }
            }
            pending.lock().unwrap().clear();
        });
        c
    }

    /// Cierra el servidor con educación (`shutdown` y `exit`, como mucho 2 s); al soltar el último
    /// `Arc`, el proceso se mata si sigue vivo (`kill_on_drop`).
    pub async fn shutdown(&self) {
        let _ = self
            .request("shutdown", Value::Null, Duration::from_secs(2))
            .await;
        let _ =
            tokio::time::timeout(Duration::from_secs(1), self.notify("exit", Value::Null)).await;
    }

    /// Lanza el servidor en `root` y lo inicializa.
    pub async fn spawn(
        root: &Path,
        command: &[String],
        sink: DiagnosticsSink,
    ) -> Result<Arc<LspClient>, String> {
        let (prog, args) = command.split_first().ok_or("orden LSP vacía")?;
        let mut cmd = tokio::process::Command::new(prog);
        cmd.args(args)
            .current_dir(root)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("no se pudo lanzar {prog}: {e}"))?;
        let (Some(out), Some(inp)) = (child.stdout.take(), child.stdin.take()) else {
            return Err("sin stdio".into());
        };
        let c = Self::build(root, out, inp, Some(child), sink);
        c.initialize().await?;
        Ok(c)
    }

    /// Petición con tiempo máximo.
    pub async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        if let Err(e) = write_msg(&mut **self.writer.lock().await, &msg).await {
            self.pending.lock().unwrap().remove(&id);
            return Err(format!("servidor LSP caído: {e}"));
        }
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(v)) => match v.get("error") {
                Some(e) => Err(e["message"].as_str().unwrap_or("error LSP").to_string()),
                None => Ok(v["result"].clone()),
            },
            Ok(Err(_)) => Err("el servidor LSP se cerró".into()),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err(format!("el servidor LSP no respondió a {method}"))
            }
        }
    }

    async fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        let msg = json!({"jsonrpc": "2.0", "method": method, "params": params});
        write_msg(&mut **self.writer.lock().await, &msg)
            .await
            .map_err(|e| e.to_string())
    }

    async fn initialize(&self) -> Result<(), String> {
        let root_uri = path_to_uri(&self.root);
        let name = self
            .root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": root_uri,
                "workspaceFolders": [{"uri": root_uri, "name": name}],
                "capabilities": {
                    "textDocument": {
                        "synchronization": {"didSave": true},
                        "definition": {"linkSupport": false},
                        "references": {},
                        "completion": {"completionItem": {"snippetSupport": false}},
                        "formatting": {},
                        "hover": {"contentFormat": ["plaintext", "markdown"]},
                        "rename": {},
                        "codeAction": {"codeActionLiteralSupport": {"codeActionKind": {"valueSet": ["quickfix", "refactor", "source"]}}},
                        "publishDiagnostics": {"relatedInformation": false}
                    },
                    "workspace": {"configuration": true, "workspaceFolders": true},
                    "general": {"positionEncodings": ["utf-16"]}
                },
                "clientInfo": {"name": "pcode"}
            }),
            INIT_TIMEOUT,
        )
        .await?;
        self.notify("initialized", json!({})).await
    }

    fn abs(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Abre o actualiza un documento (sincronización completa).
    pub async fn sync(&self, rel: &str, text: &str) -> Result<(), String> {
        let uri = path_to_uri(&self.abs(rel));
        let version = {
            let mut v = self.versions.lock().unwrap();
            let e = v.entry(rel.to_string()).or_insert(0);
            *e += 1;
            *e
        };
        if version == 1 {
            let lang = language_id(rel).unwrap_or("plaintext");
            self.notify(
                "textDocument/didOpen",
                json!({"textDocument": {"uri": uri, "languageId": lang, "version": version, "text": text}}),
            )
            .await
        } else {
            self.notify(
                "textDocument/didChange",
                json!({"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}),
            )
            .await
        }
    }

    /// Avisa de que el documento se guardó (algunos servidores solo comprueban al guardar).
    pub async fn saved(&self, rel: &str) -> Result<(), String> {
        let uri = path_to_uri(&self.abs(rel));
        self.notify(
            "textDocument/didSave",
            json!({"textDocument": {"uri": uri}}),
        )
        .await
    }

    fn position(&self, rel: &str, line: u32, character: u32) -> Value {
        json!({"textDocument": {"uri": path_to_uri(&self.abs(rel))}, "position": {"line": line, "character": character}})
    }

    fn locations(&self, v: &Value) -> Vec<Location> {
        let items: Vec<&Value> = match v {
            Value::Array(a) => a.iter().collect(),
            Value::Null => vec![],
            o => vec![o],
        };
        items
            .into_iter()
            .filter_map(|l| {
                let uri = l.get("uri").or_else(|| l.get("targetUri"))?.as_str()?;
                let range = l.get("range").or_else(|| l.get("targetSelectionRange"))?;
                let path = uri_to_path(uri)?;
                Some(Location {
                    path: rel_path(&self.root, &path),
                    line: range["start"]["line"].as_u64()? as u32,
                    character: range["start"]["character"].as_u64()? as u32,
                })
            })
            .collect()
    }

    /// Ir a la definición.
    pub async fn definition(
        &self,
        rel: &str,
        line: u32,
        character: u32,
    ) -> Result<Vec<Location>, String> {
        let v = self
            .request(
                "textDocument/definition",
                self.position(rel, line, character),
                REQUEST_TIMEOUT,
            )
            .await?;
        Ok(self.locations(&v))
    }

    /// Referencias (incluida la declaración).
    pub async fn references(
        &self,
        rel: &str,
        line: u32,
        character: u32,
    ) -> Result<Vec<Location>, String> {
        let mut p = self.position(rel, line, character);
        p["context"] = json!({"includeDeclaration": true});
        let v = self
            .request("textDocument/references", p, REQUEST_TIMEOUT)
            .await?;
        Ok(self.locations(&v))
    }

    /// Texto del hover (tipos, documentación).
    pub async fn hover(&self, rel: &str, line: u32, character: u32) -> Result<String, String> {
        let v = self
            .request(
                "textDocument/hover",
                self.position(rel, line, character),
                REQUEST_TIMEOUT,
            )
            .await?;
        let c = &v["contents"];
        let text = match c {
            Value::String(s) => s.clone(),
            Value::Array(a) => a
                .iter()
                .map(|x| {
                    x.as_str()
                        .map(String::from)
                        .unwrap_or_else(|| x["value"].as_str().unwrap_or_default().to_string())
                })
                .collect::<Vec<_>>()
                .join("\n\n"),
            Value::Object(_) => c["value"].as_str().unwrap_or_default().to_string(),
            _ => String::new(),
        };
        Ok(text)
    }

    /// Propuestas de autocompletado en una posición (hay que llamar antes a `sync`).
    pub async fn completion(
        &self,
        rel: &str,
        line: u32,
        character: u32,
    ) -> Result<Vec<completion::CompletionItem>, String> {
        let v = self
            .request(
                "textDocument/completion",
                self.position(rel, line, character),
                REQUEST_TIMEOUT,
            )
            .await?;
        Ok(crate::completion::parse_completion(&v))
    }

    /// Ediciones para formatear el documento entero (hay que llamar antes a `sync`).
    pub async fn formatting(&self, rel: &str) -> Result<Vec<edits::TextEdit>, String> {
        let params = json!({
            "textDocument": {"uri": path_to_uri(&self.abs(rel))},
            "options": {"tabSize": 4, "insertSpaces": true}
        });
        let v = self
            .request("textDocument/formatting", params, REQUEST_TIMEOUT)
            .await?;
        Ok(edits::parse_text_edits(&v))
    }

    /// Renombra el símbolo de la posición: devuelve las ediciones por archivo (no las aplica).
    pub async fn rename(
        &self,
        rel: &str,
        line: u32,
        character: u32,
        new_name: &str,
    ) -> Result<Vec<workspace_edit::FileEdits>, String> {
        if new_name.is_empty() || new_name.chars().any(char::is_whitespace) {
            return Err("el nombre nuevo no es válido".to_string());
        }
        let mut p = self.position(rel, line, character);
        p["newName"] = json!(new_name);
        let v = self
            .request("textDocument/rename", p, REQUEST_TIMEOUT)
            .await?;
        workspace_edit::parse_workspace_edit(&self.root, &v)
    }

    /// Acciones de código (arreglos rápidos y refactorizaciones) de una línea.
    pub async fn code_actions(&self, rel: &str, line: u32) -> Result<Vec<CodeAction>, String> {
        let v = self
            .request(
                "textDocument/codeAction",
                json!({
                    "textDocument": {"uri": path_to_uri(&self.abs(rel))},
                    "range": {"start": {"line": line, "character": 0}, "end": {"line": line + 1, "character": 0}},
                    "context": {"diagnostics": []}
                }),
                REQUEST_TIMEOUT,
            )
            .await?;
        let items: &[Value] = v.as_array().map(Vec::as_slice).unwrap_or(&[]);
        let mut out = Vec::new();
        for e in items {
            let (Some(title), Some(edit)) = (e["title"].as_str(), e.get("edit")) else {
                continue;
            };
            out.push(CodeAction {
                title: title.to_string(),
                kind: e["kind"].as_str().unwrap_or_default().to_string(),
                edits: workspace_edit::parse_workspace_edit(&self.root, edit)?,
            });
        }
        Ok(out)
    }
}

/// Ruta absoluta normalizada con `/`: canonicaliza el ancestro existente más cercano (el archivo
/// puede no existir todavía) y quita el prefijo `\\?\` de Windows. Así coinciden los nombres
/// cortos 8.3 (`RUNNER~1`) con los largos que devuelven los servidores de lenguaje.
fn normalized(p: &Path) -> String {
    let mut base = p.to_path_buf();
    let mut tail = vec![];
    let canon = loop {
        if let Ok(c) = base.canonicalize() {
            break Some(c);
        }
        match (base.file_name().map(|n| n.to_os_string()), base.parent()) {
            (Some(n), Some(parent)) => {
                tail.push(n);
                base = parent.to_path_buf();
            }
            _ => break None,
        }
    };
    let mut full = canon.unwrap_or_else(|| p.to_path_buf());
    for n in tail.iter().rev() {
        full.push(n);
    }
    let s = full.to_string_lossy().replace('\\', "/");
    s.strip_prefix("//?/").map(String::from).unwrap_or(s)
}

/// Ruta relativa a `root` con `/` (o la absoluta si está fuera). En Windows compara sin distinguir
/// mayúsculas, como el sistema de archivos.
pub fn rel_path(root: &Path, p: &Path) -> String {
    let (r, f) = (normalized(root), normalized(p));
    let parts = |s: &str| -> Vec<String> {
        s.split('/')
            .filter(|x| !x.is_empty())
            .map(String::from)
            .collect()
    };
    let (rp, fp) = (parts(&r), parts(&f));
    let same = |a: &String, b: &String| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    if fp.len() > rp.len() && rp.iter().zip(&fp).all(|(a, b)| same(a, b)) {
        fp[rp.len()..].join("/")
    } else {
        f
    }
}

/// Un servidor del gestor: el cliente (o por qué no arrancó) y cuándo se usó por última vez.
struct Slot {
    client: Result<Arc<LspClient>, String>,
    last_used: Instant,
}

/// Servidores LSP de un proyecto, arrancados al abrir el primer archivo de cada lenguaje. Con
/// [`LspLimits`] se paran los que pasan del máximo (el que lleva más sin usarse) y los inactivos;
/// el siguiente uso los vuelve a arrancar.
pub struct LspManager {
    root: PathBuf,
    sink: DiagnosticsSink,
    overrides: std::sync::Mutex<HashMap<String, Vec<String>>>,
    limits: std::sync::Mutex<LspLimits>,
    clients: Mutex<HashMap<&'static str, Slot>>,
    /// Grupos parados por el gestor (por inactividad o por el máximo), para el estado.
    stopped: std::sync::Mutex<HashMap<&'static str, String>>,
    /// Lanza un servidor; se cambia en las pruebas.
    spawner: Spawner,
}

/// Futuro en caja que se puede mandar entre hilos.
pub type BoxFuture<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send>>;

/// Cómo arranca el gestor un servidor: (raíz, orden, sumidero de diagnósticos) → cliente.
pub type Spawner = Box<
    dyn Fn(PathBuf, Vec<String>, DiagnosticsSink) -> BoxFuture<Result<Arc<LspClient>, String>>
        + Send
        + Sync,
>;

impl LspManager {
    /// Crea el gestor; `overrides` cambia la orden por grupo (`rust`, `typescript`, `python`, `go`, `c`).
    pub fn new(
        root: &Path,
        overrides: HashMap<String, Vec<String>>,
        sink: DiagnosticsSink,
    ) -> LspManager {
        LspManager {
            root: root.to_path_buf(),
            sink,
            overrides: std::sync::Mutex::new(overrides),
            limits: std::sync::Mutex::new(LspLimits::default()),
            clients: Mutex::new(HashMap::new()),
            stopped: std::sync::Mutex::new(HashMap::new()),
            spawner: Box::new(|root, cmd, sink| {
                Box::pin(async move { LspClient::spawn(&root, &cmd, sink).await })
            }),
        }
    }

    /// Cambia cómo se lanza un servidor (pruebas: servidores falsos en el propio proceso).
    pub fn with_spawner(
        mut self,
        f: impl Fn(PathBuf, Vec<String>, DiagnosticsSink) -> BoxFuture<Result<Arc<LspClient>, String>>
        + Send
        + Sync
        + 'static,
    ) -> LspManager {
        self.spawner = Box::new(f);
        self
    }

    /// Cambia los límites (de `[recursos]`); se aplican en el siguiente arranque o barrido.
    pub fn set_limits(&self, l: LspLimits) {
        *self.limits.lock().unwrap() = LspLimits {
            max: l.max.max(1),
            ..l
        };
    }

    /// Límites actuales.
    pub fn limits(&self) -> LspLimits {
        *self.limits.lock().unwrap()
    }

    /// Cliente para el lenguaje de `rel` (lo arranca si hace falta). Error si no hay servidor.
    pub async fn client_for(&self, rel: &str) -> Result<Arc<LspClient>, String> {
        let lang = language_id(rel).ok_or("sin servidor de lenguaje para este archivo")?;
        let limits = self.limits();
        let (group, candidates) = server_candidates(lang, limits.light)
            .ok_or("sin servidor de lenguaje para este archivo")?;
        let mut g = self.clients.lock().await;
        if let Some(s) = g.get_mut(group) {
            s.last_used = Instant::now();
            return s.client.clone();
        }
        // Antes de arrancar otro, se para el que lleva más sin usarse si ya se está en el máximo.
        let mut evicted = vec![];
        while g.values().filter(|s| s.client.is_ok()).count() >= limits.max {
            let Some(lru) = g
                .iter()
                .filter(|(_, s)| s.client.is_ok())
                .min_by_key(|(_, s)| s.last_used)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some(s) = g.remove(lru) {
                self.stopped.lock().unwrap().insert(
                    lru,
                    format!("parado para arrancar {group} (máximo {})", limits.max),
                );
                evicted.push(s);
            }
        }
        let command: Vec<String> = self
            .overrides
            .lock()
            .unwrap()
            .get(group)
            .cloned()
            .unwrap_or_else(|| pick_command(&candidates, on_path));
        let r = (self.spawner)(self.root.clone(), command.clone(), self.sink.clone())
            .await
            .map_err(|e| {
                let others: Vec<&str> = candidates
                    .iter()
                    .filter_map(|c| c.first().copied())
                    .collect();
                format!(
                    "{e} (instala {} o configúralo en [lsp.{group}])",
                    others.join(", ")
                )
            });
        self.stopped.lock().unwrap().remove(group);
        g.insert(
            group,
            Slot {
                client: r.clone(),
                last_used: Instant::now(),
            },
        );
        drop(g);
        for s in evicted {
            if let Ok(c) = s.client {
                c.shutdown().await;
            }
        }
        r
    }

    /// Para los servidores que llevan más de `idle` sin usarse (según `now`); devuelve sus grupos.
    pub async fn reap_idle(&self, now: Instant) -> Vec<String> {
        let Some(idle) = self.limits().idle else {
            return vec![];
        };
        let mut g = self.clients.lock().await;
        let old: Vec<&'static str> = g
            .iter()
            .filter(|(_, s)| s.client.is_ok() && now.saturating_duration_since(s.last_used) >= idle)
            .map(|(k, _)| *k)
            .collect();
        let mut out = vec![];
        let mut gone = vec![];
        for k in old {
            if let Some(s) = g.remove(k) {
                self.stopped.lock().unwrap().insert(
                    k,
                    format!("parado tras {} min sin usarse", idle.as_secs() / 60),
                );
                out.push(k.to_string());
                gone.push(s);
            }
        }
        drop(g);
        for s in gone {
            if let Ok(c) = s.client {
                c.shutdown().await;
            }
        }
        out
    }

    /// Cambia las órdenes por grupo (de `[lsp.<grupo>] orden`); afecta a los que aún no arrancaron.
    pub fn set_overrides(&self, o: HashMap<String, Vec<String>>) {
        *self.overrides.lock().unwrap() = o;
    }

    /// Estado: grupo → «activo», el error, o por qué se paró (vuelve a arrancar al usarse).
    pub async fn status(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .clients
            .lock()
            .await
            .iter()
            .map(|(k, v)| {
                (
                    k.to_string(),
                    v.client
                        .as_ref()
                        .map(|_| "activo".to_string())
                        .unwrap_or_else(|e| e.clone()),
                )
            })
            .collect();
        for (k, why) in self.stopped.lock().unwrap().iter() {
            if !out.iter().any(|(g, _)| g == k) {
                out.push((k.to_string(), why.clone()));
            }
        }
        out.sort();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Servidor LSP falso en el propio proceso.
    async fn fake(
        root: &Path,
    ) -> (
        Arc<LspClient>,
        Arc<std::sync::Mutex<Vec<(String, Vec<Diagnostic>)>>>,
    ) {
        let (client_side, server_side) = tokio::io::duplex(1 << 16);
        let (cr, cw) = tokio::io::split(client_side);
        let (sr, mut sw) = tokio::io::split(server_side);
        let root_uri = path_to_uri(root);
        tokio::spawn(async move {
            let mut r = BufReader::new(sr);
            while let Some(v) = read_msg(&mut r).await {
                let m = v["method"].as_str().unwrap_or_default().to_string();
                let reply =
                    |result: Value| json!({"jsonrpc":"2.0","id": v["id"], "result": result});
                let out = match m.as_str() {
                    "initialize" => {
                        // Antes de contestar, el servidor pide configuración.
                        let ask = json!({"jsonrpc":"2.0","id": 900,"method":"workspace/configuration","params":{"items":[{},{}]}});
                        write_msg(&mut sw, &ask).await.unwrap();
                        Some(reply(json!({"capabilities": {}})))
                    }
                    "textDocument/didOpen" | "textDocument/didChange" => {
                        let uri = v["params"]["textDocument"]["uri"].clone();
                        let n = if m.ends_with("didOpen") { 1 } else { 0 };
                        let diags: Vec<Value> = (0..n).map(|_| json!({"range":{"start":{"line":1,"character":4},"end":{"line":1,"character":9}},"severity":1,"message":"tipo incorrecto","source":"falso"})).collect();
                        Some(
                            json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri": uri, "diagnostics": diags}}),
                        )
                    }
                    "textDocument/definition" => Some(reply(
                        json!([{"uri": format!("{root_uri}/src/lib.rs"), "range":{"start":{"line":7,"character":3},"end":{"line":7,"character":8}}}]),
                    )),
                    "textDocument/references" => Some(reply(json!([
                        {"uri": format!("{root_uri}/src/lib.rs"), "range":{"start":{"line":7,"character":3},"end":{"line":7,"character":8}}},
                        {"targetUri": format!("{root_uri}/src/main.rs"), "targetSelectionRange":{"start":{"line":2,"character":1},"end":{"line":2,"character":2}}}]))),
                    "textDocument/hover" => Some(reply(
                        json!({"contents": {"kind":"markdown","value":"fn doble(x: u32) -> u32"}}),
                    )),
                    "textDocument/completion" => Some(reply(
                        json!({"isIncomplete": false, "items": [{"label": "doble", "kind": 3, "detail": "fn(u32) -> u32"}, {"label": "docena", "kind": 6}]}),
                    )),
                    "textDocument/formatting" => Some(reply(
                        json!([{"range":{"start":{"line":0,"character":2},"end":{"line":0,"character":4}},"newText":" "}]),
                    )),
                    "textDocument/rename" => Some(reply(json!({"changes": {
                        format!("{root_uri}/src/lib.rs"): [{"range":{"start":{"line":7,"character":3},"end":{"line":7,"character":8}},"newText": v["params"]["newName"]}]
                    }}))),
                    "textDocument/codeAction" => Some(reply(json!([
                        {"title":"Importar HashMap","kind":"quickfix","edit":{"changes":{
                            format!("{root_uri}/src/main.rs"): [{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":0}},"newText":"use std::collections::HashMap;\n"}]
                        }}},
                        {"title":"Solo orden","command":{"command":"x"}}
                    ]))),
                    _ if v.get("id").is_some() && v.get("method").is_some() => {
                        Some(reply(Value::Null))
                    }
                    _ => None,
                };
                if let Some(o) = out {
                    write_msg(&mut sw, &o).await.unwrap();
                }
            }
        });
        let got = Arc::new(std::sync::Mutex::new(vec![]));
        let g2 = got.clone();
        let c = LspClient::from_streams(
            root,
            cr,
            cw,
            Arc::new(move |p, d| g2.lock().unwrap().push((p, d))),
        );
        c.initialize().await.unwrap();
        (c, got)
    }

    #[tokio::test]
    async fn lsp_renombrar_devuelve_ediciones_por_archivo() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let (c, _got) = fake(&root).await;
        let ediciones = c.rename("src/main.rs", 1, 6, "triple").await.unwrap();
        assert_eq!(ediciones.len(), 1);
        assert_eq!(ediciones[0].path, "src/lib.rs");
        assert_eq!(ediciones[0].edits[0].new_text, "triple");
    }

    #[tokio::test]
    async fn lsp_renombrar_rechaza_nombre_vacio() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let (c, _got) = fake(&root).await;
        for nombre in ["", "a b"] {
            let r = tokio::time::timeout(
                Duration::from_secs(5),
                c.rename("src/main.rs", 1, 6, nombre),
            )
            .await
            .expect("rename no debe colgarse");
            assert!(r.is_err(), "{nombre:?} debería rechazarse");
        }
    }

    #[tokio::test]
    async fn lsp_acciones_solo_las_que_traen_edicion() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let (c, _got) = fake(&root).await;
        let acciones = c.code_actions("src/main.rs", 0).await.unwrap();
        assert_eq!(acciones.len(), 1);
        assert_eq!(acciones[0].title, "Importar HashMap");
        assert_eq!(acciones[0].kind, "quickfix");
        assert_eq!(acciones[0].edits[0].path, "src/main.rs");
    }

    #[test]
    fn ruta_relativa_con_archivos_que_no_existen_y_raiz_sin_normalizar() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join(".");
        assert_eq!(
            rel_path(&root, &d.path().join("src").join("nuevo.rs")),
            "src/nuevo.rs"
        );
        let canon = d.path().canonicalize().unwrap();
        assert_eq!(rel_path(&canon, &canon.join("a.rs")), "a.rs");
        let fuera = rel_path(&canon, &std::env::temp_dir().join("otro-proyecto/x.rs"));
        assert!(
            fuera.ends_with("otro-proyecto/x.rs") && fuera.contains('/'),
            "{fuera}"
        );
    }

    #[tokio::test]
    async fn lsp_definicion_referencias_hover_y_diagnosticos() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let (c, got) = fake(&root).await;
        c.sync("src/main.rs", "fn main() {\n    doble(1);\n}\n")
            .await
            .unwrap();
        let defs = c.definition("src/main.rs", 1, 6).await.unwrap();
        assert_eq!(
            defs,
            vec![Location {
                path: "src/lib.rs".into(),
                line: 7,
                character: 3
            }]
        );
        let refs = c.references("src/main.rs", 1, 6).await.unwrap();
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[1].path, "src/main.rs");
        assert_eq!(
            c.hover("src/main.rs", 1, 6).await.unwrap(),
            "fn doble(x: u32) -> u32"
        );
        c.sync("src/main.rs", "fn main() {}\n").await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let g = got.lock().unwrap();
        assert_eq!(g[0].0, "src/main.rs");
        assert_eq!(g[0].1[0].message, "tipo incorrecto");
        assert_eq!((g[0].1[0].line, g[0].1[0].end_character), (1, 9));
        assert!(g[1].1.is_empty(), "al corregir se limpian los diagnósticos");
    }

    #[tokio::test]
    async fn lsp_completado_lista_propuestas() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let (c, _got) = fake(&root).await;
        c.sync("src/main.rs", "fn main() {\n    do\n}\n")
            .await
            .unwrap();
        let items = c.completion("src/main.rs", 1, 6).await.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].label, "doble");
        assert_eq!(items[0].kind, "function");
    }

    #[tokio::test]
    async fn lsp_formato_devuelve_ediciones() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let (c, _got) = fake(&root).await;
        c.sync("src/main.rs", "fn  main() {}\n").await.unwrap();
        let eds = c.formatting("src/main.rs").await.unwrap();
        assert_eq!(eds.len(), 1);
        assert_eq!(
            crate::edits::apply_edits("fn  main() {}\n", &eds).unwrap(),
            "fn main() {}\n"
        );
    }

    #[test]
    fn uris_de_linux_y_windows() {
        assert_eq!(
            path_to_uri(Path::new("/home/a b/x.rs")),
            "file:///home/a%20b/x.rs"
        );
        assert_eq!(
            path_to_uri(Path::new("C:\\proj\\src\\ñ.rs")),
            "file:///C:/proj/src/%C3%B1.rs"
        );
        assert_eq!(
            uri_to_path("file:///home/a%20b/x.rs").unwrap(),
            PathBuf::from("/home/a b/x.rs")
        );
        assert_eq!(
            uri_to_path("file:///C:/proj/x.rs").unwrap(),
            PathBuf::from("C:/proj/x.rs")
        );
        assert_eq!(language_id("web/app.tsx"), Some("typescriptreact"));
        assert_eq!(default_server("javascript").unwrap().0, "typescript");
        assert!(language_id("README.md").is_none());
    }

    /// Gestor con servidores falsos que cuenta cuántos arranca.
    fn manager_falso(root: &Path) -> (LspManager, Arc<AtomicU64>) {
        let n = Arc::new(AtomicU64::new(0));
        let n2 = n.clone();
        let m = LspManager::new(root, HashMap::new(), Arc::new(|_, _| {})).with_spawner(
            move |root, _cmd, _sink| {
                n2.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move { Ok(fake(&root).await.0) })
            },
        );
        (m, n)
    }

    #[tokio::test]
    async fn lsp_maximo_para_el_menos_usado() {
        let d = tempfile::tempdir().unwrap();
        let (m, n) = manager_falso(d.path());
        m.set_limits(LspLimits {
            max: 1,
            idle: None,
            light: true,
        });
        m.client_for("a.rs").await.unwrap();
        m.client_for("b.rs").await.unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 1, "mismo grupo, mismo servidor");
        m.client_for("c.py").await.unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 2);
        let st = m.status().await;
        assert_eq!(st[0], ("python".to_string(), "activo".to_string()));
        assert_eq!(st[1].0, "rust");
        assert!(st[1].1.contains("máximo 1"), "{st:?}");
        // Volver a Rust lo arranca otra vez (y para Python).
        m.client_for("a.rs").await.unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 3);
        let activos = m
            .status()
            .await
            .into_iter()
            .filter(|(_, s)| s == "activo")
            .count();
        assert_eq!(activos, 1);
    }

    #[tokio::test]
    async fn lsp_inactivo_se_para_y_vuelve_al_usarse() {
        let d = tempfile::tempdir().unwrap();
        let (m, n) = manager_falso(d.path());
        m.set_limits(LspLimits {
            max: 4,
            idle: Some(Duration::from_secs(300)),
            light: false,
        });
        m.client_for("a.rs").await.unwrap();
        let ahora = Instant::now();
        assert!(m.reap_idle(ahora).await.is_empty(), "recién usado");
        let parados = m.reap_idle(ahora + Duration::from_secs(301)).await;
        assert_eq!(parados, vec!["rust".to_string()]);
        assert!(m.status().await[0].1.contains("sin usarse"));
        m.client_for("a.rs").await.unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 2);
        assert_eq!(m.status().await[0].1, "activo");
        m.set_limits(LspLimits {
            max: 4,
            idle: None,
            light: false,
        });
        assert!(
            m.reap_idle(ahora + Duration::from_secs(99_999))
                .await
                .is_empty(),
            "sin límite de inactividad no se para nada"
        );
    }

    #[test]
    fn lsp_alternativas_ligeras_primero() {
        let (g, normal) = server_candidates("python", false).unwrap();
        assert_eq!(g, "python");
        assert_eq!(normal[0][0], "pyright-langserver");
        let (_, ligero) = server_candidates("python", true).unwrap();
        assert_eq!(ligero[0][0], "jedi-language-server");
        assert_eq!(
            server_candidates("rust", true).unwrap().1,
            vec![vec!["rust-analyzer"]]
        );
        // Se elige la primera instalada; si no hay ninguna, la primera (para explicar qué instalar).
        let elegida = pick_command(&ligero, |p| p == "pylsp" || p == "pyright-langserver");
        assert_eq!(elegida, vec!["pylsp".to_string()]);
        assert_eq!(pick_command(&normal, |_| false)[0], "pyright-langserver");
        assert!(on_path("sh") || cfg!(windows));
        assert!(!on_path("no-existe-este-programa-pcode"));
    }

    #[tokio::test]
    async fn lsp_servidor_que_no_existe_explica_que_instalar() {
        let d = tempfile::tempdir().unwrap();
        let mut o = HashMap::new();
        o.insert("python".to_string(), vec!["/no/existe/pyls".to_string()]);
        let m = LspManager::new(d.path(), o, Arc::new(|_, _| {}));
        let e = m.client_for("a.py").await.err().unwrap();
        assert!(e.contains("[lsp.python]"), "{e}");
        assert!(m.client_for("README.md").await.is_err());
    }
}

#[cfg(test)]
mod real {
    use super::*;

    /// Con un servidor real si está instalado (pyright); si no, la prueba no comprueba nada.
    #[tokio::test]
    async fn lsp_pyright_real_si_esta_instalado() {
        let ok = std::process::Command::new("pyright-langserver")
            .arg("--version")
            .output()
            .is_ok();
        if !ok {
            eprintln!("pyright-langserver no está instalado: se salta");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        std::fs::write(
            root.join("util.py"),
            "def doble(x: int) -> int:\n    return x * 2\n",
        )
        .unwrap();
        let src = "from util import doble\n\nresultado: str = doble(21)\n";
        std::fs::write(root.join("main.py"), src).unwrap();
        let got = Arc::new(std::sync::Mutex::new(vec![]));
        let g2 = got.clone();
        let m = LspManager::new(
            &root,
            HashMap::new(),
            Arc::new(move |p, d| g2.lock().unwrap().push((p, d))),
        );
        let c = m.client_for("main.py").await.unwrap();
        c.sync("main.py", src).await.unwrap();
        let defs = c.definition("main.py", 2, 18).await.unwrap();
        assert_eq!(
            defs.first().map(|l| (l.path.as_str(), l.line)),
            Some(("util.py", 0)),
            "{defs:?}"
        );
        assert!(c.hover("main.py", 2, 18).await.unwrap().contains("doble"));
        let mut errores = vec![];
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            errores = got
                .lock()
                .unwrap()
                .iter()
                .filter(|(p, d)| p == "main.py" && !d.is_empty())
                .flat_map(|(_, d)| d.clone())
                .collect();
            if !errores.is_empty() {
                break;
            }
        }
        assert!(
            errores.iter().any(|d| d.severity == 1 && d.line == 2),
            "{errores:?}"
        );
    }
}
