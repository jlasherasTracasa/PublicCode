#!/usr/bin/env python3
"""Tests de tools/tareas/generar.py: `validar` y `tabla` con listas de tareas en memoria.

No usa red y no escribe en el repo. El módulo se importa con importlib desde su ruta.
"""
import importlib.util
import os
import unittest

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def cargar_generar():
    spec = importlib.util.spec_from_file_location(
        "generar", os.path.join(RAIZ, "tools", "tareas", "generar.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


generar = cargar_generar()


def tarea(**kw):
    t = {
        "id": "F0.01",
        "nombre": "workspace",
        "titulo": "tarea de prueba",
        "fase": "F0",
        "ejecutor": "haiku",
        "depende": [],
        "toca": ["x"],
        "acepta": "true",
        "objetivo": "o",
        "tests": ["t"],
    }
    t.update(kw)
    return t


class TestValidar(unittest.TestCase):
    def test_cancelada_sin_motivo_es_error(self):
        errores = generar.validar([tarea(estado="cancelada")])
        self.assertIn("F0.01: una tarea cancelada necesita motivo", errores)

    def test_estado_desconocido_es_error(self):
        errores = generar.validar([tarea(estado="cancelado")])
        self.assertIn("F0.01: estado desconocido cancelado", errores)

    def test_cancelada_con_motivo_es_valida(self):
        errores = generar.validar([tarea(estado="cancelada", motivo="no se va a hacer")])
        self.assertEqual(errores, [])

    def test_regex_admite_fase_de_dos_cifras(self):
        t = tarea(id="F10.01", nombre="tareas", titulo="tarea de fase F10")
        errores = generar.validar([t])
        self.assertEqual(errores, [])


class TestTabla(unittest.TestCase):
    def test_tabla_marca_cancelada(self):
        # F9.99 no tiene informe en informes/: la cancelada sale "cancelada" igual
        # que sin informe y la otra sale "pendiente".
        t1 = tarea(id="F9.99", nombre="noexistente", titulo="cancelada",
                   estado="cancelada", motivo="motivo")
        t2 = tarea(id="F9.98", nombre="otra", titulo="pendiente")
        ids = {t1["id"]: t1, t2["id"]: t2}
        tabla = generar.tabla([t1, t2], ids)
        fila1 = [l for l in tabla.splitlines() if "F9.99-noexistente" in l][0]
        fila2 = [l for l in tabla.splitlines() if "F9.98-otra" in l][0]
        self.assertTrue(fila1.endswith("| cancelada |"))
        self.assertTrue(fila2.endswith("| pendiente |"))


if __name__ == "__main__":
    unittest.main()
