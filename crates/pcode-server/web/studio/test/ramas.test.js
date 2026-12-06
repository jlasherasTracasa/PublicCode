// Tests de las opciones de ramas y del resumen de sincronización de Studio (ramas.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { options, syncSummary } from "../ramas.js";

test("la_rama_actual_va_primero", () => {
  const ramas = [
    { name: "zeta", current: false, upstream: null },
    { name: "main", current: true, upstream: "origin/main" },
  ];
  assert.deepEqual(options(ramas).map((o) => o.value), ["main", "zeta"]);
});

test("etiqueta_con_remota_o_sin_publicar", () => {
  const ramas = [
    { name: "zeta", current: false, upstream: null },
    { name: "main", current: true, upstream: "origin/main" },
  ];
  const [main, zeta] = options(ramas);
  assert.equal(main.label, "main ↑ origin/main");
  assert.equal(zeta.label, "zeta (sin publicar)");
});

test("no_modifica_la_entrada", () => {
  const ramas = [
    { name: "zeta", current: false, upstream: null },
    { name: "main", current: true, upstream: "origin/main" },
  ];
  const copia = JSON.parse(JSON.stringify(ramas));
  options(ramas);
  assert.deepEqual(ramas, copia);
  assert.equal(ramas[0].name, "zeta");
});

test("resumen_es_la_ultima_linea", () => {
  assert.equal(
    syncSummary("remote: ok\nTo /tmp/r.git\n   a1b2..c3d4  main -> main\n"),
    "a1b2..c3d4  main -> main",
  );
});

test("resumen_vacio", () => {
  assert.equal(syncSummary(""), "Hecho");
});
