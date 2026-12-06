// Tests de los ajustes del editor de Studio (ajustes_editor.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULTS, normalize, merge, indentUnit, dedentPattern, onSave } from "../ajustes_editor.js";

test("valores_por_defecto", () => {
  assert.deepEqual(normalize(null), DEFAULTS);
  assert.deepEqual(normalize("x"), DEFAULTS);
  assert.deepEqual(normalize({}), DEFAULTS);
});

test("recorta_y_descarta_tipos_malos", () => {
  assert.deepEqual(normalize({ fontSize: 40, tabSize: "2", x: 1 }), {
    fontSize: 16,
    tabSize: 4,
    insertSpaces: true,
    trimTrailingWhitespace: false,
    insertFinalNewline: false,
  });
});

test("redondea_letra_y_sangria", () => {
  const s = normalize({ fontSize: 12.3, tabSize: 2.9 });
  assert.equal(s.fontSize, 12.5);
  assert.equal(s.tabSize, 2);
});

test("mezcla_ignora_indefinidos", () => {
  const s = merge(DEFAULTS, { tabSize: 2, insertSpaces: undefined });
  assert.equal(s.tabSize, 2);
  assert.equal(s.insertSpaces, true);
});

test("unidad_de_sangria", () => {
  assert.equal(indentUnit({ ...DEFAULTS, tabSize: 2 }), "  ");
  assert.equal(indentUnit({ ...DEFAULTS, insertSpaces: false }), "\t");
});

test("quitar_sangria_respeta_el_ancho", () => {
  assert.equal("      x\n\ty".replace(dedentPattern({ ...DEFAULTS, tabSize: 2 }), ""), "    x\ny");
});

test("limpieza_al_guardar", () => {
  assert.equal(
    onSave("a  \nb\t", { ...DEFAULTS, trimTrailingWhitespace: true, insertFinalNewline: true }),
    "a\nb\n",
  );
  assert.equal(onSave("", { ...DEFAULTS, insertFinalNewline: true }), "");
  assert.equal(onSave("a  \nb\t", DEFAULTS), "a  \nb\t");
});
