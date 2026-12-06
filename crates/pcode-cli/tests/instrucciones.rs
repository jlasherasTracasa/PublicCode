use assert_cmd::Command;
use predicates::prelude::*;

/// Lanza `pcode instrucciones sincronizar` en `d`, con la configuración global fuera del equipo real.
fn sincronizar(d: &std::path::Path, extra: &[&str]) -> Command {
    let mut c = Command::cargo_bin("pcode").unwrap();
    c.current_dir(d)
        .env("PCODE_CONFIG", d.join("config-de-prueba.toml"))
        .args(["instrucciones", "sincronizar"])
        .args(extra);
    c
}

/// Directorio temporal con un `AGENTS.md` de prueba.
fn repo_con_agents() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("AGENTS.md"), "# Guía\nregla uno\n").unwrap();
    d
}

#[test]
fn sincronizar_crea_los_archivos() {
    let d = repo_con_agents();
    sincronizar(d.path(), &[])
        .assert()
        .success()
        .stdout(predicate::str::contains("✓ GEMINI.md"));
    for f in ["GEMINI.md", ".github/copilot-instructions.md"] {
        let texto = std::fs::read_to_string(d.path().join(f)).unwrap();
        assert!(
            texto.starts_with(pcode_skills::GENERATED_HEADER),
            "{f} sin cabecera de generado"
        );
    }
    let claude = std::fs::read_to_string(d.path().join("CLAUDE.md")).unwrap();
    assert!(claude.starts_with("@AGENTS.md"));
}

#[test]
fn comprobar_al_dia_sale_con_0() {
    let d = repo_con_agents();
    sincronizar(d.path(), &[]).assert().success();
    sincronizar(d.path(), &["--comprobar"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("Todo al día."));
}

#[test]
fn comprobar_desfasado_sale_con_1() {
    let d = repo_con_agents();
    sincronizar(d.path(), &[]).assert().success();
    std::fs::write(
        d.path().join("AGENTS.md"),
        "# Guía\nregla uno\notra regla\n",
    )
    .unwrap();
    sincronizar(d.path(), &["--comprobar"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("GEMINI.md"));
}

#[test]
fn sin_agents_md_falla() {
    let d = tempfile::tempdir().unwrap();
    sincronizar(d.path(), &[])
        .assert()
        .failure()
        .code(predicate::ne(0));
}
