## Context

El bucle del agente (`pcode-core/src/agent.rs`, 1 161 líneas) ya aplica política, auditoría,
presupuestos, hook de parada, detector de atasco, preguntas y memoria del proyecto. Los puntos de
control por turno existen (`checkpoint.rs`). Lo que falta es exponerlo con precisión en el editor y
mejorar lo que el agente ve antes de actuar.

## Goals / Non-Goals

**Goals:** que revisar lo que hace un agente cueste menos que hacerlo a mano; varios agentes sin que se pisen; cada mejora demostrada con el banco.
**Non-Goals:** autonomía sin revisión por defecto; embeddings remotos; índices que exijan GPU.

## Decisions

| Tema | Elegido | Por qué | Descartado |
|---|---|---|---|
| Diff pendiente | el agente escribe en disco como hoy; el editor muestra la diferencia contra el punto de control y «rechazar trozo» aplica el parche inverso | una sola verdad (el disco), compatible con agentes externos | buffers en sombra en el cliente: lógica fuera del núcleo |
| Edición en línea | sesión efímera del demonio con la selección y su contexto de símbolos; respuesta en formato buscar/reemplazar validado | reutiliza política y auditoría | llamada directa al modelo desde el cliente |
| Sugerencias | método `suggest.next` cancelable, antirrebote 150 ms, caché por prefijo, un modelo aparte (`[sugerencias] modelo`) preferiblemente local | latencia y coste propios, distintos del chat | usar el modelo del chat |
| Aislamiento en paralelo | N1 (overlay) en Linux; árbol de trabajo N0 en Windows; integración por la cola existente de `pcode-flow` | ya está hecho y probado | todos en el mismo árbol |
| Índice del repo | tree-sitter → símbolos y fragmentos; BM25 propio en SQLite (FTS5 de `rusqlite` incluido); fusión RRF con símbolos | sin dependencias ni red; incremental por hash de archivo | embeddings: modelo extra, RAM y ganancia no demostrada en repos medianos |
| Memoria | facetas por archivo invalidadas por hash; episodios solo de tareas cuyo `acepta` pasó | no recordar errores como aciertos | memoria libre escrita por el modelo |
| Compactación | por segmentos con prefijo estable para no romper la caché del proveedor | la caché es el mayor ahorro de coste | resumir todo |
| Router | tabla (tipo de tarea, backend) → aceptación y coste del banco; elige el más barato por encima de un umbral | determinista y explicable | un LLM que elige |
| Activación | cada mecanismo tras un interruptor en `[agente]` y una ablación en `smoke` | principio «todo se mide» | activar por intuición |

## Risks / Trade-offs

- Las sugerencias molestan o cuestan → apagadas en el perfil ligero, límite de peticiones por minuto y tecla para aceptar palabra a palabra.
- Agentes en paralelo que tocan lo mismo → la cola de integración ya revalida; el tablero avisa de solapes de archivos antes de integrar.
- Rechazar trozos deja el código incoherente → tras rechazar se recalculan diagnósticos (p3) y se muestran.
- El índice crece en repos grandes → tope de archivos y tamaño, respetando `.gitignore`; medido en IDEBench.
- Ablaciones cuestan tokens → solo `smoke`, modelo barato, resultados versionados.

## Open Questions

- Modelo de sugerencias por defecto cuando no hay ninguno local: ¿ninguno (apagado) o el del chat? Propuesta: apagado.
