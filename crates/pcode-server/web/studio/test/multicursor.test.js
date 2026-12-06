// Tests del núcleo del multicursor de Studio (multicursor.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  normalize,
  wordAt,
  nextOccurrence,
  allOccurrences,
  applyEdit,
  caretVertical,
  toggleCaret,
} from "../multicursor.js";

const T = "foo bar foo baz foo";

test("normaliza_ordena_y_quita_solapes", () => {
  assert.deepEqual(
    normalize([{ a: 5, b: 8 }, { a: 0, b: 3 }, { a: 2, b: 6 }, { a: 0, b: 3 }]),
    [{ a: 0, b: 3 }, { a: 5, b: 8 }],
  );
});

test("palabra_bajo_el_cursor", () => {
  assert.deepEqual(wordAt(T, 5), { a: 4, b: 7 });
  assert.deepEqual(wordAt(T, 7), { a: 4, b: 7 });
  assert.deepEqual(wordAt("a  b", 2), { a: 2, b: 2 });
});

test("ctrl_d_añade_siguiente_aparicion", () => {
  assert.deepEqual(nextOccurrence(T, [{ a: 0, b: 3 }]), { a: 8, b: 11 });
  assert.deepEqual(nextOccurrence(T, [{ a: 0, b: 3 }, { a: 8, b: 11 }]), { a: 16, b: 19 });
  assert.deepEqual(nextOccurrence(T, [{ a: 8, b: 11 }, { a: 16, b: 19 }]), { a: 0, b: 3 });
  assert.equal(nextOccurrence(T, [{ a: 0, b: 3 }, { a: 8, b: 11 }, { a: 16, b: 19 }]), null);
  assert.equal(nextOccurrence(T, [{ a: 3, b: 3 }]), null);
});

test("todas_las_apariciones", () => {
  assert.deepEqual(allOccurrences(T, 0, 3), [{ a: 0, b: 3 }, { a: 8, b: 11 }, { a: 16, b: 19 }]);
  assert.deepEqual(allOccurrences(T, 2, 2), []);
});

test("escribir_en_tres_cursores", () => {
  const sels = allOccurrences(T, 0, 3);
  const r = applyEdit(T, sels, { type: "insert", text: "x" });
  assert.equal(r.text, "x bar x baz x");
  assert.deepEqual(r.sels, [{ a: 1, b: 1 }, { a: 7, b: 7 }, { a: 13, b: 13 }]);
});

test("borrar_hacia_atras_en_varios_cursores", () => {
  const r = applyEdit("foo bar foo", [{ a: 3, b: 3 }, { a: 11, b: 11 }], { type: "backspace" });
  assert.deepEqual(r, { text: "fo bar fo", sels: [{ a: 2, b: 2 }, { a: 9, b: 9 }] });
  const enCero = applyEdit("abc", [{ a: 0, b: 0 }], { type: "backspace" });
  assert.deepEqual(enCero, { text: "abc", sels: [{ a: 0, b: 0 }] });
});

test("suprimir_en_varios_cursores", () => {
  const r = applyEdit("ab", [{ a: 0, b: 0 }, { a: 2, b: 2 }], { type: "delete" });
  assert.deepEqual(r, { text: "b", sels: [{ a: 0, b: 0 }, { a: 1, b: 1 }] });
});

test("columna_de_cuatro_lineas", () => {
  const texto = "aaaa\nbbbb\ncccc\ndddd";
  let sels = [{ a: 2, b: 2 }];
  for (let i = 0; i < 3; i += 1) {
    const nuevo = caretVertical(texto, sels, 1);
    sels = [...sels, nuevo];
  }
  assert.deepEqual(sels.map((s) => s.a), [2, 7, 12, 17]);
});

test("alt_clic_añade_y_quita", () => {
  assert.deepEqual(toggleCaret([], 4), [{ a: 4, b: 4 }]);
  assert.deepEqual(toggleCaret([{ a: 4, b: 4 }], 4), []);
});
