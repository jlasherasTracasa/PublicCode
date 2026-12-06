use assert_cmd::Command;
use predicates::prelude::*;

fn pcode() -> Command {
    Command::cargo_bin("pcode").unwrap()
}

#[test]
fn completions_bash_no_vacio() {
    pcode()
        .args(["completions", "bash"])
        .assert()
        .success()
        .stdout(predicate::str::contains("_pcode"))
        .stdout(predicate::str::contains("completions"));
}

#[test]
fn completions_zsh_y_fish() {
    pcode()
        .args(["completions", "zsh"])
        .assert()
        .success()
        .stdout(predicate::str::contains("#compdef pcode"));
    pcode()
        .args(["completions", "fish"])
        .assert()
        .success()
        .stdout(predicate::str::contains("complete -c pcode"));
}

#[test]
fn completions_shell_desconocida_falla() {
    pcode()
        .args(["completions", "tcsh"])
        .assert()
        .failure()
        .code(predicate::ne(0));
}
