// Tests de las acciones de línea de Studio (lineas.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { moveLines, duplicateLines, commentPrefix, toggleComment } from "../lineas.js";

test("mover_una_linea_arriba_y_abajo", () => {
  assert.deepEqual(moveLines("a\nb\nc", 2, 3, -1), { text: "b\na\nc", a: 0, b: 1 });
  assert.deepEqual(moveLines("a\nb\nc", 0, 0, 1), { text: "b\na\nc", a: 2, b: 2 });
});

test("mover_en_el_borde_es_null", () => {
  assert.equal(moveLines("a\nb\nc", 0, 0, -1), null);
  assert.equal(moveLines("a\nb\nc", 5, 5, 1), null);
});

test("mover_un_bloque_de_dos_lineas", () => {
  assert.deepEqual(moveLines("a\nb\nc\nd", 0, 4, 1), { text: "c\na\nb\nd", a: 2, b: 6 });
});

test("duplicar_con_cursor_y_con_seleccion", () => {
  assert.deepEqual(duplicateLines("a\nb", 0, 0), { text: "a\na\nb", a: 2, b: 2 });
  assert.deepEqual(duplicateLines("a\nb", 2, 3), { text: "a\nb\nb", a: 4, b: 5 });
});

test("comentar_respeta_sangria_y_lineas_en_blanco", () => {
  assert.deepEqual(toggleComment("  x\n\n    y", 0, 10, "//"), { text: "  // x\n\n  //   y", a: 0, b: 16 });
});

test("descomentar_deshace_el_comentario", () => {
  assert.deepEqual(toggleComment("  // x\n\n  //   y", 0, 16, "//"), { text: "  x\n\n    y", a: 0, b: 10 });
});

test("mezcla_comenta_todo", () => {
  assert.deepEqual(toggleComment("# a\nb", 0, 5, "#"), { text: "# # a\n# b", a: 0, b: 9 });
});

test("solo_lineas_en_blanco_es_null", () => {
  assert.equal(toggleComment("\n\n", 0, 2, "//"), null);
});

test("prefijo_por_lenguaje", () => {
  for (const lang of ["rust", "js", "go", "java", "c"]) assert.equal(commentPrefix(lang), "//");
  for (const lang of ["py", "sh", "toml"]) assert.equal(commentPrefix(lang), "#");
  assert.equal(commentPrefix("sql"), "--");
  assert.equal(commentPrefix("json"), null);
  assert.equal(commentPrefix("md"), null);
});
