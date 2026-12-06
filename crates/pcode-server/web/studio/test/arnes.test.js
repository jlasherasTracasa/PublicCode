// Arnés de tests de Studio: comprueba la convención de la carpeta de módulos.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const modulos = path.join(import.meta.dirname, "..");

function archivosJs() {
  return fs
    .readdirSync(modulos, { withFileTypes: true })
    .filter((e) => e.isFile() && e.name.endsWith(".js"))
    .map((e) => e.name);
}

test("cada_modulo_tiene_su_test", () => {
  for (const nombre of archivosJs()) {
    const base = nombre.slice(0, -".js".length);
    const archivoTest = path.join(modulos, "test", `${base}.test.js`);
    assert.ok(fs.existsSync(archivoTest), `falta ${path.relative(modulos, archivoTest)} para ${nombre}`);
  }
});

test("los_modulos_no_importan_nada", () => {
  for (const nombre of archivosJs()) {
    const codigo = fs.readFileSync(path.join(modulos, nombre), "utf8");
    assert.doesNotMatch(codigo, /^import /m, `${nombre} usa import`);
    assert.doesNotMatch(codigo, /require\(/, `${nombre} usa require(`);
  }
});

test("package_json_declara_modulos_es", () => {
  const pkg = JSON.parse(fs.readFileSync(path.join(modulos, "package.json"), "utf8"));
  assert.equal(pkg.type, "module");
  assert.equal("dependencies" in pkg, false);
  assert.equal("devDependencies" in pkg, false);
});
