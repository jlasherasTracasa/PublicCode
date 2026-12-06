// Tests del módulo de tests de Studio (pruebas.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { groupTests, applyResults, counts, mark } from "../pruebas.js";

const items = [
  { id: "b::dos", name: "dos", group: "b", runner: "cargo" },
  { id: "uno", name: "uno", group: "", runner: "cargo" },
];

test("agrupa_y_ordena", () => {
  const grupos = groupTests(items);
  assert.deepEqual(grupos, [
    { group: "(raíz)", items: [items[1]] },
    { group: "b", items: [items[0]] },
  ]);
  const entrada = [
    { id: "z", name: "zeta", group: "g", runner: "cargo" },
    { id: "a", name: "alfa", group: "g", runner: "cargo" },
  ];
  const copia = [...entrada];
  assert.deepEqual(groupTests(entrada)[0].items.map((t) => t.name), ["alfa", "zeta"]);
  assert.deepEqual(entrada, copia);
});

test("aplica_resultados_sin_mutar", () => {
  const estado = { uno: "ok" };
  const nuevo = applyResults(estado, [{ id: "b::dos", ok: false }]);
  assert.deepEqual(estado, { uno: "ok" });
  assert.equal(nuevo["b::dos"], "fail");
  assert.equal(nuevo.uno, "ok");
  assert.notEqual(nuevo, estado);
});

test("cuenta_ok_fallidos_y_pendientes", () => {
  assert.deepEqual(counts(items, { uno: "ok" }), { total: 2, ok: 1, fail: 0, pending: 1 });
});

test("ignora_resultados_de_tests_que_no_estan", () => {
  assert.deepEqual(counts(items, { fantasma: "fail", uno: "ok" }), { total: 2, ok: 1, fail: 0, pending: 1 });
});

test("marca_por_estado", () => {
  assert.equal(mark("ok"), "✓");
  assert.equal(mark("fail"), "✗");
  assert.equal(mark(undefined), "·");
});
