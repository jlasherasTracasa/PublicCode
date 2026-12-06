## Why

El editor de `pcode-ide` es un `egui::TextEdit` sobre un `String` (`crates/pcode-ide/src/app.rs`): en
cada fotograma vuelve a resaltar y a maquetar el archivo entero y a generar el margen de números.
Con eso el coste por tecla crece con el tamaño del archivo, no caben archivos grandes (el demonio
corta en 4 MB), y no hay multicursor, plegado, vista dividida ni deshacer más allá del de egui. Es el
límite que impide todo lo demás: completado, depurador, diff en línea y sugerencias del agente
necesitan un editor que sea nuestro.

## What Changes

- **BREAKING** (interno): se sustituye `TextEdit` por un widget de editor propio en `pcode-ide`.
- Nuevo crate `pcode-text` (puro, sin interfaz): buffer en cuerda, selecciones múltiples,
  transacciones, historial de deshacer en árbol, índices UTF-8/UTF-16/línea, búsqueda incremental.
- Pintado **por ventana**: solo se maquetan las líneas visibles; coste por tecla independiente del tamaño.
- Resaltado incremental con tree-sitter en un hilo aparte (se retira `highlight.rs` hecho a mano).
- Multicursor, selección en columna, plegado, guías de sangría, paréntesis emparejados, ajuste de
  línea, minimapa opcional, vista dividida y comparación lado a lado.
- Archivos grandes: lectura por trozos (`fs.readRange`) y modo solo lectura parcial por encima de un umbral.
- Vigilancia de archivos en el demonio (evento `fs.changed`) y recarga sin perder cambios locales.
- Paleta de órdenes (Ctrl+Mayús+P) y atajos configurables, con mapa de teclas de VS Code por defecto.

Fuera: completado y diagnósticos en línea (p3), depurador (p4), diff del agente en línea (p6).

Éxito: en IDEBench, `teclear-1000` con p95 ≤ 16 ms por fotograma tanto en un archivo de 1 000 líneas
como en uno de 100 MB, y la memoria del IDE dentro del tope de p1.

## Capabilities

### New Capabilities
- `editor`: buffer de texto, edición, resaltado, vistas y órdenes del editor nativo.

### Modified Capabilities

Ninguna.

## Impact

- Nuevo `crates/pcode-text`; `crates/pcode-ide/src/{app,state,find,highlight}.rs` reescritos en torno al widget.
- `crates/pcode-server/src/workspace.rs` y `pcode-protocol`: `fs.readRange`, `fs.stat`, evento `fs.changed`.
- Dependencias: `ropey` y `notify` (ADR nuevo); `tree-sitter` y gramáticas (ya permitidas «cuando la tarea lo diga»).
- `crates/pcode-tools/src/outline.rs` puede pasar a usar los mismos árboles (cierra F4.04 en parte).
