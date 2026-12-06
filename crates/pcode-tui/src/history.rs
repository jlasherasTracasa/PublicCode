//! Archivo de historial de entradas de la TUI: una entrada por línea, como cadena JSON.
//!
//! Así una entrada con saltos de línea ocupa una sola línea del archivo. La lógica es pura de
//! E/S: no sabe de teclas ni de render; solo carga, añade y busca entradas.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Entradas que se conservan en el archivo.
pub const MAX_ENTRIES: usize = 500;

/// Entradas guardadas, de la más antigua a la más reciente.
///
/// Si el archivo no existe o no se puede leer, devuelve un vector vacío. Las líneas que no son
/// una cadena JSON válida se saltan. Devuelve como mucho las últimas [`MAX_ENTRIES`].
pub fn load(path: &Path) -> Vec<String> {
    let Ok(contenido) = fs::read_to_string(path) else {
        return vec![];
    };
    let mut entradas: Vec<String> = contenido
        .lines()
        .filter_map(|linea| serde_json::from_str::<String>(linea).ok())
        .collect();
    let sobran = entradas.len().saturating_sub(MAX_ENTRIES);
    entradas.drain(..sobran);
    entradas
}

/// Añade una entrada al archivo (y lo recorta si ha crecido demasiado).
///
/// No hace nada si `entry` está vacío tras quitar espacios. Crea la carpeta si falta.
pub fn append(path: &Path, entry: &str) -> io::Result<()> {
    if entry.trim().is_empty() {
        return Ok(());
    }
    if let Some(carpeta) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(carpeta)?;
    }
    let linea = serde_json::to_string(entry).map_err(io::Error::other)?;
    let mut archivo = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(archivo, "{linea}")?;

    let contenido = fs::read_to_string(path)?;
    let lineas: Vec<&str> = contenido.lines().collect();
    if lineas.len() > MAX_ENTRIES + 100 {
        let mantener = &lineas[lineas.len() - MAX_ENTRIES..];
        let mut salida = mantener.join("\n");
        salida.push('\n');
        fs::write(path, salida)?;
    }
    Ok(())
}

/// Índice de la entrada más reciente anterior a `before` que contiene `query`.
///
/// La búsqueda no distingue mayúsculas. Devuelve `None` si `query` está vacío o no hay ninguna
/// coincidencia. Si `before` supera la longitud, se trata como la longitud.
pub fn search(history: &[String], query: &str, before: usize) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    let buscada = query.to_lowercase();
    let hasta = before.min(history.len());
    (0..hasta)
        .rev()
        .find(|&i| history[i].to_lowercase().contains(&buscada))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_y_carga_con_saltos_de_linea() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("historial.jsonl");
        append(&p, "hola").unwrap();
        append(&p, "dos\nlíneas").unwrap();
        append(&p, "  ").unwrap();
        let contenido = fs::read_to_string(&p).unwrap();
        assert_eq!(contenido, "\"hola\"\n\"dos\\nlíneas\"\n");
        assert_eq!(
            load(&p),
            vec!["hola".to_string(), "dos\nlíneas".to_string()]
        );
    }

    #[test]
    fn carga_sin_archivo_es_vacio() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("no_existe.jsonl");
        assert!(load(&p).is_empty());
    }

    #[test]
    fn lineas_corruptas_se_saltan() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("historial.jsonl");
        fs::write(&p, "\"a\"\nbasura\n\"b\"\n").unwrap();
        assert_eq!(load(&p), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn recorta_cuando_crece() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("historial.jsonl");
        for i in 0..601 {
            append(&p, &format!("entrada {i}")).unwrap();
        }
        let contenido = fs::read_to_string(&p).unwrap();
        assert_eq!(contenido.lines().count(), MAX_ENTRIES);
        let cargadas = load(&p);
        assert_eq!(cargadas.len(), MAX_ENTRIES);
        assert_eq!(cargadas.last().map(String::as_str), Some("entrada 600"));
    }

    #[test]
    fn busca_hacia_atras_sin_distinguir_mayusculas() {
        let h = vec![
            "cargo test".to_string(),
            "git status".to_string(),
            "Cargo build".to_string(),
        ];
        assert_eq!(search(&h, "cargo", 3), Some(2));
        assert_eq!(search(&h, "cargo", 2), Some(0));
        assert_eq!(search(&h, "cargo", 0), None);
        assert_eq!(search(&h, "", 3), None);
        assert_eq!(search(&h, "zzz", 99), None);
    }
}
