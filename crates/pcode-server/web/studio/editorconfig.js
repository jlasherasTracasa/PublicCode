// Lectura de `.editorconfig` para los ajustes del editor de Studio. Sin dependencias ni DOM.

/** Escapa los caracteres de una expresión regular que no son comodín. */
function escapar(c) {
  return c.replace(/[.+^${}()|[\]\\]/g, "\\$&");
}

/** Traduce un glob de `.editorconfig` a una expresión regular (sin anclas). */
function traducir(glob) {
  let out = "";
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i];
    if (c === "*") {
      if (glob[i + 1] === "*") {
        out += ".*";
        i++;
      } else {
        out += "[^/]*";
      }
    } else if (c === "?") {
      out += "[^/]";
    } else if (c === "{") {
      const fin = glob.indexOf("}", i);
      if (fin < 0) {
        out += "\\{";
      } else {
        const alternativas = glob.slice(i + 1, fin).split(",");
        out += `(?:${alternativas.map(traducir).join("|")})`;
        i = fin;
      }
    } else {
      out += escapar(c);
    }
  }
  return out;
}

/** Secciones de un `.editorconfig`: [{ glob, props: { clave: valor } }]. */
export function parse(text) {
  const secciones = [];
  let actual = null;
  for (const bruta of text.split(/\r?\n/)) {
    const linea = bruta.trim();
    if (linea === "" || linea.startsWith("#") || linea.startsWith(";")) continue;
    if (linea.startsWith("[") && linea.endsWith("]")) {
      actual = { glob: linea.slice(1, -1).trim(), props: {} };
      secciones.push(actual);
      continue;
    }
    const igual = linea.indexOf("=");
    if (igual < 0 || actual === null) continue;
    const clave = linea.slice(0, igual).trim().toLowerCase();
    const valor = linea.slice(igual + 1).trim().toLowerCase();
    actual.props[clave] = valor;
  }
  return secciones;
}

/** El glob de una sección casa con la ruta. */
export function matches(glob, path) {
  const conBarra = glob.includes("/");
  const patron = conBarra ? glob.replace(/^\//, "") : glob;
  const objetivo = conBarra ? path : path.slice(path.lastIndexOf("/") + 1);
  return new RegExp(`^${traducir(patron)}$`).test(objetivo);
}

/** Ajustes que `.editorconfig` fija para `path`: { insertSpaces?, tabSize?, trimTrailingWhitespace?, insertFinalNewline? }. */
export function settingsFor(sections, path) {
  const raw = {};
  for (const seccion of sections) {
    if (matches(seccion.glob, path)) Object.assign(raw, seccion.props);
  }
  const ajustes = {};
  if (raw.indent_style === "space") ajustes.insertSpaces = true;
  else if (raw.indent_style === "tab") ajustes.insertSpaces = false;
  if (/^\d+$/.test(raw.indent_size ?? "")) ajustes.tabSize = Number(raw.indent_size);
  else if (/^\d+$/.test(raw.tab_width ?? "")) ajustes.tabSize = Number(raw.tab_width);
  if (raw.trim_trailing_whitespace === "true" || raw.trim_trailing_whitespace === "false") {
    ajustes.trimTrailingWhitespace = raw.trim_trailing_whitespace === "true";
  }
  if (raw.insert_final_newline === "true" || raw.insert_final_newline === "false") {
    ajustes.insertFinalNewline = raw.insert_final_newline === "true";
  }
  return ajustes;
}
