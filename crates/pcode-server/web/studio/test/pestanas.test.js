// Tests de las pestañas de Studio (pestanas.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { move, togglePin, closeOthers, closeRight } from "../pestanas.js";

const T = () => [{ id: "a", pinned: true }, { id: "b" }, { id: "c" }, { id: "d" }];
const ids = (tabs) => tabs.map((t) => t.id);

test("mover_entre_normales", () => {
  assert.deepEqual(ids(move(T(), 3, 1)), ["a", "d", "b", "c"]);
});

test("las_fijadas_van_delante", () => {
  assert.deepEqual(ids(move(T(), 3, 0)), ["a", "d", "b", "c"]);
  assert.deepEqual(ids(move(T(), 0, 2)), ["a", "b", "c", "d"]);
});

test("indices_fuera_de_rango_no_cambian_nada", () => {
  assert.deepEqual(ids(move(T(), 9, 0)), ["a", "b", "c", "d"]);
  assert.deepEqual(ids(move(T(), 1, 1)), ["a", "b", "c", "d"]);
});

test("fijar_coloca_tras_las_fijadas", () => {
  const r = togglePin(T(), "c");
  assert.deepEqual(ids(r), ["a", "c", "b", "d"]);
  assert.equal(r.find((t) => t.id === "c").pinned, true);
});

test("soltar_coloca_delante_de_las_normales", () => {
  const r = togglePin(T(), "a");
  assert.deepEqual(ids(r), ["a", "b", "c", "d"]);
  assert.equal(r.find((t) => t.id === "a").pinned, false);
});

test("cerrar_las_demas_respeta_las_fijadas", () => {
  assert.deepEqual(closeOthers(T(), "c"), ["b", "d"]);
});

test("cerrar_las_de_la_derecha", () => {
  assert.deepEqual(closeRight(T(), "b"), ["c", "d"]);
  assert.deepEqual(closeRight(T(), "d"), []);
});

test("no_modifica_la_lista_de_entrada", () => {
  const original = T();
  const r = move(original, 3, 1);
  assert.deepEqual(ids(original), ["a", "b", "c", "d"]);
  assert.deepEqual(ids(r), ["a", "d", "b", "c"]);
  assert.notEqual(r, original);
});
