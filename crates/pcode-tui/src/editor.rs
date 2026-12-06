//! Edición de texto en el editor externo del usuario (`$VISUAL`, `$EDITOR`).
//!
//! Este módulo solo elige la orden del editor y lanza el archivo temporal; no toca la terminal
//! (el modo raw y la pantalla alternativa van en la tarea F10.35b).

use std::io;
use std::path::Path;
use std::process::Command;

/// Editor de respaldo cuando no hay `$VISUAL` ni `$EDITOR` en Linux y macOS.
#[cfg(not(windows))]
const EDITOR_POR_DEFECTO: &str = "vi";

/// Editor de respaldo cuando no hay `$VISUAL` ni `$EDITOR` en Windows.
#[cfg(windows)]
const EDITOR_POR_DEFECTO: &str = "notepad";

/// Orden del editor: `$VISUAL`, `$EDITOR` o el de por defecto, partida por espacios.
pub fn editor_argv(visual: Option<&str>, editor: Option<&str>) -> Vec<String> {
    let elegido = [visual, editor]
        .into_iter()
        .flatten()
        .find(|valor| !valor.trim().is_empty())
        .unwrap_or(EDITOR_POR_DEFECTO);
    elegido.split_whitespace().map(String::from).collect()
}

/// Abre `text` en el editor (archivo `dir/mensaje.md`) y devuelve lo que quede al cerrarlo.
pub fn edit_text(argv: &[String], dir: &Path, text: &str) -> io::Result<String> {
    let (programa, resto) = argv
        .split_first()
        .ok_or_else(|| io::Error::other("no hay editor configurado"))?;
    std::fs::create_dir_all(dir)?;
    let ruta = dir.join("mensaje.md");
    std::fs::write(&ruta, text)?;

    let resultado = match Command::new(programa).args(resto).arg(&ruta).status() {
        Ok(estado) if estado.success() => std::fs::read_to_string(&ruta),
        Ok(_) => Err(io::Error::other("el editor terminó con error")),
        Err(error) => Err(error),
    };
    // El archivo temporal se borra siempre, haya ido bien o mal.
    let _ = std::fs::remove_file(&ruta);

    resultado.map(|editado| editado.trim_end_matches(['\n', '\r']).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_prefiere_visual_y_parte_argumentos() {
        assert_eq!(
            editor_argv(Some("code --wait"), Some("nano")),
            vec!["code".to_string(), "--wait".to_string()]
        );
        assert_eq!(editor_argv(None, Some("nano")), vec!["nano".to_string()]);
        #[cfg(not(windows))]
        assert_eq!(editor_argv(Some("  "), None), vec!["vi".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn editor_devuelve_el_texto_editado() {
        let dir = tempfile::tempdir().unwrap();
        let argv = vec![
            "sh".to_string(),
            "-c".to_string(),
            "printf 'nuevo\\n' > \"$1\"".to_string(),
            "x".to_string(),
        ];
        let resultado = edit_text(&argv, dir.path(), "viejo");
        assert_eq!(resultado.unwrap(), "nuevo");
        assert!(!dir.path().join("mensaje.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn editor_recibe_el_texto_actual() {
        let dir = tempfile::tempdir().unwrap();
        let argv = vec![
            "sh".to_string(),
            "-c".to_string(),
            "printf ' más' >> \"$1\"".to_string(),
            "x".to_string(),
        ];
        let resultado = edit_text(&argv, dir.path(), "hola");
        assert_eq!(resultado.unwrap(), "hola más");
    }

    #[cfg(unix)]
    #[test]
    fn editor_que_falla_es_error() {
        let dir = tempfile::tempdir().unwrap();
        let argv = vec!["false".to_string()];
        assert!(edit_text(&argv, dir.path(), "hola").is_err());
        assert!(!dir.path().join("mensaje.md").exists());
    }

    #[test]
    fn editor_sin_orden_es_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(edit_text(&[], dir.path(), "hola").is_err());
    }
}
