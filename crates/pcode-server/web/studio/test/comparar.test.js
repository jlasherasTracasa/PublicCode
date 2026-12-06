// Tests de la comparación por líneas y en dos columnas de Studio (comparar.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { diffLines, sideBySide, stats } from "../comparar.js";

const EJEMPLO_A = "uno\ndos\ntres\n";
const EJEMPLO_B = "uno\n2\ntres\ncuatro\n";
const FILAS_EJEMPLO = [
  { kind: "same", left: 1, right: 1, text: "uno" },
  { kind: "del", left: 2, right: null, text: "dos" },
  { kind: "add", left: null, right: 2, text: "2" },
  { kind: "same", left: 3, right: 3, text: "tres" },
  { kind: "add", left: null, right: 4, text: "cuatro" },
];

test("textos_iguales_son_todo_same", () => {
  const filas = diffLines("a\nb\n", "a\nb\n");
  assert.equal(filas.length, 2);
  assert.ok(filas.every((f) => f.kind === "same"));
  assert.deepEqual(stats(filas), { added: 0, removed: 0 });
});

test("cambio_añadido_y_quitado", () => {
  assert.deepEqual(diffLines(EJEMPLO_A, EJEMPLO_B), FILAS_EJEMPLO);
});

test("texto_vacio_contra_texto", () => {
  const filas = diffLines("", "a\nb");
  assert.equal(filas.length, 2);
  assert.ok(filas.every((f) => f.kind === "add"));
  assert.deepEqual(filas.map((f) => f.right), [1, 2]);
});

test("lcs_conserva_lineas_comunes_en_medio", () => {
  const filas = diffLines("a\nb\nc\nd", "x\nb\nc\ny");
  const iguales = filas.filter((f) => f.kind === "same").map((f) => f.text);
  assert.deepEqual(iguales, ["b", "c"]);
});

test("dos_columnas_emparejan_cambios", () => {
  const pares = sideBySide(FILAS_EJEMPLO);
  assert.deepEqual(pares, [
    { left: { n: 1, text: "uno", kind: "same" }, right: { n: 1, text: "uno", kind: "same" } },
    { left: { n: 2, text: "dos", kind: "del" }, right: { n: 2, text: "2", kind: "add" } },
    { left: { n: 3, text: "tres", kind: "same" }, right: { n: 3, text: "tres", kind: "same" } },
    { left: null, right: { n: 4, text: "cuatro", kind: "add" } },
  ]);
});

test("sobrantes_van_con_null", () => {
  const filas = [
    { kind: "del", left: 1, right: null, text: "a" },
    { kind: "del", left: 2, right: null, text: "b" },
    { kind: "del", left: 3, right: null, text: "c" },
    { kind: "add", left: null, right: 1, text: "x" },
  ];
  const pares = sideBySide(filas);
  assert.equal(pares.length, 3);
  assert.notEqual(pares[0].right, null);
  assert.equal(pares[1].right, null);
  assert.equal(pares[2].right, null);
});

test("entrada_enorme_no_calcula_tabla", () => {
  const a = Array.from({ length: 2100 }, (_, k) => `a${k}`).join("\n");
  const b = Array.from({ length: 2100 }, (_, k) => `b${k}`).join("\n");
  const inicio = Date.now();
  const filas = diffLines(a, b);
  assert.ok(Date.now() - inicio < 2000);
  const cuenta = stats(filas);
  assert.deepEqual(cuenta, { added: 2100, removed: 2100 });
});
