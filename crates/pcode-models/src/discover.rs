//! Descubrir modelos: probar un proveedor (¿responde?, ¿qué modelos ofrece?) y detectar servidores
//! locales (Ollama, LM Studio). Lo usan la pantalla de Ajustes de Studio y `pcode config proveedores`.
//!
//! Solo lectura y con tiempo máximo: una petición `GET` a la lista de modelos de cada API.
use std::time::Duration;

use crate::local_engine::{
    Engine, context_from_llamacpp_props, context_from_models, engine_from_models, engine_from_port,
};

/// URL oficial de la API de Anthropic.
pub const ANTHROPIC_URL: &str = "https://api.anthropic.com";
/// URL oficial de la API de Gemini.
pub const GEMINI_URL: &str = "https://generativelanguage.googleapis.com";

/// Un servidor de modelos encontrado en este equipo.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct LocalServer {
    /// Nombre sugerido para el proveedor (`ollama`, `lmstudio`).
    pub name: String,
    /// Nombre para mostrar.
    pub label: String,
    /// URL base OpenAI-compatible.
    pub url: String,
    /// Modelos que ofrece.
    pub models: Vec<String>,
}

/// Servidores locales que se buscan: (nombre, etiqueta, URL base).
pub const LOCAL_CANDIDATES: &[(&str, &str, &str)] = &[
    ("ollama", "Ollama", "http://127.0.0.1:11434/v1"),
    ("lmstudio", "LM Studio", "http://127.0.0.1:1234/v1"),
    ("vllm", "vLLM", "http://127.0.0.1:8000/v1"),
    ("llamacpp", "llama.cpp", "http://127.0.0.1:8080/v1"),
    ("sglang", "SGLang", "http://127.0.0.1:30000/v1"),
];

fn client(timeout: Duration, url: &str) -> Result<reqwest::Client, String> {
    let mut b = reqwest::Client::builder().timeout(timeout);
    // Lo local no pasa por el proxy de la empresa.
    if url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
        || url.starts_with("http://[::1]")
    {
        b = b.no_proxy();
    }
    b.build().map_err(|e| e.to_string())
}

/// Lista los modelos de un proveedor. `kind`: `openai-compatible`, `anthropic` o `gemini`; `url`
/// vacía = la oficial; `key` = la clave ya resuelta (si hace falta). Devuelve los identificadores
/// ordenados, o un error legible («401: clave incorrecta», «no responde»…).
pub async fn list_models(
    kind: &str,
    url: &str,
    key: Option<&str>,
    timeout: Duration,
) -> Result<Vec<String>, String> {
    let base = |d: &str| {
        if url.trim().is_empty() {
            d.to_string()
        } else {
            url.trim().trim_end_matches('/').to_string()
        }
    };
    let (endpoint, field) = match kind {
        "anthropic" => (
            format!("{}/v1/models?limit=100", base(ANTHROPIC_URL)),
            "data",
        ),
        "gemini" => (
            format!("{}/v1beta/models?pageSize=200", base(GEMINI_URL)),
            "models",
        ),
        "openai-compatible" | "" => {
            if url.trim().is_empty() {
                return Err("falta la URL base".into());
            }
            (format!("{}/models", base("")), "data")
        }
        k => return Err(format!("tipo desconocido: {k}")),
    };
    let c = client(timeout, &endpoint)?;
    let mut req = c.get(&endpoint);
    if let Some(k) = key.filter(|k| !k.is_empty()) {
        req = match kind {
            "anthropic" => req
                .header("x-api-key", k)
                .header("anthropic-version", "2023-06-01"),
            "gemini" => req.header("x-goog-api-key", k),
            _ => req.bearer_auth(k),
        };
    }
    let resp = req.send().await.map_err(|e| {
        // En Windows, un puerto local cerrado no se rechaza al momento: se reintenta y acaba en
        // tiempo agotado. Los dos casos llevan la misma pista.
        if e.is_timeout() {
            format!(
                "no responde en {} s: ¿está arrancado el servidor y es correcta la URL?",
                timeout.as_secs()
            )
        } else if e.is_connect() {
            "no se pudo conectar: ¿está arrancado el servidor y es correcta la URL?".to_string()
        } else {
            e.to_string()
        }
    })?;
    let status = resp.status();
    if !status.is_success() {
        let why = match status.as_u16() {
            401 | 403 => "clave incorrecta o sin permiso",
            404 => "no existe esa ruta: revisa la URL base (suele acabar en /v1)",
            429 => "límite de peticiones",
            _ => "error del servidor",
        };
        return Err(format!("{}: {why}", status.as_u16()));
    }
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("respuesta que no es JSON: {e}"))?;
    let mut ids: Vec<String> = v[field]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            m.get("id")
                .or_else(|| m.get("name"))
                .and_then(|x| x.as_str())
                .map(|s| s.trim_start_matches("models/").to_string())
        })
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// Busca servidores OpenAI-compatibles en `candidates` (en paralelo, como mucho `timeout` cada
/// uno) y devuelve los que responden.
pub async fn detect_local(
    candidates: &[(&str, &str, &str)],
    timeout: Duration,
) -> Vec<LocalServer> {
    let probes = candidates.iter().map(|(name, label, url)| async move {
        list_models("openai-compatible", url, None, timeout)
            .await
            .ok()
            .map(|models| LocalServer {
                name: name.to_string(),
                label: label.to_string(),
                url: url.to_string(),
                models,
            })
    });
    futures::future::join_all(probes)
        .await
        .into_iter()
        .flatten()
        .collect()
}

/// Un servidor local con su motor reconocido y su ventana de contexto.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct LocalEngine {
    /// Servidor, URL y modelos.
    pub server: LocalServer,
    /// Motor reconocido.
    pub engine: Engine,
    /// Ventana de contexto del modelo, si el servidor la dice.
    pub context: Option<u64>,
}

/// Sondea los candidatos (en paralelo, como mucho `timeout` cada petición) y reconoce el motor de cada uno.
/// Devuelve los que responden, en el orden de `candidates`.
pub async fn detect_engines(
    candidates: &[(&str, &str, &str)],
    timeout: Duration,
) -> Vec<LocalEngine> {
    let probes = candidates
        .iter()
        .map(|(name, label, url)| probe_engine(name, label, url, timeout));
    futures::future::join_all(probes)
        .await
        .into_iter()
        .flatten()
        .collect()
}

/// Hace `GET` a `endpoint` y devuelve su cuerpo JSON si responde 2xx.
async fn get_json(c: &reqwest::Client, endpoint: &str) -> Option<serde_json::Value> {
    let resp = c.get(endpoint).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json().await.ok()
}

/// Sondea un candidato: `/models` para saber si responde y qué modelos ofrece, y `/props` en llama.cpp
/// para la ventana real. Devuelve `None` si el servidor no responde o no es JSON.
async fn probe_engine(
    name: &str,
    label: &str,
    url: &str,
    timeout: Duration,
) -> Option<LocalEngine> {
    let c = client(timeout, url).ok()?;
    let base = url.trim_end_matches('/');
    let body = get_json(&c, &format!("{base}/models")).await?;

    let mut models: Vec<String> = Vec::new();
    for id in body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str())
    {
        if !models.iter().any(|x| x == id) {
            models.push(id.to_string());
        }
    }

    let mut engine = engine_from_models(&body);
    if engine == Engine::Unknown {
        engine = engine_from_port(url);
    }
    let mut context = context_from_models(&body);
    if engine == Engine::LlamaCpp {
        // La raíz es la URL sin un `/v1` final: ahí cuelga `/props`.
        let root = base.strip_suffix("/v1").unwrap_or(base);
        if let Some(props) = get_json(&c, &format!("{root}/props")).await
            && let Some(n) = context_from_llamacpp_props(&props)
        {
            context = Some(n);
        }
    }

    Some(LocalEngine {
        server: LocalServer {
            name: name.to_string(),
            label: label.to_string(),
            url: url.to_string(),
            models,
        },
        engine,
        context,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Servidor HTTP mínimo en 127.0.0.1 que responde siempre `status` con `body` y guarda las
    /// cabeceras de la petición.
    async fn server(
        status: u16,
        body: &'static str,
    ) -> (String, std::sync::Arc<std::sync::Mutex<String>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let s2 = seen.clone();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                let mut buf = vec![0u8; 4096];
                let n = c.read(&mut buf).await.unwrap_or(0);
                *s2.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
                let r = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = c.write_all(r.as_bytes()).await;
            }
        });
        (format!("http://127.0.0.1:{}", addr.port()), seen)
    }

    #[tokio::test]
    async fn lista_modelos_openai_compatible_con_clave() {
        let (url, seen) = server(200, r#"{"data":[{"id":"qwen3"},{"id":"llama3.2"}]}"#).await;
        let m = list_models(
            "openai-compatible",
            &format!("{url}/v1/"),
            Some("sk-x"),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(m, vec!["llama3.2", "qwen3"]);
        let req = seen.lock().unwrap().to_lowercase();
        assert!(req.starts_with("get /v1/models "), "{req}");
        assert!(req.contains("authorization: bearer sk-x"));
    }

    #[tokio::test]
    async fn anthropic_y_gemini_usan_su_cabecera_y_su_formato() {
        let (url, seen) = server(200, r#"{"data":[{"id":"claude-sonnet-5-5"}]}"#).await;
        let m = list_models("anthropic", &url, Some("k"), Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(m, vec!["claude-sonnet-5-5"]);
        assert!(seen.lock().unwrap().to_lowercase().contains("x-api-key: k"));
        let (url, seen) = server(200, r#"{"models":[{"name":"models/gemini-2.5-pro"}]}"#).await;
        let m = list_models("gemini", &url, Some("g"), Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(m, vec!["gemini-2.5-pro"]);
        let req = seen.lock().unwrap().to_lowercase();
        assert!(req.starts_with("get /v1beta/models") && req.contains("x-goog-api-key: g"));
    }

    #[tokio::test]
    async fn errores_legibles() {
        let (url, _) = server(401, r#"{"error":"no"}"#).await;
        let e = list_models("openai-compatible", &url, None, Duration::from_secs(5))
            .await
            .unwrap_err();
        assert_eq!(e, "401: clave incorrecta o sin permiso");
        let (url, _) = server(404, "{}").await;
        assert!(
            list_models("openai-compatible", &url, None, Duration::from_secs(5))
                .await
                .unwrap_err()
                .contains("/v1")
        );
        // Un puerto en el que no escucha nadie.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let e = list_models(
            "openai-compatible",
            &format!("http://127.0.0.1:{port}/v1"),
            None,
            Duration::from_secs(2),
        )
        .await
        .unwrap_err();
        assert!(e.contains("¿está arrancado el servidor"), "{e}");
        assert!(
            list_models("openai-compatible", "", None, Duration::from_secs(1))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn detecta_solo_los_servidores_que_responden() {
        let (url, _) = server(200, r#"{"data":[{"id":"phi4"}]}"#).await;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let muerto = format!("http://127.0.0.1:{}/v1", l.local_addr().unwrap().port());
        drop(l);
        let vivo = format!("{url}/v1");
        let found = detect_local(
            &[
                ("ollama", "Ollama", &vivo),
                ("lmstudio", "LM Studio", &muerto),
            ],
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "ollama");
        assert_eq!(found[0].models, vec!["phi4"]);
    }

    /// Servidor HTTP falso en 127.0.0.1: responde `200` con el cuerpo de la ruta pedida (la de la
    /// primera línea de la petición, `GET /ruta HTTP/1.1`) y `404` si la ruta no está en `rutas`.
    /// Devuelve la URL base (`http://127.0.0.1:puerto`).
    async fn server_rutas(rutas: Vec<(&'static str, &'static str)>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                let mut buf = vec![0u8; 4096];
                let n = c.read(&mut buf).await.unwrap_or(0);
                let peticion = String::from_utf8_lossy(&buf[..n]).into_owned();
                let ruta = peticion.split_whitespace().nth(1).unwrap_or("");
                let (status, body) = match rutas.iter().find(|(r, _)| *r == ruta) {
                    Some((_, body)) => (200u16, *body),
                    None => (404u16, "{}"),
                };
                let r = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = c.write_all(r.as_bytes()).await;
            }
        });
        format!("http://127.0.0.1:{}", addr.port())
    }

    #[tokio::test]
    async fn detecta_motor_llamacpp_con_props() {
        let base = server_rutas(vec![
            (
                "/v1/models",
                r#"{"data":[{"id":"q.gguf","owned_by":"llamacpp","meta":{"n_ctx_train":131072}}]}"#,
            ),
            (
                "/props",
                r#"{"default_generation_settings":{"n_ctx":8192}}"#,
            ),
        ])
        .await;
        let url = format!("{base}/v1");
        let found = detect_engines(&[("x", "X", &url)], Duration::from_secs(1)).await;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].engine, Engine::LlamaCpp);
        assert_eq!(found[0].server.models, vec!["q.gguf"]);
        assert_eq!(found[0].context, Some(8192));
    }

    #[tokio::test]
    async fn detecta_motor_llamacpp_sin_props() {
        let base = server_rutas(vec![(
            "/v1/models",
            r#"{"data":[{"id":"q.gguf","owned_by":"llamacpp","meta":{"n_ctx_train":131072}}]}"#,
        )])
        .await;
        let url = format!("{base}/v1");
        let found = detect_engines(&[("x", "X", &url)], Duration::from_secs(1)).await;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].engine, Engine::LlamaCpp);
        assert_eq!(found[0].context, Some(131072));
    }

    #[tokio::test]
    async fn detecta_motor_vllm() {
        let base = server_rutas(vec![(
            "/v1/models",
            r#"{"data":[{"id":"qwen","owned_by":"vllm","max_model_len":32768}]}"#,
        )])
        .await;
        let url = format!("{base}/v1");
        let found = detect_engines(&[("vllm", "vLLM", &url)], Duration::from_secs(1)).await;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].engine, Engine::Vllm);
        assert_eq!(found[0].context, Some(32768));
    }

    #[tokio::test]
    async fn detecta_motor_por_puerto_si_no_lo_dice() {
        // owned_by desconocido y un puerto aleatorio que no es de ningún motor conocido.
        let base = server_rutas(vec![(
            "/v1/models",
            r#"{"data":[{"id":"m","owned_by":"otro"}]}"#,
        )])
        .await;
        let url = format!("{base}/v1");
        let found = detect_engines(&[("x", "X", &url)], Duration::from_secs(1)).await;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].engine, Engine::Unknown);
    }

    #[tokio::test]
    async fn detecta_motor_descarta_caidos() {
        let base = server_rutas(vec![(
            "/v1/models",
            r#"{"data":[{"id":"phi4","owned_by":"library"}]}"#,
        )])
        .await;
        let vivo = format!("{base}/v1");
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let muerto = format!("http://127.0.0.1:{}/v1", l.local_addr().unwrap().port());
        drop(l);
        let inicio = std::time::Instant::now();
        let found = detect_engines(
            &[("muerto", "Muerto", &muerto), ("vivo", "Vivo", &vivo)],
            Duration::from_secs(1),
        )
        .await;
        assert!(inicio.elapsed() < Duration::from_secs(2));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].server.name, "vivo");
        assert_eq!(found[0].engine, Engine::Ollama);
    }
}
