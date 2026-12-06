//! Imágenes en los mensajes (para modelos con visión).
use serde::{Deserialize, Serialize};

/// Tamaño máximo de una imagen: 5 MB.
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;

/// Una imagen adjunta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagePart {
    /// Tipo MIME de la imagen (`image/png`, `image/jpeg`, `image/gif` o `image/webp`).
    pub media_type: String,
    /// Contenido de la imagen en base64 estándar.
    pub data_base64: String,
}

impl ImagePart {
    /// Crea una imagen a partir de sus bytes. Falla si supera `MAX_IMAGE_BYTES`.
    pub fn from_bytes(media_type: &str, bytes: &[u8]) -> Result<ImagePart, String> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(format!(
                "imagen demasiado grande ({} bytes, máximo 5 MB)",
                bytes.len()
            ));
        }
        Ok(ImagePart {
            media_type: media_type.to_string(),
            data_base64: base64_encode(bytes),
        })
    }
}

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Codifica bytes en base64 estándar con relleno `=`.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for trozo in bytes.chunks(3) {
        let b0 = trozo[0] as u32;
        let b1 = trozo.get(1).copied().unwrap_or(0) as u32;
        let b2 = trozo.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALFABETO[(n >> 18) as usize & 0x3f] as char);
        out.push(ALFABETO[(n >> 12) as usize & 0x3f] as char);
        out.push(if trozo.len() > 1 {
            ALFABETO[(n >> 6) as usize & 0x3f] as char
        } else {
            '='
        });
        out.push(if trozo.len() > 2 {
            ALFABETO[n as usize & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

/// Tipo MIME según la extensión del archivo (sin distinguir mayúsculas). `None` si no es imagen soportada.
pub fn media_type_for(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn image_base64_vectores() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
    }

    #[test]
    fn image_tipo_por_extension() {
        assert_eq!(media_type_for(Path::new("a.PNG")), Some("image/png"));
        assert_eq!(media_type_for(Path::new("b.jpeg")), Some("image/jpeg"));
        assert_eq!(media_type_for(Path::new("c.txt")), None);
    }

    #[test]
    fn image_demasiado_grande() {
        let bytes = vec![0u8; MAX_IMAGE_BYTES + 1];
        let err = ImagePart::from_bytes("image/png", &bytes).unwrap_err();
        assert!(err.contains("demasiado grande"), "{err}");
        assert!(ImagePart::from_bytes("image/png", &bytes[..MAX_IMAGE_BYTES]).is_ok());
    }
}
