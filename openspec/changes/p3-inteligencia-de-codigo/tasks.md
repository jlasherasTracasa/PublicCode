Entre paréntesis, la tarea de `tareas/plan/` que la cubre o lo que ya hay en main.

## 1. Base de `pcode-lsp`

- [ ] 1.1 Dividir `lib.rs` en `transport`, `client`, `manager`, `types` sin cambiar comportamiento
- [ ] 1.2 Capacidades negociadas por servidor; cada función se ofrece solo si el servidor la declara
- [ ] 1.3 `didChange` incremental desde transacciones, con posiciones UTF-16 correctas
- [ ] 1.4 Cancelación (`$/cancelRequest`), antirrebote por tipo de petición y descarte por versión
- [ ] 1.5 Servidor LSP falso con guion para tests (en `127.0.0.1` o por tuberías), sin red

## 2. Funciones (demonio + protocolo)

- [ ] 2.1 (F8.07, F9.32) `lsp.completion` y `lsp.completionResolve` con fragmentos y ediciones adicionales
- [ ] 2.2 `lsp.signatureHelp` y `lsp.documentHighlight`
- [ ] 2.3 (F8.08, F9.34) `lsp.rename` (con `prepareRename`) y `lsp.codeAction`, aplicando `WorkspaceEdit` con punto de control
- [ ] 2.4 (F8.06, F9.33) `lsp.format` y `lsp.rangeFormat`; formato al guardar configurable
- [ ] 2.5 `lsp.documentSymbols` y `lsp.workspaceSymbols`; alternativa con tree-sitter si no hay servidor
- [ ] 2.6 `lsp.semanticTokens` (completo y por diferencias) y `lsp.inlayHints` por rango visible
- [ ] 2.7 `lsp.implementation`, `lsp.typeDefinition` y `lsp.callHierarchy`
- [ ] 2.8 Diagnósticos por extracción (`textDocument/diagnostic`) además de los enviados por el servidor

## 3. IDE nativo

- [ ] 3.1 Lista de completado con filtro difuso local, documentación al lado y aceptación con Tab/Intro
- [ ] 3.2 (los fragmentos de extensiones ya se insertan, F9.20; faltan las paradas) Fragmentos con paradas de tabulación y marcadores enlazados (usa el multicursor de p2)
- [ ] 3.3 Subrayados de diagnóstico, hover con Markdown sin HTML y bombilla de acciones
- [ ] 3.4 Renombrar en línea con vista previa de los archivos afectados
- [ ] 3.5 Panel de referencias y vista previa de definición sin salir del archivo
- [ ] 3.6 Tokens semánticos encima del resaltado de tree-sitter; pistas en línea atenuadas
- [ ] 3.7 Ctrl+T (símbolos del proyecto) y Ctrl+Mayús+O (símbolos del archivo) en la paleta
- [ ] 3.8 Panel «Servidores de lenguaje»: estado, memoria, reiniciar, parar y orden de instalación propuesta

## 4. Agente

- [x] 4.0 Tools `diagnosticos`, `definicion` y `referencias` sobre `LspManager` (F8.09a, F8.09b en `pcode-tools/src/lsp_tools.rs`)
- [ ] 4.1 (cierre de F8.09: F8.09c) Tools `simbolos` (solo lectura) y `renombrar` (con aprobación según política)
- [ ] 4.2 Tras cada turno que cambie archivos: diagnósticos nuevos frente a los de antes, en la tarjeta de cambios y como contexto del turno siguiente
- [ ] 4.3 Ablación en PublicBench `smoke` con y sin las tools; el resultado decide si van activas por defecto

## 5. Otros clientes

- [ ] 5.1 Studio web: completado y renombrar con los mismos métodos
- [ ] 5.2 TUI: diagnósticos del turno en el diff
