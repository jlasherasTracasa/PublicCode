//! Estado de la TUI y su actualización pura: `update(Event) -> Vec<Command>`, sin E/S.
use crate::edit;
use crate::i18n::{Lang, t};
use crate::keys::Action;
use crate::theme::Theme;
use pcode_core::AgentEvent;
use pcode_models::Usage;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Estado de una llamada a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolState {
    /// En marcha.
    Running,
    /// Terminó bien.
    Ok,
    /// Falló o se denegó.
    Err,
}

/// Una entrada de la transcripción.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// Mensaje del usuario.
    User(String),
    /// Texto del asistente (`done` falso mientras llega por streaming).
    Assistant {
        /// Texto.
        text: String,
        /// Completo.
        done: bool,
    },
    /// Llamada a una tool.
    Tool {
        /// Nombre.
        name: String,
        /// Resumen de los argumentos.
        brief: String,
        /// Estado.
        state: ToolState,
        /// Salida.
        output: String,
    },
    /// Tarjeta de bienvenida (logo, modelo y consejos).
    Welcome,
    /// Aviso informativo.
    Info(String),
    /// Error.
    Error(String),
}

/// Lo que le pasa a la TUI.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Tecla.
    Key(KeyEvent),
    /// Texto pegado de una vez.
    Paste(String),
    /// Evento del agente.
    Agent(AgentEvent),
    /// El agente pide aprobación.
    Approval {
        /// Acción.
        action: String,
        /// Motivo.
        reason: String,
    },
    /// Terminó la vuelta del agente.
    TurnDone {
        /// Error o motivo de parada anómala, si lo hubo.
        problem: Option<String>,
        /// Tokens de la vuelta.
        usage: Usage,
    },
    /// Se interrumpió la vuelta.
    Cancelled,
    /// Pasa el tiempo (anima el indicador).
    Tick,
    /// Rueda del ratón: líneas hacia arriba (positivo) o hacia abajo (negativo).
    Scroll(i16),
    /// Clic izquierdo en una celda de la pantalla.
    Click { col: u16, row: u16 },
    /// Desplegar o plegar la salida de la tool de esa entrada.
    ToggleEntry(usize),
    /// Lista de archivos del proyecto (para `@archivo`).
    Files(Vec<String>),
    /// Terminó una `!orden`.
    ShellDone {
        /// Orden.
        command: String,
        /// Salida.
        output: String,
        /// Si salió con 0.
        ok: bool,
    },
    /// Texto que devolvió el editor.
    InputEdited(String),
}

/// Qué se está eligiendo en el selector abierto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKind {
    /// Conversaciones guardadas (`/sesiones`).
    Sessions,
    /// Modelos configurados (`/modelos`).
    Models,
}

/// Lo que la TUI pide hacer fuera.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Mandar un mensaje al agente.
    Send(String),
    /// Interrumpir la vuelta en marcha.
    Cancel,
    /// Responder a la aprobación pendiente.
    Approve {
        /// Permitir.
        allow: bool,
        /// No volver a preguntar.
        remember: bool,
    },
    /// Cambiar de modelo.
    SetModel(String),
    /// Empezar una conversación nueva.
    New,
    /// Resumir la conversación para liberar contexto.
    Compact,
    /// Activar o desactivar el modo plan (solo lectura).
    SetPlan(bool),
    /// Ejecutar una orden de shell (`!orden`).
    Shell(String),
    /// Orden de la memoria del proyecto (`recuerda …`, `memoria`, `olvida n`), sin la barra.
    Memory(String),
    /// Deshacer el último turno del agente (o rehacerlo con `redo`).
    Undo {
        /// Rehacer en lugar de deshacer.
        redo: bool,
    },
    /// Abrir la revisión de los cambios del último turno.
    OpenDiff,
    /// Cargar el diff de un archivo en la revisión abierta.
    LoadDiff {
        /// Turno de los cambios.
        turn: u64,
        /// Ruta del archivo.
        path: String,
    },
    /// Dejar un archivo como estaba antes del turno.
    RevertFile {
        /// Turno de los cambios.
        turn: u64,
        /// Ruta del archivo.
        path: String,
    },
    /// Retomar la conversación guardada con ese id.
    Resume(i64),
    /// Copiar un texto al portapapeles de la terminal.
    Copy(String),
    /// Orden que resuelve quien arranca la TUI; `name` es el nombre en español.
    Extra { name: String, arg: String },
    /// Orden propia del proyecto (`.pcode/ordenes/<name>.md`): la TUI la expande y la manda como un mensaje.
    Custom {
        /// Nombre de la orden, sin la barra.
        name: String,
        /// Argumentos escritos después del nombre.
        args: String,
    },
    /// Abrir el mensaje en el editor externo.
    EditInput,
    /// Salir.
    Quit,
}

/// Marcador que se muestra en la entrada en lugar de un pegado grande.
pub fn paste_marker(lang: Lang, n: usize, lines: usize) -> String {
    format!(
        "[{} #{}: {} {}]",
        t(lang, "pasted"),
        n,
        lines,
        t(lang, "lines")
    )
}

/// Sustituye los marcadores por el texto pegado.
///
/// Recorre `text` una sola vez, así que el texto de un pegado nunca se vuelve a examinar.
/// Los marcadores que no correspondan a un pegado existente se dejan tal cual.
pub fn expand_pastes(text: &str, lang: Lang, pastes: &[String]) -> String {
    let marcadores: Vec<(String, &String)> = pastes
        .iter()
        .enumerate()
        .map(|(i, p)| (paste_marker(lang, i + 1, p.lines().count()), p))
        .collect();
    let mut out = String::with_capacity(text.len());
    let mut resto = text;
    while let Some(c) = resto.chars().next() {
        match marcadores
            .iter()
            .find(|(m, _)| resto.starts_with(m.as_str()))
        {
            Some((m, p)) => {
                out.push_str(p);
                resto = &resto[m.len()..];
            }
            None => {
                out.push(c);
                resto = &resto[c.len_utf8()..];
            }
        }
    }
    out
}

/// Todo el estado de la TUI.
#[derive(Debug, Clone)]
pub struct App {
    /// Idioma.
    pub lang: Lang,
    /// Tema.
    pub theme: Theme,
    /// Transcripción.
    pub entries: Vec<Entry>,
    /// Texto que se está escribiendo.
    pub input: String,
    /// Posición del cursor en `input`, en bytes.
    pub cursor: usize,
    /// Pegados grandes pendientes de enviar.
    pub pastes: Vec<String>,
    /// Mensajes enviados (para ↑/↓).
    pub history: Vec<String>,
    /// Posición al recorrer el historial.
    pub history_pos: Option<usize>,
    /// Líneas desplazadas hacia arriba desde el final (0 = sigue lo último).
    pub scroll: u16,
    /// El agente está trabajando.
    pub busy: bool,
    /// Mensajes en cola mientras el agente trabaja.
    pub queue: Vec<String>,
    /// Aprobación pendiente (acción, motivo).
    pub approval: Option<(String, String)>,
    /// Mostrar entera la salida de las tools.
    pub expand_tools: bool,
    /// Índices de las tools con la salida desplegada a mano.
    pub expanded: std::collections::BTreeSet<usize>,
    /// Modelo actual.
    pub model: String,
    /// Tokens acumulados.
    pub usage: Usage,
    /// Tokens que ocupa el contexto en la última petición.
    pub context_used: u64,
    /// Límite a partir del que se compacta (0 = sin medidor).
    pub context_limit: u64,
    /// Fotograma del indicador de actividad.
    pub spinner: usize,
    /// Modo plan (el agente solo lee y propone).
    pub plan: bool,
    /// Archivos del proyecto, para `@archivo`.
    pub files: Vec<String>,
    /// Sugerencias de `@archivo` para lo que se está escribiendo.
    pub suggestions: Vec<String>,
    /// Sugerencia seleccionada.
    pub suggestion: usize,
    /// Se pulsó Ctrl+X y se espera la segunda tecla.
    pub leader: bool,
    /// Título de la sesión (vacío si no tiene).
    pub title: String,
    /// Archivos tocados en la sesión.
    pub changes: Vec<pcode_core::FileChange>,
    /// La barra lateral está pedida.
    pub show_side: bool,
    /// Conversaciones guardadas del proyecto.
    pub sessions: Vec<crate::tree::SessionItem>,
    /// Atajos.
    pub keymap: crate::keys::KeyMap,
    /// Ventana de ayuda de atajos abierta.
    pub help_open: bool,
    /// Selector abierto.
    pub picker: Option<(PickerKind, crate::picker::Picker)>,
    /// Modelos que se ofrecen en `/modelos`.
    pub models: Vec<String>,
    /// Revisión de los cambios del último turno (`/cambios`), si está abierta.
    pub diff: Option<crate::diff::DiffView>,
    /// Búsqueda en el historial: lo escrito y el índice de la entrada encontrada.
    pub search: Option<(String, Option<usize>)>,
    /// Modo vi de la entrada, si está activado.
    pub vi: Option<crate::vi::Vi>,
    /// Órdenes propias del proyecto, que se invocan como `/nombre`.
    pub custom: Vec<pcode_skills::CustomCommand>,
    /// Elementos de la línea de estado; vacío = la de siempre.
    pub status_items: Vec<crate::status::StatusItem>,
    /// Rama de git del proyecto.
    pub branch: Option<String>,
    /// Precio de entrada y de salida, en dólares por millón de tokens.
    pub prices: Option<(f64, f64)>,
}

/// Tokens en corto: `950`, `3.1k`, `1.2M`.
pub fn human_tokens(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}k", n as f64 / 1_000.0).replace(".0k", "k"),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0).replace(".0M", "M"),
    }
}

impl App {
    /// Porcentaje del contexto ocupado respecto al límite de compactación (0 si no hay límite).
    pub fn context_percent(&self) -> u64 {
        (self.context_used * 100)
            .checked_div(self.context_limit)
            .unwrap_or(0)
            .min(999)
    }
}

/// Puntuación difusa de `pattern` en `candidate` (subsecuencia, sin distinguir mayúsculas), con
/// bonus por inicio de segmento (`/`, `.`, `_`, `-`) y por coincidencias seguidas; `None` si no casa.
pub fn fuzzy_score(pattern: &str, candidate: &str) -> Option<i32> {
    let c: Vec<char> = candidate.to_lowercase().chars().collect();
    let mut score = 0i32;
    let (mut i, mut run) = (0usize, 0i32);
    for pc in pattern.to_lowercase().chars() {
        let j = (i..c.len()).find(|&j| c[j] == pc)?;
        run = if j == i && i > 0 { run + 1 } else { 0 };
        let start = j == 0 || matches!(c[j - 1], '/' | '.' | '_' | '-');
        score += 10 + run * 6 + if start { 8 } else { 0 } - (j - i) as i32;
        i = j + 1;
    }
    let name_start = candidate.rfind('/').map(|x| x + 1).unwrap_or(0);
    if candidate[name_start..]
        .to_lowercase()
        .starts_with(&pattern.to_lowercase())
    {
        score += 25;
    }
    Some(score - c.len() as i32 / 8)
}

/// Mejores `n` archivos para `pattern`.
pub fn best_matches(files: &[String], pattern: &str, n: usize) -> Vec<String> {
    let mut v: Vec<(i32, &String)> = files
        .iter()
        .filter_map(|f| fuzzy_score(pattern, f).map(|s| (s, f)))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.len().cmp(&b.1.len())));
    v.into_iter().take(n).map(|x| x.1.clone()).collect()
}

/// Rutas mencionadas con `@ruta` en un mensaje.
pub fn mentions(input: &str) -> Vec<String> {
    input
        .split_whitespace()
        .filter_map(|w| w.strip_prefix('@'))
        .map(|w| {
            w.trim_end_matches([',', '.', ';', ':', ')', '?', '!'])
                .to_string()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// Resumen de los argumentos de una tool en una línea.
pub fn brief(args: &serde_json::Value) -> String {
    let s = ["command", "path", "pattern", "query"]
        .iter()
        .find_map(|k| args.get(*k).and_then(|v| v.as_str()).map(String::from))
        .unwrap_or_else(|| args.to_string());
    let first = s.lines().next().unwrap_or_default();
    let cut: String = first.chars().take(80).collect();
    if cut.len() < s.len() {
        format!("{cut}…")
    } else {
        cut
    }
}

impl App {
    /// Estado inicial.
    pub fn new(lang: Lang, theme: Theme, model: impl Into<String>) -> App {
        App {
            lang,
            theme,
            entries: vec![Entry::Welcome],
            input: String::new(),
            cursor: 0,
            pastes: vec![],
            history: vec![],
            history_pos: None,
            scroll: 0,
            busy: false,
            queue: vec![],
            approval: None,
            expand_tools: false,
            expanded: std::collections::BTreeSet::new(),
            model: model.into(),
            usage: Usage::default(),
            context_used: 0,
            context_limit: 0,
            spinner: 0,
            plan: false,
            files: vec![],
            suggestions: vec![],
            suggestion: 0,
            leader: false,
            title: String::new(),
            changes: vec![],
            show_side: false,
            sessions: vec![],
            keymap: crate::keys::KeyMap::default_map(),
            help_open: false,
            picker: None,
            models: vec![],
            diff: None,
            search: None,
            vi: None,
            custom: vec![],
            status_items: vec![],
            branch: None,
            prices: None,
        }
    }

    /// `@token` que se está escribiendo al final de la entrada.
    fn mention_token(&self) -> Option<&str> {
        let start = self
            .input
            .rfind(char::is_whitespace)
            .map(|i| i + 1)
            .unwrap_or(0);
        self.input[start..].strip_prefix('@')
    }

    fn refresh_suggestions(&mut self) {
        self.suggestion = 0;
        if self.cursor != self.input.len() {
            self.suggestions.clear();
            return;
        }
        if let Some(prefix) = self.input.strip_prefix('/')
            && !self.input.chars().any(char::is_whitespace)
        {
            let mut sugeridas: Vec<String> = crate::commands::matching(prefix, self.lang)
                .into_iter()
                .take(8)
                .map(|spec| format!("/{}", crate::commands::display_name(spec, self.lang)))
                .collect();
            for orden in &self.custom {
                let sugerencia = format!("/{}", orden.name);
                if sugeridas.len() >= 8 {
                    break;
                }
                if orden.name.starts_with(prefix) && !sugeridas.contains(&sugerencia) {
                    sugeridas.push(sugerencia);
                }
            }
            self.suggestions = sugeridas;
            return;
        }
        self.suggestions = match self.mention_token() {
            Some(q) if !self.files.is_empty() => best_matches(&self.files, q, 8),
            _ => vec![],
        };
    }

    fn complete_mention(&mut self) {
        if let Some(path) = self.suggestions.get(self.suggestion).cloned() {
            if path.starts_with('/') {
                self.input = format!("{path} ");
                self.cursor = self.input.len();
                self.suggestions.clear();
                return;
            }
            let start = self
                .input
                .rfind(char::is_whitespace)
                .map(|i| i + 1)
                .unwrap_or(0);
            self.input.truncate(start);
            self.input.push('@');
            self.input.push_str(&path);
            self.input.push(' ');
            self.cursor = self.input.len();
        }
        self.suggestions.clear();
    }

    /// Aplica un evento y devuelve lo que hay que hacer fuera.
    pub fn update(&mut self, ev: Event) -> Vec<Command> {
        match ev {
            Event::Key(k) => self.key(k),
            Event::Paste(s) => {
                self.paste(s);
                vec![]
            }
            Event::Agent(e) => {
                self.agent(e);
                vec![]
            }
            Event::Approval { action, reason } => {
                self.approval = Some((action, reason));
                vec![]
            }
            Event::TurnDone { problem, usage } => {
                self.busy = false;
                self.usage.add(&usage);
                self.finish_streaming();
                if let Some(p) = problem {
                    self.entries.push(Entry::Error(p));
                    self.unqueue();
                    return vec![];
                }
                if !self.queue.is_empty() {
                    let texto = self.queue.remove(0);
                    self.entries.push(Entry::User(texto.clone()));
                    self.busy = true;
                    self.scroll = 0;
                    return vec![Command::Send(texto)];
                }
                vec![]
            }
            Event::Cancelled => {
                self.busy = false;
                self.approval = None;
                self.finish_streaming();
                self.entries
                    .push(Entry::Error(t(self.lang, "interrupted").into()));
                self.unqueue();
                vec![]
            }
            Event::Tick => {
                self.spinner = self.spinner.wrapping_add(1);
                vec![]
            }
            Event::InputEdited(s) => {
                self.input = s;
                self.cursor = self.input.len();
                self.history_pos = None;
                vec![]
            }
            Event::Scroll(n) => {
                if n >= 0 {
                    self.scroll = self.scroll.saturating_add(n as u16);
                } else {
                    self.scroll = self.scroll.saturating_sub(n.unsigned_abs());
                }
                vec![]
            }
            Event::Click { .. } => vec![],
            Event::ToggleEntry(i) => {
                if matches!(self.entries.get(i), Some(Entry::Tool { .. }))
                    && !self.expanded.remove(&i)
                {
                    self.expanded.insert(i);
                }
                vec![]
            }
            Event::Files(f) => {
                self.files = f;
                vec![]
            }
            Event::ShellDone {
                command,
                output,
                ok,
            } => {
                self.entries.push(Entry::Tool {
                    name: "!".into(),
                    brief: command,
                    state: if ok { ToolState::Ok } else { ToolState::Err },
                    output,
                });
                self.entries
                    .push(Entry::Info(t(self.lang, "shell_attached").into()));
                vec![]
            }
        }
    }

    fn finish_streaming(&mut self) {
        for e in self.entries.iter_mut() {
            if let Entry::Assistant { done, .. } = e {
                *done = true;
            }
            if let Entry::Tool { state, .. } = e
                && *state == ToolState::Running
            {
                *state = ToolState::Err;
            }
        }
    }

    fn agent(&mut self, e: AgentEvent) {
        match e {
            AgentEvent::Info(m) => self.entries.push(Entry::Info(format!("· {m}"))),
            AgentEvent::TextDelta(d) => match self.entries.last_mut() {
                Some(Entry::Assistant { text, done: false }) => text.push_str(&d),
                _ => self.entries.push(Entry::Assistant {
                    text: d,
                    done: false,
                }),
            },
            AgentEvent::Text(full) => match self.entries.last_mut() {
                Some(Entry::Assistant { text, done }) if !*done => {
                    *text = full;
                    *done = true;
                }
                _ => self.entries.push(Entry::Assistant {
                    text: full,
                    done: true,
                }),
            },
            AgentEvent::ToolCall { name, arguments } => {
                if let Some(Entry::Assistant { done, .. }) = self.entries.last_mut() {
                    *done = true;
                }
                self.entries.push(Entry::Tool {
                    name,
                    brief: brief(&arguments),
                    state: ToolState::Running,
                    output: String::new(),
                });
            }
            AgentEvent::ToolResult {
                is_error, content, ..
            } => {
                if let Some(Entry::Tool { state, output, .. }) =
                    self.entries.iter_mut().rev().find(|e| {
                        matches!(
                            e,
                            Entry::Tool {
                                state: ToolState::Running,
                                ..
                            }
                        )
                    })
                {
                    *state = if is_error {
                        ToolState::Err
                    } else {
                        ToolState::Ok
                    };
                    *output = content;
                }
            }
        }
    }

    /// Inserta un pegado en el cursor. Nunca envía: los pegados grandes se resumen en un marcador.
    fn paste(&mut self, s: String) {
        if self.approval.is_some() {
            return;
        }
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        let lineas = s.lines().count();
        if lineas > 5 || s.chars().count() > 800 {
            self.pastes.push(s);
            let marca = paste_marker(self.lang, self.pastes.len(), lineas);
            edit::insert_str(&mut self.input, &mut self.cursor, &marca);
        } else {
            edit::insert_str(&mut self.input, &mut self.cursor, &s);
        }
        self.history_pos = None;
        self.refresh_suggestions();
    }

    fn key(&mut self, k: KeyEvent) -> Vec<Command> {
        if self.cursor > self.input.len() || !self.input.is_char_boundary(self.cursor) {
            self.cursor = self.input.len();
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if let Some(_pending) = &self.approval {
            let answer = match k.code {
                KeyCode::Char('s' | 'S' | 'y' | 'Y') => Some((true, false)),
                KeyCode::Char('t' | 'T' | 'a' | 'A') => Some((true, true)),
                KeyCode::Char('n' | 'N') | KeyCode::Esc => Some((false, false)),
                _ => None,
            };
            return match answer {
                Some((allow, remember)) => {
                    self.approval = None;
                    vec![Command::Approve { allow, remember }]
                }
                None => vec![],
            };
        }
        if self.help_open {
            self.help_open = false;
            return vec![];
        }
        if let Some(v) = self.diff.as_mut() {
            let turn = v.turn;
            return match v.key(k) {
                crate::diff::DiffAction::None => vec![],
                crate::diff::DiffAction::Close => {
                    self.diff = None;
                    vec![]
                }
                crate::diff::DiffAction::Load(path) => vec![Command::LoadDiff { turn, path }],
                crate::diff::DiffAction::Revert(path) => {
                    vec![Command::RevertFile { turn, path }]
                }
            };
        }
        if let Some((kind, picker)) = self.picker.as_mut() {
            let kind = *kind;
            return match picker.key(k) {
                crate::picker::PickerOutcome::Pending => vec![],
                crate::picker::PickerOutcome::Closed => {
                    self.picker = None;
                    vec![]
                }
                crate::picker::PickerOutcome::Chosen(id) => {
                    self.picker = None;
                    match kind {
                        PickerKind::Models => {
                            self.model = id.clone();
                            vec![Command::SetModel(id)]
                        }
                        PickerKind::Sessions => {
                            vec![Command::Resume(id.parse().unwrap_or(0))]
                        }
                    }
                }
            };
        }
        if self.search.is_some() {
            return self.search_key(k, ctrl);
        }
        if self.leader {
            self.leader = false;
            return self.leader_key(k);
        }
        // Modo vi: Esc sigue interrumpiendo al agente mientras está ocupado.
        if let Some(vi) = self.vi.as_mut()
            && !(self.busy && k.code == KeyCode::Esc)
        {
            match vi.key(&mut self.input, &mut self.cursor, k) {
                crate::vi::ViOutcome::Handled => return vec![],
                crate::vi::ViOutcome::Submit => return self.submit(),
                crate::vi::ViOutcome::PassThrough => {}
            }
        }
        if !self.suggestions.is_empty() {
            match k.code {
                KeyCode::Up => {
                    self.suggestion = self.suggestion.saturating_sub(1);
                    return vec![];
                }
                KeyCode::Down => {
                    self.suggestion = (self.suggestion + 1).min(self.suggestions.len() - 1);
                    return vec![];
                }
                KeyCode::Tab => {
                    self.complete_mention();
                    return vec![];
                }
                KeyCode::Enter => {
                    let orden = self
                        .suggestions
                        .get(self.suggestion)
                        .filter(|s| s.starts_with('/'))
                        .cloned();
                    if let Some(orden) = orden {
                        self.input = orden;
                        self.cursor = self.input.len();
                        self.suggestions.clear();
                        return self.submit();
                    }
                    self.complete_mention();
                    return vec![];
                }
                KeyCode::Esc => {
                    self.suggestions.clear();
                    return vec![];
                }
                _ => {}
            }
        }
        let cmds = self.key_main(k, ctrl);
        if matches!(k.code, KeyCode::Char(_) | KeyCode::Backspace) {
            self.refresh_suggestions();
        }
        cmds
    }

    /// Ejecuta una acción del mapa de atajos. `None` si no aplica ahora: la tecla se trata como normal.
    fn act(&mut self, a: Action) -> Option<Vec<Command>> {
        Some(match a {
            Action::Interrupt => {
                if self.busy {
                    vec![Command::Cancel]
                } else if !self.input.is_empty() {
                    self.input.clear();
                    self.cursor = self.input.len();
                    vec![]
                } else {
                    vec![Command::Quit]
                }
            }
            Action::Quit => {
                if self.input.is_empty() {
                    vec![Command::Quit]
                } else {
                    return None;
                }
            }
            Action::ToggleOutputs => {
                self.expand_tools = !self.expand_tools;
                vec![]
            }
            Action::ClearInput => {
                self.input.clear();
                self.cursor = self.input.len();
                vec![]
            }
            Action::TogglePlan => self.toggle_plan(),
            Action::ScrollUp => {
                self.scroll = self.scroll.saturating_add(10);
                vec![]
            }
            Action::ScrollDown => {
                self.scroll = self.scroll.saturating_sub(10);
                vec![]
            }
            Action::NewLine => {
                edit::insert(&mut self.input, &mut self.cursor, '\n');
                vec![]
            }
            Action::Leader => {
                self.leader = true;
                vec![]
            }
            Action::ToggleSide => {
                self.show_side = !self.show_side;
                vec![]
            }
            Action::Help => {
                self.help_open = true;
                vec![]
            }
        })
    }

    fn key_main(&mut self, k: KeyEvent, ctrl: bool) -> Vec<Command> {
        if let Some(a) = self.keymap.action(&k)
            && let Some(cmds) = self.act(a)
        {
            return cmds;
        }
        match k.code {
            KeyCode::Esc if self.busy => vec![Command::Cancel],
            KeyCode::Enter if k.modifiers.contains(KeyModifiers::SHIFT) => {
                edit::insert(&mut self.input, &mut self.cursor, '\n');
                vec![]
            }
            KeyCode::Enter if self.input.ends_with('\\') && self.cursor == self.input.len() => {
                edit::backspace(&mut self.input, &mut self.cursor);
                edit::insert(&mut self.input, &mut self.cursor, '\n');
                vec![]
            }
            KeyCode::Enter => self.submit(),
            KeyCode::Backspace => {
                edit::backspace(&mut self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Delete => {
                edit::delete(&mut self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Left if k.modifiers.contains(KeyModifiers::ALT) => {
                edit::word_left(&self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Right if k.modifiers.contains(KeyModifiers::ALT) => {
                edit::word_right(&self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Left => {
                edit::left(&self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Right => {
                edit::right(&self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Home => {
                edit::home(&self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::End => {
                edit::end(&self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Up => {
                // En una entrada multilínea, Arriba sube de línea; si ya está en la primera, va al historial.
                let subido = self.input.contains('\n') && edit::up(&self.input, &mut self.cursor);
                if !subido {
                    self.browse(true);
                }
                vec![]
            }
            KeyCode::Down => {
                let bajado = self.input.contains('\n') && edit::down(&self.input, &mut self.cursor);
                if !bajado {
                    self.browse(false);
                }
                vec![]
            }
            KeyCode::Tab => {
                if self.input.is_empty() {
                    self.toggle_plan()
                } else {
                    edit::insert_str(&mut self.input, &mut self.cursor, "    ");
                    vec![]
                }
            }
            KeyCode::Char('a') if ctrl => {
                edit::home(&self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Char('e') if ctrl => {
                edit::end(&self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Char('w') if ctrl => {
                edit::delete_word_back(&mut self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Char('k') if ctrl => {
                edit::kill_to_end(&mut self.input, &mut self.cursor);
                vec![]
            }
            KeyCode::Char('r') if ctrl => {
                self.search = Some((String::new(), None));
                vec![]
            }
            KeyCode::Char('g') if ctrl => vec![Command::EditInput],
            KeyCode::Char(c) if !ctrl => {
                edit::insert(&mut self.input, &mut self.cursor, c);
                self.history_pos = None;
                vec![]
            }
            _ => vec![],
        }
    }

    /// Teclas mientras la búsqueda del historial (Ctrl+R) está abierta.
    ///
    /// Ctrl+R busca una entrada más antigua; las letras y Retroceso cambian lo buscado y buscan
    /// desde el final. Intro usa la entrada encontrada sin enviarla. Cualquier otra tecla cierra
    /// la búsqueda sin tocar la entrada.
    fn search_key(&mut self, k: KeyEvent, ctrl: bool) -> Vec<Command> {
        let Some((mut query, found)) = self.search.take() else {
            return vec![];
        };
        let len = self.history.len();
        match k.code {
            KeyCode::Char('r') if ctrl => {
                let antes = found.unwrap_or(len);
                let nueva = crate::history::search(&self.history, &query, antes).or(found);
                self.search = Some((query, nueva));
            }
            KeyCode::Char(c) if !ctrl => {
                query.push(c);
                let nueva = crate::history::search(&self.history, &query, len);
                self.search = Some((query, nueva));
            }
            KeyCode::Backspace => {
                query.pop();
                let nueva = crate::history::search(&self.history, &query, len);
                self.search = Some((query, nueva));
            }
            KeyCode::Enter => {
                if let Some(i) = found {
                    self.input = self.history[i].clone();
                    self.cursor = self.input.len();
                }
            }
            _ => {}
        }
        vec![]
    }

    /// Segunda tecla tras Ctrl+X: atajos de órdenes frecuentes. Cualquier otra tecla cancela.
    fn leader_key(&mut self, k: KeyEvent) -> Vec<Command> {
        let orden = match k.code {
            KeyCode::Char('n') => "/nuevo",
            KeyCode::Char('u') => "/deshacer",
            KeyCode::Char('r') => "/rehacer",
            KeyCode::Char('c') => "/compactar",
            KeyCode::Char('h') => "/ayuda",
            KeyCode::Char('q') => "/salir",
            KeyCode::Char('l') => "/sesiones",
            KeyCode::Char('d') => "/cambios",
            KeyCode::Char('m') if !self.models.is_empty() => "/modelos",
            KeyCode::Char('m') => {
                self.input = "/modelo ".into();
                self.cursor = self.input.len();
                return vec![];
            }
            KeyCode::Char('t') => {
                self.theme = self.theme.next();
                self.entries
                    .push(Entry::Info(t(self.lang, "theme_changed").into()));
                return vec![];
            }
            KeyCode::Char('b') => {
                self.show_side = !self.show_side;
                return vec![];
            }
            _ => return vec![],
        };
        self.suggestions.clear();
        self.input = orden.into();
        self.cursor = self.input.len();
        self.submit()
    }

    /// Alterna el modo plan y deja constancia en la transcripción.
    fn toggle_plan(&mut self) -> Vec<Command> {
        self.plan = !self.plan;
        self.entries.push(Entry::Info(
            t(self.lang, if self.plan { "plan_on" } else { "plan_off" }).into(),
        ));
        vec![Command::SetPlan(self.plan)]
    }

    fn browse(&mut self, up: bool) {
        if self.history.is_empty() {
            return;
        }
        let last = self.history.len() - 1;
        let pos = match (self.history_pos, up) {
            (None, true) => Some(last),
            (None, false) => None,
            (Some(p), true) => Some(p.saturating_sub(1)),
            (Some(p), false) if p < last => Some(p + 1),
            (Some(_), false) => None,
        };
        self.history_pos = pos;
        self.input = pos.map(|p| self.history[p].clone()).unwrap_or_default();
        self.cursor = self.input.len();
    }

    /// Devuelve a la entrada los mensajes en cola, para que el usuario decida qué hacer con ellos.
    fn unqueue(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let mut partes = std::mem::take(&mut self.queue);
        if !self.input.is_empty() {
            partes.push(std::mem::take(&mut self.input));
        }
        self.input = partes.join("\n");
        self.cursor = self.input.len();
    }

    fn submit(&mut self) -> Vec<Command> {
        let text = self.input.trim().to_string();
        if text.is_empty() {
            return vec![];
        }
        self.input.clear();
        self.cursor = self.input.len();
        self.history_pos = None;
        // El historial y las órdenes reciben el texto con los pegados ya expandidos: los
        // marcadores solo valen mientras `pastes` los guarda, y se vacía aquí.
        let full = expand_pastes(&text, self.lang, &self.pastes);
        self.pastes.clear();
        if self.history.last() != Some(&full) {
            self.history.push(full.clone());
        }
        self.scroll = 0;
        if let Some(cmd) = full.strip_prefix('/') {
            let (name, arg) = cmd.split_once(' ').unwrap_or((cmd, ""));
            let arg = arg.trim();
            return match name {
                "salir" | "quit" | "exit" => vec![Command::Quit],
                "ayuda" | "help" => {
                    self.entries.push(Entry::Info(t(self.lang, "help").into()));
                    vec![]
                }
                "copiar" | "copy" => match crate::osc::last_assistant_text(&self.entries) {
                    None => {
                        self.entries
                            .push(Entry::Info(t(self.lang, "nothing_to_copy").into()));
                        vec![]
                    }
                    Some(txt) => {
                        self.entries
                            .push(Entry::Info(t(self.lang, "copied").into()));
                        vec![Command::Copy(txt)]
                    }
                },
                "nuevo" | "new" => {
                    self.entries = vec![Entry::Info(t(self.lang, "new").into())];
                    self.queue.clear();
                    self.pastes.clear();
                    self.expanded.clear();
                    self.usage = Usage::default();
                    self.title.clear();
                    self.changes.clear();
                    vec![Command::New]
                }
                "modelo" | "model" if arg.is_empty() => {
                    self.entries.push(Entry::Info(format!(
                        "{}: {}",
                        t(self.lang, "model"),
                        self.model
                    )));
                    vec![]
                }
                "modelo" | "model" => {
                    self.model = arg.to_string();
                    self.entries.push(Entry::Info(format!(
                        "{}: {}",
                        t(self.lang, "model"),
                        self.model
                    )));
                    vec![Command::SetModel(arg.to_string())]
                }
                "plan" => {
                    self.plan = true;
                    self.entries
                        .push(Entry::Info(t(self.lang, "plan_on").into()));
                    vec![Command::SetPlan(true)]
                }
                "construir" | "build" | "normal" => {
                    self.plan = false;
                    self.entries
                        .push(Entry::Info(t(self.lang, "plan_off").into()));
                    vec![Command::SetPlan(false)]
                }
                "deshacer" | "undo" | "rehacer" | "redo" if self.busy => {
                    self.entries.push(Entry::Info(t(self.lang, "wait").into()));
                    vec![]
                }
                "deshacer" | "undo" => vec![Command::Undo { redo: false }],
                "recuerda" | "remember" | "memoria" | "memory" | "olvida" | "forget" => {
                    vec![Command::Memory(cmd.to_string())]
                }
                "rehacer" | "redo" => vec![Command::Undo { redo: true }],
                "compactar" | "compact" if !self.busy => {
                    self.busy = true;
                    vec![Command::Compact]
                }
                "uso" | "usage" => {
                    self.entries.push(Entry::Info(format!(
                        "{} ↑{} ({} caché) ↓{}",
                        t(self.lang, "tokens"),
                        self.usage.input_tokens,
                        self.usage.cached_input_tokens,
                        self.usage.output_tokens
                    )));
                    if self.context_limit > 0 {
                        self.entries.push(Entry::Info(format!(
                            "{}: {} / {} ({} %)",
                            t(self.lang, "context"),
                            human_tokens(self.context_used),
                            human_tokens(self.context_limit),
                            self.context_percent()
                        )));
                    }
                    vec![]
                }
                "cambios" | "changes" | "diff" => {
                    if self.busy {
                        self.entries.push(Entry::Info(t(self.lang, "wait").into()));
                        return vec![];
                    }
                    vec![Command::OpenDiff]
                }
                "sesiones" | "sessions" => {
                    if self.sessions.is_empty() {
                        self.entries
                            .push(Entry::Info(t(self.lang, "no_sessions").into()));
                        return vec![];
                    }
                    let items = self
                        .sessions
                        .iter()
                        .map(|s| crate::picker::PickItem {
                            id: s.id.to_string(),
                            label: s.title.clone(),
                            detail: format!("{} {}", s.messages, t(self.lang, "messages")),
                        })
                        .collect();
                    self.picker = Some((
                        PickerKind::Sessions,
                        crate::picker::Picker::new(t(self.lang, "pick_sessions"), items),
                    ));
                    vec![]
                }
                "modelos" | "models" => {
                    if self.models.is_empty() {
                        self.entries
                            .push(Entry::Info(t(self.lang, "no_models").into()));
                        return vec![];
                    }
                    let items = self
                        .models
                        .iter()
                        .map(|m| crate::picker::PickItem {
                            id: m.clone(),
                            label: m.clone(),
                            detail: String::new(),
                        })
                        .collect();
                    self.picker = Some((
                        PickerKind::Models,
                        crate::picker::Picker::new(t(self.lang, "pick_models"), items),
                    ));
                    vec![]
                }
                // Una orden propia puede tapar a una externa del catálogo (p. ej. `revisar`); las internas mandan.
                _ if self.custom.iter().any(|c| c.name == name) => {
                    if self.busy {
                        self.entries.push(Entry::Info(t(self.lang, "wait").into()));
                        return vec![];
                    }
                    self.entries.push(Entry::User(text.clone()));
                    self.busy = true;
                    vec![Command::Custom {
                        name: name.to_string(),
                        args: arg.to_string(),
                    }]
                }
                n if crate::commands::find(n).is_some_and(|c| c.external) => {
                    vec![Command::Extra {
                        name: crate::commands::find(n).unwrap().name.to_string(),
                        arg: arg.to_string(),
                    }]
                }
                _ => {
                    self.entries
                        .push(Entry::Info(t(self.lang, "unknown").into()));
                    vec![]
                }
            };
        }
        if self.busy {
            // Los mensajes normales esperan en la cola; las órdenes de shell avisan como antes.
            if full.starts_with('!') {
                self.entries.push(Entry::Info(t(self.lang, "wait").into()));
            } else {
                self.queue.push(full);
            }
            return vec![];
        }
        if let Some(cmd) = full.strip_prefix('!') {
            let cmd = cmd.trim().to_string();
            if cmd.is_empty() {
                return vec![];
            }
            return vec![Command::Shell(cmd)];
        }
        if self.title.is_empty() {
            self.title = text
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(40)
                .collect();
        }
        self.entries.push(Entry::User(text.clone()));
        self.busy = true;
        vec![Command::Send(full)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEventKind;

    fn app() -> App {
        App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m")
    }
    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    fn ctrl(c: char) -> Event {
        Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
    }
    fn typed(a: &mut App, s: &str) {
        for c in s.chars() {
            a.update(key(KeyCode::Char(c)));
        }
    }

    fn intro_con_mayusculas() -> Event {
        Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT))
    }

    #[test]
    fn cursor_inserta_en_medio() {
        let mut a = app();
        typed(&mut a, "hola");
        a.update(key(KeyCode::Left));
        a.update(key(KeyCode::Left));
        typed(&mut a, "X");
        assert_eq!(a.input, "hoXla");
        assert_eq!(a.cursor, 3);
    }

    #[test]
    fn cursor_inicio_fin_y_borrados() {
        let mut a = app();
        typed(&mut a, "a b");
        a.update(ctrl('a'));
        typed(&mut a, "z");
        assert_eq!(a.input, "za b");

        let mut a = app();
        typed(&mut a, "git commit");
        a.update(ctrl('w'));
        assert_eq!(a.input, "git ");
        assert_eq!(a.cursor, 4);

        let mut a = app();
        typed(&mut a, "a b");
        a.update(ctrl('a'));
        a.update(key(KeyCode::Right));
        a.update(ctrl('k'));
        assert_eq!(a.input, "a");
        assert_eq!(a.cursor, 1);
    }

    #[test]
    fn cursor_arriba_en_multilinea_no_toca_el_historial() {
        let mut a = app();
        a.history = vec!["x".into()];
        typed(&mut a, "uno");
        a.update(intro_con_mayusculas());
        typed(&mut a, "dos");
        a.update(key(KeyCode::Up));
        assert_eq!(a.input, "uno\ndos");
        assert_eq!(a.cursor, 3);
        assert_eq!(a.history_pos, None);
    }

    #[test]
    fn cursor_arriba_en_una_linea_recorre_el_historial() {
        let mut a = app();
        a.history = vec!["x".into()];
        typed(&mut a, "una línea");
        a.update(key(KeyCode::Up));
        assert_eq!(a.input, "x");
        assert_eq!(a.cursor, 1);
    }

    #[test]
    fn cursor_al_final_tras_completar_y_borrar() {
        let mut a = app();
        a.files = vec!["src/main.rs".into()];
        typed(&mut a, "mira @ma");
        a.update(key(KeyCode::Tab));
        assert_eq!(a.input, "mira @src/main.rs ");
        assert_eq!(a.cursor, a.input.len());
        a.update(ctrl('u'));
        assert_eq!(a.input, "");
        assert_eq!(a.cursor, a.input.len());
    }

    #[test]
    fn editor_ctrl_g_pide_abrir() {
        let mut a = app();
        typed(&mut a, "borrador");
        assert_eq!(a.update(ctrl('g')), vec![Command::EditInput]);
        assert_eq!(a.input, "borrador");
    }

    #[test]
    fn editor_texto_editado_vuelve_a_la_entrada_sin_enviar() {
        let mut a = app();
        a.update(Event::InputEdited("texto\nlargo".into()));
        assert_eq!(a.input, "texto\nlargo");
        assert!(a.history.is_empty());
    }

    #[test]
    fn editor_ctrl_g_con_aprobacion_pendiente_no_hace_nada() {
        let mut a = app();
        a.update(Event::Approval {
            action: "ejecutar".into(),
            reason: "motivo".into(),
        });
        assert!(a.update(ctrl('g')).is_empty());
    }

    #[test]
    fn raton_rueda_desplaza() {
        let mut a = app();
        a.update(Event::Scroll(3));
        assert_eq!(a.scroll, 3);
        a.update(Event::Scroll(-3));
        assert_eq!(a.scroll, 0);
        a.update(Event::Scroll(-3));
        assert_eq!(a.scroll, 0);
    }

    #[test]
    fn atajos_por_defecto_no_cambian_nada() {
        let mut a = app();
        a.update(ctrl('o'));
        assert!(a.expand_tools);
        a.update(key(KeyCode::PageUp));
        assert_eq!(a.scroll, 10);
        assert_eq!(a.update(ctrl('d')), vec![Command::Quit]);
    }

    #[test]
    fn atajos_remapeados_mandan() {
        let mut a = app();
        a.keymap = crate::keys::KeyMap::from_toml("[atajos]\nsalir = \"ctrl+q\"\n").unwrap();
        assert_eq!(a.update(ctrl('q')), vec![Command::Quit]);
        assert_eq!(a.update(ctrl('d')), vec![]);
        typed(&mut a, "hola");
        assert_eq!(a.update(ctrl('q')), vec![]);
        assert_eq!(a.input, "hola");
    }

    #[test]
    fn atajos_salir_no_aplica_con_texto() {
        let mut a = app();
        a.keymap = crate::keys::KeyMap::from_toml("[atajos]\nsalir = \"ctrl+q\"\n").unwrap();
        typed(&mut a, "hola");
        assert_eq!(a.update(ctrl('q')), vec![]);
        assert_eq!(a.input, "hola");
    }

    #[test]
    fn ayuda_f1_abre_y_cualquier_tecla_cierra() {
        let mut a = app();
        assert_eq!(a.update(key(KeyCode::F(1))), vec![]);
        assert!(a.help_open);
        assert_eq!(a.update(key(KeyCode::Char('x'))), vec![]);
        assert!(!a.help_open);
        assert_eq!(a.input, "");
    }

    fn orden_propia(name: &str) -> pcode_skills::CustomCommand {
        pcode_skills::CustomCommand {
            name: name.into(),
            description: String::new(),
            model: None,
            plan: false,
            template: "Revisa $ARGUMENTOS".into(),
        }
    }

    #[test]
    fn custom_tui_sugiere_orden_propia() {
        let mut a = app();
        a.custom = vec![orden_propia("revisar")];
        typed(&mut a, "/rev");
        assert!(a.suggestions.contains(&"/revisar".to_string()));
    }

    #[test]
    fn custom_tui_envia_orden_propia() {
        let mut a = app();
        a.custom = vec![orden_propia("revisar")];
        typed(&mut a, "/revisar a.rs");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Custom {
                name: "revisar".into(),
                args: "a.rs".into(),
            }]
        );
        assert!(a.busy);
        assert_eq!(a.entries.last(), Some(&Entry::User("/revisar a.rs".into())));
    }

    #[test]
    fn custom_tui_desconocida_sigue_igual() {
        let mut a = app();
        typed(&mut a, "/nada");
        assert!(a.update(key(KeyCode::Enter)).is_empty());
        assert_eq!(
            a.entries.last(),
            Some(&Entry::Info(t(Lang::Es, "unknown").into()))
        );
        assert!(!a.busy);
    }

    #[test]
    fn atajos_lateral_con_ctrl_b() {
        let mut a = app();
        a.update(ctrl('b'));
        assert!(a.show_side);
    }

    #[test]
    fn cola_guarda_el_mensaje_mientras_trabaja() {
        let mut a = app();
        a.busy = true;
        typed(&mut a, "siguiente");
        assert!(a.update(key(KeyCode::Enter)).is_empty());
        assert_eq!(a.queue, vec!["siguiente".to_string()]);
        assert!(a.input.is_empty());
        // No aparece en la conversación hasta que se envía.
        assert_eq!(a.entries.len(), 1);
        // `/nuevo` vacía la cola.
        typed(&mut a, "/nuevo");
        a.update(key(KeyCode::Enter));
        assert!(a.queue.is_empty());
    }

    #[test]
    fn cola_envia_al_terminar_el_turno() {
        let mut a = app();
        a.busy = true;
        a.queue = vec!["a".into(), "b".into()];
        let cmds = a.update(Event::TurnDone {
            problem: None,
            usage: Usage::default(),
        });
        assert_eq!(cmds, vec![Command::Send("a".into())]);
        assert_eq!(a.queue, vec!["b".to_string()]);
        assert_eq!(a.entries.last(), Some(&Entry::User("a".into())));
        assert!(a.busy);
        let cmds = a.update(Event::TurnDone {
            problem: None,
            usage: Usage::default(),
        });
        assert_eq!(cmds, vec![Command::Send("b".into())]);
        assert!(a.queue.is_empty());
    }

    #[test]
    fn cola_vuelve_a_la_entrada_al_cancelar() {
        let mut a = app();
        a.busy = true;
        a.queue = vec!["a".into(), "b".into()];
        typed(&mut a, "c");
        assert!(a.update(Event::Cancelled).is_empty());
        assert!(a.queue.is_empty());
        assert_eq!(a.input, "a\nb\nc");
        assert_eq!(a.cursor, a.input.len());
        assert!(!a.busy);
    }

    #[test]
    fn cola_vuelve_a_la_entrada_si_el_turno_falla() {
        let mut a = app();
        a.busy = true;
        a.queue = vec!["a".into()];
        let cmds = a.update(Event::TurnDone {
            problem: Some("✗ fallo".into()),
            usage: Usage::default(),
        });
        assert!(cmds.is_empty());
        assert_eq!(a.input, "a");
        assert!(a.queue.is_empty());
        assert!(!a.busy);
    }

    #[test]
    fn cola_no_acepta_ordenes_de_shell() {
        let mut a = app();
        a.busy = true;
        typed(&mut a, "!ls");
        assert!(a.update(key(KeyCode::Enter)).is_empty());
        assert!(a.queue.is_empty());
        assert_eq!(
            a.entries.last(),
            Some(&Entry::Info(t(Lang::Es, "wait").into()))
        );
    }

    #[test]
    fn chat_intro_envia_y_marca_ocupado() {
        let mut a = app();
        typed(&mut a, "hola");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Send("hola".into())]
        );
        assert!(a.busy && a.input.is_empty());
        assert_eq!(a.entries.last(), Some(&Entry::User("hola".into())));
        // Mientras trabaja no se manda otro mensaje.
        typed(&mut a, "otro");
        assert!(a.update(key(KeyCode::Enter)).is_empty());
    }

    #[test]
    fn chat_alt_intro_y_barra_final_hacen_nueva_linea() {
        let mut a = app();
        typed(&mut a, "a");
        a.update(Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)));
        typed(&mut a, "b\\");
        a.update(key(KeyCode::Enter));
        typed(&mut a, "c");
        assert_eq!(a.input, "a\nb\nc");
    }

    #[test]
    fn chat_streaming_une_trozos_y_tools_cambian_de_estado() {
        let mut a = app();
        a.update(Event::Agent(AgentEvent::TextDelta("Ho".into())));
        a.update(Event::Agent(AgentEvent::TextDelta("la".into())));
        assert_eq!(
            a.entries.last(),
            Some(&Entry::Assistant {
                text: "Hola".into(),
                done: false
            })
        );
        a.update(Event::Agent(AgentEvent::Text("Hola".into())));
        a.update(Event::Agent(AgentEvent::ToolCall {
            name: "bash".into(),
            arguments: serde_json::json!({"command": "ls"}),
        }));
        assert!(
            matches!(a.entries.last(), Some(Entry::Tool { state: ToolState::Running, brief, .. }) if brief == "ls")
        );
        a.update(Event::Agent(AgentEvent::ToolResult {
            name: "bash".into(),
            is_error: true,
            content: "no".into(),
        }));
        assert!(matches!(
            a.entries.last(),
            Some(Entry::Tool {
                state: ToolState::Err,
                ..
            })
        ));
        // Un texto nuevo tras la tool empieza otra entrada.
        a.update(Event::Agent(AgentEvent::TextDelta("Fin".into())));
        assert!(matches!(a.entries.last(), Some(Entry::Assistant { text, .. }) if text == "Fin"));
    }

    #[test]
    fn chat_aprobacion_bloquea_el_teclado_hasta_responder() {
        let mut a = app();
        a.update(Event::Approval {
            action: "bash rm".into(),
            reason: "irreversible".into(),
        });
        assert!(a.update(key(KeyCode::Char('x'))).is_empty());
        assert!(a.input.is_empty());
        assert_eq!(
            a.update(key(KeyCode::Char('t'))),
            vec![Command::Approve {
                allow: true,
                remember: true
            }]
        );
        assert!(a.approval.is_none());
        a.update(Event::Approval {
            action: "x".into(),
            reason: "y".into(),
        });
        assert_eq!(
            a.update(key(KeyCode::Char('n'))),
            vec![Command::Approve {
                allow: false,
                remember: false
            }]
        );
    }

    #[test]
    fn chat_esc_y_ctrl_c_cancelan_o_salen() {
        let mut a = app();
        assert_eq!(a.update(ctrl('c')), vec![Command::Quit]);
        typed(&mut a, "x");
        a.update(key(KeyCode::Enter));
        assert_eq!(a.update(key(KeyCode::Esc)), vec![Command::Cancel]);
        assert_eq!(a.update(ctrl('c')), vec![Command::Cancel]);
        a.update(Event::Cancelled);
        assert!(!a.busy);
        assert!(matches!(a.entries.last(), Some(Entry::Error(_))));
    }

    #[test]
    fn tokens_en_corto_y_porcentaje_de_contexto() {
        assert_eq!(human_tokens(950), "950");
        assert_eq!(human_tokens(3_120), "3.1k");
        assert_eq!(human_tokens(160_000), "160k");
        assert_eq!(human_tokens(1_250_000), "1.2M");
        let mut a = app();
        assert_eq!(a.context_percent(), 0);
        a.context_limit = 160_000;
        a.context_used = 40_000;
        assert_eq!(a.context_percent(), 25);
        typed(&mut a, "/uso");
        a.update(key(KeyCode::Enter));
        assert!(
            matches!(a.entries.last(), Some(Entry::Info(t)) if t.contains("40k / 160k (25 %)"))
        );
    }

    #[test]
    fn ordenes_de_memoria() {
        let mut a = app();
        typed(&mut a, "/recuerda los commits en inglés");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Memory("recuerda los commits en inglés".into())]
        );
        typed(&mut a, "/memoria");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Memory("memoria".into())]
        );
    }

    #[test]
    fn deshacer_y_rehacer() {
        let mut a = app();
        a.busy = true;
        typed(&mut a, "/deshacer");
        assert_eq!(a.update(key(KeyCode::Enter)), vec![], "ocupado: espera");
        a.busy = false;
        typed(&mut a, "/deshacer");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Undo { redo: false }]
        );
        typed(&mut a, "/rehacer");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Undo { redo: true }]
        );
    }

    #[test]
    fn chat_ordenes_y_historial() {
        let mut a = app();
        typed(&mut a, "/modelo otro");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::SetModel("otro".into())]
        );
        assert_eq!(a.model, "otro");
        typed(&mut a, "/nuevo");
        assert_eq!(a.update(key(KeyCode::Enter)), vec![Command::New]);
        assert_eq!(a.entries.len(), 1);
        typed(&mut a, "/compactar");
        assert_eq!(a.update(key(KeyCode::Enter)), vec![Command::Compact]);
        a.update(Event::TurnDone {
            problem: None,
            usage: Usage::default(),
        });
        typed(&mut a, "/salir");
        assert_eq!(a.update(key(KeyCode::Enter)), vec![Command::Quit]);
        a.update(key(KeyCode::Up));
        assert_eq!(a.input, "/salir");
        a.update(key(KeyCode::Up));
        assert_eq!(a.input, "/compactar");
        a.update(key(KeyCode::Down));
        a.update(key(KeyCode::Down));
        assert_eq!(a.input, "");
        let _ = KeyEventKind::Press;
    }

    #[test]
    fn historial_ctrl_r_busca_mientras_se_escribe() {
        let mut a = app();
        a.history = vec![
            "cargo test".to_string(),
            "git status".to_string(),
            "cargo build".to_string(),
        ];
        a.update(ctrl('r'));
        assert_eq!(a.search, Some((String::new(), None)));
        typed(&mut a, "cargo");
        assert_eq!(a.search, Some(("cargo".to_string(), Some(2))));
        a.update(ctrl('r'));
        assert_eq!(a.search, Some(("cargo".to_string(), Some(0))));
    }

    #[test]
    fn historial_intro_usa_la_encontrada_sin_enviar() {
        let mut a = app();
        a.history = vec![
            "cargo test".to_string(),
            "git status".to_string(),
            "cargo build".to_string(),
        ];
        a.update(ctrl('r'));
        typed(&mut a, "cargo");
        a.update(ctrl('r'));
        let cmds = a.update(key(KeyCode::Enter));
        assert_eq!(a.input, "cargo test");
        assert_eq!(a.search, None);
        assert!(!cmds.iter().any(|c| matches!(c, Command::Send(_))));
    }

    #[test]
    fn historial_esc_cierra_sin_cambiar_la_entrada() {
        let mut a = app();
        a.history = vec!["git status".to_string()];
        typed(&mut a, "x");
        a.update(ctrl('r'));
        typed(&mut a, "g");
        a.update(key(KeyCode::Esc));
        assert_eq!(a.search, None);
        assert_eq!(a.input, "x");
    }

    #[test]
    fn historial_sin_coincidencias_no_falla() {
        let mut a = app();
        a.history = vec!["git status".to_string()];
        typed(&mut a, "abc");
        a.update(ctrl('r'));
        typed(&mut a, "zzz");
        assert_eq!(a.search, Some(("zzz".to_string(), None)));
        a.update(key(KeyCode::Enter));
        assert_eq!(a.input, "abc");
        assert_eq!(a.search, None);
    }

    #[test]
    fn fuzzy_prefiere_nombre_e_inicio_de_segmento() {
        assert!(fuzzy_score("mrs", "src/main.rs").is_some());
        assert!(fuzzy_score("xyz", "src/main.rs").is_none());
        let files: Vec<String> = ["docs/manual.md", "src/main.rs", "crates/a/src/domain.rs"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(best_matches(&files, "main", 3)[0], "src/main.rs");
        assert_eq!(
            mentions("mira @src/main.rs, y @README.md."),
            vec!["src/main.rs", "README.md"]
        );
    }

    #[test]
    fn chat_mencion_sugiere_y_tab_completa() {
        let mut a = app();
        a.update(Event::Files(vec![
            "src/main.rs".into(),
            "src/lib.rs".into(),
            "README.md".into(),
        ]));
        typed(&mut a, "explica @lib");
        assert_eq!(a.suggestions, vec!["src/lib.rs"]);
        a.update(key(KeyCode::Tab));
        assert_eq!(a.input, "explica @src/lib.rs ");
        assert!(a.suggestions.is_empty());
        typed(&mut a, "y @");
        assert_eq!(a.suggestions.len(), 3);
        a.update(key(KeyCode::Down));
        a.update(key(KeyCode::Enter));
        assert!(a.input.ends_with("@src/lib.rs "), "{}", a.input);
    }

    #[test]
    fn paleta_sugiere_al_escribir_barra() {
        let mut a = app();
        typed(&mut a, "/desh");
        assert_eq!(a.suggestions, vec!["/deshacer"]);
        a.update(key(KeyCode::Backspace));
        a.update(key(KeyCode::Backspace));
        a.update(key(KeyCode::Backspace));
        a.update(key(KeyCode::Backspace));
        assert_eq!(a.input, "/");
        assert_eq!(a.suggestions.len(), 8);
        assert_eq!(a.suggestions[0], "/ayuda");
    }

    #[test]
    fn paleta_tab_completa_con_espacio() {
        let mut a = app();
        typed(&mut a, "/mo");
        a.update(key(KeyCode::Tab));
        assert_eq!(a.input, "/modelo ");
        assert!(a.suggestions.is_empty());
    }

    #[test]
    fn modo_tab_con_entrada_vacia_alterna_plan() {
        let mut a = app();
        assert_eq!(a.update(key(KeyCode::Tab)), vec![Command::SetPlan(true)]);
        assert!(a.plan);
        assert_eq!(a.update(key(KeyCode::Tab)), vec![Command::SetPlan(false)]);
        assert!(!a.plan);
    }

    #[test]
    fn modo_tab_con_texto_inserta_espacios() {
        let mut a = app();
        typed(&mut a, "a");
        assert!(a.update(key(KeyCode::Tab)).is_empty());
        assert_eq!(a.input, "a    ");
        assert!(!a.plan);
    }

    #[test]
    fn paleta_intro_ejecuta_la_elegida() {
        let mut a = app();
        typed(&mut a, "/sal");
        assert_eq!(a.update(key(KeyCode::Enter)), vec![Command::Quit]);
    }

    #[test]
    fn paleta_no_aparece_con_argumento() {
        let mut a = app();
        typed(&mut a, "/modelo x");
        assert!(a.suggestions.is_empty());
    }

    #[test]
    fn chat_modo_plan_y_orden_de_shell() {
        let mut a = app();
        assert_eq!(
            a.update(Event::Key(KeyEvent::new(
                KeyCode::BackTab,
                KeyModifiers::SHIFT
            ))),
            vec![Command::SetPlan(true)]
        );
        assert!(a.plan);
        typed(&mut a, "/construir");
        assert_eq!(a.update(key(KeyCode::Enter)), vec![Command::SetPlan(false)]);
        typed(&mut a, "!cargo test");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Shell("cargo test".into())]
        );
        assert!(!a.busy);
        a.update(Event::ShellDone {
            command: "cargo test".into(),
            output: "ok".into(),
            ok: true,
        });
        assert!(
            a.entries.iter().any(
                |e| matches!(e, Entry::Tool { name, state: ToolState::Ok, .. } if name == "!")
            )
        );
    }

    #[test]
    fn chat_turno_termina_con_problema_y_suma_tokens() {
        let mut a = app();
        a.busy = true;
        a.update(Event::TurnDone {
            problem: Some("✗ fallo".into()),
            usage: Usage {
                input_tokens: 5,
                output_tokens: 2,
                cached_input_tokens: 1,
            },
        });
        assert!(!a.busy);
        assert_eq!(a.usage.input_tokens, 5);
        assert_eq!(a.entries.last(), Some(&Entry::Error("✗ fallo".into())));
    }

    #[test]
    fn lateral_titulo_sale_del_primer_mensaje() {
        let mut a = app();
        typed(&mut a, "arregla el test");
        a.update(key(KeyCode::Enter));
        assert_eq!(a.title, "arregla el test");
        a.busy = false;
        typed(&mut a, "otra cosa");
        a.update(key(KeyCode::Enter));
        assert_eq!(a.title, "arregla el test");
        typed(&mut a, "/nuevo");
        a.update(key(KeyCode::Enter));
        assert_eq!(a.title, "");
        assert!(a.changes.is_empty());
    }

    #[test]
    fn lateral_ctrl_x_b_alterna() {
        let mut a = app();
        assert!(!a.show_side);
        a.update(ctrl('x'));
        assert!(a.update(key(KeyCode::Char('b'))).is_empty());
        assert!(a.show_side);
        a.update(ctrl('x'));
        a.update(key(KeyCode::Char('b')));
        assert!(!a.show_side);
    }

    #[test]
    fn lider_ctrl_x_n_nueva_sesion() {
        let mut a = app();
        a.update(ctrl('x'));
        assert!(a.leader);
        assert_eq!(a.update(key(KeyCode::Char('n'))), vec![Command::New]);
        assert!(!a.leader);
    }

    #[test]
    fn lider_m_prepara_la_orden_de_modelo() {
        let mut a = app();
        a.update(ctrl('x'));
        assert!(a.update(key(KeyCode::Char('m'))).is_empty());
        assert_eq!(a.input, "/modelo ");
        assert!(!a.leader);
    }

    #[test]
    fn lider_t_cambia_de_tema() {
        let mut a = app();
        let antes = a.theme;
        a.update(ctrl('x'));
        assert!(a.update(key(KeyCode::Char('t'))).is_empty());
        assert!(a.theme != antes);
    }

    #[test]
    fn lider_tecla_desconocida_cancela() {
        let mut a = app();
        a.update(ctrl('x'));
        assert!(a.update(key(KeyCode::Char('z'))).is_empty());
        assert!(a.input.is_empty());
        assert!(!a.leader);
    }

    fn sesion(id: i64, title: &str, messages: usize) -> crate::tree::SessionItem {
        crate::tree::SessionItem {
            id,
            title: title.into(),
            messages,
            current: false,
        }
    }

    #[test]
    fn selector_de_modelos_elige_y_cambia() {
        let mut a = app();
        a.models = vec!["m1".into(), "m2".into()];
        typed(&mut a, "/modelos");
        assert!(a.update(key(KeyCode::Enter)).is_empty());
        assert!(matches!(a.picker, Some((PickerKind::Models, _))));
        a.update(key(KeyCode::Down));
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::SetModel("m2".into())]
        );
        assert_eq!(a.model, "m2");
        assert!(a.picker.is_none());
    }

    #[test]
    fn selector_de_sesiones_pide_retomar() {
        let mut a = app();
        a.sessions = vec![sesion(7, "arregla el test", 6)];
        typed(&mut a, "/sesiones");
        a.update(key(KeyCode::Enter));
        assert!(matches!(a.picker, Some((PickerKind::Sessions, _))));
        assert_eq!(a.update(key(KeyCode::Enter)), vec![Command::Resume(7)]);
        assert!(a.picker.is_none());
    }

    #[test]
    fn selector_esc_cierra_sin_cambiar() {
        let mut a = app();
        a.models = vec!["m1".into(), "m2".into()];
        typed(&mut a, "/modelos");
        a.update(key(KeyCode::Enter));
        assert!(a.update(key(KeyCode::Esc)).is_empty());
        assert!(a.picker.is_none());
        assert_eq!(a.model, "m");
    }

    #[test]
    fn selector_sin_datos_avisa() {
        let mut a = app();
        typed(&mut a, "/sesiones");
        a.update(key(KeyCode::Enter));
        assert!(matches!(
            a.entries.last(),
            Some(Entry::Info(t)) if t == "No hay conversaciones guardadas en este proyecto."
        ));
        typed(&mut a, "/modelos");
        a.update(key(KeyCode::Enter));
        assert!(matches!(
            a.entries.last(),
            Some(Entry::Info(t)) if t.starts_with("No hay modelos configurados")
        ));
        assert!(a.picker.is_none());
    }

    #[test]
    fn selector_teclas_no_llegan_a_la_entrada() {
        let mut a = app();
        a.models = vec!["m1".into()];
        typed(&mut a, "/modelos");
        a.update(key(KeyCode::Enter));
        a.update(key(KeyCode::Char('x')));
        assert!(a.input.is_empty());
        let (_, picker) = a.picker.as_ref().expect("selector abierto");
        assert_eq!(picker.query, "x");
    }

    #[test]
    fn selector_lider_l_abre_sesiones() {
        let mut a = app();
        a.sessions = vec![sesion(7, "arregla el test", 6)];
        a.update(ctrl('x'));
        a.update(key(KeyCode::Char('l')));
        assert!(matches!(a.picker, Some((PickerKind::Sessions, _))));
        assert!(!a.leader);
    }

    fn cambio(path: &str) -> pcode_core::FileChange {
        pcode_core::FileChange {
            path: path.into(),
            added: 3,
            removed: 1,
            created: false,
            deleted: false,
        }
    }

    #[test]
    fn diff_orden_cambios_pide_abrir() {
        let mut a = app();
        typed(&mut a, "/cambios");
        assert_eq!(a.update(key(KeyCode::Enter)), vec![Command::OpenDiff]);
        let mut b = app();
        b.busy = true;
        typed(&mut b, "/cambios");
        assert!(b.update(key(KeyCode::Enter)).is_empty());
        assert!(b.diff.is_none());
    }

    #[test]
    fn diff_teclas_van_a_la_vista() {
        let mut a = app();
        a.diff = Some(crate::diff::DiffView::new(
            1,
            vec![cambio("a.rs"), cambio("b.rs")],
        ));
        assert_eq!(
            a.update(key(KeyCode::Down)),
            vec![Command::LoadDiff {
                turn: 1,
                path: "b.rs".into()
            }]
        );
        assert_eq!(
            a.update(key(KeyCode::Char('r'))),
            vec![Command::RevertFile {
                turn: 1,
                path: "b.rs".into()
            }]
        );
        assert!(a.update(key(KeyCode::Char('x'))).is_empty());
        assert!(a.input.is_empty());
        assert!(a.update(key(KeyCode::Esc)).is_empty());
        assert!(a.diff.is_none());
    }

    #[test]
    fn copiar_la_ultima_respuesta() {
        let mut a = app();
        a.entries = vec![
            Entry::User("hola".into()),
            Entry::Assistant {
                text: "respuesta".into(),
                done: true,
            },
        ];
        typed(&mut a, "/copiar");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Copy("respuesta".into())]
        );
        assert!(matches!(
            a.entries.last(),
            Some(Entry::Info(t)) if t == "⎘ Última respuesta copiada al portapapeles."
        ));
    }

    #[test]
    fn copiar_sin_respuestas_avisa() {
        let mut a = app();
        a.entries = vec![Entry::User("hola".into())];
        typed(&mut a, "/copiar");
        assert!(a.update(key(KeyCode::Enter)).is_empty());
        assert!(matches!(
            a.entries.last(),
            Some(Entry::Info(t)) if t == "Aún no hay ninguna respuesta que copiar."
        ));
    }

    #[test]
    fn extra_orden_externa_emite_command() {
        let mut a = app();
        typed(&mut a, "/skills");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Extra {
                name: "skills".into(),
                arg: String::new(),
            }]
        );
        typed(&mut a, "/permissions x");
        assert_eq!(
            a.update(key(KeyCode::Enter)),
            vec![Command::Extra {
                name: "permisos".into(),
                arg: "x".into(),
            }]
        );
    }

    #[test]
    fn extra_orden_normal_no_cambia() {
        let mut a = app();
        typed(&mut a, "/uso");
        let cmds = a.update(key(KeyCode::Enter));
        assert!(
            !cmds.iter().any(|c| matches!(c, Command::Extra { .. })),
            "{cmds:?}"
        );
    }

    fn pegar(a: &mut App, s: &str) -> Vec<Command> {
        a.update(Event::Paste(s.to_string()))
    }
    fn diez_lineas() -> String {
        (1..=10)
            .map(|i| format!("linea {i}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn pegado_multilinea_no_envia() {
        let mut a = app();
        let cmds = pegar(&mut a, "a\nb");
        assert_eq!(a.input, "a\nb");
        assert!(cmds.is_empty(), "{cmds:?}");
    }

    #[test]
    fn pegado_grande_se_resume() {
        let mut a = app();
        pegar(&mut a, &diez_lineas());
        assert_eq!(a.input, "[pegado #1: 10 líneas]");
        assert_eq!(a.pastes.len(), 1);
    }

    #[test]
    fn pegado_grande_se_expande_al_enviar() {
        let mut a = app();
        pegar(&mut a, &diez_lineas());
        typed(&mut a, " explica");
        let cmds = a.update(key(KeyCode::Enter));
        assert_eq!(
            a.entries.last(),
            Some(&Entry::User("[pegado #1: 10 líneas] explica".into()))
        );
        assert_eq!(
            cmds,
            vec![Command::Send(format!("{} explica", diez_lineas()))]
        );
        assert!(a.pastes.is_empty());
        assert_eq!(
            a.history.last(),
            Some(&format!("{} explica", diez_lineas()))
        );
    }

    #[test]
    fn pegado_normaliza_retornos_de_carro() {
        let mut a = app();
        pegar(&mut a, "x\r\ny");
        assert_eq!(a.input, "x\ny");
    }

    #[test]
    fn pegado_en_medio_respeta_el_cursor() {
        let mut a = app();
        a.input = "ab".into();
        a.cursor = 1;
        pegar(&mut a, "X");
        assert_eq!(a.input, "aXb");
    }

    #[test]
    fn pegado_con_aprobacion_pendiente_se_ignora() {
        let mut a = app();
        a.approval = Some(("accion".into(), "motivo".into()));
        pegar(&mut a, "a\nb");
        assert_eq!(a.input, "");
    }
}

#[cfg(test)]
mod vi_entrada_tests {
    use super::*;
    use crate::vi::{Vi, ViMode};

    fn app() -> App {
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        a.vi = Some(Vi::new());
        a
    }

    fn tecla(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn escribe(a: &mut App, s: &str) {
        for c in s.chars() {
            a.update(tecla(KeyCode::Char(c)));
        }
    }

    fn modo(a: &App) -> ViMode {
        a.vi.as_ref().expect("vi activado").mode
    }

    #[test]
    fn vi_entrada_edita_en_normal_y_vuelve_a_insertar() {
        let mut a = app();
        escribe(&mut a, "hola");
        assert_eq!(a.input, "hola");
        a.update(tecla(KeyCode::Esc));
        assert_eq!(modo(&a), ViMode::Normal);
        assert_eq!(a.input, "hola");
        a.update(tecla(KeyCode::Char('0')));
        a.update(tecla(KeyCode::Char('x')));
        assert_eq!(a.input, "ola");
        a.update(tecla(KeyCode::Char('i')));
        escribe(&mut a, "H");
        assert_eq!(a.input, "Hola");
        a.update(tecla(KeyCode::Esc));
        let cmds = a.update(tecla(KeyCode::Enter));
        assert_eq!(cmds, vec![Command::Send("Hola".into())]);
    }

    #[test]
    fn vi_entrada_esc_interrumpe_si_esta_ocupado() {
        let mut a = app();
        a.busy = true;
        let cmds = a.update(tecla(KeyCode::Esc));
        assert_eq!(cmds, vec![Command::Cancel]);
        assert_eq!(modo(&a), ViMode::Insert);
    }

    #[test]
    fn vi_entrada_desactivado_no_cambia_nada() {
        let mut a = app();
        a.vi = None;
        escribe(&mut a, "ab");
        a.update(tecla(KeyCode::Esc));
        assert_eq!(a.input, "ab");
        a.update(tecla(KeyCode::Char('x')));
        assert_eq!(a.input, "abx");
        assert!(a.vi.is_none());
    }

    #[test]
    fn vi_entrada_no_captura_teclas_con_modal_abierta() {
        let mut a = app();
        a.approval = Some(("accion".into(), "motivo".into()));
        a.update(tecla(KeyCode::Esc));
        assert_eq!(modo(&a), ViMode::Insert);
        assert!(a.approval.is_none());
    }
}
