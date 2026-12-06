## Context

`tools/bench/rendimiento.py` ya mide arranque de `pcode`, Studio listo y memoria (PSS del árbol de
procesos) y tiene `comparar` y `presupuesto`, pero nadie lo ejecuta en la CI. Del IDE nativo no se
mide nada (F9.27 pendiente). Los corredores de GitHub no tienen pantalla ni GPU.

## Goals / Non-Goals

**Goals:** números reproducibles, comparables con VS Code y que frenen regresiones.
**Non-Goals:** un banco universal de editores; medir en macOS; medir calidad del agente (eso es PublicBench).

## Decisions

| Decisión | Elegido | Alternativa descartada |
|---|---|---|
| Entrada del IDE para medir | guion interno (`--medir guion.json`): el IDE inyecta eventos de egui y registra el tiempo de cada fotograma | `xdotool`: frágil y no mide el pintado |
| Pantalla en la CI | Xvfb + llvmpipe | corredor con GPU: caro y no representa al equipo modesto |
| Memoria | PSS de `/proc/<pid>/smaps_rollup` sumando hijos (ya está en `rendimiento.py`) | RSS: cuenta dos veces lo compartido |
| VS Code | se mide solo si `code` está en el PATH; arranque y memoria por procesos, latencia no | automatizar su interfaz: fuera de alcance |
| Umbrales en la CI | relativos a `bench/base/ci.json` (+20 %) más topes absolutos | solo absolutos: los corredores varían demasiado |
| Tareas que ya no se harán | estado `cancelada` con motivo en `plan.toml` | borrarlas: se pierde la historia |

## Risks / Trade-offs

- Ruido de los corredores → mediana de 7 repeticiones y umbral del 20 %; el tope absoluto se valida a mano en el equipo de referencia antes de cada release.
- llvmpipe es más lento que una GPU → se mide tiempo de CPU del fotograma, no fotogramas por segundo.
- La línea base de PublicBench cuesta tokens → solo `smoke` (20 tareas) y un modelo barato; el resultado se versiona para no repetirlo.

## Open Questions

- ¿Qué modelo fija la línea base (GLM por LiteLLM o Haiku 5.5)? Lo decide el propietario por presupuesto.
