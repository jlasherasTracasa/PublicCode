// Tests del minimapa de Studio (minimapa.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { rows, usedHeight, viewport, lineAt } from "../minimapa.js";

test("filas_con_sangria_y_largo", () => {
  assert.deepEqual(rows("a\n    bb  \n", 10), [
    { indent: 0, length: 1 },
    { indent: 4, length: 6 },
    { indent: 0, length: 0 },
  ]);
});

test("muestreo_de_archivos_largos", () => {
  const ocho = "0\n1\n2\n3\n4\n5\n6\n7";
  const r4 = rows(ocho, 4);
  assert.equal(r4.length, 4);
  const mil = Array.from({ length: 1000 }, (_, i) => `l${i}`).join("\n");
  assert.equal(rows(mil, 100).length, 100);
  // Filas de las líneas 0, 2, 4 y 6 (cada una de un carácter).
  assert.deepEqual(r4.map((f) => f.length), [1, 1, 1, 1]);
});

test("tabulador_cuenta_cuatro", () => {
  assert.deepEqual(rows("\tx", 5), [{ indent: 4, length: 5 }]);
});

test("alto_usado", () => {
  assert.equal(usedHeight(50, 300), 150);
  assert.equal(usedHeight(1000, 300), 300);
});

test("zona_visible_proporcional", () => {
  assert.deepEqual(viewport(0, 420, 100, 21, 300), { top: 0, height: 60 });
  assert.deepEqual(viewport(1050, 420, 100, 21, 300), { top: 150, height: 60 });
  assert.deepEqual(viewport(0, 420, 10, 21, 30), { top: 0, height: 30 });
});

test("clic_a_linea_recortado", () => {
  assert.equal(lineAt(150, 300, 100), 51);
  assert.equal(lineAt(-5, 300, 100), 1);
  assert.equal(lineAt(999, 300, 100), 100);
});
