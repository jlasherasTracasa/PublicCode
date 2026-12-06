// Tests de los borradores de Studio (borradores.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { draftKey, hash, makeDraft, parseDraft, status, prune } from "../borradores.js";

test("clave_por_proyecto_y_ruta", () => {
  assert.equal(draftKey("app", "src/main.rs"), "pcode.borrador.app:src/main.rs");
});

test("huella_determinista", () => {
  assert.equal(hash(""), "1505");
  assert.equal(hash("a"), hash("a"));
  assert.notEqual(hash("a"), hash("b"));
});

test("estado_del_borrador", () => {
  assert.equal(status(null, "viejo"), "none");
  assert.equal(status(makeDraft("nuevo", "viejo", 1), "nuevo"), "none");
  assert.equal(status(makeDraft("nuevo", "viejo", 1), "viejo"), "recover");
  assert.equal(status(makeDraft("nuevo", "viejo", 1), "otra cosa"), "conflict");
});

test("borrador_invalido_es_null", () => {
  assert.equal(parseDraft(null), null);
  assert.equal(parseDraft("no es json"), null);
  assert.equal(parseDraft("{}"), null);
  assert.equal(parseDraft('{"content":1,"base":"1505","at":3}'), null);
});

test("borrador_valido_se_lee", () => {
  assert.deepEqual(parseDraft('{"content":"x","base":"1505","at":3}'), { content: "x", base: "1505", at: 3 });
});

test("limpieza_conserva_los_recientes", () => {
  assert.deepEqual(prune([{ key: "a", at: 3 }, { key: "b", at: 1 }, { key: "c", at: 2 }], 2), ["b"]);
  assert.deepEqual(prune([{ key: "a", at: 3 }], 5), []);
});
