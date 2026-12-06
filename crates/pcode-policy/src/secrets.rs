//! Detección pura de credenciales y tokens de alta entropía en texto.

use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Un posible secreto encontrado en un texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretHit {
    /// Tipo de secreto.
    pub kind: &'static str,
    /// Inicio en bytes.
    pub start: usize,
    /// Final exclusivo en bytes.
    pub end: usize,
}

static PATTERNS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    [
        (
            "clave-privada",
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
        ),
        ("aws-access-key", r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
        ("github-token", r"\bgh[pousr]_[A-Za-z0-9]{36,}"),
        ("github-token", r"\bgithub_pat_[A-Za-z0-9_]{22,}"),
        ("anthropic-key", r"\bsk-ant-[A-Za-z0-9_-]{20,}"),
        ("openai-key", r"\bsk-[A-Za-z0-9_-]{20,}"),
        ("google-api-key", r"\bAIza[0-9A-Za-z_-]{35}"),
        ("slack-token", r"\bxox[baprs]-[A-Za-z0-9-]{10,}"),
        (
            "jwt",
            r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
        ),
        (
            "asignacion",
            r#"(?i)\b[a-z0-9_]*(?:password|passwd|secret|token|api_?key|clave)[a-z0-9_]*\s*[:=]\s*["']?([^\s"']{12,})"#,
        ),
    ]
    .into_iter()
    .map(|(kind, pattern)| (kind, Regex::new(pattern).expect("patrón de secreto válido")))
    .collect()
});

/// Entropía de Shannon en bits por carácter.
pub fn shannon_entropy(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<char, usize> = HashMap::new();
    for character in s.chars() {
        *counts.entry(character).or_default() += 1;
    }
    let len = s.chars().count() as f64;
    -counts.values().fold(0.0, |entropy, count| {
        let probability = *count as f64 / len;
        entropy + probability * probability.log2()
    })
}

/// Secretos que parece contener `text` (claves, tokens, contraseñas asignadas), por orden de aparición.
pub fn find_secrets(text: &str) -> Vec<SecretHit> {
    let excluded = ["{env:", "${", "<", "xxxx", "changeme", "example", "ejemplo"];
    let mut candidates = Vec::new();
    for (priority, (kind, regex)) in PATTERNS.iter().enumerate() {
        for captures in regex.captures_iter(text) {
            let matched = if *kind == "asignacion" {
                captures.get(1)
            } else {
                captures.get(0)
            };
            let Some(matched) = matched else {
                continue;
            };
            if *kind == "asignacion" {
                let value = matched.as_str().to_lowercase();
                if shannon_entropy(matched.as_str()) < 3.5
                    || excluded.iter().any(|marker| value.contains(marker))
                {
                    continue;
                }
            }
            candidates.push((matched.start(), priority, matched.end(), *kind));
        }
    }
    candidates.sort_by_key(|(start, priority, end, _)| (*start, *priority, *end));
    let mut hits: Vec<SecretHit> = Vec::new();
    for (start, _, end, kind) in candidates {
        if hits.last().is_some_and(|hit| start < hit.end) {
            continue;
        }
        hits.push(SecretHit { kind, start, end });
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_aws() {
        let token = format!("AKIA{}", "A".repeat(16));
        let text = format!("clave = {token}");
        assert_eq!(
            find_secrets(&text),
            [SecretHit {
                kind: "aws-access-key",
                start: 8,
                end: 28,
            }]
        );
    }

    #[test]
    fn detecta_github_anthropic_y_openai() {
        let github = format!("ghp_{}", "a1B2".repeat(9));
        let anthropic = format!("sk-ant-{}", "x9Z".repeat(10));
        let openai = format!("sk-{}", "q8W".repeat(10));
        let kinds: Vec<&str> = find_secrets(&format!("{github} {anthropic} {openai}"))
            .into_iter()
            .map(|hit| hit.kind)
            .collect();
        assert_eq!(kinds, ["github-token", "anthropic-key", "openai-key"]);
    }

    #[test]
    fn detecta_clave_privada() {
        let header = format!("-----BEGIN {} PRIVATE KEY-----", "RSA");
        assert_eq!(find_secrets(&header)[0].kind, "clave-privada");
    }

    #[test]
    fn detecta_asignacion_con_entropia() {
        let value = format!("{}{}", "q7Lm2X", "v9Tz4Rb8Kd");
        let text = format!("DB_PASSWORD={value}");
        assert_eq!(
            find_secrets(&text),
            [SecretHit {
                kind: "asignacion",
                start: 12,
                end: 28,
            }]
        );
    }

    #[test]
    fn detecta_que_no_es_secreto_un_marcador() {
        for text in [
            "password: {env:DB_PASS}",
            "token = <tu token>",
            "api_key = changeme1234",
        ] {
            assert!(find_secrets(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn detecta_que_baja_entropia_no_cuenta() {
        assert!(find_secrets("token = aaaaaaaaaaaaaaaa").is_empty());
    }

    #[test]
    fn detecta_sin_solapes_y_en_orden() {
        let anthropic = format!("sk-ant-{}", "x9Z".repeat(10));
        let github = format!("ghp_{}", "a1B2".repeat(9));
        let hits = find_secrets(&format!("{anthropic} y {github}"));
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].kind, "anthropic-key");
        assert!(hits[0].start < hits[1].start);
        assert_eq!(hits[1].kind, "github-token");
    }

    #[test]
    fn detecta_entropia() {
        assert!((shannon_entropy("aabb") - 1.0).abs() < f64::EPSILON);
        assert_eq!(shannon_entropy(""), 0.0);
    }

    #[test]
    fn detecta_texto_normal_limpio() {
        let text = "pub fn suma(a: i32, b: i32) -> i32 { a + b }";
        assert!(find_secrets(text).is_empty());
    }
}
