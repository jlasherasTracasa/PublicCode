//! Partir un diff unificado de un archivo en trozos (hunks) y construir el parche de uno solo.

/// Un trozo (hunk) de un diff unificado.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Hunk {
    /// Posición del trozo dentro del diff, desde 0.
    pub index: usize,
    /// Línea `@@ … @@` sin el salto de línea.
    pub header: String,
    /// Texto completo del trozo, desde su `@@` hasta antes del siguiente, con sus saltos de línea.
    pub text: String,
}

/// Separa el diff de un solo archivo en su cabecera y sus trozos.
///
/// Todo lo anterior a la primera línea `@@` es la cabecera; cada trozo se copia tal cual.
pub fn split_hunks(diff: &str) -> (String, Vec<Hunk>) {
    let mut header = String::new();
    let mut hunks: Vec<Hunk> = Vec::new();
    for line in diff.split_inclusive('\n') {
        if line.starts_with("@@") {
            hunks.push(Hunk {
                index: hunks.len(),
                header: line.trim_end_matches('\n').to_string(),
                text: line.to_string(),
            });
        } else if let Some(hunk) = hunks.last_mut() {
            hunk.text.push_str(line);
        } else {
            header.push_str(line);
        }
    }
    (header, hunks)
}

/// Parche con la cabecera del archivo y solo el trozo `index`; `None` si ese trozo no existe.
pub fn hunk_patch(diff: &str, index: usize) -> Option<String> {
    let (header, hunks) = split_hunks(diff);
    let hunk = hunks.get(index)?;
    Some(format!("{header}{}", hunk.text))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n-uno\n+UNO\n dos\n@@ -9,2 +9,3 @@\n nueve\n+nueve y medio\n diez\n";

    #[test]
    fn parte_en_dos_trozos() {
        let (cabecera, trozos) = split_hunks(DIFF);
        assert_eq!(
            cabecera,
            "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n"
        );
        assert_eq!(trozos.len(), 2);
        assert_eq!(trozos[0].header, "@@ -1,2 +1,2 @@");
        assert_eq!(trozos[1].header, "@@ -9,2 +9,3 @@");
        assert_eq!(
            trozos[1],
            Hunk {
                index: 1,
                header: "@@ -9,2 +9,3 @@".to_string(),
                text: "@@ -9,2 +9,3 @@\n nueve\n+nueve y medio\n diez\n".to_string(),
            }
        );
    }

    #[test]
    fn parche_de_un_trozo() {
        assert_eq!(
            hunk_patch(DIFF, 1).as_deref(),
            Some(
                "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -9,2 +9,3 @@\n nueve\n+nueve y medio\n diez\n"
            )
        );
    }

    #[test]
    fn trozo_que_no_existe() {
        assert_eq!(hunk_patch(DIFF, 2), None);
    }

    #[test]
    fn diff_vacio() {
        let (cabecera, trozos) = split_hunks("");
        assert_eq!(cabecera, "");
        assert!(trozos.is_empty());
    }
}
