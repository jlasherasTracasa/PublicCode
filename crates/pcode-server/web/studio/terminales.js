// Estado de las pestañas de terminal de Studio. Puro: cada función devuelve un estado nuevo y no toca el recibido. Sin dependencias.

/** Caracteres máximos que se conservan del buffer de cada pestaña. */
export const MAX_BUFFER = 200000;

/** Crea una pestaña vacía con el id dado. */
function vacia(id) {
  return { id, title: "Terminal", buffer: "", proc: null, running: false, code: null, command: "" };
}

/** Recorta el buffer para conservar solo sus últimos `MAX_BUFFER` caracteres. */
function conTope(buffer) {
  return buffer.length > MAX_BUFFER ? buffer.slice(-MAX_BUFFER) : buffer;
}

/** Devuelve un estado nuevo en el que la pestaña `id` se sustituye por los campos que devuelve `cambio`. */
function reemplazar(state, id, cambio) {
  return { ...state, tabs: state.tabs.map((t) => (t.id === id ? { ...t, ...cambio(t) } : t)) };
}

/** Estado inicial: una única pestaña vacía, activa, con id 1. */
export function initial() {
  return { tabs: [vacia(1)], active: 1, next: 2 };
}

/** Añade una pestaña vacía con id `next` y la activa. */
export function addTab(state) {
  return { tabs: [...state.tabs, vacia(state.next)], active: state.next, next: state.next + 1 };
}

/** Quita la pestaña `id`. Si era la activa, activa la siguiente (o la anterior si era la última). Si no queda ninguna, crea una vacía. */
export function closeTab(state, id) {
  const i = state.tabs.findIndex((t) => t.id === id);
  if (i < 0) return state;
  const tabs = state.tabs.filter((t) => t.id !== id);
  if (tabs.length === 0) {
    return { tabs: [vacia(state.next)], active: state.next, next: state.next + 1 };
  }
  const active = state.active === id ? (state.tabs[i + 1] ?? state.tabs[i - 1]).id : state.active;
  return { tabs, active, next: state.next };
}

/** Activa la pestaña `id` solo si existe. */
export function setActive(state, id) {
  return state.tabs.some((t) => t.id === id) ? { ...state, active: id } : state;
}

/** Título corto de una orden: su primera palabra sin ruta, como mucho 16 caracteres. Orden vacía → "Terminal". */
export function title(command) {
  const primera = (command ?? "").trim().split(/\s+/)[0] ?? "";
  const nombre = primera.includes("/") ? primera.slice(primera.lastIndexOf("/") + 1) : primera;
  return nombre === "" ? "Terminal" : nombre.slice(0, 16);
}

/** Añade `text` al buffer de la pestaña `tabId`, respetando el tope `MAX_BUFFER`. */
export function append(state, tabId, text) {
  return reemplazar(state, tabId, (t) => ({ buffer: conTope(t.buffer + text) }));
}

/** Marca la pestaña `tabId` como en ejecución con el proceso `proc` y la orden `command`, y anota la orden en el buffer. */
export function started(state, tabId, proc, command) {
  const linea = "❯ " + command + "\n";
  return reemplazar(state, tabId, (t) => ({
    proc,
    running: true,
    code: null,
    command,
    title: title(command),
    buffer: conTope(t.buffer + linea),
  }));
}

/** Añade la salida `text` a la pestaña cuyo proceso es `proc`. Si no hay ninguna, devuelve el mismo estado. */
export function output(state, proc, text) {
  const t = tabOf(state, proc);
  return t ? append(state, t.id, text) : state;
}

/** Marca como terminada la pestaña del proceso `proc` con código `code` y anota el resultado. Si no hay ninguna, devuelve el mismo estado. */
export function exited(state, proc, code) {
  const t = tabOf(state, proc);
  if (!t) return state;
  const fin = code === 0 ? "✓ terminado\n" : "✗ salió con " + (code ?? "señal") + "\n";
  return reemplazar(state, t.id, (x) => ({ running: false, proc: null, code, buffer: conTope(x.buffer + fin) }));
}

/** Pestaña cuyo proceso es `proc`, o `null`. Un `proc` nulo nunca coincide (las pestañas inactivas no tienen proceso). */
export function tabOf(state, proc) {
  if (proc == null) return null;
  return state.tabs.find((t) => t.proc === proc) ?? null;
}

/** Pestaña activa, o `null` si no existe. */
export function activeTab(state) {
  return state.tabs.find((t) => t.id === state.active) ?? null;
}
