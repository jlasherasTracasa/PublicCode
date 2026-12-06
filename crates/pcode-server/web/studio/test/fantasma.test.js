import { test } from "node:test";
import assert from "node:assert/strict";
import { shouldSuggest, accept, advance, display } from "../fantasma.js";

test("sugiere_solo_al_final_de_la_linea", () => {
  assert.equal(shouldSuggest("let total = ", 12), true);
  assert.equal(shouldSuggest("let total = 1;\nx", 5), false);
  assert.equal(shouldSuggest("  \n", 2), false);
});

test("aceptar_inserta_y_mueve_el_cursor", () => {
  assert.deepEqual(accept("let t = ", 8, "a + b;"), { text: "let t = a + b;", cursor: 14 });
});

test("aceptar_en_mitad_del_texto", () => {
  const r = accept("uno\ndos", 3, " x");
  assert.equal(r.text, "uno x\ndos");
  assert.equal(r.cursor, 5);
});

test("avanza_si_se_teclea_lo_sugerido", () => {
  assert.equal(advance("a + b;", "a "), "+ b;");
  assert.equal(advance("a + b;", "x"), "");
});

test("muestra_la_primera_linea_y_cuenta_el_resto", () => {
  assert.deepEqual(display("a + b;\nreturn t;\n}"), { inline: "a + b;", more: 2 });
});
