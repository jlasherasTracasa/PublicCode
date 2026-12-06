//! Elección del proveedor de modelos: `pcode.toml` primero y, si no hay, variables de entorno.
use crate::wizard::{self, WizardOption};
use anyhow::{Context, bail};
use pcode_config::edit::{set_defaults, update_file};
use pcode_config::{Config, ProviderCfg, user_config_path};
use pcode_models::discover::{LOCAL_CANDIDATES, detect_engines};
use pcode_models::{
    AnthropicProvider, GeminiProvider, MockProvider, OpenAiCompatProvider, Provider, RetryProvider,
};
use pcode_server::settings::{ConfigPaths, PRESETS, save_provider};
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Proveedor elegido y el modelo que se usa si el usuario no indica otro.
pub struct Selected {
    /// Nombre del proveedor elegido (`anthropic`, `ollama`…).
    pub name: String,
    /// El proveedor.
    pub provider: Arc<dyn Provider>,
    /// Modelo por defecto del proveedor.
    pub default_model: Option<String>,
    /// Tokens de entrada a partir de los que conviene compactar (ventana del modelo con margen).
    pub context_limit: u64,
}

impl Selected {
    fn new(p: Arc<dyn Provider>, model: Option<&str>, context_limit: u64) -> Selected {
        // Reintentos ante 429, 5xx y cortes de red: 4 intentos, esperando 2, 4 y 8 s.
        Selected {
            name: p.name().to_string(),
            provider: Arc::new(RetryProvider::new(p, 4, Duration::from_secs(2))),
            default_model: model.map(String::from),
            context_limit,
        }
    }
}

const ANTHROPIC_URL: &str = "https://api.anthropic.com";
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com";
const ANTHROPIC_MODEL: &str = "claude-sonnet-5-5";
const GEMINI_MODEL: &str = "gemini-2.5-pro";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn from_cfg(name: &str, p: &ProviderCfg) -> anyhow::Result<Selected> {
    if let Some(v) = &p.missing_key_env {
        bail!(
            "el proveedor {name} usa la clave {{env:{v}}}, pero la variable {v} no está definida: \
             defínela y vuelve a abrir PublicCode (o elige otro proveedor en Ajustes o con --proveedor)"
        );
    }
    let mut sel = from_cfg_inner(name, p)?;
    if let Some(m) = p.model.as_deref().filter(|m| !m.is_empty()) {
        sel.default_model = Some(m.to_string());
    }
    Ok(sel)
}

fn from_cfg_inner(name: &str, p: &ProviderCfg) -> anyhow::Result<Selected> {
    let url = |d: &str| {
        if p.url.is_empty() {
            d.to_string()
        } else {
            p.url.clone()
        }
    };
    match p.kind.as_str() {
        "openai-compatible" | "" => Ok(Selected::new(
            Arc::new(OpenAiCompatProvider::new(
                name,
                p.url.clone(),
                p.api_key.clone(),
            )),
            None,
            100_000,
        )),
        "anthropic" => {
            let key = p
                .api_key
                .clone()
                .or_else(|| env("ANTHROPIC_API_KEY"))
                .with_context(|| {
                    format!("al proveedor {name} le falta `clave` o ANTHROPIC_API_KEY")
                })?;
            Ok(Selected::new(
                Arc::new(AnthropicProvider::new(name, url(ANTHROPIC_URL), key)),
                Some(ANTHROPIC_MODEL),
                160_000,
            ))
        }
        "gemini" => {
            let key = p
                .api_key
                .clone()
                .or_else(|| env("GEMINI_API_KEY"))
                .or_else(|| env("GOOGLE_API_KEY"))
                .with_context(|| {
                    format!("al proveedor {name} le falta `clave` o GEMINI_API_KEY")
                })?;
            Ok(Selected::new(
                Arc::new(GeminiProvider::new(name, url(GEMINI_URL), key)),
                Some(GEMINI_MODEL),
                400_000,
            ))
        }
        k => bail!(
            "el proveedor {name} es de tipo desconocido: {k} (openai-compatible, anthropic o gemini)"
        ),
    }
}

/// Construye el proveedor. Orden: `PCODE_MOCK_SCRIPT` (pruebas), el indicado con `--proveedor`,
/// `[preferencias] proveedor` (o el primero configurado) y, por último, la clave que haya en el entorno
/// (`ANTHROPIC_API_KEY`, `GEMINI_API_KEY`/`GOOGLE_API_KEY`, `OPENAI_API_KEY`).
pub fn build_provider(cfg: &Config, name: Option<&str>) -> anyhow::Result<Selected> {
    if let Ok(script) = std::env::var("PCODE_MOCK_SCRIPT") {
        return Ok(Selected {
            name: "mock".into(),
            provider: Arc::new(MockProvider::from_script_file(std::path::Path::new(
                &script,
            ))?),
            default_model: None,
            context_limit: 100_000,
        });
    }
    if let Some(n) = name.or(cfg.preferences.provider.as_deref()) {
        let p = cfg
            .providers
            .get(n)
            .with_context(|| format!("proveedor desconocido: {n}"))?;
        return from_cfg(n, p);
    }
    if let Some((n, p)) = cfg.providers.iter().next() {
        return from_cfg(n, p);
    }
    if let Some(k) = env("ANTHROPIC_API_KEY") {
        return from_cfg(
            "anthropic",
            &ProviderCfg {
                kind: "anthropic".into(),
                api_key: Some(k),
                ..Default::default()
            },
        );
    }
    if env("GEMINI_API_KEY").is_some() || env("GOOGLE_API_KEY").is_some() {
        return from_cfg(
            "gemini",
            &ProviderCfg {
                kind: "gemini".into(),
                ..Default::default()
            },
        );
    }
    if let Some(k) = env("OPENAI_API_KEY") {
        return from_cfg(
            "openai",
            &ProviderCfg {
                kind: "openai-compatible".into(),
                url: env("OPENAI_BASE_URL").unwrap_or_else(|| "https://api.openai.com/v1".into()),
                api_key: Some(k),
                ..Default::default()
            },
        );
    }
    bail!(
        "no hay ningún modelo configurado: define ANTHROPIC_API_KEY, GEMINI_API_KEY u OPENAI_API_KEY, \
         o añade un proveedor en pcode.toml (ver README, «Configuración»), o ejecuta `pcode` en una terminal \
         para abrir el asistente"
    )
}

/// Primer arranque: si no hay ningún modelo, configura solo un servidor local o, en una terminal, pregunta
/// con el asistente; guarda la elección en `user_cfg`. Devuelve `true` si guardó algo.
pub async fn first_run_setup(
    cfg: &Config,
    interactive: bool,
    user_cfg: &std::path::Path,
    input: &mut dyn std::io::BufRead,
    out: &mut dyn std::io::Write,
    candidates: &[(&str, &str, &str)],
    timeout: std::time::Duration,
) -> anyhow::Result<bool> {
    if !cfg.providers.is_empty() || build_provider(cfg, None).is_ok() {
        return Ok(false);
    }
    let found = detect_engines(candidates, timeout).await;
    if let Some(opt) = wizard::auto_choice(&found) {
        return guardar(&opt, user_cfg, out);
    }
    if !interactive {
        return Ok(false);
    }
    let opts = wizard::wizard_options(&found, PRESETS);
    let menu = |opts: &[WizardOption]| {
        wizard::menu_text(opts, &|v| std::env::var(v).is_ok_and(|x| !x.is_empty()))
    };
    write!(out, "{}", menu(&opts))?;
    let mut intentos = 0;
    loop {
        intentos += 1;
        let mut linea = String::new();
        if input.read_line(&mut linea)? == 0 {
            bail!("no se eligió ningún modelo");
        }
        match wizard::parse_choice(&linea, opts.len()) {
            Ok(i) => {
                let opt = &opts[i];
                guardar(opt, user_cfg, out)?;
                if opt.needs_key && !std::env::var(&opt.input.key_env).is_ok_and(|v| !v.is_empty())
                {
                    writeln!(
                        out,
                        "Falta la clave: añade `export {}=…` a tu ~/.bashrc y vuelve a abrir pcode",
                        opt.input.key_env
                    )?;
                }
                return Ok(true);
            }
            Err(e) if intentos >= 3 => bail!("{e}"),
            Err(e) => {
                writeln!(out, "{e}")?;
                write!(out, "{}", menu(&opts))?;
            }
        }
    }
}

/// Guarda una opción del asistente como proveedor por defecto en `user_cfg` (sin claves: solo el nombre
/// de la variable) y, si conoce la ventana de contexto, la fija. Escribe una línea de confirmación.
fn guardar(opt: &WizardOption, user_cfg: &Path, out: &mut dyn Write) -> anyhow::Result<bool> {
    let paths = ConfigPaths {
        global: Some(user_cfg.to_path_buf()),
        project: "pcode.toml".into(),
    };
    save_provider(&paths, "global", &opt.input, true).map_err(anyhow::Error::msg)?;
    if let Some(c) = opt.context.filter(|c| *c >= 1000) {
        update_file(user_cfg, |t| {
            set_defaults(t, Some(&opt.input.name), Some(&opt.input.model), Some(c))
        })
        .context("no se pudo fijar el contexto del modelo")?;
    }
    writeln!(
        out,
        "Configurado {} (guardado en {})",
        opt.label,
        user_cfg.display()
    )?;
    Ok(true)
}

/// Carga la configuración y elige el proveedor; si no hay ninguno, primero el primer arranque.
pub async fn build_provider_or_setup(
    config: &Path,
    name: Option<&str>,
) -> anyhow::Result<(Config, Selected)> {
    let (mut cfg, _) = Config::load_layered(config)?;
    if name.is_none()
        && let Some(user) = user_config_path()
    {
        let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
        let stdin = std::io::stdin();
        let mut err = std::io::stderr();
        let guardado = first_run_setup(
            &cfg,
            interactive,
            &user,
            &mut stdin.lock(),
            &mut err,
            LOCAL_CANDIDATES,
            Duration::from_millis(400),
        )
        .await?;
        if guardado {
            cfg = Config::load_layered(config)?.0;
        }
    }
    let sel = build_provider(&cfg, name)?;
    Ok((cfg, sel))
}

/// Modelo a usar: `--modelo`, `PCODE_MODEL`, `[preferencias] modelo` (solo si el proveedor elegido
/// es el preferido: el modelo de otro proveedor no le sirve), el `modelo` del proveedor, el suyo por
/// defecto o `default` (LiteLLM lo resuelve).
pub fn pick_model(flag: Option<&str>, cfg: &Config, sel: &Selected) -> String {
    let preferred = cfg
        .preferences
        .provider
        .as_deref()
        .is_none_or(|p| p == sel.name);
    flag.map(String::from)
        .or_else(|| env("PCODE_MODEL"))
        .or_else(|| preferred.then(|| cfg.preferences.model.clone()).flatten())
        .or_else(|| sel.default_model.clone())
        .unwrap_or_else(|| "default".into())
}

/// Prompt de sistema del agente interactivo, con el directorio, la plataforma y las instrucciones
/// del proyecto (`AGENTS.md`, `CLAUDE.md`… lo que diga `[proyecto] instrucciones`).
pub fn system_prompt(cfg: &Config, root: &std::path::Path) -> String {
    let mut s = format!(
        "Eres PublicCode, un agente de programación que trabaja en la terminal del usuario.\n\
         Directorio de trabajo: {}\nSistema: {} (la tool bash usa {})\n\
         Usa las tools (esquema, leer, buscar, listar, editar, escribir, bash) para investigar y cambiar el código. \
         Localiza antes de leer: `esquema` da los símbolos de un archivo o de una carpeta y dónde se define un \
         símbolo, sin gastar contexto en archivos enteros; después lee solo lo necesario, edita y comprueba con \
         los tests cuando existan.\n\
         Ediciones mínimas: cambia solo lo que hace falta para lo que se pide; conserva el estilo, los nombres, \
         los comentarios y la estructura del código que no tienes que tocar; no reformatees ni reescribas \
         funciones enteras para un arreglo pequeño; edita con `editar` (no reescribas archivos completos) \
         y no añadas cosas que nadie ha pedido.\n\
         Responde en el idioma del usuario y sé breve: di qué hiciste y qué queda.",
        root.display(),
        std::env::consts::OS,
        if cfg!(windows) { "cmd.exe" } else { "sh" }
    );
    let mut files = cfg.project.instructions.clone();
    if files.is_empty() {
        files = vec!["AGENTS.md".into(), "CLAUDE.md".into()];
    }
    for f in files {
        if let Ok(text) = std::fs::read_to_string(root.join(&f)) {
            let cut: String = text.chars().take(20_000).collect();
            s.push_str(&format!("\n\n# Instrucciones del proyecto ({f})\n{cut}"));
        }
    }
    // Si el proyecto se desarrolla con especificaciones, son la fuente de verdad.
    if cfg.project.specs_mode()
        && let Some(specs) = pcode_spec::prompts::prompt_section(root)
    {
        s.push_str(&format!("\n\n{specs}"));
    }
    s
}

/// Conecta con los servidores MCP configurados (en paralelo, como mucho 30 s cada uno) y
/// devuelve sus tools y los avisos de los que no se pudieron usar.
pub async fn mcp_tools(cfg: &Config) -> (Vec<Arc<dyn pcode_tools::Tool>>, Vec<String>) {
    let servers: Vec<pcode_tools::mcp::McpServer> = cfg
        .mcp
        .iter()
        .filter(|(_, m)| !m.disabled)
        .map(|(n, m)| pcode_tools::mcp::McpServer {
            name: n.clone(),
            command: m.command.clone(),
            env: m.env.clone(),
            ask: m.ask,
        })
        .collect();
    let results = futures::future::join_all(servers.iter().map(|s| async move {
        match tokio::time::timeout(Duration::from_secs(30), pcode_tools::mcp::tools_of(s)).await {
            Ok(r) => (s.name.clone(), r),
            Err(_) => (s.name.clone(), Err("no respondió en 30 s".into())),
        }
    }))
    .await;
    let (mut tools, mut warnings) = (vec![], vec![]);
    for (name, r) in results {
        match r {
            Ok(t) => tools.extend(t),
            Err(e) => warnings.push(format!("MCP {name}: {e}")),
        }
    }
    (tools, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tipo_desconocido_da_error_claro() {
        let p = ProviderCfg {
            kind: "otro".into(),
            ..Default::default()
        };
        let e = from_cfg("x", &p).err().unwrap().to_string();
        assert!(e.contains("tipo desconocido"));
    }

    #[test]
    fn anthropic_con_clave_en_config_usa_modelo_por_defecto() {
        let p = ProviderCfg {
            kind: "anthropic".into(),
            api_key: Some("k".into()),
            ..Default::default()
        };
        let s = from_cfg("a", &p).unwrap();
        assert_eq!(s.default_model.as_deref(), Some(ANTHROPIC_MODEL));
        assert_eq!(pick_model(Some("otro"), &Config::default(), &s), "otro");
        let mut cfg = Config::default();
        cfg.preferences.model = Some("pref".into());
        assert_eq!(pick_model(None, &cfg, &s), "pref");
    }

    #[test]
    fn modelo_del_proveedor_y_clave_sin_variable() {
        let cfg = Config::from_str(
            "[preferencias]\nproveedor = \"anthropic\"\nmodelo = \"claude-opus-5-5\"\n\
             [proveedores.anthropic]\ntipo = \"anthropic\"\nclave = \"k\"\n\
             [proveedores.ollama]\ntipo = \"openai-compatible\"\nurl = \"http://127.0.0.1:11434/v1\"\nmodelo = \"qwen3\"\n\
             [proveedores.roto]\ntipo = \"openai-compatible\"\nurl = \"http://x/v1\"\nclave = \"{env:PCODE_TEST_NO_EXISTE_JAMAS}\"\n",
        )
        .unwrap();
        let a = build_provider(&cfg, None).unwrap();
        assert_eq!(pick_model(None, &cfg, &a), "claude-opus-5-5");
        let o = build_provider(&cfg, Some("ollama")).unwrap();
        assert_eq!(o.name, "ollama");
        assert_eq!(
            pick_model(None, &cfg, &o),
            "qwen3",
            "el modelo preferido es de otro proveedor"
        );
        let e = build_provider(&cfg, Some("roto"))
            .err()
            .unwrap()
            .to_string();
        assert!(
            e.contains("PCODE_TEST_NO_EXISTE_JAMAS no está definida"),
            "{e}"
        );
    }

    #[test]
    fn prompt_de_sistema_pide_ediciones_minimas() {
        let d = tempfile::tempdir().unwrap();
        let s = system_prompt(&Config::default(), d.path());
        assert!(s.contains("Ediciones mínimas") && s.contains("conserva el estilo"));
        assert!(s.contains("Localiza antes de leer: `esquema`"));
    }

    #[test]
    fn system_prompt_incluye_instrucciones_del_proyecto() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("AGENTS.md"), "REGLA-UNICA").unwrap();
        let s = system_prompt(&Config::default(), d.path());
        assert!(s.contains("REGLA-UNICA") && s.contains("Directorio de trabajo"));
        assert!(
            !s.contains("## Especificaciones"),
            "sin specs/ no se menciona"
        );
    }

    #[test]
    fn system_prompt_con_especificaciones() {
        let d = tempfile::tempdir().unwrap();
        pcode_spec::status::create(
            d.path(),
            "pagos",
            "# Pagos\n## Requisitos\n### R1. Cobrar\n- ok\n",
        )
        .unwrap();
        // Programación tradicional (por defecto): las specs no cambian nada.
        let s = system_prompt(&Config::default(), d.path());
        assert!(!s.contains("## Especificaciones"), "{s}");
        let cfg = Config::from_str("[proyecto]\ndesarrollo = \"specs\"\n").unwrap();
        let s = system_prompt(&cfg, d.path());
        assert!(
            s.contains("## Especificaciones") && s.contains("pagos («Pagos»)"),
            "{s}"
        );
    }
}

#[cfg(test)]
mod primer_arranque_tests {
    use super::*;
    use std::io::Cursor;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Si alguna de estas variables está definida, el primer arranque no se puede probar aislado.
    const VARS_DEL_ENTORNO: &[&str] = &[
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
        "OPENAI_API_KEY",
        "PCODE_MOCK_SCRIPT",
    ];

    fn entorno_limpio() -> bool {
        VARS_DEL_ENTORNO
            .iter()
            .all(|v| std::env::var_os(v).is_none())
    }

    /// Servidor HTTP falso en 127.0.0.1 que responde siempre `cuerpo` como JSON.
    async fn servidor_falso(cuerpo: &'static str) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                let mut buf = vec![0u8; 4096];
                let _ = c.read(&mut buf).await;
                let r = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{cuerpo}",
                    cuerpo.len()
                );
                let _ = c.write_all(r.as_bytes()).await;
            }
        });
        format!("http://127.0.0.1:{port}/v1")
    }

    /// URL de un puerto que acaba de quedar libre (nadie escucha).
    fn puerto_cerrado() -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        format!("http://127.0.0.1:{port}/v1")
    }

    #[tokio::test]
    async fn primer_arranque_configura_solo_el_local() {
        if !entorno_limpio() {
            return;
        }
        let url =
            servidor_falso(r#"{"data":[{"id":"qwen3","owned_by":"vllm","max_model_len":32768}]}"#)
                .await;
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("pcode.toml");
        let cand = [("vllm", "vLLM", url.as_str())];
        let mut input = Cursor::new(Vec::new());
        let mut out: Vec<u8> = Vec::new();
        let r = first_run_setup(
            &Config::default(),
            false,
            &user,
            &mut input,
            &mut out,
            &cand,
            Duration::from_millis(400),
        )
        .await
        .unwrap();
        assert!(r);
        assert_eq!(input.position(), 0, "no debe leer la entrada");
        let texto = std::fs::read_to_string(&user).unwrap();
        assert!(texto.contains("[proveedores.vllm]"), "{texto}");
        assert!(texto.contains("modelo = \"qwen3\""), "{texto}");
        assert!(texto.contains("contexto_max = 32768"), "{texto}");
    }

    #[tokio::test]
    async fn primer_arranque_asistente_elige_remoto() {
        if !entorno_limpio() {
            return;
        }
        let url = puerto_cerrado();
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("pcode.toml");
        let cand = [("vllm", "vLLM", url.as_str())];
        let mut input = Cursor::new(b"1\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        let r = first_run_setup(
            &Config::default(),
            true,
            &user,
            &mut input,
            &mut out,
            &cand,
            Duration::from_millis(400),
        )
        .await
        .unwrap();
        assert!(r);
        let salida = String::from_utf8(out).unwrap();
        assert!(salida.contains("Elige uno"), "{salida}");
        let texto = std::fs::read_to_string(&user).unwrap();
        assert!(texto.contains("[proveedores.anthropic]"), "{texto}");
    }

    #[tokio::test]
    async fn primer_arranque_reintenta_respuesta_mala() {
        if !entorno_limpio() {
            return;
        }
        let url = puerto_cerrado();
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("pcode.toml");
        let cand = [("vllm", "vLLM", url.as_str())];
        let mut input = Cursor::new(b"9\n1\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        let r = first_run_setup(
            &Config::default(),
            true,
            &user,
            &mut input,
            &mut out,
            &cand,
            Duration::from_millis(400),
        )
        .await
        .unwrap();
        assert!(r);
        let salida = String::from_utf8(out).unwrap();
        assert!(salida.contains("elige un número"), "{salida}");
    }

    #[tokio::test]
    async fn primer_arranque_sin_terminal_no_pregunta() {
        if !entorno_limpio() {
            return;
        }
        let url = puerto_cerrado();
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("pcode.toml");
        let cand = [("vllm", "vLLM", url.as_str())];
        let mut input = Cursor::new(b"1\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        let r = first_run_setup(
            &Config::default(),
            false,
            &user,
            &mut input,
            &mut out,
            &cand,
            Duration::from_millis(400),
        )
        .await
        .unwrap();
        assert!(!r);
        assert!(out.is_empty(), "{}", String::from_utf8_lossy(&out));
        assert!(!user.exists());
    }

    #[tokio::test]
    async fn primer_arranque_con_proveedor_no_hace_nada() {
        if !entorno_limpio() {
            return;
        }
        let url = puerto_cerrado();
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("pcode.toml");
        let cand = [("vllm", "vLLM", url.as_str())];
        let cfg = Config::from_str(
            "[proveedores.ollama]\ntipo = \"openai-compatible\"\nurl = \"http://127.0.0.1:1/v1\"\n",
        )
        .unwrap();
        let mut input = Cursor::new(Vec::new());
        let mut out: Vec<u8> = Vec::new();
        let inicio = std::time::Instant::now();
        let r = first_run_setup(
            &cfg,
            true,
            &user,
            &mut input,
            &mut out,
            &cand,
            Duration::from_millis(400),
        )
        .await
        .unwrap();
        assert!(!r);
        assert!(inicio.elapsed() < Duration::from_secs(1));
        assert!(!user.exists());
    }
}
