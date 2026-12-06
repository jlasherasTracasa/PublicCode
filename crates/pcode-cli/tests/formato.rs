use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::json;

fn script(d: &std::path::Path, v: serde_json::Value) -> std::path::PathBuf {
    let p = d.join("script.json");
    std::fs::write(&p, v.to_string()).unwrap();
    p
}
fn resp(content: &str, calls: serde_json::Value) -> serde_json::Value {
    json!({"message":{"role":"assistant","content":content,"tool_calls":calls},
           "usage":{"input_tokens":1,"output_tokens":1,"cached_input_tokens":0},"stop_reason":"EndTurn"})
}
fn pcode(d: &std::path::Path, s: &std::path::Path) -> Command {
    let mut c = Command::cargo_bin("pcode").unwrap();
    c.current_dir(d).env("PCODE_MOCK_SCRIPT", s);
    c
}

#[test]
fn formato_json_tiene_campos() {
    let d = tempfile::tempdir().unwrap();
    let s = script(d.path(), json!([resp("listo", json!([]))]));
    let out = pcode(d.path(), &s)
        .args(["run", "haz algo", "--formato", "json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let lineas: Vec<&str> = stdout.lines().collect();
    assert_eq!(lineas.len(), 1, "{stdout}");
    let v: serde_json::Value = serde_json::from_str(lineas[0]).unwrap();
    assert_eq!(v["tipo"], "fin");
    assert_eq!(v["resultado"], "hecho");
    assert_eq!(v["texto"], "listo");
    for clave in ["pasos", "uso", "cambios", "salida_acepta"] {
        assert!(v.get(clave).is_some(), "falta {clave}: {stdout}");
    }
}

#[test]
fn stream_json_una_linea_por_evento() {
    let d = tempfile::tempdir().unwrap();
    let s = script(
        d.path(),
        json!([
            resp(
                "",
                json!([{"id":"1","name":"escribir","arguments":{"path":"hola.txt","content":"hi"}}])
            ),
            resp("listo", json!([]))
        ]),
    );
    let out = pcode(d.path(), &s)
        .args(["run", "haz algo", "--formato", "stream-json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let valores: Vec<serde_json::Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("línea no JSON «{l}»: {e}")))
        .collect();
    assert!(
        valores.iter().any(|v| v["tipo"] == "tool"),
        "falta evento tool: {stdout}"
    );
    assert_eq!(valores.last().unwrap()["tipo"], "fin", "{stdout}");
}

#[test]
fn formato_texto_no_cambia() {
    let d = tempfile::tempdir().unwrap();
    let s = script(d.path(), json!([resp("listo", json!([]))]));
    pcode(d.path(), &s)
        .args(["run", "haz algo"])
        .assert()
        .success()
        .stdout(predicate::str::contains("listo").and(predicate::str::starts_with("{").not()));
}

#[test]
fn formato_desconocido_falla() {
    let d = tempfile::tempdir().unwrap();
    Command::cargo_bin("pcode")
        .unwrap()
        .current_dir(d.path())
        .args(["run", "x", "--formato", "xml"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("formato desconocido"));
}

#[test]
fn json_con_acepta_que_falla_sale_con_2() {
    let d = tempfile::tempdir().unwrap();
    let s = script(
        d.path(),
        json!([
            resp("a", json!([])),
            resp("b", json!([])),
            resp("c", json!([])),
            resp("d", json!([])),
            resp("e", json!([]))
        ]),
    );
    let out = pcode(d.path(), &s)
        .args(["run", "x", "--acepta", "false", "--formato", "json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let v: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(v["resultado"], "fallo");
}
