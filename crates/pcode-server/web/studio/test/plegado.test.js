// Tests del plegado por sangría de Studio (plegado.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { foldRanges, project, toRealOffset, toShownOffset, rangeAt } from "../plegado.js";

const T = "fn a() {\n    if x {\n        y();\n    }\n}\n\nfn b() {}\n";

test("rangos_por_sangria", () => {
  assert.deepEqual(foldRanges(T), [{ start: 0, end: 3 }, { start: 1, end: 2 }]);
});

test("rangos_de_python", () => {
  assert.deepEqual(foldRanges("def f():\n    a\n\n    b\nc\n"), [{ start: 0, end: 3 }]);
});

test("tabuladores_cuentan_como_sangria", () => {
  assert.deepEqual(foldRanges("a\n\tb\nc"), [{ start: 0, end: 1 }]);
});

test("sin_bloques_no_hay_rangos", () => {
  assert.deepEqual(foldRanges("a\nb\nc"), []);
  assert.deepEqual(foldRanges(""), []);
});

test("proyectar_oculta_lineas_y_numeracion_sigue", () => {
  const r = foldRanges(T);
  assert.deepEqual(project(T, r, [1]), {
    shown: "fn a() {\n    if x {\n    }\n}\n\nfn b() {}\n",
    lines: [0, 1, 3, 4, 5, 6, 7],
  });
});

test("plegados_anidados_no_quitan_dos_veces", () => {
  const r = foldRanges(T);
  assert.deepEqual(project(T, r, [0, 1]), {
    shown: "fn a() {\n}\n\nfn b() {}\n",
    lines: [0, 4, 5, 6, 7],
  });
});

test("sin_plegados_es_identidad", () => {
  const r = foldRanges(T);
  const p = project(T, r, []);
  assert.equal(p.shown, T);
  assert.deepEqual(p.lines, [0, 1, 2, 3, 4, 5, 6, 7]);
});

test("offsets_ida_y_vuelta", () => {
  const lines = [0, 1, 3, 4, 5, 6, 7];
  assert.equal(toRealOffset(T, lines, 20), 33);
  assert.equal(toShownOffset(T, lines, 33), 20);
  assert.equal(toShownOffset(T, lines, 25), 19);
});

test("rango_mas_interno", () => {
  const r = foldRanges(T);
  assert.deepEqual(rangeAt(r, 2), { start: 1, end: 2 });
  assert.equal(rangeAt(r, 6), null);
});
