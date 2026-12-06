// Tests del tablero del centro de control de Studio (tablero.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { COLUMNS, columnOf, board, upsertTask, agentTree, moveFocus } from "../tablero.js";

const tareas = [
  { id: "F1.02", state: "accepted", attempts: 1 },
  { id: "F1.01", state: "running", attempts: 2 },
];

test("tablero_coloca_por_estado", () => {
  const b = board(tareas);
  assert.deepEqual(Object.keys(b), ["pending", "running", "accepted", "integrated", "blocked"]);
  assert.deepEqual(b.running, [{ id: "F1.01", state: "running", attempts: 2 }]);
  assert.deepEqual(b.accepted, [{ id: "F1.02", state: "accepted", attempts: 1 }]);
  assert.deepEqual(b.pending, []);
  assert.deepEqual(b.integrated, []);
  assert.deepEqual(b.blocked, []);
  assert.equal(COLUMNS.length, 5);
});

test("columna_por_estado", () => {
  assert.equal(columnOf("Running(2)"), "running");
  assert.equal(columnOf("Blocked: sin red"), "blocked");
  assert.equal(columnOf("lo que sea"), "pending");
  assert.equal(columnOf("Integrated"), "integrated");
  assert.equal(columnOf("Aceptada"), "accepted");
  assert.equal(columnOf("pendiente"), "pending");
  assert.equal(columnOf(""), "pending");
});

test("task_updated_mueve_tarjeta", () => {
  const nuevas = upsertTask(tareas, { id: "F1.01", state: "accepted", attempts: 3 });
  const b = board(nuevas);
  assert.equal(b.running.length, 0);
  assert.deepEqual(b.accepted.map((t) => t.id), ["F1.01", "F1.02"]);
  assert.equal(nuevas.length, 2);
});

test("upsert_no_muta", () => {
  const copia = JSON.stringify(tareas);
  const nuevas = upsertTask(tareas, { id: "F9.09", state: "pending", attempts: 0 });
  assert.equal(tareas.length, 2);
  assert.equal(JSON.stringify(tareas), copia);
  assert.equal(nuevas.length, 3);
  assert.equal(nuevas[2].id, "F9.09");
});

test("arbol_anida", () => {
  const sesiones = [
    { id: 3, title: "t3", backend: "claude", state: "running", parent: 1 },
    { id: 1, title: "t1", backend: "claude", state: "running", parent: null },
    { id: 2, title: "t2", backend: "claude", state: "running", parent: 9 },
  ];
  const arbol = agentTree(sesiones);
  assert.equal(arbol.length, 2);
  assert.equal(arbol[0].session.id, 1);
  assert.equal(arbol[1].session.id, 2);
  assert.equal(arbol[0].children.length, 1);
  assert.equal(arbol[0].children[0].session.id, 3);
  assert.deepEqual(arbol[0].children[0].children, []);
  assert.deepEqual(arbol[1].children, []);
});

test("teclado_entre_columnas", () => {
  const b = board([
    { id: "F1.01", state: "pending", attempts: 0 },
    { id: "F1.02", state: "pending", attempts: 0 },
    { id: "F1.03", state: "pending", attempts: 0 },
    { id: "F2.01", state: "running", attempts: 1 },
  ]);
  // Columna 0 con tres tarjetas, columna 1 con una. Bajar en la 0 llega a la fila 2 y no pasa de ahí.
  assert.deepEqual(moveFocus(b, 0, 0, "ArrowDown"), { col: 0, row: 1 });
  assert.deepEqual(moveFocus(b, 0, 2, "ArrowDown"), { col: 0, row: 2 });
  // Pasar a la columna 1 ajusta la fila a su última tarjeta.
  assert.deepEqual(moveFocus(b, 0, 2, "ArrowRight"), { col: 1, row: 0 });
  // Volver a la columna 0 conserva la fila si cabe.
  assert.deepEqual(moveFocus(b, 1, 0, "ArrowLeft"), { col: 0, row: 0 });
  // No se sale de los límites de columnas.
  assert.deepEqual(moveFocus(b, 0, 0, "ArrowLeft"), { col: 0, row: 0 });
  assert.deepEqual(moveFocus(b, 4, 0, "ArrowRight"), { col: 4, row: 0 });
  // Home y End van a la primera y última tarjeta.
  assert.deepEqual(moveFocus(b, 0, 1, "End"), { col: 0, row: 2 });
  assert.deepEqual(moveFocus(b, 0, 2, "Home"), { col: 0, row: 0 });
  // Otra tecla no mueve el foco.
  assert.deepEqual(moveFocus(b, 0, 1, "Enter"), { col: 0, row: 1 });
});
