//! Sesiones y eventos en SQLite.
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

/// Una sesión en la que aparece un texto buscado.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    /// La sesión.
    pub session: SessionRow,
    /// Fragmento del mensaje donde aparece.
    pub snippet: String,
}

/// Errores del almacén.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// SQLite.
    #[error("sqlite: {0}")]
    Sql(#[from] rusqlite::Error),
    /// JSON.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

/// Un evento.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Id.
    pub id: i64,
    /// Sesión.
    pub session_id: i64,
    /// Marca de tiempo (ms).
    pub ts_ms: i64,
    /// Tipo.
    pub kind: String,
    /// Contenido.
    pub payload: serde_json::Value,
}

/// Una sesión.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionRow {
    /// Id.
    pub id: i64,
    /// Creación (ms).
    pub created_ms: i64,
    /// Modelo.
    pub model: String,
    /// Tarea.
    pub task: String,
    /// Resultado.
    pub outcome: Option<String>,
}

/// Almacén.
pub struct Store {
    conn: Connection,
}

const VERSION: i64 = 1;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl Store {
    fn migrate(conn: Connection) -> Result<Store, StoreError> {
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v < 1 {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sessions(id INTEGER PRIMARY KEY, created_ms INTEGER NOT NULL, model TEXT NOT NULL, task TEXT NOT NULL, outcome TEXT);
                 CREATE TABLE IF NOT EXISTS events(id INTEGER PRIMARY KEY, session_id INTEGER NOT NULL REFERENCES sessions(id), ts_ms INTEGER NOT NULL, kind TEXT NOT NULL, payload TEXT NOT NULL);
                 CREATE INDEX IF NOT EXISTS events_session ON events(session_id, id);",
            )?;
            conn.execute_batch(&format!("PRAGMA user_version = {VERSION}"))?;
        }
        Ok(Store { conn })
    }
    /// Abre (y migra) un archivo.
    pub fn open(path: &Path) -> Result<Store, StoreError> {
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        Self::migrate(Connection::open(path)?)
    }
    /// Base en memoria.
    pub fn open_in_memory() -> Result<Store, StoreError> {
        Self::migrate(Connection::open_in_memory()?)
    }
    /// Crea una sesión.
    pub fn create_session(&self, model: &str, task: &str) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO sessions(created_ms, model, task) VALUES (?1, ?2, ?3)",
            params![now_ms(), model, task],
        )?;
        Ok(self.conn.last_insert_rowid())
    }
    /// Cierra una sesión.
    pub fn finish_session(&self, id: i64, outcome: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE sessions SET outcome = ?1 WHERE id = ?2",
            params![outcome, id],
        )?;
        Ok(())
    }
    /// Añade un evento.
    pub fn append_event(
        &self,
        session_id: i64,
        kind: &str,
        payload: &serde_json::Value,
    ) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO events(session_id, ts_ms, kind, payload) VALUES (?1, ?2, ?3, ?4)",
            params![session_id, now_ms(), kind, serde_json::to_string(payload)?],
        )?;
        Ok(self.conn.last_insert_rowid())
    }
    /// Eventos de una sesión, en orden.
    pub fn events(&self, session_id: i64) -> Result<Vec<Event>, StoreError> {
        let mut st = self
            .conn
            .prepare("SELECT id, session_id, ts_ms, kind, payload FROM events WHERE session_id = ?1 ORDER BY id")?;
        let rows = st.query_map(params![session_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        let mut out = vec![];
        for r in rows {
            let (id, session_id, ts_ms, kind, p) = r?;
            out.push(Event {
                id,
                session_id,
                ts_ms,
                kind,
                payload: serde_json::from_str(&p)?,
            });
        }
        Ok(out)
    }
    /// Últimas sesiones.
    pub fn sessions(&self, limit: u32) -> Result<Vec<SessionRow>, StoreError> {
        let mut st = self.conn.prepare(
            "SELECT id, created_ms, model, task, outcome FROM sessions ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit], |r| {
            Ok(SessionRow {
                id: r.get(0)?,
                created_ms: r.get(1)?,
                model: r.get(2)?,
                task: r.get(3)?,
                outcome: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// Una sesión por su id.
    pub fn session(&self, id: i64) -> Result<Option<SessionRow>, StoreError> {
        let row = self
            .conn
            .query_row(
                "SELECT id, created_ms, model, task, outcome FROM sessions WHERE id = ?1",
                params![id],
                |r| {
                    Ok(SessionRow {
                        id: r.get(0)?,
                        created_ms: r.get(1)?,
                        model: r.get(2)?,
                        task: r.get(3)?,
                        outcome: r.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }
    /// Mensajes guardados de una sesión.
    pub fn message_count(&self, id: i64) -> Result<u64, StoreError> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM events WHERE session_id = ?1 AND kind = 'mensaje'",
            params![id],
            |r| r.get(0),
        )?;
        Ok(n as u64)
    }
    /// Sesiones (de la más reciente a la más antigua) con algún mensaje que contiene `text`.
    pub fn search(&self, text: &str, limit: u32) -> Result<Vec<SearchHit>, StoreError> {
        if text.trim().is_empty() {
            return Ok(vec![]);
        }
        let needle = text.to_lowercase();
        let max = limit as usize;
        let mut hits = vec![];
        for session in self.sessions(u32::MAX)? {
            if hits.len() >= max {
                break;
            }
            let mut found = None;
            for ev in self.events(session.id)? {
                // El prompt de sistema no es conversación.
                if ev.kind != "mensaje" || ev.payload["role"] == "system" {
                    continue;
                }
                let Some(content) = ev.payload["content"].as_str() else {
                    continue;
                };
                if let Some(snippet) = fragmento(content, &needle) {
                    found = Some(snippet);
                    break;
                }
            }
            if let Some(snippet) = found {
                hits.push(SearchHit { session, snippet });
            }
        }
        Ok(hits)
    }
    /// Copia una sesión con todos sus eventos; devuelve el id de la copia.
    ///
    /// La copia es atómica: si algo falla a mitad, no queda una sesión parcial.
    pub fn fork(&self, id: i64) -> Result<Option<i64>, StoreError> {
        let Some(orig) = self.session(id)? else {
            return Ok(None);
        };
        self.conn.execute_batch("BEGIN")?;
        let copia = (|| {
            let nuevo = self.create_session(&orig.model, &format!("⑂ {}", orig.task))?;
            for ev in self.events(id)? {
                self.append_event(nuevo, &ev.kind, &ev.payload)?;
            }
            Ok::<i64, StoreError>(nuevo)
        })();
        match copia {
            Ok(nuevo) => {
                self.conn.execute_batch("COMMIT")?;
                Ok(Some(nuevo))
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }
}

/// Fragmento de `content` alrededor de la primera aparición de `needle` (ya en minúsculas), o `None`.
fn fragmento(content: &str, needle: &str) -> Option<String> {
    let lower = content.to_lowercase();
    let pos = lower.find(needle)?;
    let orig: Vec<char> = content.chars().collect();
    let low: Vec<char> = lower.chars().collect();
    let limpia = |s: &[char]| -> String {
        s.iter()
            .map(|&c| if c == '\n' || c == '\r' { ' ' } else { c })
            .collect()
    };
    if orig.len() != low.len() {
        // Las minúsculas cambian la longitud: no hay posiciones fiables, se usa el inicio.
        return Some(limpia(&orig[..orig.len().min(80)]));
    }
    let centro = lower[..pos].chars().count();
    let n = needle.chars().count();
    let ini = centro.saturating_sub(30);
    let fin = (centro + n + 50).min(orig.len());
    let mut out = String::new();
    if ini > 0 {
        out.push('…');
    }
    out.push_str(&limpia(&orig[ini..fin]));
    if fin < orig.len() {
        out.push('…');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Base con la sesión 1 ("login", 3 mensajes con prompt de sistema) y la 2 ("tests").
    fn ejemplo() -> Store {
        let s = Store::open_in_memory().unwrap();
        let a = s.create_session("m", "login").unwrap();
        s.append_event(
            a,
            "mensaje",
            &json!({"role":"system","content":"eres un agente"}),
        )
        .unwrap();
        s.append_event(
            a,
            "mensaje",
            &json!({"role":"user","content":"añade el Login con OAuth"}),
        )
        .unwrap();
        s.append_event(a, "mensaje", &json!({"role":"assistant","content":"hecho"}))
            .unwrap();
        let b = s.create_session("m", "tests").unwrap();
        s.append_event(
            b,
            "mensaje",
            &json!({"role":"user","content":"arregla los tests"}),
        )
        .unwrap();
        s.append_event(b, "otro", &json!({"x": 1})).unwrap();
        s
    }

    #[test]
    fn sesion_por_id_y_numero_de_mensajes() {
        let s = ejemplo();
        assert_eq!(s.message_count(1).unwrap(), 3);
        assert_eq!(s.message_count(2).unwrap(), 1);
        assert_eq!(s.session(9).unwrap(), None);
        assert_eq!(s.session(1).unwrap().unwrap().task, "login");
    }
    #[test]
    fn sesion_buscar_encuentra_sin_distinguir_mayusculas() {
        let s = ejemplo();
        let r = s.search("login", 10).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].session.id, 1);
        assert_eq!(r[0].snippet, "añade el Login con OAuth");
    }
    #[test]
    fn sesion_buscar_ordena_por_reciente_y_respeta_el_limite() {
        let s = ejemplo();
        let r = s.search("e", 10).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].session.id, 2);
        assert_eq!(s.search("e", 1).unwrap().len(), 1);
    }
    #[test]
    fn sesion_buscar_vacio_o_sin_resultados() {
        let s = ejemplo();
        assert!(s.search("  ", 10).unwrap().is_empty());
        assert!(s.search("zzz", 10).unwrap().is_empty());
    }
    #[test]
    fn sesion_buscar_salta_el_mensaje_de_sistema() {
        let s = ejemplo();
        assert!(s.search("agente", 10).unwrap().is_empty());
    }
    #[test]
    fn sesion_buscar_recorta_el_fragmento() {
        let s = Store::open_in_memory().unwrap();
        let id = s.create_session("m", "largo").unwrap();
        let texto = format!("{}login{}", "a".repeat(150), "b".repeat(144));
        s.append_event(id, "mensaje", &json!({"role":"user","content":texto}))
            .unwrap();
        let r = s.search("login", 10).unwrap();
        assert_eq!(r.len(), 1);
        let f = &r[0].snippet;
        assert!(f.starts_with('…') && f.ends_with('…'));
        assert!(f.chars().count() < 100);
    }
    #[test]
    fn sesion_bifurcar_copia_los_eventos() {
        let s = ejemplo();
        assert_eq!(s.fork(9).unwrap(), None);
        assert_eq!(s.fork(1).unwrap(), Some(3));
        let copia = s.session(3).unwrap().unwrap();
        assert_eq!(copia.task, "⑂ login");
        assert_eq!(copia.model, "m");
        assert_eq!(s.message_count(3).unwrap(), 3);
        let (orig, nueva) = (s.events(1).unwrap(), s.events(3).unwrap());
        assert_eq!(orig.len(), nueva.len());
        for (a, b) in orig.iter().zip(nueva.iter()) {
            assert_eq!((&a.kind, &a.payload), (&b.kind, &b.payload));
        }
    }
    #[test]
    fn store_crea_y_lista_sesiones() {
        let s = Store::open_in_memory().unwrap();
        let a = s.create_session("m", "t1").unwrap();
        let b = s.create_session("m", "t2").unwrap();
        let l = s.sessions(10).unwrap();
        assert_eq!((l[0].id, l[1].id), (b, a));
    }
    #[test]
    fn store_eventos_en_orden() {
        let s = Store::open_in_memory().unwrap();
        let id = s.create_session("m", "t").unwrap();
        s.append_event(id, "a", &json!(1)).unwrap();
        s.append_event(id, "b", &json!({"x": 2})).unwrap();
        let e = s.events(id).unwrap();
        assert_eq!((e[0].kind.as_str(), e[1].kind.as_str()), ("a", "b"));
        assert_eq!(e[1].payload["x"], 2);
    }
    #[test]
    fn store_finish_session() {
        let s = Store::open_in_memory().unwrap();
        let id = s.create_session("m", "t").unwrap();
        s.finish_session(id, "done").unwrap();
        assert_eq!(s.sessions(1).unwrap()[0].outcome.as_deref(), Some("done"));
    }
    #[test]
    fn store_reabrir_conserva_datos() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x/p.db");
        Store::open(&p).unwrap().create_session("m", "t").unwrap();
        assert_eq!(Store::open(&p).unwrap().sessions(5).unwrap().len(), 1);
    }
    #[test]
    fn store_migracion_idempotente() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("p.db");
        Store::open(&p).unwrap();
        Store::open(&p).unwrap();
    }
}
