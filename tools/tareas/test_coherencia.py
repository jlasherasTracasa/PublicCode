#!/usr/bin/env python3
"""Tests de coherencia entre el plan, AGENTS.md y el repositorio.

Uso: python3 -m unittest tools/tareas/test_coherencia.py -v

Comprueba que los crates que AGENTS.md dice que existen existen, y que los
archivos que las tareas con informe dicen tocar existen (o figuran movidos en
movidos.toml). No usa red.
"""

import glob
import os
import re
import tomllib
import unittest

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
AGENTS = os.path.join(RAIZ, "AGENTS.md")
MOVIDOS = os.path.join(RAIZ, "tools", "tareas", "movidos.toml")
INFORMES = os.path.join(RAIZ, "informes")


def leer_tareas():
    """Devuelve la lista de [[tarea]] de todos los tareas/plan/F*.toml."""
    tareas = []
    for ruta in sorted(glob.glob(os.path.join(RAIZ, "tareas", "plan", "F*.toml"))):
        with open(ruta, "rb") as f:
            tareas.extend(tomllib.load(f).get("tarea", []))
    return tareas


def esta_hecha(ruta_informe):
    """`True` si el informe existe y no dice `Estado: bloqueada`."""
    if not os.path.isfile(ruta_informe):
        return False
    with open(ruta_informe, encoding="utf-8") as f:
        return not any(l.strip() == "Estado: bloqueada" for l in f.readlines()[:3])


def leer_movidos():
    """Devuelve la lista de [[movido]] de movidos.toml."""
    with open(MOVIDOS, "rb") as f:
        return tomllib.load(f).get("movido", [])


def crates_del_mapa():
    """Extrae los pcode-* de la sección 5 de AGENTS.md, sin la línea de previstos."""
    with open(AGENTS, encoding="utf-8") as f:
        texto = f.read()
    inicio = texto.index("## 5.")
    fin = texto.index("## 6.", inicio)
    seccion = texto[inicio:fin]
    lineas = [l for l in seccion.splitlines() if "previstos" not in l]
    nombres = set()
    for linea in lineas:
        nombres.update(re.findall(r"pcode-[a-z]+", linea))
    return sorted(nombres)


class TestCoherencia(unittest.TestCase):
    def test_crates_de_agents_existen(self):
        faltan = [
            n for n in crates_del_mapa()
            if not os.path.isfile(os.path.join(RAIZ, "crates", n, "Cargo.toml"))
        ]
        self.assertEqual(faltan, [], "crates del mapa de AGENTS.md sin Cargo.toml: %s" % faltan)

    def test_archivos_de_tareas_hechas_existen(self):
        antes = {m["antes"] for m in leer_movidos()}
        fallos = []
        for tarea in leer_tareas():
            id_ = tarea["id"]
            ruta_informe = os.path.join(INFORMES, "%s-%s.md" % (id_, tarea["nombre"]))
            if not esta_hecha(ruta_informe):
                continue
            rutas = list(tarea.get("toca", [])) + list(tarea.get("toca_extra", []))
            for ruta in rutas:
                ruta = ruta.rstrip("/")
                if os.path.exists(os.path.join(RAIZ, ruta)) or ruta in antes:
                    continue
                fallos.append("%s: %s" % (id_, ruta))
        self.assertEqual(fallos, [], "archivos de tareas hechas que no existen:\n" + "\n".join(fallos))

    def test_movidos_apuntan_a_algo(self):
        fallos = []
        for m in leer_movidos():
            ahora = m.get("ahora", "")
            motivo = m.get("motivo", "").strip()
            if ahora != "eliminado" and not os.path.exists(os.path.join(RAIZ, ahora)):
                fallos.append("%s -> %s: ruta inexistente" % (m.get("antes"), ahora))
            if not motivo:
                fallos.append("%s: motivo vacío" % m.get("antes"))
        self.assertEqual(fallos, [], "\n".join(fallos))


if __name__ == "__main__":
    unittest.main()
