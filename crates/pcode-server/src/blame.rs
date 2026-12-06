//! Parser puro de `git blame --porcelain`: convierte la salida de git en una línea por línea del archivo.

use std::collections::HashMap;

/// Una línea de `git blame`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct BlameLine {
    /// Número de la línea (desde 1) en el archivo final.
    pub line: u32,
    /// Los 8 primeros caracteres del sha del commit que last tocó la línea.
    pub sha: String,
    /// Autor del commit (vacío si la línea no está confirmada).
    pub author: String,
    /// Fecha del autor en segundos desde 1970 (0 si la línea no está confirmada).
    pub time: i64,
    /// Resumen (primera línea del mensaje) del commit.
    pub summary: String,
}

/// Cabeceras conocidas de un commit en el formato porcelain.
#[derive(Debug, Clone, Default)]
struct Meta {
    /// Autor del commit.
    author: String,
    /// Fecha del autor en segundos desde 1970.
    time: i64,
    /// Resumen del commit.
    summary: String,
}

/// Indica si un sha es el de «sin confirmar» (solo ceros).
fn sin_confirmar(sha: &str) -> bool {
    sha.bytes().all(|b| b == b'0')
}

/// Parsea la salida de `git blame --porcelain`.
pub fn parse_blame(porcelain: &str) -> Vec<BlameLine> {
    let mut out: Vec<BlameLine> = Vec::new();
    // Cabeceras ya vistas por sha: git solo las repite la primera vez que aparece el commit.
    let mut metas: HashMap<String, Meta> = HashMap::new();
    // Sha y línea final del bloque en curso.
    let mut actual: Option<(String, Option<u32>)> = None;

    for l in porcelain.lines() {
        if l.starts_with('\t') {
            // Línea de contenido: cierra el bloque.
            let Some((sha, final_line)) = actual.as_ref() else {
                continue;
            };
            let meta = if sin_confirmar(sha) {
                Meta::default()
            } else {
                metas.get(sha).cloned().unwrap_or_default()
            };
            let line = final_line.unwrap_or(out.len() as u32 + 1);
            out.push(BlameLine {
                line,
                sha: sha.chars().take(8).collect(),
                author: meta.author,
                time: meta.time,
                summary: meta.summary,
            });
            continue;
        }

        let mut partes = l.split_whitespace();
        let primera = partes.next().unwrap_or("");
        if primera.len() == 40 && primera.bytes().all(|b| b.is_ascii_hexdigit()) {
            // Cabecera de bloque: <sha> <línea-orig> <línea-final> [n]
            let _orig = partes.next();
            let final_line = partes.next().and_then(|s| s.parse::<u32>().ok());
            metas.entry(primera.to_string()).or_default();
            actual = Some((primera.to_string(), final_line));
            continue;
        }

        let Some((sha, _)) = actual.as_ref() else {
            continue;
        };
        let meta = metas.entry(sha.clone()).or_default();
        if let Some(valor) = l.strip_prefix("author ") {
            meta.author = valor.to_string();
        } else if let Some(valor) = l.strip_prefix("author-time ") {
            meta.time = valor.trim().parse::<i64>().unwrap_or(0);
        } else if let Some(valor) = l.strip_prefix("summary ") {
            meta.summary = valor.to_string();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "a1b2c3d4e5f6a7b8c9d0a1b2c3d4e5f6a7b8c9d0";

    #[test]
    fn parsea_un_bloque() {
        let entrada = "a1b2c3d4e5f6a7b8c9d0a1b2c3d4e5f6a7b8c9d0 1 1 1\nauthor Ana\nauthor-time 1700000000\nsummary arregla x\n\tfn main() {}\n";
        let v = parse_blame(entrada);
        assert_eq!(
            v,
            vec![BlameLine {
                line: 1,
                sha: "a1b2c3d4".to_string(),
                author: "Ana".to_string(),
                time: 1700000000,
                summary: "arregla x".to_string(),
            }]
        );
    }

    #[test]
    fn reutiliza_la_cabecera_de_un_sha_repetido() {
        let entrada = format!(
            "{SHA} 1 1 2\nauthor Ana\nauthor-time 1700000000\nsummary arregla x\n\tuno\n{SHA} 2 2\n\tdos\n"
        );
        let v = parse_blame(&entrada);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].line, 1);
        assert_eq!(v[1].line, 2);
        assert_eq!(v[0].author, v[1].author);
        assert_eq!(v[1].author, "Ana");
        assert_eq!(v[1].time, 1700000000);
        assert_eq!(v[1].summary, "arregla x");
    }

    #[test]
    fn linea_sin_confirmar() {
        let ceros = "0000000000000000000000000000000000000000";
        let entrada = format!(
            "{ceros} 1 1 1\nauthor Not Committed Yet\nauthor-time 1700000000\n\tcambio local\n"
        );
        let v = parse_blame(&entrada);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].author, "");
        assert_eq!(v[0].time, 0);
        assert_eq!(v[0].sha, "00000000");
    }

    #[test]
    fn entrada_vacia() {
        assert!(parse_blame("").is_empty());
    }
}
