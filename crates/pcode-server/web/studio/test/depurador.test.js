// Tests del estado puro del depurador de Studio (depurador.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { toggleBreakpoint, linesOf, initialState, reduce, currentLocation } from "../depurador.js";

test("alterna_un_punto_de_ruptura", () => {
  let bps = toggleBreakpoint({}, "a.py", 7);
  assert.deepEqual(bps, { "a.py": [7] });
  bps = toggleBreakpoint(bps, "a.py", 5);
  assert.deepEqual(bps, { "a.py": [5, 7] });
  bps = toggleBreakpoint(bps, "a.py", 7);
  assert.deepEqual(bps, { "a.py": [5] });
  assert.deepEqual(linesOf(bps, "a.py"), [5]);
  assert.deepEqual(linesOf(bps, "b.py"), []);
});

test("quitar_el_ultimo_borra_la_ruta", () => {
  const bps = toggleBreakpoint({ "a.py": [7] }, "a.py", 7);
  assert.deepEqual(bps, {});
  assert.equal("a.py" in bps, false);
});

test("no_modifica_la_entrada", () => {
  const bps = { "a.py": [3, 7] };
  const copia = JSON.parse(JSON.stringify(bps));
  toggleBreakpoint(bps, "a.py", 5);
  toggleBreakpoint(bps, "a.py", 3);
  assert.deepEqual(bps, copia);
});

test("parado_guarda_motivo_y_pila", () => {
  const frames = [{ id: 4, name: "main", path: "a.py", line: 7 }];
  const estado = reduce(initialState(), { tipo: "debugStopped", reason: "breakpoint", frames });
  assert.deepEqual(estado, {
    status: "stopped",
    reason: "breakpoint",
    frames,
    variables: [],
    output: "",
    exitCode: null,
  });
});

test("salida_se_acumula_y_se_recorta", () => {
  let estado = reduce(initialState(), { tipo: "debugOutput", text: "hola " });
  estado = reduce(estado, { tipo: "debugOutput", text: "mundo" });
  assert.equal(estado.output, "hola mundo");

  const grande = "a".repeat(20000);
  estado = reduce(estado, { tipo: "debugOutput", text: grande + "FIN" });
  assert.equal(estado.output.length, 20000);
  assert.ok(estado.output.endsWith("FIN"));
});

test("al_terminar_vuelve_a_reposo", () => {
  const parado = reduce(initialState(), {
    tipo: "debugStopped",
    reason: "step",
    frames: [{ id: 1, name: "main", path: "a.py", line: 2 }],
  });
  const estado = reduce(parado, { tipo: "debugExited", code: 1 });
  assert.equal(estado.status, "idle");
  assert.deepEqual(estado.frames, []);
  assert.equal(estado.exitCode, 1);
});

test("posicion_actual_solo_si_esta_parado", () => {
  const frames = [
    { id: 2, name: "f", path: "b.py", line: 10 },
    { id: 1, name: "main", path: "a.py", line: 3 },
  ];
  const parado = reduce(initialState(), { tipo: "debugStopped", reason: "breakpoint", frames });
  assert.deepEqual(currentLocation(parado), { path: "b.py", line: 10 });

  const enMarcha = reduce(parado, { tipo: "continued" });
  assert.equal(currentLocation(enMarcha), null);
});
