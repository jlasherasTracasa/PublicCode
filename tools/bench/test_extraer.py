"""Tests de `tools/bench/extraer.py`."""
import io
import json
import os
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

from tools.bench.conjunto import validar_linea
from tools.bench.extraer import acepta_de, crates_de, candidata, main

_TAREA = """<!-- acepta: true -->
# T1 — prueba
"""
_INFOME = """# Informe T1
"""


def _env():
    return {
        **os.environ,
        "GIT_AUTHOR_NAME": "test",
        "GIT_AUTHOR_EMAIL": "test@example.com",
        "GIT_COMMITTER_NAME": "test",
        "GIT_COMMITTER_EMAIL": "test@example.com",
    }


def _escribir(repo, ruta, contenido):
    ruta_abs = os.path.join(repo, ruta)
    os.makedirs(os.path.dirname(ruta_abs), exist_ok=True)
    with open(ruta_abs, "w", encoding="utf-8") as f:
        f.write(contenido)


def _commit(repo, *rutas):
    env = _env()
    subprocess.run(["git", "-C", repo, "add", *rutas], check=True, capture_output=True, env=env)
    subprocess.run(["git", "-C", repo, "commit", "-m", "test"], check=True, capture_output=True, env=env)


def repo_2commits(tmp):
    """Repo temporal con dos commits: el primero con `tareas/T1.md`; el segundo añade
    `informes/T1.md` y `crates/x/src/lib.rs`. Devuelve (sha del primero, sha del segundo)."""
    env = _env()
    subprocess.run(["git", "init", tmp], check=True, capture_output=True, env=env)
    _escribir(tmp, "tareas/T1.md", _TAREA)
    _commit(tmp, "tareas/T1.md")
    _escribir(tmp, "informes/T1.md", _INFOME)
    _escribir(tmp, "crates/x/src/lib.rs", "fn main() {}\n")
    _commit(tmp, "informes/T1.md", "crates/x/src/lib.rs")

    def sha(ref):
        r = subprocess.run(
            ["git", "-C", tmp, "rev-parse", ref], check=True, capture_output=True, text=True, env=env,
        )
        return r.stdout.strip()

    return sha("HEAD~1"), sha("HEAD")


class TestExtraer(unittest.TestCase):
    def test_acepta_de_la_cabecera(self):
        self.assertEqual(acepta_de("<!-- acepta: cargo test -p x -->\n# T1\n"), "cargo test -p x")
        self.assertIsNone(acepta_de("# T1\n\nSin cabecera\n"))

    def test_crates_distintos_y_ordenados(self):
        rutas = [
            "crates/pcode-flow/src/a.rs",
            "crates/pcode-cli/src/b.rs",
            "docs/x.md",
            "crates/pcode-flow/Cargo.toml",
        ]
        self.assertEqual(crates_de(rutas), ["pcode-cli", "pcode-flow"])

    def test_candidata_con_base_y_aceptada(self):
        with tempfile.TemporaryDirectory() as tmp:
            sha1, sha2 = repo_2commits(tmp)
            cand = candidata(tmp, "T1")
            self.assertEqual(
                cand,
                {
                    "id": "T1",
                    "acepta": "true",
                    "tarea": "tareas/T1.md",
                    "base": sha1,
                    "aceptada_en": sha2,
                    "crates": ["x"],
                },
            )

    def test_sin_informe_no_hay_candidata(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo_2commits(tmp)
            self.assertIsNone(candidata(tmp, "T2"))

    def test_main_imprime_jsonl(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo_2commits(tmp)
            # Un informe sin tarea en git: se omite.
            _escribir(tmp, "informes/T2.md", "# T2\n")
            _commit(tmp, "informes/T2.md")
            out, err = io.StringIO(), io.StringIO()
            with redirect_stdout(out), redirect_stderr(err):
                codigo = main(["--repo", tmp])
            self.assertEqual(codigo, 0)
            lineas = [l for l in out.getvalue().splitlines() if l.strip()]
            self.assertEqual(len(lineas), 1)
            obj = json.loads(lineas[0])
            self.assertEqual(validar_linea(obj), [])
            self.assertEqual(err.getvalue().strip(), "omitida: T2")


if __name__ == "__main__":
    unittest.main()
