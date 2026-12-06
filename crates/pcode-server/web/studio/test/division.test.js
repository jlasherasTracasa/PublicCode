// Tests del estado de la vista dividida de Studio (division.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { split, close, swap } from "../division.js";

test("dividir_crea_dos_grupos", () => {
  assert.deepStrictEqual(
    split({ tabs: ["a", "b"], active: "a", right: null }),
    { tabs: ["a", "b"], active: "a", right: "a" },
  );
});

test("dividir_otra_vez_cierra_la_division", () => {
  assert.deepStrictEqual(
    split({ tabs: ["a", "b"], active: "a", right: "b" }),
    { tabs: ["a", "b"], active: "a", right: null },
  );
  const sin_activa = { tabs: ["a", "b"], active: null, right: null };
  assert.deepStrictEqual(split(sin_activa), sin_activa);
});

test("cerrar_la_activa_elige_la_siguiente", () => {
  assert.deepStrictEqual(
    close({ tabs: ["a", "b", "c"], active: "b", right: "a" }, "b"),
    { tabs: ["a", "c"], active: "c", right: "a" },
  );
  assert.deepStrictEqual(
    close({ tabs: ["a", "b"], active: "b", right: null }, "b"),
    { tabs: ["a"], active: "a", right: null },
  );
});

test("cerrar_la_derecha_quita_la_division", () => {
  assert.deepStrictEqual(
    close({ tabs: ["a", "b"], active: "a", right: "b" }, "b"),
    { tabs: ["a"], active: "a", right: null },
  );
});

test("cerrar_ultima_pestaña_une_grupos", () => {
  assert.deepStrictEqual(
    close({ tabs: ["a", "b"], active: "b", right: "a" }, "b"),
    { tabs: ["a"], active: "a", right: null },
  );
});

test("cerrar_un_id_desconocido_no_cambia_nada", () => {
  const estado = { tabs: ["a", "b"], active: "a", right: "b" };
  assert.deepStrictEqual(close(estado, "zz"), estado);
});

test("intercambiar_paneles", () => {
  assert.deepStrictEqual(
    swap({ tabs: ["a", "b"], active: "a", right: "b" }),
    { tabs: ["a", "b"], active: "b", right: "a" },
  );
  const sin_derecha = { tabs: ["a", "b"], active: "a", right: null };
  assert.deepStrictEqual(swap(sin_derecha), sin_derecha);
});

test("no_modifica_la_entrada", () => {
  const tabs = ["a", "b", "c"];
  const estado = { tabs, active: "b", right: "a" };
  close(estado, "b");
  assert.deepStrictEqual(tabs, ["a", "b", "c"]);
  assert.deepStrictEqual(estado, { tabs: ["a", "b", "c"], active: "b", right: "a" });
});
