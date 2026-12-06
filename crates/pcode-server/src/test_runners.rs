//! Detección de los ejecutores de tests del proyecto y construcción de las órdenes de shell.
use std::path::Path;

/// Un ejecutor de tests detectado en el proyecto.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Runner {
    /// Identificador corto del ejecutor (`cargo`, `pytest`, `go`, `npm`).
    pub id: String,
    /// Nombre legible que se muestra al usuario.
    pub label: String,
    /// Orden que lista los tests disponibles, si el ejecutor la soporta.
    pub list: Option<String>,
    /// Orden que ejecuta todos los tests.
    pub run_all: String,
}

/// Devuelve los ejecutores de tests que corresponden a los ficheros presentes en `root`.
pub fn detect_runners(root: &Path) -> Vec<Runner> {
    let mut out = Vec::new();
    if root.join("Cargo.toml").exists() {
        out.push(Runner {
            id: "cargo".into(),
            label: "Rust (cargo)".into(),
            list: Some("cargo test -- --list --format terse".into()),
            run_all: "cargo test".into(),
        });
    }
    if root.join("pyproject.toml").exists()
        || root.join("pytest.ini").exists()
        || root.join("setup.py").exists()
        || root.join("tests").is_dir()
    {
        out.push(Runner {
            id: "pytest".into(),
            label: "Python (pytest)".into(),
            list: Some("python3 -m pytest --collect-only -q".into()),
            run_all: "python3 -m pytest -v".into(),
        });
    }
    if root.join("go.mod").exists() {
        out.push(Runner {
            id: "go".into(),
            label: "Go".into(),
            list: Some("go test -list . ./...".into()),
            run_all: "go test -v ./...".into(),
        });
    }
    if let Ok(texto) = std::fs::read_to_string(root.join("package.json"))
        && texto.contains("\"test\"")
    {
        out.push(Runner {
            id: "npm".into(),
            label: "npm test".into(),
            list: None,
            run_all: "npm test".into(),
        });
    }
    out
}

/// Indica si un nombre de test es seguro para incluirlo en una orden de shell.
/// No puede empezar por `-`, para que el ejecutor no lo lea como una opción.
pub fn valid_test_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id.chars().count() <= 300
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '/' | '-'))
}

/// Orden de shell para ejecutar todos los tests (`None`) o uno.
pub fn run_command(runner: &str, test: Option<&str>) -> Result<String, String> {
    let Some(id) = test else {
        return match runner {
            "cargo" => Ok("cargo test".into()),
            "pytest" => Ok("python3 -m pytest -v".into()),
            "go" => Ok("go test -v ./...".into()),
            "npm" => Ok("npm test".into()),
            otro => Err(format!("ejecutor de tests desconocido: {otro}")),
        };
    };
    if !valid_test_id(id) {
        return Err("nombre de test no admitido".into());
    }
    match runner {
        "cargo" => Ok(format!("cargo test -- --exact {id}")),
        "pytest" => Ok(format!("python3 -m pytest -v {id}")),
        "go" => Ok(format!("go test -v -run '^{id}$' ./...")),
        "npm" => Err("npm test no permite ejecutar un solo test".into()),
        otro => Err(format!("ejecutor de tests desconocido: {otro}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_cargo_y_npm() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts": {"test": "node --test"}}"#,
        )
        .unwrap();
        let ids: Vec<String> = detect_runners(dir.path())
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(ids, vec!["cargo", "npm"]);
    }

    #[test]
    fn carpeta_vacia_sin_ejecutores() {
        let dir = tempfile::tempdir().unwrap();
        assert!(detect_runners(dir.path()).is_empty());
    }

    #[test]
    fn package_json_sin_test_no_cuenta() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("package.json"), r#"{"name": "x"}"#).unwrap();
        assert!(detect_runners(dir.path()).is_empty());
    }

    #[test]
    fn orden_de_un_test_por_ejecutor() {
        assert_eq!(
            run_command("cargo", Some("workspace::tests::lista_lee_y_escribe")),
            Ok("cargo test -- --exact workspace::tests::lista_lee_y_escribe".into())
        );
        assert_eq!(
            run_command("pytest", Some("tests/test_a.py::test_b")),
            Ok("python3 -m pytest -v tests/test_a.py::test_b".into())
        );
        assert_eq!(
            run_command("go", Some("TestSuma")),
            Ok("go test -v -run '^TestSuma$' ./...".into())
        );
    }

    #[test]
    fn id_con_caracteres_de_shell_se_rechaza() {
        for id in [
            "x; rm -rf ~",
            "a b",
            "a'b",
            "a$b",
            "",
            "--nocapture",
            "-pmodulo",
        ] {
            assert_eq!(
                run_command("cargo", Some(id)),
                Err("nombre de test no admitido".into()),
                "id: {id:?}"
            );
        }
    }

    #[test]
    fn ejecutar_todos() {
        assert_eq!(
            run_command("pytest", None),
            Ok("python3 -m pytest -v".into())
        );
    }
}
