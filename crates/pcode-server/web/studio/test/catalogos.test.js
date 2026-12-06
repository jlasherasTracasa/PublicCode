// Tests de los catálogos de idioma de Studio (catalogos.js) frente a index.html.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { en, LANGUAGES } from "../catalogos.js";
import { extractTexts, missing } from "../i18n.js";

const html = fs.readFileSync(path.join(import.meta.dirname, "../../index.html"), "utf8");

const variables = (texto) => (texto.match(/\{[^{}]+\}/g) ?? []).sort();

test("mismas_claves_en_todos_los_idiomas", () => {
  const faltan = missing(extractTexts(html), en);
  assert.deepEqual(faltan, [], `faltan traducciones en en: ${faltan.join(", ")}`);
});

test("variables_iguales_en_clave_y_traduccion", () => {
  for (const [clave, traduccion] of Object.entries(en)) {
    assert.deepEqual(variables(traduccion), variables(clave), `variables distintas en "${clave}"`);
  }
});

test("sin_traducciones_vacias", () => {
  for (const [clave, traduccion] of Object.entries(en)) {
    assert.ok(traduccion.trim() !== "", `traducción vacía para "${clave}"`);
  }
  assert.ok("es" in LANGUAGES, "falta es en LANGUAGES");
  assert.ok("en" in LANGUAGES, "falta en en LANGUAGES");
});
