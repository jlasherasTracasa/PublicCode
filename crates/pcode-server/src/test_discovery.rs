//! Descubrimiento de tests: convierte la salida de `cargo test --list`, `pytest --collect-only`
//! y `go test -list` en una lista uniforme. Solo parsea texto; no ejecuta ningún comando.

use std::collections::HashSet;

/// Un test descubierto.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TestItem {
    /// Identificador completo del test (único dentro de una lista).
    pub id: String,
    /// Nombre corto del test, lo que va tras el último `::` (o el id entero).
    pub name: String,
    /// Grupo al que pertenece el test (módulo, archivo o `""` si no hay).
    pub group: String,
    /// Ejecutor que lo descubrió (`cargo`, `pytest` o `go`).
    pub runner: String,
}

/// Quita los duplicados por `id` conservando el primero que llegó.
fn sin_duplicados(items: Vec<TestItem>) -> Vec<TestItem> {
    let mut vistos = HashSet::new();
    items
        .into_iter()
        .filter(|t| vistos.insert(t.id.clone()))
        .collect()
}

/// Parsea la salida de `cargo test -- --list --format terse`.
///
/// Solo valen las líneas que terminan en `: test`. Se ignoran benchmarks, líneas vacías,
/// resúmenes y doc-tests (su id contiene espacios).
pub fn parse_cargo_list(out: &str) -> Vec<TestItem> {
    let items = out
        .lines()
        .filter_map(|linea| linea.strip_suffix(": test"))
        .filter(|id| !id.is_empty() && !id.contains(char::is_whitespace))
        .map(|id| {
            let (group, name) = match id.rfind("::") {
                Some(pos) => (&id[..pos], &id[pos + 2..]),
                None => ("", id),
            };
            TestItem {
                id: id.to_string(),
                name: name.to_string(),
                group: group.to_string(),
                runner: "cargo".to_string(),
            }
        })
        .collect();
    sin_duplicados(items)
}

/// Parsea la salida de `python3 -m pytest --collect-only -q`.
///
/// Valen las líneas que contienen `::` y no tienen espacios. El grupo es el archivo (lo anterior
/// al primer `::`) y el nombre lo posterior.
pub fn parse_pytest_collect(out: &str) -> Vec<TestItem> {
    let items = out
        .lines()
        .filter(|linea| linea.contains("::") && !linea.contains(char::is_whitespace))
        .map(|linea| {
            let (group, name) = match linea.find("::") {
                Some(pos) => (&linea[..pos], &linea[pos + 2..]),
                None => ("", linea),
            };
            TestItem {
                id: linea.to_string(),
                name: name.to_string(),
                group: group.to_string(),
                runner: "pytest".to_string(),
            }
        })
        .collect();
    sin_duplicados(items)
}

/// Parsea la salida de `go test -list . ./...`.
///
/// Valen las líneas que empiezan por `Test` y no tienen espacios. Las líneas `ok  paquete 0.01s`
/// se ignoran. El id y el nombre son la propia línea y el grupo queda vacío.
pub fn parse_go_list(out: &str) -> Vec<TestItem> {
    let items = out
        .lines()
        .filter(|linea| linea.starts_with("Test") && !linea.contains(char::is_whitespace))
        .map(|linea| TestItem {
            id: linea.to_string(),
            name: linea.to_string(),
            group: String::new(),
            runner: "go".to_string(),
        })
        .collect();
    sin_duplicados(items)
}

/// Reparte según el ejecutor (`cargo`, `pytest`, `go`).
///
/// Cualquier otro ejecutor devuelve `Err` con un mensaje en español.
pub fn parse_list(runner: &str, out: &str) -> Result<Vec<TestItem>, String> {
    match runner {
        "cargo" => Ok(parse_cargo_list(out)),
        "pytest" => Ok(parse_pytest_collect(out)),
        "go" => Ok(parse_go_list(out)),
        otro => Err(format!("no se pueden listar tests con {otro}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, name: &str, group: &str, runner: &str) -> TestItem {
        TestItem {
            id: id.to_string(),
            name: name.to_string(),
            group: group.to_string(),
            runner: runner.to_string(),
        }
    }

    #[test]
    fn lista_de_cargo() {
        let out =
            "workspace::tests::lista_lee_y_escribe: test\nrapido: test\n\n2 tests, 0 benchmarks\n";
        assert_eq!(
            parse_cargo_list(out),
            vec![
                item(
                    "workspace::tests::lista_lee_y_escribe",
                    "lista_lee_y_escribe",
                    "workspace::tests",
                    "cargo"
                ),
                item("rapido", "rapido", "", "cargo"),
            ]
        );
    }

    #[test]
    fn cargo_ignora_benchmarks_y_doctests() {
        let out = "x: benchmark\nsrc/lib.rs - foo (line 3): test\nmod::uno: test\n";
        assert_eq!(
            parse_cargo_list(out),
            vec![item("mod::uno", "uno", "mod", "cargo")]
        );
    }

    #[test]
    fn lista_de_pytest() {
        let out = "tests/test_a.py::TestX::test_y\n\n1 test collected in 0.01s\n";
        assert_eq!(
            parse_pytest_collect(out),
            vec![item(
                "tests/test_a.py::TestX::test_y",
                "TestX::test_y",
                "tests/test_a.py",
                "pytest"
            )]
        );
    }

    #[test]
    fn lista_de_go() {
        let out = "TestSuma\nok  \tejemplo/x\t0.003s\n";
        assert_eq!(
            parse_go_list(out),
            vec![item("TestSuma", "TestSuma", "", "go")]
        );
    }

    #[test]
    fn sin_duplicados() {
        let out = "a::b: test\na::b: test\n";
        assert_eq!(parse_cargo_list(out), vec![item("a::b", "b", "a", "cargo")]);
    }

    #[test]
    fn ejecutor_desconocido() {
        let r = parse_list("npm", "");
        match r {
            Err(msg) => assert!(msg.contains("no se pueden listar")),
            Ok(_) => panic!("se esperaba un error para el ejecutor npm"),
        }
    }
}
