// Tests del movimiento del foco con el teclado de Studio (foco.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { nextZone, treeMove, tabMove } from "../foco.js";

const A = [
  { level: 0, expanded: true },
  { level: 1, expanded: null },
  { level: 1, expanded: false },
  { level: 0, expanded: null },
];

test("f6_recorre_zonas", () => {
  assert.equal(nextZone(["explorador", "editor", "agente"], "editor", 1), "agente");
  assert.equal(nextZone(["explorador", "editor", "agente"], "agente", 1), "explorador");
  assert.equal(nextZone(["explorador", "editor", "agente"], "terminal", -1), "agente");
  assert.equal(nextZone([], "editor", 1), null);
});

test("flechas_arriba_y_abajo_no_se_salen", () => {
  assert.equal(treeMove(A, 0, "ArrowUp").index, 0);
  assert.equal(treeMove(A, 3, "ArrowDown").index, 3);
});

test("derecha_abre_o_entra", () => {
  assert.deepEqual(treeMove(A, 0, "ArrowRight"), { index: 1, action: null });
  assert.deepEqual(treeMove(A, 2, "ArrowRight"), { index: 2, action: "expand" });
  assert.deepEqual(treeMove(A, 1, "ArrowRight"), { index: 1, action: null });
});

test("izquierda_cierra_o_sube_al_padre", () => {
  assert.deepEqual(treeMove(A, 0, "ArrowLeft"), { index: 0, action: "collapse" });
  assert.deepEqual(treeMove(A, 1, "ArrowLeft"), { index: 0, action: null });
  assert.deepEqual(treeMove(A, 3, "ArrowLeft"), { index: 3, action: null });
});

test("inicio_y_fin", () => {
  assert.equal(treeMove(A, 2, "Home").index, 0);
  assert.equal(treeMove(A, 1, "End").index, 3);
});

test("otra_tecla_es_null", () => {
  assert.equal(treeMove(A, 0, "a"), null);
  assert.equal(tabMove(3, 0, "a"), null);
});

test("pestañas_dan_la_vuelta", () => {
  assert.equal(tabMove(3, 2, "ArrowRight"), 0);
  assert.equal(tabMove(3, 0, "ArrowLeft"), 2);
  assert.equal(tabMove(3, 1, "End"), 2);
});
