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

/// Ejecuta `git -C dir args` y comprueba que sale bien.
fn git(dir: &std::path::Path, args: &[&str]) {
    let st = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .unwrap();
    assert!(st.success(), "git {args:?} falló");
}

/// Repositorio con un commit y `lib.rs` sin cambios.
fn repo_con_commit(d: &std::path::Path) {
    git(d, &["init", "-q"]);
    git(d, &["config", "user.email", "t@t"]);
    git(d, &["config", "user.name", "t"]);
    std::fs::write(d.join("lib.rs"), "pub fn uno() {}\n").unwrap();
    git(d, &["add", "-A"]);
    git(d, &["commit", "-qm", "base"]);
}

#[test]
fn revisar_los_cambios_sin_commit() {
    let d = tempfile::tempdir().unwrap();
    repo_con_commit(d.path());
    std::fs::write(
        d.path().join("lib.rs"),
        "pub fn uno() {}\npub fn dos() {}\n",
    )
    .unwrap();
    pcode(
        d.path(),
        json!([resp("🟡 falta un test. No está listo.", json!([]))]),
    )
    .arg("revisar")
    .assert()
    .success()
    .stdout(predicate::str::contains("falta un test"));
}

#[test]
fn revisar_formato_json() {
    let d = tempfile::tempdir().unwrap();
    repo_con_commit(d.path());
    std::fs::write(
        d.path().join("lib.rs"),
        "pub fn uno() {}\npub fn dos() {}\n",
    )
    .unwrap();
    let out = pcode(
        d.path(),
        json!([resp("🟡 falta un test. No está listo.", json!([]))]),
    )
    .args(["revisar", "--formato", "json"])
    .assert()
    .success()
    .get_output()
    .stdout
    .clone();
    let texto = String::from_utf8_lossy(&out);
    let linea = texto.lines().last().unwrap();
    let v: serde_json::Value = serde_json::from_str(linea).unwrap();
    assert_eq!(v["texto"], "🟡 falta un test. No está listo.");
    assert_eq!(v["entrada"], 3);
    assert_eq!(v["salida"], 2);
}

#[test]
fn revisar_staged_sin_nada_preparado_sale_con_2() {
    let d = tempfile::tempdir().unwrap();
    repo_con_commit(d.path());
    std::fs::write(
        d.path().join("lib.rs"),
        "pub fn uno() {}\npub fn dos() {}\n",
    )
    .unwrap();
    pcode(d.path(), json!([]))
        .args(["revisar", "--staged"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no hay cambios preparados"));
}

#[test]
fn revisar_sin_git_sale_con_2() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([]))
        .arg("revisar")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no es un repositorio git"));
}

#[test]
fn revisar_respecto_a_una_rama() {
    let d = tempfile::tempdir().unwrap();
    repo_con_commit(d.path());
    git(d.path(), &["branch", "base"]);
    std::fs::write(
        d.path().join("lib.rs"),
        "pub fn uno() {}\npub fn dos() {}\n",
    )
    .unwrap();
    git(d.path(), &["add", "-A"]);
    git(d.path(), &["commit", "-qm", "cambio"]);
    pcode(
        d.path(),
        json!([resp("🟡 falta un test. No está listo.", json!([]))]),
    )
    .args(["revisar", "--base", "base"])
    .assert()
    .success()
    .stdout(predicate::str::contains("falta un test"));
}
