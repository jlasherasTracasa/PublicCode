//! Tool `web`: lee una URL como texto.
use crate::{Effect, Tool, ToolContext, ToolOutput};
use pcode_models::ToolSpec;
use serde_json::{Value, json};
use std::time::Duration;

/// Tamaño máximo por defecto: 200 KB.
pub const DEFAULT_MAX_BYTES: usize = 200_000;

/// Tiempo máximo de una petición web, aunque el contexto permita más.
const MAX_TIMEOUT: Duration = Duration::from_secs(30);

/// Tool `web`.
#[derive(Debug, Clone)]
pub struct WebTool {
    /// Bytes máximos que se leen del cuerpo de la respuesta.
    pub max_bytes: usize,
}

impl Default for WebTool {
    fn default() -> Self {
        WebTool {
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }
}

/// Texto legible de un HTML: sin scripts, estilos ni comentarios, con saltos de línea en bloques.
pub fn html_to_text(html: &str) -> String {
    let re = |p: &str| regex::Regex::new(p).expect("expresión regular válida");
    let s = re(r"(?is)<script[^>]*>.*?</script>").replace_all(html, "");
    let s = re(r"(?is)<style[^>]*>.*?</style>").replace_all(&s, "");
    let s = re(r"(?s)<!--.*?-->").replace_all(&s, "");
    let s = re(r"(?i)<br\s*/?>|</p>|</div>|</li>|</h[1-6]>").replace_all(&s, "\n");
    let s = re(r"<[^>]*>").replace_all(&s, "");
    let s = s
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    let spaces = re(r"[ \t\r\u{a0}]+");
    let mut out: Vec<String> = Vec::new();
    for linea in s.split('\n') {
        let limpia = spaces.replace_all(linea, " ").trim().to_string();
        if limpia.is_empty() && out.last().is_some_and(|l| l.is_empty()) {
            continue;
        }
        out.push(limpia);
    }
    out.join("\n").trim().to_string()
}

/// Host de una URL http(s), en minúsculas y sin usuario, puerto ni ruta. Otro esquema, `None`.
pub fn host_of(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let resto = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    // `\` también acaba la autoridad: el cliente HTTP lo trata como `/` en URLs http(s), así que
    // `http://malo.com\@bueno.com` conecta con `malo.com` y no puede leerse como `bueno.com`.
    let autoridad = resto.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let sin_usuario = autoridad.rsplit('@').next().unwrap_or("");
    let host = if let Some(dentro) = sin_usuario.strip_prefix('[') {
        dentro.split(']').next().unwrap_or("")
    } else {
        sin_usuario.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

/// Tipo de contenido que la tool sabe leer.
#[derive(Debug, PartialEq, Eq)]
enum Formato {
    Html,
    Texto,
}

/// Clasifica el `content-type`. `None` si no es un tipo admitido.
fn formato_de(tipo: &str) -> Option<Formato> {
    let tipo = tipo.to_ascii_lowercase();
    if tipo.contains("html") {
        Some(Formato::Html)
    } else if tipo.starts_with("text/") || tipo.contains("json") {
        Some(Formato::Texto)
    } else {
        None
    }
}

#[async_trait::async_trait]
impl Tool for WebTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "web".into(),
            description: "Lee una página web (GET) y devuelve su texto".into(),
            parameters: json!({"type":"object","properties":{"url":{"type":"string"}},"required":["url"]}),
        }
    }

    fn effects(&self) -> &'static [Effect] {
        &[Effect::Network]
    }

    async fn call(&self, args: Value, ctx: &ToolContext) -> ToolOutput {
        let Some(url) = args.get("url").and_then(Value::as_str) else {
            return ToolOutput::error("falta `url`");
        };
        let Some(host) = host_of(url) else {
            return ToolOutput::error("solo URLs http(s)");
        };
        let timeout = ctx.timeout.min(MAX_TIMEOUT);
        // Solo se siguen redirecciones al mismo host (como mucho 5): la política de red se decide con
        // el host de la URL inicial y una redirección a otro dominio se la saltaría.
        let host_inicial = host.clone();
        let redirecciones = reqwest::redirect::Policy::custom(move |intento| {
            let mismo_host =
                host_of(intento.url().as_str()).as_deref() == Some(host_inicial.as_str());
            if intento.previous().len() >= 5 {
                intento.error("demasiadas redirecciones")
            } else if mismo_host {
                intento.follow()
            } else {
                intento.stop()
            }
        });
        let mut builder = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(redirecciones);
        // Lo local no pasa por el proxy de la empresa.
        if host == "127.0.0.1" || host == "localhost" {
            builder = builder.no_proxy();
        }
        let client = match builder.build() {
            Ok(c) => c,
            Err(e) => return ToolOutput::error(format!("no se pudo crear el cliente: {e}")),
        };
        let mut resp = match client.get(url).send().await {
            Ok(r) => r,
            Err(e) => return ToolOutput::error(format!("no se pudo leer {url}: {e}")),
        };
        let status = resp.status();
        if !status.is_success() {
            return ToolOutput::error(format!("HTTP {}", status.as_u16()));
        }
        let tipo_completo = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("desconocido")
            .to_string();
        let tipo = tipo_completo
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(formato) = formato_de(&tipo) else {
            return ToolOutput::error(format!("tipo no admitido: {tipo}"));
        };

        let mut cuerpo: Vec<u8> = Vec::new();
        let mut recortado = false;
        loop {
            let trozo = match resp.chunk().await {
                Ok(Some(t)) => t,
                Ok(None) => break,
                Err(e) => return ToolOutput::error(format!("error leyendo {url}: {e}")),
            };
            let restante = self.max_bytes.saturating_sub(cuerpo.len());
            if trozo.len() > restante {
                cuerpo.extend_from_slice(&trozo[..restante]);
                recortado = true;
                break;
            }
            cuerpo.extend_from_slice(&trozo);
        }

        let texto = String::from_utf8_lossy(&cuerpo);
        let mut salida = match formato {
            Formato::Html => html_to_text(&texto),
            Formato::Texto => texto.into_owned(),
        };
        if recortado {
            salida.push_str(&format!("\n[… recortado a {} bytes]", self.max_bytes));
        }
        ToolOutput::ok(salida)
    }
}
