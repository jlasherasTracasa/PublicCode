//! Tests de la tool `web` contra un servidor HTTP falso en 127.0.0.1.
use pcode_tools::web::{WebTool, host_of, html_to_text};
use pcode_tools::{Tool, ToolContext};
use serde_json::json;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Servidor HTTP mínimo en 127.0.0.1 que responde siempre `status`, `content-type` y `body`.
async fn servidor(status: u16, content_type: &'static str, body: Vec<u8>) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut c, _)) = l.accept().await {
            let mut buf = vec![0u8; 4096];
            let _ = c.read(&mut buf).await;
            let cabecera = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = c.write_all(cabecera.as_bytes()).await;
            let _ = c.write_all(&body).await;
        }
    });
    format!("http://127.0.0.1:{port}/p")
}

fn ctx() -> ToolContext {
    ToolContext {
        root: std::env::temp_dir(),
        timeout: Duration::from_secs(5),
    }
}

#[test]
fn html_a_texto_sin_scripts() {
    let t = html_to_text("<p>Hola &amp; adiós</p><script>x()</script><style>p{}</style>");
    assert_eq!(t, "Hola & adiós");
    assert!(!t.contains("x()"));
    assert!(!t.contains("p{}"));
}

#[test]
fn host_de_la_url() {
    assert_eq!(
        host_of("https://User@Ejemplo.com:8080/a?b").as_deref(),
        Some("ejemplo.com")
    );
    assert_eq!(host_of("ftp://x"), None);
}

#[test]
fn host_con_barra_invertida_no_engana() {
    // El cliente HTTP conecta con `malo.com`: el host que se comprueba tiene que ser ese.
    assert_eq!(
        host_of("http://malo.com\\@bueno.com/").as_deref(),
        Some("malo.com")
    );
}

#[tokio::test]
async fn web_lee_html_del_servidor_falso() {
    let url = servidor(
        200,
        "text/html; charset=utf-8",
        b"<html><head><style>p{}</style></head><body><h1>Titulo</h1><p>Texto &amp; mas</p></body></html>".to_vec(),
    )
    .await;
    let o = WebTool::default().call(json!({"url": url}), &ctx()).await;
    assert!(!o.is_error, "{}", o.content);
    assert!(o.content.contains("Titulo"));
    assert!(o.content.contains("Texto & mas"));
    assert!(!o.content.contains('<'));
    assert!(!o.content.contains("p{}"));
}

#[tokio::test]
async fn web_limite_de_tamano() {
    let url = servidor(200, "text/plain", vec![b'a'; 1000]).await;
    let tool = WebTool { max_bytes: 100 };
    let o = tool.call(json!({"url": url}), &ctx()).await;
    assert!(!o.is_error, "{}", o.content);
    assert!(o.content.contains("recortado"));
}

#[tokio::test]
async fn web_error_http() {
    let url = servidor(404, "text/html", b"<p>no</p>".to_vec()).await;
    let o = WebTool::default().call(json!({"url": url}), &ctx()).await;
    assert!(o.is_error);
    assert!(o.content.contains("HTTP 404"));
}

/// Servidor en 127.0.0.1 que redirige siempre (302) a `destino`.
async fn redirige(destino: String) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut c, _)) = l.accept().await {
            let mut buf = vec![0u8; 4096];
            let _ = c.read(&mut buf).await;
            let cabecera = format!(
                "HTTP/1.1 302 X\r\nlocation: {destino}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            );
            let _ = c.write_all(cabecera.as_bytes()).await;
        }
    });
    format!("http://127.0.0.1:{port}/p")
}

#[tokio::test]
async fn web_no_sigue_redirecciones_a_otro_host() {
    // `localhost` es otro host para la política: la redirección no se sigue y sale el 302.
    let destino = servidor(200, "text/plain", b"secreto".to_vec()).await;
    let destino = destino.replace("127.0.0.1", "localhost");
    let url = redirige(destino).await;
    let out = WebTool::default().call(json!({"url": url}), &ctx()).await;
    assert!(out.is_error, "{}", out.content);
    assert!(out.content.contains("302"), "{}", out.content);
    assert!(!out.content.contains("secreto"));
}

#[tokio::test]
async fn web_sigue_redirecciones_al_mismo_host() {
    let destino = servidor(200, "text/plain", b"contenido".to_vec()).await;
    let url = redirige(destino).await;
    let out = WebTool::default().call(json!({"url": url}), &ctx()).await;
    assert!(!out.is_error, "{}", out.content);
    assert_eq!(out.content, "contenido");
}
