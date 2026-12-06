//! Secuencia OSC 52 para copiar texto al portapapeles de la terminal (lógica pura, sin E/S).
//!
//! La secuencia `ESC ] 52 ; c ; <base64> BEL` la interpreta la propia terminal, también por SSH.
//! Este módulo solo la construye; escribirla en la terminal es tarea de la capa de E/S.
use crate::app::Entry;

/// Tamaño máximo, en bytes, del texto que se copia.
const LIMITE_BYTES: usize = 100_000;

/// Alfabeto base64 estándar.
const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 estándar con relleno.
pub fn base64(bytes: &[u8]) -> String {
    let mut salida = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for trozo in bytes.chunks(3) {
        let b0 = trozo[0] as u32;
        let b1 = trozo.get(1).copied().unwrap_or(0) as u32;
        let b2 = trozo.get(2).copied().unwrap_or(0) as u32;
        let grupo = (b0 << 16) | (b1 << 8) | b2;
        salida.push(ALFABETO[((grupo >> 18) & 63) as usize] as char);
        salida.push(ALFABETO[((grupo >> 12) & 63) as usize] as char);
        salida.push(if trozo.len() > 1 {
            ALFABETO[((grupo >> 6) & 63) as usize] as char
        } else {
            '='
        });
        salida.push(if trozo.len() > 2 {
            ALFABETO[(grupo & 63) as usize] as char
        } else {
            '='
        });
    }
    salida
}

/// Secuencia OSC 52 que copia `text` al portapapeles de la terminal.
///
/// Si el texto supera los 100 000 bytes, solo se copia su principio, cortado en un límite de carácter.
pub fn osc52(text: &str) -> String {
    let mut fin = text.len().min(LIMITE_BYTES);
    while !text.is_char_boundary(fin) {
        fin -= 1;
    }
    format!("\x1b]52;c;{}\x07", base64(&text.as_bytes()[..fin]))
}

/// Texto de la última respuesta del asistente que no esté vacía.
pub fn last_assistant_text(entries: &[Entry]) -> Option<String> {
    entries.iter().rev().find_map(|entrada| match entrada {
        Entry::Assistant { text, .. } if !text.is_empty() => Some(text.clone()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ToolState;

    #[test]
    fn base64_vectores_conocidos() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64("ñ".as_bytes()), "w7E=");
    }

    #[test]
    fn osc52_bien_formado() {
        assert_eq!(osc52("hola"), "\x1b]52;c;aG9sYQ==\x07");
    }

    #[test]
    fn osc52_recorta_textos_enormes() {
        let texto = "a".repeat(200_000);
        let secuencia = osc52(&texto);
        assert!(secuencia.len() < 140_000, "mide {}", secuencia.len());
        assert!(secuencia.ends_with('\x07'));
    }

    #[test]
    fn ultima_respuesta_salta_las_vacias() {
        let entradas = vec![
            Entry::User("a".into()),
            Entry::Assistant {
                text: "uno".into(),
                done: true,
            },
            Entry::Tool {
                name: "leer".into(),
                brief: String::new(),
                state: ToolState::Ok,
                output: String::new(),
            },
            Entry::Assistant {
                text: String::new(),
                done: true,
            },
        ];
        assert_eq!(last_assistant_text(&entradas), Some("uno".to_string()));
        assert_eq!(last_assistant_text(&[Entry::User("a".into())]), None);
    }
}
