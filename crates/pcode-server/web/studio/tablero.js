// Tablero del centro de control de Studio: columnas del flujo, árbol de agentes y foco por teclado. Sin dependencias ni DOM.

/** Columnas del tablero como pares [clave, etiqueta], en el orden en que se muestran. */
export const COLUMNS = [["pending", "Pendiente"], ["running", "En marcha"], ["accepted", "Aceptada"], ["integrated", "Integrada"], ["blocked", "Bloqueada"]];

/** Clave de columna de un estado de tarea (texto libre, sin distinguir mayúsculas). Cualquier estado desconocido va a `pending`. */
export function columnOf(state) {
  const s = String(state ?? "").toLowerCase();
  if (s.startsWith("run") || s.startsWith("en marcha")) return "running";
  if (s.startsWith("accept") || s.startsWith("acept")) return "accepted";
  if (s.startsWith("integr")) return "integrated";
  if (s.startsWith("block") || s.startsWith("bloq")) return "blocked";
  return "pending";
}

/** Reparte las tareas en las cinco columnas, cada una ordenada por `id` (orden de texto). */
export function board(tasks) {
  const b = { pending: [], running: [], accepted: [], integrated: [], blocked: [] };
  for (const task of tasks) b[columnOf(task.state)].push(task);
  for (const key of Object.keys(b)) b[key].sort((x, y) => (x.id < y.id ? -1 : x.id > y.id ? 1 : 0));
  return b;
}

/** Devuelve un array nuevo: sustituye la tarea con el mismo `id` o añade `task` al final. No muta `tasks`. */
export function upsertTask(tasks, task) {
  if (tasks.some((t) => t.id === task.id)) return tasks.map((t) => (t.id === task.id ? task : t));
  return [...tasks, task];
}

/** Árbol de sesiones `[{ session, children }]` anidado por `parent`. Son raíces las sesiones sin padre o cuyo padre no está en la lista. */
export function agentTree(sessions) {
  const ids = new Set(sessions.map((s) => s.id));
  const byId = (x, y) => x.id - y.id;
  const hijos = new Map();
  for (const s of sessions) {
    if (s.parent == null || !ids.has(s.parent)) continue;
    if (!hijos.has(s.parent)) hijos.set(s.parent, []);
    hijos.get(s.parent).push(s);
  }
  const nodo = (session) => ({
    session,
    children: (hijos.get(session.id) ?? []).slice().sort(byId).map(nodo),
  });
  return sessions
    .filter((s) => s.parent == null || !ids.has(s.parent))
    .slice()
    .sort(byId)
    .map(nodo);
}

/** Nueva posición de foco `{ col, row }` tras pulsar `key` sobre la tarjeta `row` de la columna `col` de `b` (resultado de `board`). */
export function moveFocus(b, col, row, key) {
  const tarjetas = (c) => b[COLUMNS[c][0]].length;
  const ultima = (c) => Math.max(tarjetas(c) - 1, 0);
  if (key === "ArrowLeft" || key === "ArrowRight") {
    const nueva = Math.min(COLUMNS.length - 1, Math.max(0, col + (key === "ArrowRight" ? 1 : -1)));
    return { col: nueva, row: Math.min(row, ultima(nueva)) };
  }
  if (key === "ArrowUp") return { col, row: Math.max(0, Math.min(row, ultima(col)) - 1) };
  if (key === "ArrowDown") return { col, row: Math.min(ultima(col), row + 1) };
  if (key === "Home") return { col, row: 0 };
  if (key === "End") return { col, row: ultima(col) };
  return { col, row };
}
