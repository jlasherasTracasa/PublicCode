//! Reglas puras para decidir destinos y entender la primera línea de un proxy HTTP.

/// ¿Permite la lista conectar con `host:port`?
pub fn host_allowed(allow: &[String], host: &str, port: u16) -> bool {
    let host = normalize_host(host);
    allow.iter().any(|entry| {
        let entry = entry.trim();
        if entry.is_empty() {
            return false;
        }
        let (pattern, expected_port) = match entry.rsplit_once(':') {
            Some((pattern, value))
                if !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()) =>
            {
                (pattern, value.parse::<u16>().ok())
            }
            _ => (entry, None),
        };
        let pattern = normalize_host(pattern);
        if pattern.is_empty() {
            return false;
        }
        let port_allowed = match expected_port {
            Some(expected) => port == expected,
            None => port == 80 || port == 443,
        };
        if !port_allowed {
            return false;
        }
        if let Some(domain) = pattern.strip_prefix("*.") {
            !domain.is_empty()
                && host.len() > domain.len() + 1
                && host.ends_with(domain)
                && host.as_bytes()[host.len() - domain.len() - 1] == b'.'
        } else {
            host == pattern
        }
    })
}

fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_lowercase()
}

/// Lo que pide la primera línea de una petición al proxy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyRequest {
    /// `CONNECT host:puerto` (túnel, para HTTPS).
    Connect { host: String, port: u16 },
    /// Petición HTTP en claro con URL absoluta; `rewritten` es la línea que se envía al servidor.
    Http {
        host: String,
        port: u16,
        rewritten: String,
    },
}

/// Parsea la primera línea; `None` si no es una petición de proxy válida.
pub fn parse_request_line(line: &str) -> Option<ProxyRequest> {
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    let version = parts.next()?;
    if parts.next().is_some() || !valid_http_1(version) {
        return None;
    }

    if method == "CONNECT" {
        let (host, port) = parse_host_port(target, None)?;
        return Some(ProxyRequest::Connect { host, port });
    }

    let rest = target.strip_prefix("http://")?;
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, format!("/{path}")),
        None => (rest, "/".to_string()),
    };
    let (host, port) = parse_host_port(authority, Some(80))?;
    Some(ProxyRequest::Http {
        host,
        port,
        rewritten: format!("{method} {path} {version}"),
    })
}

fn valid_http_1(version: &str) -> bool {
    version
        .strip_prefix("HTTP/1.")
        .is_some_and(|minor| minor.len() == 1 && minor.as_bytes()[0].is_ascii_digit())
}

fn parse_host_port(value: &str, default_port: Option<u16>) -> Option<(String, u16)> {
    let (host, port) = match value.rsplit_once(':') {
        Some((host, port_text)) if !port_text.is_empty() => (host, port_text.parse().ok()?),
        Some(_) => return None,
        None => (value, default_port?),
    };
    if host.is_empty() {
        return None;
    }
    Some((host.to_string(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglas_dominio_exacto() {
        let allow = vec!["github.com".to_string()];
        assert!(host_allowed(&allow, "github.com", 443));
        assert!(host_allowed(&allow, "GitHub.com.", 80));
        assert!(!host_allowed(&allow, "evil.com", 443));
    }

    #[test]
    fn reglas_comodin_solo_subdominios() {
        let allow = vec!["*.github.com".to_string()];
        assert!(host_allowed(&allow, "api.github.com", 443));
        assert!(host_allowed(&allow, "a.b.github.com", 443));
        assert!(!host_allowed(&allow, "github.com", 443));
        assert!(!host_allowed(&allow, "xgithub.com", 443));
    }

    #[test]
    fn reglas_puerto() {
        let normal = vec!["github.com".to_string()];
        assert!(host_allowed(&normal, "github.com", 80));
        assert!(host_allowed(&normal, "github.com", 443));
        assert!(!host_allowed(&normal, "github.com", 30400));
        let local = vec!["127.0.0.1:30400".to_string()];
        assert!(host_allowed(&local, "127.0.0.1", 30400));
        assert!(!host_allowed(&local, "127.0.0.1", 443));
    }

    #[test]
    fn reglas_lista_vacia_no_permite_nada() {
        assert!(!host_allowed(&[], "github.com", 443));
    }

    #[test]
    fn reglas_parsea_connect() {
        assert_eq!(
            parse_request_line("CONNECT api.github.com:443 HTTP/1.1"),
            Some(ProxyRequest::Connect {
                host: "api.github.com".to_string(),
                port: 443,
            })
        );
    }

    #[test]
    fn reglas_parsea_http_absoluto() {
        assert_eq!(
            parse_request_line("GET http://127.0.0.1:30400/v1/models HTTP/1.1"),
            Some(ProxyRequest::Http {
                host: "127.0.0.1".to_string(),
                port: 30400,
                rewritten: "GET /v1/models HTTP/1.1".to_string(),
            })
        );
        assert_eq!(
            parse_request_line("POST http://example.com HTTP/1.0"),
            Some(ProxyRequest::Http {
                host: "example.com".to_string(),
                port: 80,
                rewritten: "POST / HTTP/1.0".to_string(),
            })
        );
    }

    #[test]
    fn reglas_rechaza_lo_demas() {
        for line in [
            "GET /ruta HTTP/1.1",
            "CONNECT host HTTP/1.1",
            "GET https://a/ HTTP/1.1",
            "",
        ] {
            assert_eq!(parse_request_line(line), None, "{line}");
        }
    }
}
