// Estado puro del depurador de Studio: puntos de ruptura y sesión de depuración. Sin dependencias.

const MAX_SALIDA = 20000;

/** Alterna el punto de ruptura `line` en `path` y devuelve un objeto nuevo (ordena las líneas; borra la ruta si queda vacía). */
export function toggleBreakpoint(bps, path, line) {
  const out = {};
  for (const k of Object.keys(bps)) out[k] = [...bps[k]];
  const lista = out[path] || [];
  if (lista.includes(line)) {
    const resto = lista.filter((l) => l !== line);
    if (resto.length === 0) delete out[path];
    else out[path] = resto;
  } else {
    out[path] = [...lista, line].sort((a, b) => a - b);
  }
  return out;
}

/** Líneas con punto de ruptura en `path` (copia), o `[]` si no hay ninguna. */
export function linesOf(bps, path) {
  return [...(bps[path] || [])];
}

/** Estado inicial de la sesión de depuración (en reposo, sin marcos ni salida). */
export function initialState() {
  return { status: "idle", reason: "", frames: [], variables: [], output: "", exitCode: null };
}

/** Aplica el evento `ev` (con `ev.tipo`) al estado y devuelve el estado nuevo; sin cambios si el tipo no se conoce. */
export function reduce(state, ev) {
  switch (ev.tipo) {
    case "started":
      return { ...initialState(), status: "running" };
    case "debugStopped":
      return { ...state, status: "stopped", reason: ev.reason || "", frames: ev.frames || [], variables: [] };
    case "continued":
      return { ...state, status: "running", reason: "", frames: [], variables: [] };
    case "variables":
      return { ...state, variables: ev.items || [] };
    case "debugOutput": {
      const output = (state.output + ev.text).slice(-MAX_SALIDA);
      return { ...state, output };
    }
    case "debugExited":
      return { ...state, status: "idle", reason: "", frames: [], variables: [], exitCode: ev.code ?? null };
    default:
      return state;
  }
}

/** Posición `{ path, line }` del marco superior si la sesión está parada con marcos; `null` en otro caso. */
export function currentLocation(state) {
  if (state.status !== "stopped" || !state.frames || state.frames.length === 0) return null;
  const { path, line } = state.frames[0];
  return { path, line };
}
