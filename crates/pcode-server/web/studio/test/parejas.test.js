// Tests de las parejas de paréntesis y comillas de Studio (parejas.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { matchBracket, onKey, onBackspace } from "../parejas.js";

test("pareja_desde_la_apertura_y_el_cierre", () => {
  assert.deepEqual(matchBracket("a(b[c]d)e", 1), { open: 1, close: 7 });
  assert.deepEqual(matchBracket("a(b[c]d)e", 8), { open: 1, close: 7 });
});

test("pareja_anidada_de_otro_tipo", () => {
  assert.deepEqual(matchBracket("a(b[c]d)e", 3), { open: 3, close: 5 });
});

test("sin_pareja_es_null", () => {
  assert.equal(matchBracket("(()", 0), null);
  assert.equal(matchBracket("abc", 1), null);
});

test("limite_de_busqueda", () => {
  const text = "(" + "a".repeat(30000) + ")";
  assert.equal(matchBracket(text, 0), null);
  assert.deepEqual(matchBracket(text, 0, 40000), { open: 0, close: 30001 });
});

test("autocierre_al_final", () => {
  assert.deepEqual(onKey("foo", 3, 3, "("), { text: "foo()", a: 4, b: 4 });
});

test("salta_el_cierre_existente", () => {
  assert.deepEqual(onKey("foo()", 4, 4, ")"), { text: "foo()", a: 5, b: 5 });
});

test("envuelve_la_seleccion", () => {
  assert.deepEqual(onKey("a b", 0, 1, "["), { text: "[a] b", a: 1, b: 2 });
});

test("no_cierra_delante_de_una_palabra", () => {
  assert.equal(onKey("xfoo", 1, 1, "("), null);
});

test("comillas_tras_letra_no_se_cierran", () => {
  assert.equal(onKey("don", 3, 3, "'"), null);
  assert.deepEqual(onKey("x ", 2, 2, "'"), { text: "x ''", a: 3, b: 3 });
});

test("retroceso_borra_la_pareja_vacia", () => {
  assert.deepEqual(onBackspace("foo()", 4, 4), { text: "foo", a: 3, b: 3 });
  assert.equal(onBackspace("foo()", 5, 5), null);
});
