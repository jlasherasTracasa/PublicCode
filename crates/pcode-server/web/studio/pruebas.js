// Agrupación, resultados y recuentos de tests para el explorador de tests de Studio. Sin dependencias ni DOM.

/** Comparación alfabética simple (sin configuración regional) para que el orden sea determinista. */
function comparar(a, b) {
  return a < b ? -1 : a > b ? 1 : 0;
}

/** Agrupa los tests por `group` (el grupo vacío va primero con el nombre "(raíz)") y ordena por nombre. No modifica `items`. */
export function groupTests(items) {
  const porGrupo = new Map();
  for (const item of items) {
    const clave = item.group ?? "";
    if (!porGrupo.has(clave)) porGrupo.set(clave, []);
    porGrupo.get(clave).push(item);
  }
  const claves = [...porGrupo.keys()].sort(comparar);
  return claves.map((clave) => ({
    group: clave === "" ? "(raíz)" : clave,
    items: [...porGrupo.get(clave)].sort((a, b) => comparar(a.name, b.name)),
  }));
}

/** Devuelve un estado nuevo con "ok" o "fail" para cada `{ id, ok }` de `results`; el resto de claves se conserva. */
export function applyResults(state, results) {
  const nuevo = { ...state };
  for (const { id, ok } of results) {
    nuevo[id] = ok ? "ok" : "fail";
  }
  return nuevo;
}

/** Cuenta total, ok, fallidos y pendientes de `items` según `state`; los ids de `state` que no están en `items` se ignoran. */
export function counts(items, state) {
  let ok = 0;
  let fail = 0;
  for (const item of items) {
    const estado = state[item.id];
    if (estado === "ok") ok++;
    else if (estado === "fail") fail++;
  }
  const total = items.length;
  return { total, ok, fail, pending: total - ok - fail };
}

/** Símbolo de un estado: "ok" → "✓", "fail" → "✗", cualquier otro → "·". Así no se depende solo del color. */
export function mark(status) {
  if (status === "ok") return "✓";
  if (status === "fail") return "✗";
  return "·";
}
