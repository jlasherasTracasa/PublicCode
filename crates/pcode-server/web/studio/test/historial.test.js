// Tests del texto del blame y de las fechas relativas de Studio (historial.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { ago, blameLine, annotation } from "../historial.js";

test("hace_en_minutos_horas_y_dias", () => {
  assert.equal(ago(1000, 1000 + 90), "hace 1 min");
  assert.equal(ago(1000, 1000 + 7200), "hace 2 h");
  assert.equal(ago(1000, 1000 + 3 * 86400), "hace 3 días");
});

test("hace_en_singular", () => {
  assert.equal(ago(1000, 1000 + 86400), "hace 1 día");
  assert.equal(ago(1000, 1000 + 30 * 86400), "hace 1 mes");
  assert.equal(ago(1000, 1000 + 365 * 86400), "hace 1 año");
});

test("anotacion_con_autor_y_resumen", () => {
  const b = { line: 1, sha: "a1b2c3d4", author: "Ana", time: 1000, summary: "arregla x" };
  assert.equal(annotation(b, 1000 + 7200), "Ana, hace 2 h · arregla x");
});

test("anotacion_corta_resumenes_largos", () => {
  const resumen = "a".repeat(80);
  const b = { line: 1, sha: "a1b2c3d4", author: "Ana", time: 0, summary: resumen };
  assert.equal(annotation(b, 5), `Ana, ahora · ${"a".repeat(60)}…`);
});

test("anotacion_sin_confirmar", () => {
  const b = { line: 2, sha: "00000000", author: "", time: 0, summary: "" };
  assert.equal(annotation(b, 5), "Sin confirmar todavía");
  assert.equal(annotation(null, 5), "");
});

test("linea_blame_busca_por_numero", () => {
  const blame = [
    { line: 1, sha: "a1b2c3d4", author: "Ana", time: 1000, summary: "uno" },
    { line: 2, sha: "e5f6a7b8", author: "Luis", time: 2000, summary: "dos" },
  ];
  assert.equal(blameLine(blame, 2), blame[1]);
  assert.equal(blameLine(blame, 9), null);
});
