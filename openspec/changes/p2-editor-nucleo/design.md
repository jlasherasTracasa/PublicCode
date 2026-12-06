## Context

`pcode-ide` usa `eframe` 0.37 con `glow` (ADR-0011), repinta solo con eventos y no tiene lógica de
negocio. La regla «la lógica vive en el núcleo» se refiere a decisiones del agente y del proyecto; el
texto que se está editando es estado de presentación y debe vivir en el cliente para que la tecla no
dependa de la red (también en `pcode remoto`).

## Goals / Non-Goals

**Goals:** coste por tecla O(log n + líneas visibles); mismo modelo de texto para el IDE, la TUI y los tests; todo el modelo probado sin ventana.
**Non-Goals:** edición colaborativa (CRDT); motor de texto con GPU propio; modo Vim (queda para una extensión).

## Decisions

| Tema | Elegido | Por qué | Descartado |
|---|---|---|---|
| Buffer | cuerda (`ropey`) | inserción y borrado O(log n), índice de líneas incluido, madura | piece table a mano (semanas de trabajo y fallos de Unicode); `String` (O(n) por tecla) |
| Dónde vive | crate `pcode-text` sin dependencias de interfaz | tests deterministas; reutilizable en la TUI | dentro de `pcode-ide` |
| Selecciones | lista ordenada de rangos (ancla, cabeza) sin solapes; el cursor único es el caso de tamaño 1 | multicursor sin casos especiales | cursor único + añadido posterior |
| Ediciones | transacciones (lista de cambios sobre una versión) que devuelven su inversa | deshacer, LSP incremental y tree-sitter consumen lo mismo | mutar y calcular diffs después |
| Deshacer | árbol con agrupación por tiempo y por tipo | no se pierde una rama al deshacer y escribir | pila lineal |
| Pintado | widget propio: por fotograma se maquetan solo las líneas del rectángulo visible, con caché de galeras por (línea, versión, ancho) | coste independiente del tamaño | `TextEdit` con `layouter` (maqueta todo) |
| Resaltado | tree-sitter incremental en un hilo; el pintado usa el último árbol disponible y nunca espera | una tecla nunca bloquea por el análisis | expresiones regulares por línea; tokens semánticos del LSP solos (lentos al abrir) |
| Gramáticas | Rust, Python, JS/TS, JSON, TOML, Markdown, Bash, C/C++, Go, HTML, CSS compiladas dentro; el resto como extensiones (p7) | binario acotado | todas dentro |
| Plegado y esquema | consultas de tree-sitter; sangría como alternativa | mismo árbol, sin coste extra | solo sangría |
| Archivos grandes | > 20 MB: carga por trozos bajo demanda y sin resaltado; > 1 GB: solo lectura | abrir un log no cuelga el IDE | cargar entero |
| Guardado | el cliente envía el texto y la versión del disco que conocía; el demonio rechaza si cambió | no pisar cambios del agente | sobrescribir siempre |
| Cambios externos | `notify` en el demonio con antirrebote de 100 ms → `fs.changed` | el agente y git cambian archivos constantemente | sondeo periódico |
| Atajos | tabla orden → teclas en `keybindings.toml`, con el mapa de VS Code de serie | quien viene de VS Code no reaprende | atajos fijos |

## Risks / Trade-offs

- Escribir un widget de texto es lo más caro del plan (IME, bidireccional, ligaduras) → primera versión solo de izquierda a derecha y monoespaciada; IME probado en X11; lo bidireccional se documenta como límite.
- egui maqueta en CPU → caché de galeras por línea y tope de líneas maquetadas por fotograma; IDEBench vigila el p95.
- Dos dependencias nuevas → ADR-0013 (`ropey`, `notify`) antes de la primera tarea.
- Gramáticas de tree-sitter engordan el binario (~1 MB por lenguaje) → característica de Cargo por lenguaje y medida en la CI.

## Migration Plan

1. `pcode-text` y sus tests, sin tocar el IDE.
2. Widget nuevo tras el ajuste `editor = "nuevo"`; `TextEdit` sigue por defecto.
3. Cuando IDEBench y los tests de paridad pasen, el nuevo es el predeterminado y se borra el antiguo y `highlight.rs`.

## Open Questions

- ¿La TUI adopta `pcode-text` para su entrada multilínea en este cambio o después? Propuesta: después.
