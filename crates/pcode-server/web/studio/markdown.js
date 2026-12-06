// Markdown de la vista previa de Studio convertido en datos (bloques y tramos). Sin dependencias ni DOM.
// Nunca genera HTML: lo que parezca etiquetas se devuelve como texto.

/** URL segura para un enlace o una imagen, o null. */
export function safeUrl(url) {
  const u = String(url ?? "").trim();
  // Se comprueba sin espacios ni caracteres de control, porque el navegador los ignora dentro de una URL.
  const s = u.replace(/[\u0000- \u007f]/g, "");
  if (!s) return null;
  if (/^(https?:\/\/|mailto:)/i.test(s) || s.startsWith("#")) return u;
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(s) || /^[\\/]{2}/.test(s) || s.startsWith("\\")) return null;
  return u;
}

/** Tramos de una línea: text, code, strong, em, link o image. Sin anidar; los enlaces no seguros quedan como texto. */
export function inline(text) {
  const str = String(text ?? "");
  const out = [];
  const añadeTexto = (t) => {
    if (!t) return;
    const ult = out[out.length - 1];
    if (ult && ult.type === "text") ult.text += t;
    else out.push({ type: "text", text: t });
  };
  const re = /`([^`\n]+)`|!\[([^\]\n]*)\]\(([^)\s]*)\)|\[([^\]\n]*)\]\(([^)\s]*)\)|\*\*(.+?)\*\*|\*([^*\n]+)\*/g;
  let pos = 0, m;
  while ((m = re.exec(str)) !== null) {
    añadeTexto(str.slice(pos, m.index));
    pos = m.index + m[0].length;
    if (m[1] !== undefined) out.push({ type: "code", text: m[1] });
    else if (m[2] !== undefined) {
      const src = safeUrl(m[3]);
      if (src) out.push({ type: "image", alt: m[2], src });
      else añadeTexto(m[0]);
    } else if (m[4] !== undefined) {
      const href = safeUrl(m[5]);
      if (href) out.push({ type: "link", text: m[4], href });
      else añadeTexto(m[0]);
    } else if (m[6] !== undefined) out.push({ type: "strong", text: m[6] });
    else out.push({ type: "em", text: m[7] });
  }
  añadeTexto(str.slice(pos));
  return out;
}

const RE_TITULO = /^(#{1,6})\s+(.*)$/;
const RE_REGLA = /^(-{3,}|\*{3,}|_{3,})\s*$/;
const RE_LISTA = /^\s*([-*+]|\d+[.)])\s+(.*)$/;
const RE_SEPARADOR = /^[\s|:-]+$/;

/** Celdas de una fila de tabla, sin las barras de los extremos y con los espacios recortados. */
function celdas(linea) {
  let s = linea.trim();
  if (s.startsWith("|")) s = s.slice(1);
  if (s.endsWith("|")) s = s.slice(0, -1);
  return s.split("|").map((c) => c.trim());
}

/** Cabecera de tabla en la línea i: fila con `|` seguida de una línea separadora. */
function esInicioTabla(lines, i) {
  const sig = lines[i + 1];
  return lines[i].trim().startsWith("|") && sig !== undefined && RE_SEPARADOR.test(sig) && sig.includes("-") && sig.includes("|");
}

/** Verdadero si la línea i abre un bloque distinto de párrafo (no hay que unirla al párrafo anterior). */
function abreBloque(lines, i) {
  const l = lines[i];
  return l.startsWith("```") || RE_TITULO.test(l) || RE_REGLA.test(l) || l.startsWith(">") || RE_LISTA.test(l) || esInicioTabla(lines, i);
}

/**
 * Bloques del documento:
 *   { type: "heading", level, spans }      { type: "paragraph", spans }      { type: "rule" }
 *   { type: "code", lang, text }           { type: "quote", spans }
 *   { type: "list", ordered, items: [spans, …] }
 *   { type: "table", header: [spans, …], rows: [[spans, …], …] }
 */
export function parse(text) {
  const lines = String(text ?? "").replace(/\r\n?/g, "\n").split("\n");
  const bloques = [];
  let i = 0;
  while (i < lines.length) {
    const linea = lines[i];
    if (linea.startsWith("```")) {
      const lang = linea.slice(3).trim();
      const cuerpo = [];
      i++;
      while (i < lines.length && !lines[i].startsWith("```")) { cuerpo.push(lines[i]); i++; }
      i++; // Salta la línea de cierre (si no existe, el bloque llega hasta el final).
      bloques.push({ type: "code", lang, text: cuerpo.join("\n") });
      continue;
    }
    const h = linea.match(RE_TITULO);
    if (h) {
      bloques.push({ type: "heading", level: h[1].length, spans: inline(h[2].trim()) });
      i++;
      continue;
    }
    if (RE_REGLA.test(linea)) {
      bloques.push({ type: "rule" });
      i++;
      continue;
    }
    if (linea.startsWith(">")) {
      const partes = [];
      while (i < lines.length && lines[i].startsWith(">")) {
        const t = lines[i].replace(/^>\s?/, "").trim();
        if (t) partes.push(t);
        i++;
      }
      bloques.push({ type: "quote", spans: inline(partes.join(" ")) });
      continue;
    }
    if (esInicioTabla(lines, i)) {
      const header = celdas(linea).map((c) => inline(c));
      i += 2;
      const rows = [];
      while (i < lines.length && lines[i].trim().startsWith("|")) {
        rows.push(celdas(lines[i]).map((c) => inline(c)));
        i++;
      }
      bloques.push({ type: "table", header, rows });
      continue;
    }
    if (RE_LISTA.test(linea)) {
      const ordered = /^\s*\d/.test(linea);
      const items = [];
      while (i < lines.length) {
        const m = lines[i].match(RE_LISTA);
        if (!m) break;
        items.push(inline(m[2].trim()));
        i++;
      }
      bloques.push({ type: "list", ordered, items });
      continue;
    }
    if (!linea.trim()) {
      i++;
      continue;
    }
    const partes = [];
    while (i < lines.length && lines[i].trim() && (partes.length === 0 || !abreBloque(lines, i))) {
      partes.push(lines[i].trim());
      i++;
    }
    bloques.push({ type: "paragraph", spans: inline(partes.join(" ")) });
  }
  return bloques;
}
