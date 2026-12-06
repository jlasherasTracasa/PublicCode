//! Resultados de tests: convierte la salida de `cargo test`, `pytest -v`, `go test -v` y TAP
//! (`node --test`) en una lista uniforme. Solo parsea texto; no ejecuta ningún comando.

/// Resultado de un test.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TestResult {
    /// Identificador del test, tal como lo escribe el ejecutor.
    pub id: String,
    /// `true` si pasó, `false` si falló o dio error.
    pub ok: bool,
}

/// Añade un resultado; si el id ya estaba, vale el último (se conserva la posición original).
fn acumular(res: &mut Vec<TestResult>, id: &str, ok: bool) {
    if let Some(previo) = res.iter_mut().find(|r| r.id == id) {
        previo.ok = ok;
    } else {
        res.push(TestResult {
            id: id.to_string(),
            ok,
        });
    }
}

/// Lee los resultados de `cargo test`: líneas `test <id> ... ok` o `test <id> ... FAILED`.
pub fn parse_cargo_results(out: &str) -> Vec<TestResult> {
    let mut res = vec![];
    for linea in out.lines() {
        let Some(resto) = linea.strip_prefix("test ") else {
            continue;
        };
        let Some((id, estado)) = resto.rsplit_once(" ... ") else {
            continue;
        };
        match estado {
            "ok" => acumular(&mut res, id, true),
            "FAILED" => acumular(&mut res, id, false),
            _ => {}
        }
    }
    res
}

/// Lee los resultados de `pytest -v`: líneas `<id> PASSED …`, `<id> FAILED …` o `<id> ERROR …`.
pub fn parse_pytest_results(out: &str) -> Vec<TestResult> {
    let mut res = vec![];
    for linea in out.lines() {
        let mut palabras = linea.split_whitespace();
        let (Some(id), Some(estado)) = (palabras.next(), palabras.next()) else {
            continue;
        };
        if !id.contains("::") {
            continue;
        }
        match estado {
            "PASSED" => acumular(&mut res, id, true),
            "FAILED" | "ERROR" => acumular(&mut res, id, false),
            _ => {}
        }
    }
    res
}

/// Lee los resultados de `go test -v`: líneas `--- PASS: <id> (…)` o `--- FAIL: <id> (…)`.
pub fn parse_go_results(out: &str) -> Vec<TestResult> {
    let mut res = vec![];
    for linea in out.lines() {
        let linea = linea.trim_start();
        let (ok, resto) = if let Some(r) = linea.strip_prefix("--- PASS: ") {
            (true, r)
        } else if let Some(r) = linea.strip_prefix("--- FAIL: ") {
            (false, r)
        } else {
            continue;
        };
        if let Some(id) = resto.split_whitespace().next() {
            acumular(&mut res, id, ok);
        }
    }
    res
}

/// Quita un final de duración ` (<número>ms)` del nombre de un test TAP.
fn quitar_duracion(nombre: &str) -> &str {
    if let Some(sin_ms) = nombre.strip_suffix("ms)")
        && let Some(pos) = sin_ms.rfind(" (")
    {
        let numero = &sin_ms[pos + 2..];
        if !numero.is_empty() && numero.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return &nombre[..pos];
        }
    }
    nombre
}

/// Lee los resultados TAP (`node --test` y similares): `ok <n> - <nombre>`, `not ok <n> - <nombre>`,
/// `✔ <nombre>` y `✖ <nombre>`. Las líneas con `# SKIP` se ignoran.
pub fn parse_tap_results(out: &str) -> Vec<TestResult> {
    let mut res = vec![];
    for linea in out.lines() {
        let linea = linea.trim_start();
        if linea.to_ascii_uppercase().contains("# SKIP") {
            continue;
        }
        let (ok, nombre) = if let Some(r) = linea.strip_prefix("not ok ") {
            (false, r.split_once(" - ").map(|(_, n)| n))
        } else if let Some(r) = linea.strip_prefix("ok ") {
            (true, r.split_once(" - ").map(|(_, n)| n))
        } else if let Some(r) = linea.strip_prefix("✔ ") {
            (true, Some(r))
        } else if let Some(r) = linea.strip_prefix("✖ ") {
            (false, Some(r))
        } else {
            continue;
        };
        if let Some(nombre) = nombre {
            let id = quitar_duracion(nombre.trim());
            if !id.is_empty() {
                acumular(&mut res, id, ok);
            }
        }
    }
    res
}

/// Reparte según el ejecutor (`cargo`, `pytest`, `go`, `npm`).
pub fn parse_results(runner: &str, out: &str) -> Result<Vec<TestResult>, String> {
    match runner {
        "cargo" => Ok(parse_cargo_results(out)),
        "pytest" => Ok(parse_pytest_results(out)),
        "go" => Ok(parse_go_results(out)),
        "npm" => Ok(parse_tap_results(out)),
        otro => Err(format!("ejecutor de tests desconocido: {otro}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr(id: &str, ok: bool) -> TestResult {
        TestResult {
            id: id.to_string(),
            ok,
        }
    }

    #[test]
    fn resultado_marca_fallidos() {
        let salida = "running 2 tests\ntest a::uno ... ok\ntest a::dos ... FAILED\ntest a::tres ... ignored\n";
        assert_eq!(
            parse_cargo_results(salida),
            vec![tr("a::uno", true), tr("a::dos", false)]
        );
    }

    #[test]
    fn resultados_de_pytest() {
        let salida = "tests/test_a.py::test_x PASSED   [ 50%]\n\
                      tests/test_a.py::test_y FAILED   [100%]\n\
                      tests/test_a.py::test_z SKIPPED  [100%]\n";
        assert_eq!(
            parse_pytest_results(salida),
            vec![
                tr("tests/test_a.py::test_x", true),
                tr("tests/test_a.py::test_y", false)
            ]
        );
    }

    #[test]
    fn resultados_de_go_con_subtests() {
        let salida = "=== RUN   TestSuma\n--- PASS: TestSuma (0.00s)\n    --- FAIL: TestSuma/negativos (0.00s)\n";
        assert_eq!(
            parse_go_results(salida),
            vec![tr("TestSuma", true), tr("TestSuma/negativos", false)]
        );
    }

    #[test]
    fn resultados_tap_y_simbolos() {
        let salida = "ok 1 - suma\nnot ok 2 - resta\n✔ divide (1.2ms)\n";
        assert_eq!(
            parse_tap_results(salida),
            vec![tr("suma", true), tr("resta", false), tr("divide", true)]
        );
    }

    #[test]
    fn id_repetido_vale_el_ultimo() {
        let salida = "test x ... FAILED\ntest x ... ok\n";
        assert_eq!(parse_cargo_results(salida), vec![tr("x", true)]);
    }

    #[test]
    fn ejecutor_desconocido_en_resultados() {
        let err = parse_results("make", "").unwrap_err();
        assert!(err.contains("desconocido"), "mensaje: {err}");
    }
}
