//! `pcode revisar`: una revisión del modelo sobre los cambios sin commit, los preparados o los de una rama (F10.41b).
//!
//! Es una sola llamada al modelo sin tools, como `pcode preguntar`. El prompt sale de
//! `pcode_server::assist::review_prompt_for`, que es la misma revisión que usa Studio.
use crate::provider::{build_provider, pick_model};
use pcode_config::Config;
use pcode_models::{ChatRequest, Message};
use pcode_server::assist::{ReviewTarget, review_prompt_for};
use std::io::Write;

/// Argumentos de `pcode revisar`.
#[derive(Debug, clap::Args)]
pub struct ReviewArgs {
    /// Revisa solo lo preparado con `git add`.
    #[arg(long = "staged", conflicts_with = "base")]
    pub staged: bool,
    /// Revisa los commits de la rama actual que no están en esta rama base (p. ej. `main`).
    #[arg(long = "base")]
    pub base: Option<String>,
    /// Modelo.
    #[arg(long = "modelo")]
    pub model: Option<String>,
    /// Proveedor de `[proveedores]`.
    #[arg(long = "proveedor")]
    pub provider: Option<String>,
    /// Configuración del proyecto.
    #[arg(long = "config", default_value = "pcode.toml")]
    pub config: std::path::PathBuf,
    /// `texto` (en streaming) o `json` (`{"texto", "entrada", "salida"}`).
    #[arg(long = "formato", default_value = "texto")]
    pub format: String,
    /// Tokens de salida máximos.
    #[arg(long = "max-tokens", default_value_t = 4000)]
    pub max_tokens: u32,
}

/// Ejecuta `pcode revisar` y devuelve el código de salida.
pub async fn review(a: ReviewArgs) -> anyhow::Result<i32> {
    let root = std::env::current_dir()?;
    let objetivo = if a.staged {
        ReviewTarget::Staged
    } else if let Some(rama) = a.base.clone() {
        ReviewTarget::Base(rama)
    } else {
        ReviewTarget::Worktree
    };
    let prompt = match review_prompt_for(&root, &objetivo) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return Ok(2);
        }
    };
    let (cfg, _) = Config::load_layered(&a.config)?;
    let sel = build_provider(&cfg, a.provider.as_deref())?;
    let model = pick_model(a.model.as_deref(), &cfg, &sel);
    let req = ChatRequest {
        model,
        messages: vec![
            Message::system("Eres un revisor de código exigente y concreto. Responde en español."),
            Message::user(prompt),
        ],
        tools: vec![],
        max_tokens: Some(a.max_tokens),
        ..Default::default()
    };
    let json = a.format == "json";
    let printed = std::sync::atomic::AtomicBool::new(false);
    let on_text = |t: &str| {
        if !json {
            printed.store(true, std::sync::atomic::Ordering::Relaxed);
            print!("{t}");
            let _ = std::io::stdout().flush();
        }
    };
    let r = sel.provider.chat_stream(&req, &on_text).await?;
    if json {
        println!(
            "{}",
            serde_json::json!({
                "texto": r.message.content,
                "entrada": r.usage.input_tokens,
                "salida": r.usage.output_tokens,
            })
        );
    } else {
        if !printed.load(std::sync::atomic::Ordering::Relaxed) {
            print!("{}", r.message.content);
        }
        if !r.message.content.ends_with('\n') {
            println!();
        }
    }
    Ok(0)
}
