"""Tests de `tools/bench/conjunto.py`."""
import json
import os
import subprocess
import tempfile
import unittest

from tools.bench.conjunto import main, validar, validar_git, validar_linea

OK = {
    "id": "F1.09-tool-leer",
    "acepta": "cargo test -p pcode-tools read",
    "tarea": "tareas/F1.09-tool-leer.md",
    "base": "a1b2c3d",
    "aceptada_en": "e4f5a6b",
}


class TestConjunto(unittest.TestCase):
    def test_linea_valida(self):
        self.assertEqual(validar_linea(OK), [])

    def test_falta_campo(self):
        obj = dict(OK)
        del obj["acepta"]
        self.assertEqual(validar_linea(obj), ["falta acepta"])

    def test_commit_no_hexadecimal(self):
        self.assertEqual(validar_linea({**OK, "base": "zzz"}), ["base no es un commit"])

    def test_id_repetido_y_numero(self):
        texto = json.dumps(OK) + "\n" + json.dumps(OK) + "\n"
        self.assertEqual(
            validar(texto, n=20),
            ["línea 2: id repetido F1.09-tool-leer", "se esperaban 20 tareas y hay 2"],
        )

    def test_linea_que_no_es_json(self):
        self.assertEqual(validar("{\n"), ["línea 1: no es JSON"])

    def test_git_commit_inexistente(self):
        with tempfile.TemporaryDirectory() as tmp:
            env = {
                **os.environ,
                "GIT_AUTHOR_NAME": "test",
                "GIT_AUTHOR_EMAIL": "test@example.com",
                "GIT_COMMITTER_NAME": "test",
                "GIT_COMMITTER_EMAIL": "test@example.com",
            }
            subprocess.run(["git", "init", tmp], check=True, capture_output=True, env=env)
            subprocess.run(
                ["git", "-C", tmp, "commit", "--allow-empty", "-m", "commit de prueba"],
                check=True, capture_output=True, env=env,
            )
            sha = subprocess.run(
                ["git", "-C", tmp, "rev-parse", "HEAD"],
                check=True, capture_output=True, text=True, env=env,
            ).stdout.strip()
            obj = {**OK, "base": sha, "aceptada_en": "0000000"}
            problemas = validar_git(json.dumps(obj) + "\n", tmp)
            self.assertEqual(problemas, ["línea 1: no existe el commit 0000000"])

    def test_main_codigos(self):
        with tempfile.TemporaryDirectory() as tmp:
            valido = os.path.join(tmp, "ok.jsonl")
            invalido = os.path.join(tmp, "no.jsonl")
            with open(valido, "w", encoding="utf-8") as f:
                f.write(json.dumps(OK) + "\n")
            self.assertEqual(main([valido]), 0)
            with open(invalido, "w", encoding="utf-8") as f:
                f.write("{\n")
            self.assertEqual(main([invalido]), 1)


if __name__ == "__main__":
    unittest.main()
