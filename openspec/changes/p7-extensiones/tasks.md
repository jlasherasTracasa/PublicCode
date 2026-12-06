## 1. Base

- [ ] 1.1 ADR-0014: `wasmi`, lector de zip y motor de expresiones para TextMate; AGENTS.md §7 (coordinador)
- [ ] 1.2 Crate `pcode-ext`: manifiesto `extension.toml`, registro, directorios global y de proyecto, `extensiones.lock` con SHA-256
- [ ] 1.3 `pcode ext instalar|listar|quitar|auditar` y métodos `ext.*` en el demonio

## 2. Lo declarativo de un `.vsix`

- [ ] 2.1 Leer `.vsix` (zip + `package.json`) y extraer solo `contributes`: temas, iconos, gramáticas, fragmentos, lenguajes, atajos
- [ ] 2.2 Aviso con la lista de lo ejecutable que se ignora (`main`, `browser`, `activationEvents`)
- [ ] 2.3 Temas de color de VS Code → tokens de tema del IDE (interfaz y sintaxis); temas de iconos
- [ ] 2.4 Fragmentos con sintaxis de VS Code (paradas, marcadores, variables) sobre los fragmentos de p3
- [ ] 2.5 Configuración de lenguaje: paréntesis, cierre automático, comentarios, sangría
- [ ] 2.6 Motor TextMate de apoyo para lenguajes sin tree-sitter, tras característica de Cargo
- [ ] 2.7 Instalar desde Open VSX por identificador, con la política de red y la suma registrada

## 3. Paquetes de lenguaje

- [ ] 3.1 Manifiesto de lenguaje: gramática de tree-sitter (biblioteca WASM o consultas sobre una incluida), servidor LSP, adaptador DAP, adaptador de tests
- [ ] 3.2 Carga de gramáticas externas en `pcode-text::syntax`
- [ ] 3.3 Paquetes de serie para los 12 lenguajes más usados, con su orden de instalación del servidor

## 4. Plugins con permisos

- [ ] 4.1 Capacidades del manifiesto traducidas a `pcode-policy`; pantalla de permisos al instalar
- [ ] 4.2 Plugin como servidor MCP local lanzado en N1 con solo sus capacidades
- [ ] 4.3 Plugin WASM con `wasmi`: API anfitriona mínima (leer y escribir según permisos, registrar orden, emitir diagnóstico), con límite de combustible y de memoria
- [ ] 4.4 Puntos de extensión en el IDE: órdenes, paneles de texto y árbol, decoraciones, entradas de menú contextual
- [ ] 4.5 Tests de aislamiento: un plugin sin permiso no lee, no escribe, no abre red y no ejecuta; se añade a `bench/seguridad.jsonl`

## 5. Migración desde VS Code

- [ ] 5.1 `pcode migrar vscode`: importa `settings.json` (lo que tenga equivalente), atajos y fragmentos de usuario
- [ ] 5.2 Informe de equivalencias de las extensiones instaladas: cubierta por declarativo, por LSP/DAP, por función propia o sin equivalente
- [ ] 5.3 IDE: gestor de extensiones (buscar en Open VSX, instalar, activar por proyecto, permisos, memoria)
- [ ] 5.4 `docs/usuario.md`: guía «vengo de VS Code»
