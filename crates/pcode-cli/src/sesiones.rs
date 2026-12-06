//! `pcode sesiones`: lista, busca y bifurca las conversaciones guardadas de este proyecto.

use pcode_store::Store;

/// Argumentos de `pcode sesiones`.
#[derive(Debug, clap::Args)]
pub struct SessionsArgs {
    /// Subórdenes; sin ninguna se listan las conversaciones.
    #[command(subcommand)]
    pub cmd: Option<SessionsCmd>,
    /// `texto` (por defecto) o `json`.
    #[arg(long = "formato", default_value = "texto", global = true)]
    pub format: String,
}

/// Subórdenes de `pcode sesiones`.
#[derive(Debug, clap::Subcommand)]
pub enum SessionsCmd {
    /// Lista las últimas conversaciones (es lo que hace `pcode sesiones` a secas).
    Listar,
    /// Busca un texto en los mensajes de las conversaciones guardadas.
    Buscar {
        /// Texto a buscar (sin distinguir mayúsculas).
        texto: String,
    },
    /// Crea una copia de una conversación para seguir por otro camino.
    Bifurcar {
        /// Número de la conversación a copiar.
        id: i64,
    },
}

/// Ejecuta `pcode sesiones` y devuelve el código de salida.
pub fn sessions(a: SessionsArgs) -> anyhow::Result<i32> {
    let json = match a.format.as_str() {
        "texto" => false,
        "json" => true,
        otro => anyhow::bail!("formato desconocido «{otro}»: usa texto o json"),
    };
    let cwd = std::env::current_dir()?;
    let store = Store::open(&cwd.join(".pcode/pcode.db"))?;
    match a.cmd {
        None | Some(SessionsCmd::Listar) => listar(&store, json),
        Some(SessionsCmd::Buscar { texto }) => buscar(&store, &texto, json),
        Some(SessionsCmd::Bifurcar { id }) => bifurcar(&store, id),
    }
}

/// Muestra las últimas 50 conversaciones, de la más reciente a la más antigua.
fn listar(store: &Store, json: bool) -> anyhow::Result<i32> {
    let filas = store.sessions(50)?;
    if json {
        let mut lista = vec![];
        for s in &filas {
            lista.push(serde_json::json!({
                "id": s.id,
                "titulo": s.task,
                "modelo": s.model,
                "mensajes": store.message_count(s.id)?,
                "creado_ms": s.created_ms,
            }));
        }
        println!("{}", serde_json::Value::Array(lista));
        return Ok(0);
    }
    if filas.is_empty() {
        println!("No hay conversaciones guardadas en este proyecto.");
        return Ok(0);
    }
    for s in &filas {
        println!(
            "#{}  {} mensajes  {}  {}",
            s.id,
            store.message_count(s.id)?,
            s.model,
            s.task
        );
    }
    Ok(0)
}

/// Busca un texto en los mensajes guardados (hasta 20 conversaciones).
fn buscar(store: &Store, texto: &str, json: bool) -> anyhow::Result<i32> {
    let hits = store.search(texto, 20)?;
    if json {
        let lista: Vec<serde_json::Value> = hits
            .iter()
            .map(|h| {
                serde_json::json!({
                    "id": h.session.id,
                    "titulo": h.session.task,
                    "fragmento": h.snippet,
                })
            })
            .collect();
        println!("{}", serde_json::Value::Array(lista));
        return Ok(0);
    }
    if hits.is_empty() {
        println!("Sin resultados.");
        return Ok(0);
    }
    for h in &hits {
        println!("#{}  {}", h.session.id, h.session.task);
        println!("    {}", h.snippet);
    }
    Ok(0)
}

/// Copia una conversación; devuelve 2 si no existe.
fn bifurcar(store: &Store, id: i64) -> anyhow::Result<i32> {
    match store.fork(id)? {
        Some(nuevo) => {
            println!(
                "Sesión {id} bifurcada en la {nuevo}. Es la más reciente: retómala con pcode tui --continuar"
            );
            Ok(0)
        }
        None => {
            eprintln!("no existe la sesión {id}");
            Ok(2)
        }
    }
}
