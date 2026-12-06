## Why

Hoy no se puede afirmar que PublicCode sea mejor que nada: la línea base de PublicBench nunca se
midió (F0.03 y F0.04 no tienen informe), el presupuesto de rendimiento no corre en la CI y no existe
ninguna medida comparable con VS Code más allá de una tabla tomada a mano. Además el plan y el repo
se contradicen (AGENTS.md lista crates que no existen, `docs/PLAN.md` declara no-objetivo un IDE que
ya está en `main`, y el código de F9 no tiene informes), así que un agente que siga las reglas al pie
de la letra trabaja sobre un mapa falso.

## What Changes

- Poner de acuerdo plan, documentos y repo: mapa de crates real, IDE propio como objetivo, tareas
  canceladas marcadas como tales e informes de F9 con su `acepta` ejecutado.
- Medir la línea base de PublicBench (conjunto `smoke`) con opencode y con `pcode`, mismo modelo.
- Crear **IDEBench**: un guion reproducible que mide arranque, memoria, latencia de tecla y apertura
  de archivo grande en `pcode-ide` y, cuando está instalado, en VS Code, en el mismo equipo.
- Meter el presupuesto de rendimiento en la CI: un cambio que lo rompe no entra.
- Añadir `pcode ide --medir`: el IDE ejecuta un guion de entrada sintética y escribe los tiempos.

Fuera: mejorar cualquiera de los números. Este cambio solo los hace visibles y obligatorios.

Éxito: `tools/bench/idebench.py comparar` produce una tabla PublicCode frente a VS Code y la CI falla
si se supera el presupuesto.

## Capabilities

### New Capabilities
- `medicion`: bancos reproducibles (PublicBench, IDEBench), presupuestos en la CI y coherencia entre plan y repo.

### Modified Capabilities

Ninguna.

## Impact

- `tareas/plan.toml`, `AGENTS.md §5`, `docs/PLAN.md §2 y §5`, `docs/evaluacion.md`, `docs/ligero.md` (solo el coordinador).
- `tools/bench/` (nuevo `idebench.py`, ampliar `rendimiento.py`), `tools/tareas/generar.py` (estado `cancelada`).
- `crates/pcode-ide` (modo `--medir`), `.github/workflows/ci.yml` (trabajo `rendimiento`).
- `informes/F9.*.md` y `bench/base/*.json` (resultados versionados).
