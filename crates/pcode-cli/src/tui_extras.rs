//! Órdenes externas de la TUI que solo muestran lo configurado: `/skills`, `/mcp` y `/permisos`.
use crate::exportar::{env_secrets, escape_html, mask, to_html, to_markdown};
use pcode_config::{Config, McpCfg};
use pcode_models::Message;
use pcode_policy::Capabilities;
use pcode_skills::Registry;
use pcode_store::Store;
use pcode_tui::run::Reply;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Lo que se le pide al agente con `/init`.
pub const INIT_PROMPT: &str = "Analiza este proyecto y crea (o actualiza) `AGENTS.md` en la raíz con: 1) qué es el proyecto, en dos frases; 2) las órdenes para compilar, probar y comprobar el estilo; 3) un mapa de las carpetas principales; 4) las convenciones del código que se ven en el repositorio. Sé breve (menos de 60 líneas) y no inventes órdenes: compruébalas leyendo los archivos de configuración. Si `AGENTS.md` ya existe, consérvalo y añade solo lo que falte.";

/// Lo que necesitan las órdenes externas de la TUI.
pub struct ExtraCtx {
    /// Raíz del proyecto.
    pub root: PathBuf,
    /// Configuración ya cargada.
    pub cfg: Config,
    /// Ruta del `pcode.toml` del proyecto.
    pub config_path: PathBuf,
}

/// Número máximo de órdenes que se muestran por lista en `/permisos`.
const MAX_ITEMS: usize = 6;

/// Skills del proyecto, una por línea.
pub fn skills_text(root: &Path) -> String {
    let dirs = [root.join(".claude/skills"), root.join(".pcode/skills")];
    match Registry::load(&dirs) {
        Err(e) => format!("✗ skills: {e}"),
        Ok(reg) => {
            let n = reg.all().count();
            if n == 0 {
                "No hay skills en .claude/skills ni en .pcode/skills.".to_string()
            } else {
                format!("Skills ({n}):\n{}", reg.index())
            }
        }
    }
}

/// Servidores MCP configurados.
pub fn mcp_text(mcp: &BTreeMap<String, McpCfg>) -> String {
    if mcp.is_empty() {
        return "No hay servidores MCP configurados. Añade uno en [mcp.<nombre>] de pcode.toml."
            .to_string();
    }
    let mut lines = vec![format!("Servidores MCP ({}):", mcp.len())];
    for (nombre, cfg) in mcp {
        let desactivado = if cfg.disabled { " (desactivado)" } else { "" };
        lines.push(format!(
            "  · {nombre}: {}{desactivado}",
            cfg.command.join(" ")
        ));
    }
    lines.push("pcode mcp muestra las tools de cada uno.".to_string());
    lines.join("\n")
}

/// Reglas de permisos, capa a capa.
pub fn permissions_text(layers: &[(&str, Capabilities)]) -> String {
    let mut lines = Vec::new();
    for (nombre, caps) in layers {
        lines.push(format!("{nombre}:"));
        let listas: [(&str, &Vec<String>); 7] = [
            ("leer", &caps.read),
            ("escribir", &caps.write),
            ("no_escribir", &caps.deny_write),
            ("denegar_ordenes", &caps.deny_commands),
            ("preguntar_ordenes", &caps.ask_commands),
            ("permitir_ordenes", &caps.allow_commands),
            ("red_permitir", &caps.net_allow),
        ];
        let mut hay = false;
        for (etiqueta, items) in listas {
            if items.is_empty() {
                continue;
            }
            hay = true;
            let mut linea = format!(
                "  {etiqueta}: {}",
                items
                    .iter()
                    .take(MAX_ITEMS)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            if items.len() > MAX_ITEMS {
                linea.push_str(&format!(" … (+{})", items.len() - MAX_ITEMS));
            }
            lines.push(linea);
        }
        if !hay {
            lines.push("  (sin reglas)".to_string());
        }
    }
    lines.join("\n")
}

/// Exporta la última sesión del proyecto (`md` o `html`) a `.pcode/export/` y devuelve el aviso.
fn exportar_ultima(root: &Path, html: bool) -> anyhow::Result<Option<(i64, String)>> {
    let store = Store::open(&root.join(".pcode/pcode.db"))?;
    let Some(sesion) = store.sessions(1)?.into_iter().next() else {
        return Ok(None);
    };
    let msgs: Vec<Message> = store
        .events(sesion.id)?
        .into_iter()
        .filter(|e| e.kind == "mensaje")
        .filter_map(|e| serde_json::from_value::<Message>(e.payload).ok())
        .collect();
    if msgs.is_empty() {
        return Ok(None);
    }
    let texto = if html {
        to_html(&sesion.task, &sesion.model, &msgs)
    } else {
        to_markdown(&sesion.task, &sesion.model, &msgs)
    };
    let home = std::env::var("HOME").ok();
    let mut secretos = env_secrets(std::env::vars());
    if html {
        // En HTML el texto ya va escapado: se ocultan también las claves en su forma escapada.
        let escapados: Vec<String> = secretos.iter().map(|s| escape_html(s)).collect();
        secretos.extend(escapados);
    }
    let texto = mask(&texto, home.as_deref(), &secretos);
    let ext = if html { "html" } else { "md" };
    let dir = root.join(".pcode/export");
    std::fs::create_dir_all(&dir)?;
    let nombre = format!("sesion-{}.{ext}", sesion.id);
    std::fs::write(dir.join(&nombre), texto)?;
    Ok(Some((sesion.id, format!(".pcode/export/{nombre}"))))
}

/// Exporta la conversación más reciente del proyecto y devuelve el aviso para mostrar.
pub fn export_session(root: &Path, arg: &str) -> String {
    let html = match arg {
        "" | "md" => false,
        "html" => true,
        _ => return "Uso: /exportar [md|html]".to_string(),
    };
    match exportar_ultima(root, html) {
        Ok(Some((_, ruta))) => format!("Exportado a {ruta}"),
        Ok(None) => "Todavía no hay nada que exportar.".to_string(),
        Err(e) => format!("✗ {e}"),
    }
}

/// Respuesta a una orden externa de la TUI.
pub fn reply(ctx: &ExtraCtx, name: &str, arg: &str) -> Reply {
    match name {
        "init" => Reply::Prompt {
            label: "/init".into(),
            text: INIT_PROMPT.into(),
        },
        "revisar" => match pcode_server::assist::review_prompt(&ctx.root) {
            Ok(p) => Reply::Prompt {
                label: "/revisar".into(),
                text: p,
            },
            Err(e) => Reply::Info(format!("✗ {e}")),
        },
        "exportar" => Reply::Info(export_session(&ctx.root, arg)),
        "skills" => Reply::Info(skills_text(&ctx.root)),
        "mcp" => Reply::Info(mcp_text(&ctx.cfg.mcp)),
        "permisos" => {
            let mut capas: Vec<(&str, Capabilities)> =
                vec![("por defecto", Capabilities::interactive_defaults())];
            if let Some(ruta) = pcode_config::user_config_path().filter(|p| p.is_file()) {
                capas.push(("usuario", crate::run::load_capabilities(&ruta)));
            }
            capas.push(("proyecto", crate::run::load_capabilities(&ctx.config_path)));
            Reply::Info(permissions_text(&capas))
        }
        otra => Reply::Info(format!("La orden /{otra} no está disponible.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_con(mcp: BTreeMap<String, McpCfg>) -> ExtraCtx {
        ExtraCtx {
            root: PathBuf::from("/no-existe"),
            cfg: Config {
                mcp,
                ..Default::default()
            },
            config_path: PathBuf::from("/no-existe/pcode.toml"),
        }
    }

    #[test]
    fn skills_lista_las_del_proyecto() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(".claude/skills/adr");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            "---\nname: adr\ndescription: Registra una decisión\n---\nCuerpo\n",
        )
        .unwrap();
        assert_eq!(
            skills_text(d.path()),
            "Skills (1):\n- adr: Registra una decisión"
        );
    }

    #[test]
    fn skills_sin_carpeta_lo_dice() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            skills_text(d.path()),
            "No hay skills en .claude/skills ni en .pcode/skills."
        );
    }

    #[test]
    fn mcp_lista_servidores_y_marca_desactivados() {
        let mut mcp = BTreeMap::new();
        mcp.insert(
            "github".to_string(),
            McpCfg {
                command: vec!["npx".into(), "-y".into(), "srv".into()],
                ..Default::default()
            },
        );
        mcp.insert(
            "viejo".to_string(),
            McpCfg {
                command: vec!["x".into()],
                disabled: true,
                ..Default::default()
            },
        );
        assert_eq!(
            mcp_text(&mcp),
            "Servidores MCP (2):\n  · github: npx -y srv\n  · viejo: x (desactivado)\npcode mcp muestra las tools de cada uno."
        );
        assert_eq!(
            mcp_text(&BTreeMap::new()),
            "No hay servidores MCP configurados. Añade uno en [mcp.<nombre>] de pcode.toml."
        );
    }

    #[test]
    fn permisos_por_capas_y_listas_largas() {
        let caps = Capabilities {
            write: vec!["src/**".into()],
            ..Default::default()
        };
        assert_eq!(
            permissions_text(&[("proyecto", caps), ("usuario", Capabilities::default()),]),
            "proyecto:\n  escribir: src/**\nusuario:\n  (sin reglas)"
        );
        let largas: Vec<String> = (1..=8).map(|i| format!("cmd{i}")).collect();
        let caps = Capabilities {
            allow_commands: largas,
            ..Default::default()
        };
        assert_eq!(
            permissions_text(&[("proyecto", caps)]),
            "proyecto:\n  permitir_ordenes: cmd1, cmd2, cmd3, cmd4, cmd5, cmd6 … (+2)"
        );
    }

    #[test]
    fn reply_orden_desconocida() {
        let ctx = ctx_con(BTreeMap::new());
        match reply(&ctx, "nada", "") {
            Reply::Info(t) => assert!(t.contains("no está disponible")),
            _ => panic!("se esperaba Reply::Info"),
        }
    }

    /// Contexto con la raíz en `root` y la configuración por defecto.
    fn ctx_en(root: &Path) -> ExtraCtx {
        ExtraCtx {
            root: root.to_path_buf(),
            cfg: Config::default(),
            config_path: root.join("pcode.toml"),
        }
    }

    #[test]
    fn init_envia_el_prompt() {
        let ctx = ctx_con(BTreeMap::new());
        assert_eq!(
            reply(&ctx, "init", ""),
            Reply::Prompt {
                label: "/init".into(),
                text: INIT_PROMPT.into(),
            }
        );
        assert!(INIT_PROMPT.contains("AGENTS.md"));
    }

    #[test]
    fn revisar_sin_git_avisa() {
        let d = tempfile::tempdir().unwrap();
        let ctx = ctx_en(d.path());
        assert_eq!(
            reply(&ctx, "revisar", ""),
            Reply::Info("✗ el proyecto no es un repositorio git".into())
        );
    }

    #[test]
    fn exportar_sin_sesiones_avisa() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            export_session(d.path(), ""),
            "Todavía no hay nada que exportar."
        );
    }

    #[test]
    fn exportar_escribe_el_archivo() {
        let d = tempfile::tempdir().unwrap();
        {
            let store = Store::open(&d.path().join(".pcode/pcode.db")).unwrap();
            let id = store.create_session("modelo-test", "hola").unwrap();
            let usuario = serde_json::to_value(Message::user("hola")).unwrap();
            store.append_event(id, "mensaje", &usuario).unwrap();
            let asistente = serde_json::to_value(Message::assistant("¿qué tal?")).unwrap();
            store.append_event(id, "mensaje", &asistente).unwrap();
        }
        let aviso = export_session(d.path(), "html");
        assert_eq!(aviso, "Exportado a .pcode/export/sesion-1.html");
        let texto = std::fs::read_to_string(d.path().join(".pcode/export/sesion-1.html")).unwrap();
        assert!(texto.starts_with("<!doctype html>"));
    }

    #[test]
    fn exportar_formato_desconocido_explica_el_uso() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(export_session(d.path(), "pdf"), "Uso: /exportar [md|html]");
    }
}
