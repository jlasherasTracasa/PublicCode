// Tests del estado de las pestañas de terminal de Studio (terminales.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { initial, addTab, closeTab, setActive, title, append, started, output, exited, tabOf, activeTab, MAX_BUFFER } from "../terminales.js";

test("estado_inicial_con_una_pestana", () => {
  const s = initial();
  assert.equal(s.tabs.length, 1);
  assert.equal(s.tabs[0].id, 1);
  assert.equal(s.active, 1);
  assert.equal(s.next, 2);
  assert.equal(activeTab(s).id, 1);
});

test("anadir_y_cerrar_pestanas", () => {
  const dos = addTab(initial());
  assert.equal(dos.active, 2);
  assert.equal(dos.next, 3);
  assert.equal(dos.tabs.length, 2);

  // Cerrar la activa que es la última pasa a la anterior.
  assert.equal(closeTab(dos, 2).active, 1);

  // Cerrar la activa en medio pasa a la siguiente.
  const tres = setActive(addTab(dos), 2);
  assert.equal(closeTab(tres, 2).active, 3);

  // Cerrar la última pestaña crea una vacía nueva.
  const cerrada = closeTab(initial(), 1);
  assert.deepEqual(cerrada.tabs.map((t) => t.id), [2]);
  assert.equal(cerrada.active, 2);
  assert.equal(cerrada.next, 3);
  assert.equal(cerrada.tabs[0].buffer, "");
});

test("titulo_de_la_orden", () => {
  assert.equal(title("/usr/bin/cargo test"), "cargo");
  assert.equal(title(""), "Terminal");
  assert.equal(title("x".repeat(30)), "x".repeat(16));
});

test("salida_va_a_la_pestana_de_su_proceso", () => {
  let s = addTab(initial());
  s = started(s, 1, 5, "ls");
  s = started(s, 2, 6, "pwd");
  const antes = tabOf(s, 5).buffer;
  const s2 = output(s, 6, "x");
  assert.equal(tabOf(s2, 5).buffer, antes);
  assert.ok(tabOf(s2, 6).buffer.endsWith("x"));
});

test("salida_de_proceso_desconocido_no_cambia_nada", () => {
  const s = initial();
  assert.equal(output(s, 99, "x"), s);
});

test("al_terminar_marca_el_codigo", () => {
  const s = started(initial(), 1, 7, "cargo");
  assert.ok(exited(s, 7, 0).tabs[0].buffer.endsWith("✓ terminado\n"));
  assert.ok(exited(s, 7, 2).tabs[0].buffer.endsWith("✗ salió con 2\n"));
  assert.ok(exited(s, 7, null).tabs[0].buffer.endsWith("✗ salió con señal\n"));
  assert.equal(exited(s, 7, 0).tabs[0].running, false);
});

test("el_buffer_tiene_tope", () => {
  const s = append(initial(), 1, "a".repeat(MAX_BUFFER + 10) + "FIN");
  const buffer = activeTab(s).buffer;
  assert.equal(buffer.length, MAX_BUFFER);
  assert.ok(buffer.endsWith("FIN"));
});

test("no_muta_el_estado", () => {
  const ini = initial();
  const copia = JSON.stringify(ini);
  const s = append(started(ini, 1, 7, "ls"), 1, "x");
  assert.equal(JSON.stringify(ini), copia);
  assert.equal(ini.tabs[0].buffer, "");
  assert.ok(s.tabs[0].buffer.endsWith("x"));
});
