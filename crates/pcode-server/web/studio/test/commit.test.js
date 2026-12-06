// Tests de la cabecera y el resumen de commits de Studio (commit.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { totals, fileRow, headerLines } from "../commit.js";

const info = {
  sha: "a1b2c3d4e5", short: "a1b2c3d4", author: "Ana", email: "ana@x.es", time: 1700000000,
  subject: "arregla x", body: "Detalle.",
  files: [{ path: "src/a.rs", added: 3, deleted: 1 }, { path: "logo.png", added: null, deleted: null }],
};

test("totales_suman_y_tratan_binarios_como_cero", () => {
  assert.deepEqual(totals(info.files), { files: 2, added: 3, deleted: 1 });
});

test("fila_de_archivo_de_texto", () => {
  assert.equal(fileRow(info.files[0]), "+3 −1  src/a.rs");
});

test("fila_de_binario", () => {
  assert.equal(fileRow({ path: "logo.png", added: null, deleted: null }), "bin  logo.png");
});

test("cabecera_con_cuerpo", () => {
  assert.deepEqual(headerLines(info, "14/11/2023 22:13"), [
    "commit a1b2c3d4e5",
    "Autor: Ana <ana@x.es>",
    "Fecha: 14/11/2023 22:13",
    "",
    "arregla x",
    "",
    "Detalle.",
    "",
    "2 archivos, +3 −1",
  ]);
});

test("cabecera_sin_cuerpo_y_en_singular", () => {
  const solo = { ...info, body: "", files: [{ path: "src/a.rs", added: 3, deleted: 1 }] };
  assert.deepEqual(headerLines(solo, "14/11/2023 22:13"), [
    "commit a1b2c3d4e5",
    "Autor: Ana <ana@x.es>",
    "Fecha: 14/11/2023 22:13",
    "",
    "arregla x",
    "",
    "1 archivo, +3 −1",
  ]);
});
