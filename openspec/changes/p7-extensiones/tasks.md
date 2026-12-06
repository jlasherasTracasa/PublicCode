Lo ya hecho en main está marcado (ADR-0012: solo lo declarativo de VS Code, nunca su código). Los plugins
de §4 no son extensiones de VS Code: son MCP o WASM propios, con permisos, y no contradicen ADR-0012.

## 1. Base

- [ ] 1.1 ADR-0015: `wasmi` y motor de expresiones para TextMate; AGENTS.md §7 (coordinador). El `.vsix` se sigue abriendo con `unzip` del sistema (ADR-0012)
- [x] 1.2a Crate `pcode-extensions`: lectura de `package.json`, instalar, listar y quitar en un directorio global (F9.19)
- [ ] 1.2 `pcode-extensions`: manifiesto propio `extension.toml` para plugins, directorio de proyecto y `extensiones.lock` con SHA-256
- [x] 1.3a `pcode extensiones instalar|importar-vscode|listar|quitar` (F9.19, F9.19b)
- [ ] 1.3 `pcode extensiones auditar` y métodos `ext.*` en el demonio para el IDE y Studio

## 2. Lo declarativo de un `.vsix`

- [x] 2.1 Leer `.vsix` (zip + `package.json`) y extraer solo `contributes`: temas, iconos, gramáticas, fragmentos, lenguajes, atajos
- [x] 2.2 Aviso con la lista de lo ejecutable que se ignora (`main`, `browser`, `activationEvents`)
- [x] 2.3a Temas de color de VS Code → paleta del IDE, elegibles en Ajustes (F9.40)
- [ ] 2.3 Temas de color → tokens de sintaxis de tree-sitter (p2); temas de iconos
- [x] 2.4a Fragmentos de extensiones insertables en el IDE (F9.20)
- [ ] 2.4 Paradas, marcadores enlazados y variables de los fragmentos (usa el multicursor de p2 y p3 3.2)
- [ ] 2.5 Configuración de lenguaje: paréntesis, cierre automático, comentarios, sangría
- [ ] 2.6 Motor TextMate de apoyo para lenguajes sin tree-sitter, tras característica de Cargo
- [x] 2.7 Instalar desde Open VSX por identificador, con la política de red y la suma registrada

## 3. Paquetes de lenguaje

- [ ] 3.1 Manifiesto de lenguaje: gramática de tree-sitter (biblioteca WASM o consultas sobre una incluida), servidor LSP, adaptador DAP, adaptador de tests
- [ ] 3.2 Carga de gramáticas externas en `pcode-text::syntax`
- [ ] 3.3 Paquetes de serie para los 12 lenguajes más usados, con su orden de instalación del servidor

## 4. Plugins con permisos

- [ ] 4.1 Capacidades del manifiesto traducidas a `pcode-policy`; pantalla de permisos al instalar
- [ ] 4.2 (F8.32) Plugin como servidor MCP local lanzado en N1 con solo sus capacidades
- [ ] 4.3 (F9.44, hoy esbozo) Plugin WASM con `wasmi`: API anfitriona mínima (leer y escribir según permisos, registrar orden, emitir diagnóstico), con límite de combustible y de memoria
- [ ] 4.4 Puntos de extensión en el IDE: órdenes, paneles de texto y árbol, decoraciones, entradas de menú contextual
- [ ] 4.5 Tests de aislamiento: un plugin sin permiso no lee, no escribe, no abre red y no ejecuta; se añade a `bench/seguridad.jsonl`

## 5. Migración desde VS Code

- [ ] 5.1 `pcode migrar vscode`: importa `settings.json` (lo que tenga equivalente), atajos y fragmentos de usuario
- [ ] 5.2 Informe de equivalencias de las extensiones instaladas: cubierta por declarativo, por LSP/DAP, por función propia o sin equivalente
- [ ] 5.3 IDE: gestor de extensiones (buscar en Open VSX, instalar, activar por proyecto, permisos, memoria)
- [ ] 5.4 `docs/usuario.md`: guía «vengo de VS Code»
