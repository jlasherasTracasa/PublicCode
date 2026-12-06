# ADR-0013: buffer de texto en cuerda (`ropey`) y vigilancia de archivos (`notify`)

- Estado: aceptado
- Fecha: 2026-12-06

## Contexto
El editor de `pcode-ide` es un `egui::TextEdit` sobre un `String`: cada tecla vuelve a resaltar y maquetar el archivo
entero, y no hay multicursor, deshacer propio ni archivos grandes (openspec `p2-editor-nucleo`). El demonio tampoco se
entera de los cambios que hacen el agente o git en disco salvo sondeando.

## Decisión
- Crate nuevo `pcode-text` (sin interfaz) sobre `ropey` 1.6 (MIT): buffer, selecciones, transacciones e historial.
- `notify` 9 (CC0) en `pcode-server` para emitir `fs.changed`.

## Alternativas
| Opción | Por qué no |
|---|---|
| `String` o `Vec<String>` por líneas | O(n) por tecla o por línea larga; índices de Unicode a mano |
| piece table propia | semanas de trabajo y errores de Unicode que `ropey` ya resolvió |
| `ropey` 2.0 | todavía en beta |
| `crop` | menos usada y sin índice de líneas UTF-16 |
| sondear el disco | latencia y CPU en reposo; contradice el perfil ligero |

## Consecuencias
+ coste por tecla O(log n); conversiones carácter ↔ byte ↔ línea ↔ UTF-16 probadas.
+ el agente y git cambian archivos y el IDE lo sabe al momento.
− dos dependencias nuevas: AGENTS.md §7 las añade en «cuando la tarea lo diga».
