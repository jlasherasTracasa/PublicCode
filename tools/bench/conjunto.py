#!/usr/bin/env python3
"""Valida un conjunto de tareas de PublicBench (un archivo JSONL de tareas).

Uso:
    conjunto.py [--n N] [--git] [--repo R] ARCHIVO

Una línea del conjunto es un objeto JSON por tarea con los campos obligatorios
`id`, `acepta`, `tarea`, `base` y `aceptada_en` (se admiten campos de más).
Imprime los problemas a stderr y sale con 1 si hay alguno, 0 en caso contrario.
"""
import argparse
import json
import re
import subprocess
import sys

CAMPOS = ("id", "acepta", "tarea", "base", "aceptada_en")

_COMMIT = re.compile(r"^[0-9a-fA-F]{7,40}$")


def validar_linea(obj: dict) -> list[str]:
    """Problemas de un objeto ya parseado: campos faltantes, tarea no .md, bases que no
    son commits y `base` igual que `aceptada_en`."""
    problemas = []
    for campo in CAMPOS:
        valor = obj.get(campo)
        if not isinstance(valor, str) or not valor.strip():
            problemas.append(f"falta {campo}")
    tarea = obj.get("tarea")
    if isinstance(tarea, str) and tarea.strip() and not tarea.endswith(".md"):
        problemas.append("tarea debe ser un .md")
    base = obj.get("base")
    aceptada_en = obj.get("aceptada_en")
    if isinstance(base, str) and base.strip() and not _COMMIT.match(base):
        problemas.append("base no es un commit")
    if isinstance(aceptada_en, str) and aceptada_en.strip() and not _COMMIT.match(aceptada_en):
        problemas.append("aceptada_en no es un commit")
    if (isinstance(base, str) and isinstance(aceptada_en, str)
            and base and base == aceptada_en):
        problemas.append("base y aceptada_en son iguales")
    return problemas


def validar(texto: str, n: int | None = None) -> list[str]:
    """Problemas de un conjunto (texto JSONL). Cada problema va precedido de `línea <k>: `
    (k empieza en 1) y, si se da `n` y el número de líneas es otro, añade
    `se esperaban <n> tareas y hay <m>`."""
    problemas = []
    vistos = set()
    k = 0
    for linea in texto.splitlines():
        if not linea.strip():
            continue
        k += 1
        try:
            obj = json.loads(linea)
        except json.JSONDecodeError:
            problemas.append(f"línea {k}: no es JSON")
            continue
        if not isinstance(obj, dict):
            problemas.append(f"línea {k}: no es JSON")
            continue
        for problema in validar_linea(obj):
            problemas.append(f"línea {k}: {problema}")
        id_ = obj.get("id")
        if isinstance(id_, str) and id_.strip():
            if id_ in vistos:
                problemas.append(f"línea {k}: id repetido {id_}")
            else:
                vistos.add(id_)
    if n is not None and k != n:
        problemas.append(f"se esperaban {n} tareas y hay {k}")
    return problemas


def validar_git(texto: str, repo: str) -> list[str]:
    """Por cada línea válida comprueba con `git -C repo cat-file -e <sha>^{commit}`
    que `base` y `aceptada_en` existen: `línea <k>: no existe el commit <sha>`."""
    problemas = []
    k = 0
    for linea in texto.splitlines():
        if not linea.strip():
            continue
        k += 1
        try:
            obj = json.loads(linea)
        except json.JSONDecodeError:
            continue
        if not isinstance(obj, dict) or validar_linea(obj):
            continue
        for campo in ("base", "aceptada_en"):
            sha = obj[campo]
            resultado = subprocess.run(
                ["git", "-C", repo, "cat-file", "-e", f"{sha}^{{commit}}"],
                capture_output=True,
            )
            if resultado.returncode != 0:
                problemas.append(f"línea {k}: no existe el commit {sha}")
    return problemas


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--n", type=int, default=None, help="número esperado de tareas")
    ap.add_argument("--git", action="store_true", help="comprobar que base y aceptada_en existen en el repo")
    ap.add_argument("--repo", default=None, help="repo para --git")
    ap.add_argument("archivo", help="archivo JSONL del conjunto")
    a = ap.parse_args(argv)
    with open(a.archivo, encoding="utf-8") as f:
        texto = f.read()
    problemas = validar(texto, n=a.n)
    if a.git:
        if not a.repo:
            ap.error("--git requiere --repo")
        problemas.extend(validar_git(texto, a.repo))
    for problema in problemas:
        print(problema, file=sys.stderr)
    return 1 if problemas else 0


if __name__ == "__main__":
    sys.exit(main())
