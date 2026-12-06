use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::json;

fn resp(content: &str, calls: serde_json::Value) -> serde_json::Value {
    json!({"message":{"role":"assistant","content":content,"tool_calls":calls},
           "usage":{"input_tokens":3,"output_tokens":2,"cached_input_tokens":0},"stop_reason":"EndTurn"})
}
fn pcode(d: &std::path::Path, script: serde_json::Value) -> Command {
    let p = d.join("script.json");
    std::fs::write(&p, script.to_string()).unwrap();
    let mut c = Command::cargo_bin("pcode").unwrap();
    c.current_dir(d)
        .env("PCODE_MOCK_SCRIPT", p)
        .env("NO_COLOR", "1");
    c
}

#[test]
fn exportar_markdown_de_la_ultima_sesion() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([resp("hola desde el mock", json!([]))]))
        .args(["chat", "di", "hola"])
        .write_stdin("")
        .assert()
        .success();
    pcode(d.path(), json!([]))
        .arg("exportar")
        .assert()
        .success()
        .stdout(predicate::str::contains("## Usuario"))
        .stdout(predicate::str::contains("di hola"))
        .stdout(predicate::str::contains("hola desde el mock"));
}

#[test]
fn exportar_html_a_un_archivo() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([resp("hola desde el mock", json!([]))]))
        .args(["chat", "di", "hola"])
        .write_stdin("")
        .assert()
        .success();
    pcode(d.path(), json!([]))
        .args(["exportar", "--formato", "html", "--salida", "s.html"])
        .assert()
        .success();
    let html = std::fs::read_to_string(d.path().join("s.html")).unwrap();
    assert!(html.starts_with("<!doctype html>"), "{html}");
    assert!(!html.contains("<script"), "{html}");
}

#[test]
fn exportar_oculta_claves_del_entorno() {
    let d = tempfile::tempdir().unwrap();
    pcode(
        d.path(),
        json!([resp("La clave es sk-secreto-12345678", json!([]))]),
    )
    .env("MI_API_KEY", "sk-secreto-12345678")
    .args(["chat", "dime", "la", "clave"])
    .write_stdin("")
    .assert()
    .success();
    pcode(d.path(), json!([]))
        .env("MI_API_KEY", "sk-secreto-12345678")
        .arg("exportar")
        .assert()
        .success()
        .stdout(predicate::str::contains("sk-secreto-12345678").not())
        .stdout(predicate::str::contains("•••"));
}

#[test]
fn exportar_sin_sesiones_sale_con_2() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([]))
        .arg("exportar")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no hay ninguna sesión"));
}

#[test]
fn exportar_sesion_inexistente_sale_con_2() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([resp("hola desde el mock", json!([]))]))
        .args(["chat", "di", "hola"])
        .write_stdin("")
        .assert()
        .success();
    pcode(d.path(), json!([]))
        .args(["exportar", "99"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no existe la sesión 99"));
}
