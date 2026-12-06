// Tests de la traducción de Studio (i18n.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { pickLanguage, translate, extractTexts, missing } from "../i18n.js";

test("idioma_guardado_gana", () => {
  assert.equal(pickLanguage("en", ["es-ES"], ["es", "en"]), "en");
});

test("idioma_del_navegador_por_prefijo", () => {
  assert.equal(pickLanguage(null, ["en-US", "es"], ["es", "en"]), "en");
});

test("idioma_por_defecto_es_español", () => {
  assert.equal(pickLanguage("fr", ["de-DE"], ["es", "en"]), "es");
});

test("traduce_y_rellena_variables", () => {
  assert.equal(
    translate({ "Guardado {nombre}": "Saved {nombre}" }, "Guardado {nombre}", { nombre: "a.rs" }),
    "Saved a.rs",
  );
  assert.equal(translate(undefined, "Guardado {nombre}", { nombre: "a.rs" }), "Guardado a.rs");
  assert.equal(translate({}, "Sin {x}", {}), "Sin {x}");
});

test("extrae_atributos_y_llamadas", () => {
  assert.deepEqual(
    extractTexts(
      '<b data-i18n="Explorador"></b><input data-i18n-placeholder="Buscar"> aviso(tr("Guardado {nombre}", v)); tr("Explorador")',
    ),
    ["Explorador", "Buscar", "Guardado {nombre}"],
  );
});

test("extrae_llamadas_con_comillas_escapadas", () => {
  assert.deepEqual(extractTexts('tr("Di \\"hola\\"")'), ['Di "hola"']);
});

test("lista_de_faltantes", () => {
  assert.deepEqual(missing(["Explorador", "Nuevo"], { "Explorador": "Explorer" }), ["Nuevo"]);
});
