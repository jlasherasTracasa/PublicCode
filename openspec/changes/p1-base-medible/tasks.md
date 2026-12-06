## 1. Plan y repo coherentes (coordinador)

- [x] 1.1 Estados de cierre en el plan: main ya tiene `sustituida`, `descartada` y `esbozo` con `motivo` en `tools/tareas/generar.py`
- [x] 1.2 F5.12–F5.21 marcadas como sustituidas por Studio y el IDE nativo (ADR-0011); F5.25 queda como esbozo
- [x] 1.3 `AGENTS.md §5`: mapa con los crates que existen (incluye `pcode-dap`, `pcode-extensions`, `pcode-text`)
- [x] 1.4 `docs/PLAN.md §2`: IDE nativo «Dentro» y enlace a `openspec/README.md`
- [x] 1.5 Informes de F9.02–F9.16 escritos en main
- [ ] 1.6 Test `test_coherencia.py` en `tools/tareas/`: toda ruta de `toca` de una tarea hecha existe (o figura en una lista de movidos) y todo crate de AGENTS.md §5 existe

## 2. Línea base de PublicBench

- [ ] 2.1 F0.03: verificar las CLIs externas y guardar sus salidas como fixtures
- [ ] 2.2 F0.04: construir `smoke` (20 tareas con commit base) en `bench/smoke.jsonl`
- [ ] 2.3 F3.13: `pcode bench` ejecuta un conjunto con cualquier backend y escribe JSON
- [ ] 2.4 Medir `smoke` con opencode y con `pcode`, mismo modelo; versionar `bench/base/publicbench.json`

## 3. IDEBench

- [x] 3.0 Memoria del IDE en reposo: `tools/bench/rendimiento.py medir-ide` con presupuesto `ide_reposo_mb` (F9.27)
- [ ] 3.1 `pcode-ide --medir <guion.json> --salida <res.json>`: reproduce eventos y registra ms por fotograma, primera ventana y PSS
- [ ] 3.2 Guiones en `bench/ide/`: `arranque`, `teclear-1000`, `desplazar`, `abrir-100mb`, `buscar-proyecto`
- [ ] 3.3 `rendimiento.py medir-ide --guion` (o `idebench.py`) con Xvfb si no hay pantalla, sobre lo de 3.0
- [ ] 3.4 Medición de VS Code (arranque y PSS por procesos) cuando `code` existe; si no, se omite y se dice
- [ ] 3.5 Medir en el equipo de referencia y actualizar la tabla de `docs/ligero.md §1`

## 4. Presupuesto en la CI

- [x] 4.1 Presupuesto de rendimiento en la CI: arranque, Studio listo, memoria y primera respuesta (F8.34, F9.17)
- [ ] 4.2 Añadir los guiones de IDEBench de 3.2 al trabajo de rendimiento
- [ ] 4.3 `tools/studio/e2e.js` en la CI contra el demonio con `PCODE_MOCK_SCRIPT`
