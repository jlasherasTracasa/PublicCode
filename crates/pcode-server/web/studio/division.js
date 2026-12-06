// Estado puro de la vista dividida del editor de Studio (dos paneles). Sin dependencias ni DOM.
// El estado es { tabs, active, right }: ids de pestañas en orden, la del editor y la del panel derecho.

/** Divide el editor o cierra la división. */
export function split(state) {
  if (state.right !== null) return { ...state, right: null };
  if (state.active !== null) return { ...state, right: state.active };
  return state;
}

/** Cierra la pestaña `id` y recoloca `active` y `right`. */
export function close(state, id) {
  if (!state.tabs.includes(id)) return state;
  const idx = state.tabs.indexOf(id);
  const tabs = state.tabs.filter((t) => t !== id);
  let active = state.active;
  if (active === id) {
    if (idx < tabs.length) active = tabs[idx];
    else if (idx > 0) active = tabs[idx - 1];
    else active = null;
  }
  let right = state.right === id ? null : state.right;
  if (right !== null && right === active && tabs.length === 1) right = null;
  return { tabs, active, right };
}

/** Intercambia la pestaña del editor y la del panel derecho. */
export function swap(state) {
  if (state.right === null || state.right === state.active) return state;
  return { ...state, active: state.right, right: state.active };
}
