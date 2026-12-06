//! Motores de servidores locales: reconocer si un servidor OpenAI-compatible es llama.cpp, vLLM,
//! SGLang, Ollama o LM Studio, y leer su ventana de contexto. Lógica pura: recibe JSON ya leído y
//! no hace peticiones HTTP.

/// Motor de un servidor de modelos local OpenAI-compatible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Engine {
    /// Ollama (puerto 11434).
    Ollama,
    /// LM Studio (puerto 1234).
    LmStudio,
    /// llama.cpp (`llama-server`, puerto 8080 por defecto).
    LlamaCpp,
    /// vLLM (puerto 8000 por defecto).
    Vllm,
    /// SGLang (puerto 30000 por defecto).
    Sglang,
    /// Motor no reconocido.
    Unknown,
}

impl Engine {
    /// Nombre del proveedor en `pcode.toml`.
    pub fn provider_name(self) -> &'static str {
        match self {
            Engine::Ollama => "ollama",
            Engine::LmStudio => "lmstudio",
            Engine::LlamaCpp => "llamacpp",
            Engine::Vllm => "vllm",
            Engine::Sglang => "sglang",
            Engine::Unknown => "local",
        }
    }

    /// Nombre para mostrar.
    pub fn label(self) -> &'static str {
        match self {
            Engine::Ollama => "Ollama",
            Engine::LmStudio => "LM Studio",
            Engine::LlamaCpp => "llama.cpp",
            Engine::Vllm => "vLLM",
            Engine::Sglang => "SGLang",
            Engine::Unknown => "servidor local",
        }
    }
}

/// Motor según la respuesta de `GET /v1/models` (campo `owned_by`).
pub fn engine_from_models(body: &serde_json::Value) -> Engine {
    let owner = body["data"][0]["owned_by"]
        .as_str()
        .map(|s| s.to_ascii_lowercase());
    match owner.as_deref() {
        Some("llamacpp") => Engine::LlamaCpp,
        Some("vllm") => Engine::Vllm,
        Some("sglang") => Engine::Sglang,
        Some("library") => Engine::Ollama,
        Some("organization_owner") => Engine::LmStudio,
        _ => Engine::Unknown,
    }
}

/// Ventana de contexto según `GET /v1/models` (`max_model_len` o `meta.n_ctx_train`).
pub fn context_from_models(body: &serde_json::Value) -> Option<u64> {
    let first = &body["data"][0];
    first["max_model_len"]
        .as_u64()
        .or_else(|| first["meta"]["n_ctx_train"].as_u64())
        .filter(|n| *n > 0)
}

/// Ventana real de llama.cpp según `GET /props`.
pub fn context_from_llamacpp_props(body: &serde_json::Value) -> Option<u64> {
    body["default_generation_settings"]["n_ctx"]
        .as_u64()
        .or_else(|| body["n_ctx"].as_u64())
        .filter(|n| *n > 0)
}

/// Motor habitual del puerto de `url` (cuando la respuesta no lo dice).
pub fn engine_from_port(url: &str) -> Engine {
    let Some(port) = port_of(url) else {
        return Engine::Unknown;
    };
    match port {
        11434 => Engine::Ollama,
        1234 => Engine::LmStudio,
        8080 => Engine::LlamaCpp,
        8000 => Engine::Vllm,
        30000 => Engine::Sglang,
        _ => Engine::Unknown,
    }
}

/// Puerto explícito de una URL: lo que hay entre el último `:` del host y la siguiente `/`.
fn port_of(url: &str) -> Option<u16> {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host_and_port = after_scheme.split('/').next()?;
    let (_, port) = host_and_port.rsplit_once(':')?;
    port.parse::<u16>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn local_engine_por_owned_by() {
        let caso = |owner: &str| json!({"data":[{"id":"m","owned_by":owner}]});
        assert_eq!(engine_from_models(&caso("llamacpp")), Engine::LlamaCpp);
        assert_eq!(engine_from_models(&caso("vllm")), Engine::Vllm);
        assert_eq!(engine_from_models(&caso("sglang")), Engine::Sglang);
        assert_eq!(engine_from_models(&caso("library")), Engine::Ollama);
        assert_eq!(
            engine_from_models(&caso("organization_owner")),
            Engine::LmStudio
        );
        assert_eq!(engine_from_models(&caso("otro")), Engine::Unknown);
    }

    #[test]
    fn local_engine_sin_data_es_unknown() {
        for body in [json!({}), json!({"data":[]})] {
            assert_eq!(engine_from_models(&body), Engine::Unknown);
            assert_eq!(context_from_models(&body), None);
        }
    }

    #[test]
    fn local_engine_contexto_vllm_y_llamacpp() {
        let vllm = json!({"data":[{"id":"qwen","owned_by":"vllm","max_model_len":32768}]});
        assert_eq!(context_from_models(&vllm), Some(32768));
        let llamacpp =
            json!({"data":[{"id":"m.gguf","owned_by":"llamacpp","meta":{"n_ctx_train":131072}}]});
        assert_eq!(context_from_models(&llamacpp), Some(131072));
    }

    #[test]
    fn local_engine_props_llamacpp() {
        assert_eq!(
            context_from_llamacpp_props(&json!({"default_generation_settings":{"n_ctx":8192}})),
            Some(8192)
        );
        assert_eq!(
            context_from_llamacpp_props(&json!({"n_ctx":4096})),
            Some(4096)
        );
        assert_eq!(context_from_llamacpp_props(&json!({"n_ctx":0})), None);
    }

    #[test]
    fn local_engine_por_puerto() {
        assert_eq!(
            engine_from_port("http://127.0.0.1:11434/v1"),
            Engine::Ollama
        );
        assert_eq!(
            engine_from_port("http://127.0.0.1:1234/v1"),
            Engine::LmStudio
        );
        assert_eq!(
            engine_from_port("http://127.0.0.1:8080/v1"),
            Engine::LlamaCpp
        );
        assert_eq!(engine_from_port("http://127.0.0.1:8000/v1"), Engine::Vllm);
        assert_eq!(
            engine_from_port("http://127.0.0.1:30000/v1"),
            Engine::Sglang
        );
        assert_eq!(
            engine_from_port("http://127.0.0.1:9999/v1"),
            Engine::Unknown
        );
        assert_eq!(engine_from_port("http://localhost/v1"), Engine::Unknown);
    }

    #[test]
    fn local_engine_nombres() {
        let tabla = [
            (Engine::Ollama, "ollama", "Ollama"),
            (Engine::LmStudio, "lmstudio", "LM Studio"),
            (Engine::LlamaCpp, "llamacpp", "llama.cpp"),
            (Engine::Vllm, "vllm", "vLLM"),
            (Engine::Sglang, "sglang", "SGLang"),
            (Engine::Unknown, "local", "servidor local"),
        ];
        for (motor, proveedor, etiqueta) in tabla {
            assert_eq!(motor.provider_name(), proveedor);
            assert_eq!(motor.label(), etiqueta);
        }
    }
}
