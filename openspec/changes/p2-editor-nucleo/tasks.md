Entre paréntesis, la tarea de `tareas/plan/` que la cubre. Las del IDE que pintan en el editor (F8.02, F8.03,
F8.55, F8.56, F9.37, F9.42, F9.43) se hacen sobre el widget nuevo (§4), no sobre `TextEdit`.

## 1. Preparación

- [x] 1.1 ADR-0013: `ropey` y `notify`; añadidas a AGENTS.md §7 (coordinador)
- [ ] 1.2 Guiones de IDEBench `teclear-1000` sobre archivos de 1 000 líneas, 50 000 líneas y 100 MB como criterio de aceptación

## 2. Crate `pcode-text` (sin interfaz)

- [ ] 2.1 (F13.01) `Buffer`: cuerda, versión, conversión byte ↔ carácter ↔ (línea, columna) ↔ UTF-16; fin de línea y codificación detectados y conservados
- [ ] 2.2 (F13.02; los movimientos, tarea aparte) `Selection`/`Selections`: rangos ordenados, fusión de solapes, movimientos (carácter, palabra, línea, documento, paréntesis)
- [ ] 2.3 (F13.03) `Transaction`: aplicar, invertir, componer y transformar selecciones a través de un cambio
- [ ] 2.4 (F13.04) `History`: árbol de deshacer con agrupación; deshacer, rehacer y saltar a un estado
- [ ] 2.5 (lógica de F8.56) Órdenes de edición: insertar, borrar, sangrar, comentar, duplicar y mover línea, unir líneas, mayúsculas, ordenar
- [ ] 2.6 (lógica de F8.03 y F9.43) Multicursor: añadir cursor arriba/abajo, siguiente coincidencia (Ctrl+D), todas las coincidencias, selección en columna
- [ ] 2.7 Búsqueda incremental (literal, regex, palabra completa, mayúsculas) y reemplazo con una sola transacción
- [ ] 2.8 Tests de propiedades con semilla fija: toda transacción seguida de su inversa deja el buffer igual

## 3. Resaltado y estructura

- [ ] 3.1 `pcode-text::syntax`: tree-sitter incremental alimentado por transacciones; consultas de resaltado, plegado y sangría
- [ ] 3.2 Análisis en un hilo con cancelación; el pintado usa el último árbol terminado
- [ ] 3.3 Gramáticas iniciales tras características de Cargo; tamaño del binario medido en la CI
- [ ] 3.4 `fs.outline` del demonio y la tool `esquema` usan los mismos árboles

## 4. Widget de editor en `pcode-ide`

- [ ] 4.1 Pintado por ventana con caché de galeras por línea; margen con números, plegado y marcas
- [ ] 4.2 Entrada: teclado, ratón (clic, doble, triple, arrastrar, Alt+clic), IME, portapapeles
- [ ] 4.3 (paréntesis: F8.55) Desplazamiento suave, ajuste de línea opcional, guías de sangría, paréntesis emparejados, espacios visibles
- [ ] 4.4 (F8.02, F9.42) Plegado (por árbol o sangría) y minimapa opcional (apagado en el perfil ligero)
- [ ] 4.5 (F9.37) Vista dividida (horizontal y vertical) con el mismo buffer en dos vistas
- [ ] 4.6 (F8.04) Comparar dos archivos lado a lado con `similar`
- [ ] 4.7 (buscar en el archivo e ir a línea ya existen sobre `TextEdit`: F9.08, F9.09) Buscar y reemplazar sobre el widget nuevo; ir a línea; migas de pan desde el árbol
- [ ] 4.8 Sustituir `TextEdit`, borrar `highlight.rs` y pasar los guiones de 1.2

## 5. Archivos y demonio

- [ ] 5.1 `fs.stat`, `fs.readRange` y `fs.write` con versión esperada en `pcode-protocol` y `workspace.rs`
- [ ] 5.2 Vigilancia con `notify` y evento `fs.changed` con antirrebote; ignora `.git`, `target` y lo de `.gitignore`
- [ ] 5.3 IDE: recarga automática si no hay cambios locales; aviso con comparación si los hay
- [ ] 5.4 Archivos grandes: carga por trozos, sin resaltado, aviso en la barra de estado
- [ ] 5.5 (F8.51 en Studio, F9.30 en el IDE) Autoguardado opcional y copia de recuperación en `.pcode/recuperacion/` cada 2 s de inactividad

## 6. Órdenes y atajos

- [ ] 6.1 Registro de órdenes con identificador, texto i18n y contexto; paleta Ctrl+Mayús+P con búsqueda difusa
- [ ] 6.2 (F9.39) `~/.config/pcode/keybindings.toml` con el mapa de VS Code de serie; detección de conflictos
- [ ] 6.3 Ctrl+P con búsqueda difusa de archivos ordenada por recientes y `:línea`
