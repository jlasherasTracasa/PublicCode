//! Asistente de primer arranque: qué opciones ofrecer cuando no hay ningún modelo configurado,
//! cuál se guarda sin preguntar y cómo leer la respuesta del usuario. Lógica pura: no lee la
//! entrada ni escribe en la terminal.

// Lo usa F8.65d (primer arranque).
#![allow(dead_code)]

use pcode_config::edit::ProviderInput;
use pcode_models::discover::LocalEngine;
use pcode_server::settings::Preset;

/// Una opción del asistente de primer arranque.
#[derive(Debug, Clone, PartialEq)]
pub struct WizardOption {
    /// Texto que se enseña.
    pub label: String,
    /// Proveedor que se guarda si se elige.
    pub input: ProviderInput,
    /// Ventana de contexto conocida (modelos locales).
    pub context: Option<u64>,
    /// Necesita una clave de API (en la variable `input.key_env`).
    pub needs_key: bool,
}

/// Opciones: primero los servidores locales detectados y después las plantillas remotas.
pub fn wizard_options(found: &[LocalEngine], presets: &[Preset]) -> Vec<WizardOption> {
    let mut opts = Vec::new();
    let mut used: Vec<String> = Vec::new();
    for local in found {
        let Some(model) = local.server.models.first() else {
            continue;
        };
        // Si dos servidores dan el mismo nombre de motor, el segundo usa el nombre del candidato.
        let provider = local.engine.provider_name();
        let name = if used.iter().any(|u| u == provider) {
            local.server.name.clone()
        } else {
            provider.to_string()
        };
        used.push(name.clone());
        opts.push(WizardOption {
            label: format!("{} en este equipo · {model}", local.engine.label()),
            input: ProviderInput {
                name,
                kind: "openai-compatible".to_string(),
                url: local.server.url.clone(),
                key_env: String::new(),
                model: model.clone(),
            },
            context: local.context,
            needs_key: false,
        });
    }
    for preset in presets.iter().filter(|p| !p.local) {
        opts.push(WizardOption {
            label: format!("{} · {}", preset.label, preset.hint),
            input: ProviderInput {
                name: preset.name.to_string(),
                kind: preset.kind.to_string(),
                url: preset.url.to_string(),
                key_env: preset.key_env.to_string(),
                model: preset.model.to_string(),
            },
            context: None,
            needs_key: !preset.key_env.is_empty(),
        });
    }
    opts
}

/// Lo que se configura sin preguntar: el primer servidor local con algún modelo.
pub fn auto_choice(found: &[LocalEngine]) -> Option<WizardOption> {
    wizard_options(found, &[]).into_iter().next()
}

/// Menú numerado; `env_has_key` dice si una variable de entorno tiene valor.
pub fn menu_text(opts: &[WizardOption], env_has_key: &dyn Fn(&str) -> bool) -> String {
    let mut out = String::from("PublicCode necesita un modelo. Elige uno:\n");
    for (i, opt) in opts.iter().enumerate() {
        out.push_str(&format!("  {}) {}", i + 1, opt.label));
        if opt.needs_key && !env_has_key(&opt.input.key_env) {
            out.push_str(&format!(" (necesita {})", opt.input.key_env));
        }
        out.push('\n');
    }
    out.push_str("Número [1]: ");
    out
}

/// Índice elegido a partir de la respuesta (vacía = la primera).
pub fn parse_choice(answer: &str, n: usize) -> Result<usize, String> {
    let t = answer.trim();
    if t.is_empty() {
        return Ok(0);
    }
    match t.parse::<usize>() {
        Ok(k) if (1..=n).contains(&k) => Ok(k - 1),
        _ => Err(format!("elige un número del 1 al {n}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcode_models::discover::LocalServer;
    use pcode_models::local_engine::Engine;

    fn local(name: &str, label: &str, url: &str, models: &[&str], engine: Engine) -> LocalEngine {
        LocalEngine {
            server: LocalServer {
                name: name.to_string(),
                label: label.to_string(),
                url: url.to_string(),
                models: models.iter().map(|m| m.to_string()).collect(),
            },
            engine,
            context: Some(32768),
        }
    }

    fn vllm_found() -> Vec<LocalEngine> {
        vec![local(
            "vllm",
            "vLLM",
            "http://127.0.0.1:8000/v1",
            &["qwen3"],
            Engine::Vllm,
        )]
    }

    fn anthropic_preset() -> Preset {
        Preset {
            name: "anthropic",
            label: "Anthropic",
            hint: "Claude",
            kind: "anthropic",
            url: "",
            key_env: "ANTHROPIC_API_KEY",
            model: "claude-sonnet-5-5",
            local: false,
        }
    }

    #[test]
    fn asistente_opciones_locales_primero() {
        let presets = vec![anthropic_preset()];
        let opts = wizard_options(&vllm_found(), &presets);
        assert_eq!(
            opts,
            vec![
                WizardOption {
                    label: "vLLM en este equipo · qwen3".to_string(),
                    input: ProviderInput {
                        name: "vllm".to_string(),
                        kind: "openai-compatible".to_string(),
                        url: "http://127.0.0.1:8000/v1".to_string(),
                        key_env: String::new(),
                        model: "qwen3".to_string(),
                    },
                    context: Some(32768),
                    needs_key: false,
                },
                WizardOption {
                    label: "Anthropic · Claude".to_string(),
                    input: ProviderInput {
                        name: "anthropic".to_string(),
                        kind: "anthropic".to_string(),
                        url: String::new(),
                        key_env: "ANTHROPIC_API_KEY".to_string(),
                        model: "claude-sonnet-5-5".to_string(),
                    },
                    context: None,
                    needs_key: true,
                },
            ]
        );
    }

    #[test]
    fn asistente_local_sin_modelos_no_sale() {
        let found = vec![local(
            "ollama",
            "Ollama",
            "http://127.0.0.1:11434/v1",
            &[],
            Engine::Ollama,
        )];
        assert!(wizard_options(&found, &[]).is_empty());
        assert_eq!(auto_choice(&found), None);
    }

    #[test]
    fn asistente_nombre_repetido_usa_el_del_candidato() {
        let found = vec![
            local(
                "vllm",
                "vLLM",
                "http://127.0.0.1:8000/v1",
                &["a"],
                Engine::Vllm,
            ),
            local(
                "vllm2",
                "vLLM",
                "http://127.0.0.1:8001/v1",
                &["b"],
                Engine::Vllm,
            ),
        ];
        let opts = wizard_options(&found, &[]);
        assert_eq!(opts.len(), 2);
        assert_eq!(opts[0].input.name, "vllm");
        assert_eq!(opts[1].input.name, "vllm2");
    }

    #[test]
    fn asistente_auto_elige_el_primero_local() {
        let opt = auto_choice(&vllm_found()).expect("debe haber una opción local");
        assert_eq!(opt.label, "vLLM en este equipo · qwen3");
        assert_eq!(opt.input.name, "vllm");
        assert_eq!(auto_choice(&[]), None);
    }

    #[test]
    fn asistente_menu_marca_la_clave() {
        let opts = wizard_options(&vllm_found(), &[anthropic_preset()]);
        let texto = menu_text(&opts, &|_| false);
        assert_eq!(
            texto,
            "PublicCode necesita un modelo. Elige uno:\n  1) vLLM en este equipo · qwen3\n  2) Anthropic · Claude (necesita ANTHROPIC_API_KEY)\nNúmero [1]: "
        );
        let con_clave = menu_text(&opts, &|_| true);
        assert!(!con_clave.contains("(necesita"));
    }

    #[test]
    fn asistente_respuesta() {
        assert_eq!(parse_choice("", 2), Ok(0));
        assert_eq!(parse_choice(" 2 ", 2), Ok(1));
        assert_eq!(
            parse_choice("3", 2),
            Err("elige un número del 1 al 2".to_string())
        );
        assert!(parse_choice("x", 2).is_err());
    }
}
