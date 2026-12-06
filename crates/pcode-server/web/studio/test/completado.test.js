// Tests del completado de Studio (completado.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { prefix, filter, apply, inComment } from "../completado.js";

test("prefijo_de_la_palabra_actual", () => {
  assert.deepEqual(prefix("let x = do", 10), { text: "do", start: 8 });
});

test("prefijo_vacio_tras_espacio", () => {
  assert.deepEqual(prefix("let x = ", 8), { text: "", start: 8 });
});

test("filtra_al_escribir", () => {
  const items = [{ label: "Doble" }, { label: "doble" }, { label: "otro" }];
  assert.deepEqual(filter(items, "do"), [{ label: "doble" }, { label: "Doble" }]);
  assert.equal(items.length, 3);
});

test("aplica_sustituye_el_prefijo", () => {
  assert.deepEqual(apply("let x = do", 10, { insertText: "doble()" }), {
    text: "let x = doble()",
    cursor: 15,
  });
});

test("aplica_respeta_text_edit", () => {
  assert.deepEqual(
    apply("a\n  foo.ba", 10, { insertText: "bar", replaceStart: 6, replaceEnd: 8 }),
    { text: "a\n  foo.bar", cursor: 11 },
  );
});

test("no_abre_dentro_de_comentarios", () => {
  assert.equal(inComment("let a = 1; // do", "rust"), true);
  assert.equal(inComment("let a = 1; do", "rust"), false);
});
