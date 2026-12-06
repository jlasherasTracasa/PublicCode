// Tests de los atajos de teclado de Studio (atajos.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { combo, parseCombo, resolve, setBinding, conflicts } from "../atajos.js";

test("combinacion_canonica", () => {
  assert.equal(combo({ key: "p", ctrlKey: true, shiftKey: true }), "Ctrl+Shift+P");
  assert.equal(combo({ key: "s", metaKey: true }), "Ctrl+S");
  assert.equal(combo({ key: "ArrowUp", altKey: true }), "Alt+ArrowUp");
  assert.equal(combo({ key: " ", ctrlKey: true }), "Ctrl+Space");
});

test("solo_modificador_es_null", () => {
  assert.equal(combo({ key: "Shift", shiftKey: true }), null);
  assert.equal(combo({ key: "Control", ctrlKey: true }), null);
  assert.equal(combo({ key: "Alt", altKey: true }), null);
  assert.equal(combo({ key: "Meta", metaKey: true }), null);
});

test("lo_que_escribe_el_usuario_se_normaliza", () => {
  assert.equal(parseCombo(" ctrl + mayús+p "), "Ctrl+Shift+P");
  assert.equal(parseCombo("alt+F6"), "Alt+F6");
});

test("combinacion_invalida_es_null", () => {
  assert.equal(parseCombo("ctrl+"), null);
  assert.equal(parseCombo("a+b"), null);
  assert.equal(parseCombo(""), null);
});

test("resolver_distingue_desactivado_de_ausente", () => {
  assert.equal(resolve({ "Ctrl+I": "" }, "Ctrl+I"), "");
  assert.equal(resolve({}, "Ctrl+I"), undefined);
});

test("asignar_y_quitar_no_modifican_la_entrada", () => {
  const original = { "Ctrl+I": "" };
  assert.deepStrictEqual(setBinding(original, "Ctrl+Alt+S", "Guardar"), { "Ctrl+I": "", "Ctrl+Alt+S": "Guardar" });
  assert.deepStrictEqual(setBinding(original, "Ctrl+I", null), {});
  assert.deepStrictEqual(original, { "Ctrl+I": "" });
});

test("conflictos_con_los_de_fabrica", () => {
  assert.deepStrictEqual(
    conflicts({ "Ctrl+S": "Terminal", "Ctrl+Alt+S": "Guardar" }, { "Ctrl+S": "Guardar" }),
    [{ combo: "Ctrl+S", was: "Guardar", now: "Terminal" }],
  );
  assert.deepStrictEqual(conflicts({ "Ctrl+Alt+S": "Guardar" }, { "Ctrl+S": "Guardar" }), []);
});
