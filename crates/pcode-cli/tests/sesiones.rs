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

/// Crea una conversación con un mensaje del usuario y la respuesta del mock.
fn chat(d: &std::path::Path, prompt: &str) {
    pcode(d, json!([resp("hecho", json!([]))]))
        .arg("chat")
        .arg(prompt)
        .write_stdin("")
        .assert()
        .success();
}

#[test]
fn orden_listar_muestra_las_sesiones_recientes_primero() {
    let d = tempfile::tempdir().unwrap();
    chat(d.path(), "añade el login");
    chat(d.path(), "arregla los tests");
    let out = pcode(d.path(), json!([]))
        .arg("sesiones")
        .assert()
        .success()
        .stdout(predicate::str::contains("arregla los tests"))
        .stdout(predicate::str::contains("#2"))
        .stdout(predicate::str::contains("#1"))
        .get_output()
        .stdout
        .clone();
    let texto = String::from_utf8_lossy(&out).to_string();
    let pos_nuevo = texto.find("arregla los tests").unwrap();
    let pos_viejo = texto.find("añade el login").unwrap();
    assert!(pos_nuevo < pos_viejo, "la más reciente va primero: {texto}");
    let lineas: Vec<&str> = texto.lines().collect();
    assert!(lineas[0].starts_with("#2"), "primera línea: {texto}");
    assert!(lineas[1].starts_with("#1"), "segunda línea: {texto}");
}

#[test]
fn orden_listar_vacio_lo_dice() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([]))
        .arg("sesiones")
        .assert()
        .success()
        .stdout(predicate::str::contains("No hay conversaciones guardadas"));
}

#[test]
fn orden_listar_json_es_una_lista() {
    let d = tempfile::tempdir().unwrap();
    chat(d.path(), "añade el login");
    chat(d.path(), "arregla los tests");
    let out = pcode(d.path(), json!([]))
        .args(["sesiones", "--formato", "json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let valor: serde_json::Value = serde_json::from_slice(&out).expect("JSON válido");
    let lista = valor.as_array().expect("una lista");
    assert_eq!(lista.len(), 2);
    for obj in lista {
        assert!(obj.get("id").is_some(), "falta id: {obj}");
        assert!(obj.get("titulo").is_some(), "falta titulo: {obj}");
    }
}

#[test]
fn orden_buscar_encuentra_por_texto() {
    let d = tempfile::tempdir().unwrap();
    chat(d.path(), "añade el login");
    chat(d.path(), "arregla los tests");
    pcode(d.path(), json!([]))
        .args(["sesiones", "buscar", "LOGIN"])
        .assert()
        .success()
        .stdout(predicate::str::contains("#1"))
        .stdout(predicate::str::contains("#2").not());
    pcode(d.path(), json!([]))
        .args(["sesiones", "buscar", "zzz"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Sin resultados."));
}

#[test]
fn orden_bifurcar_crea_una_copia() {
    let d = tempfile::tempdir().unwrap();
    chat(d.path(), "añade el login");
    chat(d.path(), "arregla los tests");
    pcode(d.path(), json!([]))
        .args(["sesiones", "bifurcar", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("bifurcada en la 3"));
    pcode(d.path(), json!([]))
        .arg("sesiones")
        .assert()
        .success()
        .stdout(predicate::str::contains("⑂ añade el login"));
    let out = pcode(d.path(), json!([]))
        .args(["sesiones", "--formato", "json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let valor: serde_json::Value = serde_json::from_slice(&out).expect("JSON válido");
    assert_eq!(valor.as_array().expect("lista").len(), 3);
}

#[test]
fn orden_bifurcar_inexistente_sale_con_2() {
    let d = tempfile::tempdir().unwrap();
    chat(d.path(), "añade el login");
    pcode(d.path(), json!([]))
        .args(["sesiones", "bifurcar", "99"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no existe la sesión 99"));
}

#[test]
fn retomar_por_numero_de_sesion() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([resp("uno", json!([]))]))
        .args(["chat", "primero"])
        .write_stdin("")
        .assert()
        .success();
    pcode(d.path(), json!([resp("dos", json!([]))]))
        .args(["chat", "otra cosa"])
        .write_stdin("")
        .assert()
        .success();
    pcode(d.path(), json!([resp("tres", json!([]))]))
        .args(["chat", "--sesion", "1", "sigue"])
        .write_stdin("")
        .assert()
        .success()
        .stdout(predicate::str::contains("Retomando la sesión 1"))
        .stdout(predicate::str::contains("tres"));
    let out = pcode(d.path(), json!([]))
        .args(["sesiones", "--formato", "json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let valor: serde_json::Value = serde_json::from_slice(&out).expect("JSON válido");
    assert_eq!(
        valor.as_array().expect("lista").len(),
        2,
        "no se crea una tercera"
    );
}

#[test]
fn retomar_sesion_inexistente_falla() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([resp("uno", json!([]))]))
        .args(["chat", "primero"])
        .write_stdin("")
        .assert()
        .success();
    pcode(d.path(), json!([]))
        .args(["chat", "--sesion", "9", "hola"])
        .write_stdin("")
        .assert()
        .failure()
        .stderr(predicate::str::contains("no existe la sesión 9"));
}

#[test]
fn retomar_es_incompatible_con_continuar() {
    let d = tempfile::tempdir().unwrap();
    pcode(d.path(), json!([resp("uno", json!([]))]))
        .args(["chat", "primero"])
        .write_stdin("")
        .assert()
        .success();
    pcode(d.path(), json!([]))
        .args(["chat", "--sesion", "1", "--continuar", "x"])
        .write_stdin("")
        .assert()
        .failure();
}
