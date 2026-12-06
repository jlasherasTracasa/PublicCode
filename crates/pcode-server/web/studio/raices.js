// Varias carpetas de Studio: raíz activa de las peticiones e ids de pestaña por raíz. Sin dependencias.
// La raíz principal se representa con la cadena vacía; las extra, con su nombre.

/** El método de la API trabaja sobre una raíz. */
export function usesRoot(method) {
  return method.startsWith("fs.") || method.startsWith("search.") || method.startsWith("git.");
}

/** Parámetros de la petición con `root` cuando hace falta. */
export function withRoot(method, params, root) {
  const out = { ...(params ?? {}) };
  if (usesRoot(method) && root && out.root === undefined) out.root = root;
  return out;
}

/** Id de la pestaña de un archivo. */
export function tabId(root, path) {
  return root ? "f:" + root + ":" + path : "f:" + path;
}

/** Texto de la pestaña. */
export function label(root, path) {
  const nombre = path.slice(path.lastIndexOf("/") + 1);
  return root ? nombre + " · " + root : nombre;
}
