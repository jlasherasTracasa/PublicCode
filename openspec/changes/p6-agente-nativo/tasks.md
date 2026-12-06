## 1. Revisión precisa de lo que hace el agente

- [ ] 1.1 `turn.hunks`: trozos de cada archivo cambiado en un turno frente a su punto de control
- [ ] 1.2 `turn.rejectHunk` y `turn.acceptAll`: parche inverso atómico, registrado en la auditoría
- [ ] 1.3 IDE: diff pendiente dentro del editor con aceptar o rechazar por trozo y navegación entre trozos
- [ ] 1.4 Tarjeta del turno: archivos, trozos, diagnósticos nuevos (p3), resultado de `acepta`, tokens y coste
- [ ] 1.5 Campo «comprobar con» en la petición: orden de aceptación por turno conectada al hook de parada

## 2. Edición en línea y sugerencias

- [ ] 2.1 `edit.inline` (selección + instrucción → ediciones validadas) con cancelación
- [ ] 2.2 IDE: Ctrl+K sobre la selección, vista previa como diff, aceptar, rechazar o reintentar
- [ ] 2.3 `pcode-models`: cancelación real de peticiones en curso en los tres proveedores
- [ ] 2.4 `suggest.next` con antirrebote, caché por prefijo, límite por minuto y `[sugerencias]` en la configuración
- [ ] 2.5 IDE: texto fantasma; Tab acepta, Ctrl+→ acepta una palabra, Esc descarta
- [ ] 2.6 «Siguiente edición»: tras un cambio, proponer el siguiente lugar relacionado (apagado por defecto)
- [ ] 2.7 Guion de IDEBench `sugerencia` con proveedor falso: latencia p95 y cero bloqueos del pintado

## 3. Agentes en paralelo

- [ ] 3.1 `sessions.board`: sesiones con backend, sandbox, estado, archivos tocados, coste y aprobaciones pendientes
- [ ] 3.2 IDE: tablero con crear, pausar, cancelar, abrir su diff e integrar; aviso de solape de archivos
- [ ] 3.3 «Probar con varios»: la misma petición en N backends, cada uno en su sandbox, y comparar diffs y `acepta`
- [ ] 3.4 Las sesiones siguen con el IDE cerrado; notificación al terminar o al pedir aprobación
- [ ] 3.5 Revisión cruzada por otro backend antes de integrar (cierra F3.12)
- [ ] 3.6 Agentes y órdenes del proyecto: `.pcode/agentes/*.md` con `@agente` y `.pcode/ordenes/*.md` como `/nombre` (cierra F8.16, F8.17)

## 4. Contexto y memoria (crate `pcode-memory`)

- [ ] 4.1 Índice del repo: símbolos y fragmentos con tree-sitter, incremental por hash, en SQLite (cierra F4.04)
- [ ] 4.2 Búsqueda híbrida BM25 (FTS5) + símbolos con fusión RRF; tool `buscar_codigo` (cierra F4.05)
- [ ] 4.3 Memoria por facetas de archivo invalidada por hash (cierra F4.03)
- [ ] 4.4 Tool `contexto` (fijar, soltar, resumir) y compactación por segmentos con prefijo estable (cierra F4.01, F4.02)
- [ ] 4.5 Memoria episódica: solo de tareas con `acepta` en verde (cierra F4.09)
- [ ] 4.6 Búsqueda y deduplicación de tools: anunciar solo las relevantes cuando hay muchas (cierra F4.10)
- [ ] 4.7 Router por histórico del banco y puerta de incertidumbre antes de acciones caras (cierra F4.07, F4.08)
- [ ] 4.8 Ablación de cada mecanismo en `smoke`; activar por defecto solo los que mejoran y anotarlo en `docs/evaluacion.md`

## 5. Contexto explícito y coste

- [ ] 5.1 Menciones `@archivo`, `@símbolo`, `@problemas`, `@terminal`, `@diff` resueltas en el demonio
- [ ] 5.2 Tool `web` con dominios permitidos e imágenes pegadas para modelos con visión (cierra F8.20, F8.21)
- [ ] 5.3 Coste por turno, sesión y día en euros con presupuesto y aviso (cierra F8.18)
- [ ] 5.4 Modelos locales: detectar Ollama y LM Studio y elegirlos por sesión (cierra F8.22)
