#!/usr/bin/env python3
"""Extrae las tareas candidatas de PublicBench del historial de git.

Uso:
    extraer.py [--repo R]

Una tarea hecha tiene `informes/<id>.md`: el commit que añadió ese informe es
`aceptada_en` y su padre es `base`. Recorre `informes/*.md` de R en orden
alfabético, imprime una línea JSON por candidata (`id`, `acepta`, `tarea`,
`base`, `aceptada_en`, `crates`) y, en stderr, `omitida: <id>` por cada
informe sin candidata. Sale con 0.
"""
import argparse
import glob
import json
import os
import re
import subprocess
import sys

_ACEPTA = re.compile(r"^<!--\s*acepta:\s*(.*?)\s*-->")


def _git(repo: str, *args: str) -> subprocess.CompletedProcess:
    """Ejecuta `git -C repo <args>` con captura."""
    return subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True)


def acepta_de(md: str) -> str | None:
    """Texto de la cabecera `<!-- acepta: … -->` (primeras 12 líneas) o None."""
    for linea in md.splitlines()[:12]:
        m = _ACEPTA.match(linea)
        if m:
            return m.group(1)
    return None


def crates_de(rutas: list[str]) -> list[str]:
    """Nombres distintos y ordenados de los crates tocados (`crates/<nombre>/…` → `<nombre>`)."""
    nombres = set()
    for ruta in rutas:
        partes = ruta.split("/")
        if len(partes) >= 3 and partes[0] == "crates":
            nombres.add(partes[1])
    return sorted(nombres)


def candidata(repo: str, id_tarea: str) -> dict | None:
    """Candidata de la tarea `<id_tarea>`: el commit que añadió `informes/<id_tarea>.md`
    es `aceptada_en`, su padre es `base`, la tarea es `tareas/<id_tarea>.md` y `crates`
    son los crates tocados entre ambos."""
    r = _git(repo, "log", "--diff-filter=A", "--format=%H", "--", f"informes/{id_tarea}.md")
    shas = [l.strip() for l in r.stdout.splitlines() if l.strip()]
    if not shas:
        return None
    aceptada_en = shas[-1]
    r = _git(repo, "rev-parse", f"{aceptada_en}^")
    if r.returncode != 0:
        return None  # commit raíz: no hay base desde la que repetir la tarea
    base = r.stdout.strip()
    r = _git(repo, "show", f"{aceptada_en}:tareas/{id_tarea}.md")
    if r.returncode != 0:
        return None
    acepta = acepta_de(r.stdout)
    if acepta is None:
        return None
    r = _git(repo, "diff", "--name-only", base, aceptada_en)
    crates = crates_de([l.strip() for l in r.stdout.splitlines() if l.strip()])
    return {
        "id": id_tarea,
        "acepta": acepta,
        "tarea": f"tareas/{id_tarea}.md",
        "base": base,
        "aceptada_en": aceptada_en,
        "crates": crates,
    }


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", default=None, help="repositorio git (por defecto el directorio actual)")
    a = ap.parse_args(argv)
    repo = a.repo if a.repo is not None else os.getcwd()
    for ruta in sorted(glob.glob(os.path.join(repo, "informes", "*.md"))):
        id_tarea = os.path.basename(ruta)[:-3]
        cand = candidata(repo, id_tarea)
        if cand is None:
            print(f"omitida: {id_tarea}", file=sys.stderr)
        else:
            print(json.dumps(cand, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
