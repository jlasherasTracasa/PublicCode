## Why

`pcode-lsp` solo ofrece definición, referencias, hover y diagnósticos. Sin completado, ayuda de
firma, renombrar, acciones de código ni formato no se puede programar a diario, y es lo primero que
alguien echa de menos al dejar VS Code. Además el agente no consulta el servidor de lenguaje (F8.09
pendiente): busca con regex lo que el servidor ya sabe con exactitud.

## What Changes

- `pcode-lsp`: completado (con resolución perezosa y fragmentos), ayuda de firma, renombrar, acciones
  de código y arreglos rápidos, formato de documento y de selección, símbolos de documento y de
  proyecto, tokens semánticos, pistas en línea, resaltado de apariciones, jerarquía de llamadas,
  implementaciones y tipo.
- Sincronización **incremental** (`didChange` con rangos) alimentada por las transacciones de `pcode-text`.
- Peticiones cancelables y con antirrebote; respuestas de una versión antigua se descartan.
- IDE: lista de completado, firma flotante, subrayados, bombilla de acciones, renombrar en línea,
  formato al guardar, panel de referencias, vista previa de definición (peek).
- Gestor de servidores: detectar, proponer la orden de instalación y mostrar estado y memoria por servidor.
- Tools del agente `diagnosticos`, `definicion`, `referencias`, `renombrar` y `simbolos` (cierra F8.09).
- Diagnósticos del proyecto tras cada turno del agente: lo que rompió aparece en su tarjeta de cambios.

Fuera: depuración (p4); servidores de lenguaje empaquetados dentro del binario.

Éxito: completado visible en ≤ 100 ms p95 tras la respuesta del servidor; con las tools de LSP, menos
tokens por tarea aceptada en PublicBench `smoke` que sin ellas (ablación).

## Capabilities

### New Capabilities
- `lenguajes`: funciones de servidor de lenguaje para personas (IDE, Studio, TUI) y para el agente.

### Modified Capabilities

Ninguna.

## Impact

- `crates/pcode-lsp` (se divide `lib.rs` de 1 123 líneas en módulos), `pcode-protocol` (métodos `lsp.*`), `pcode-server`.
- `crates/pcode-ide` (ventanas flotantes sobre el widget de p2), `crates/pcode-tools` (tools nuevas), `pcode-core` (diagnósticos por turno).
- Respeta `[recursos]`: `lsp_max` y `lsp_inactivo_min` siguen mandando.
