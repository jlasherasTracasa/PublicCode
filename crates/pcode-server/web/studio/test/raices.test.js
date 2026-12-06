// Tests de las raíces múltiples de Studio (raices.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { usesRoot, withRoot, tabId, label } from "../raices.js";

test("metodos_con_raiz", () => {
  assert.equal(usesRoot("fs.read"), true);
  assert.equal(usesRoot("search.text"), true);
  assert.equal(usesRoot("git.status"), true);
  assert.equal(usesRoot("session.list"), false);
  assert.equal(usesRoot("lsp.sync"), false);
  assert.equal(usesRoot("terminal.run"), false);
});

test("añade_la_raiz_activa", () => {
  assert.deepEqual(withRoot("fs.read", { path: "a.txt" }, "lib"), { path: "a.txt", root: "lib" });
});

test("la_principal_no_añade_nada", () => {
  assert.deepEqual(withRoot("fs.read", { path: "a.txt" }, ""), { path: "a.txt" });
});

test("no_pisa_una_raiz_explicita", () => {
  assert.deepEqual(withRoot("fs.read", { path: "a.txt", root: "" }, "lib"), { path: "a.txt", root: "" });
});

test("sin_parametros_devuelve_objeto", () => {
  assert.deepEqual(withRoot("session.list", undefined, "lib"), {});
});

test("no_modifica_la_entrada", () => {
  const entrada = { path: "a.txt" };
  withRoot("fs.read", entrada, "lib");
  assert.equal("root" in entrada, false);
});

test("ids_y_etiquetas", () => {
  assert.equal(tabId("", "src/main.rs"), "f:src/main.rs");
  assert.equal(tabId("lib", "src/main.rs"), "f:lib:src/main.rs");
  assert.equal(label("", "src/main.rs"), "main.rs");
  assert.equal(label("lib", "src/main.rs"), "main.rs · lib");
});
