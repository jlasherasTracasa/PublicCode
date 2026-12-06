// Tests de la puntuación difusa de Studio (difusa.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { score } from "../difusa.js";

test("sin_coincidencia_devuelve_menos_uno", () => {
  assert.equal(score("xyz", "src/main.rs"), -1);
});

test("prefiere_el_nombre_al_directorio", () => {
  assert.ok(score("main", "src/main.rs") > score("main", "src/domain/x.rs"));
  assert.equal(score("main", "src/main.rs"), 211);
  assert.equal(score("main", "src/domain/x.rs"), 149.75);
});

test("no_distingue_mayusculas", () => {
  assert.equal(score("MAIN", "src/main.rs"), score("main", "src/main.rs"));
  assert.equal(score("MAIN", "src/main.rs"), 211);
});

test("subsecuencia_en_orden", () => {
  assert.equal(score("smr", "src/main.rs"), 129);
  assert.equal(score("rms", "main.rs"), -1);
});
