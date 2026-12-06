## 1. Plan y repo coherentes (coordinador)

- [ ] 1.1 `tools/tareas/generar.py`: admitir `estado = "cancelada"` con `motivo`; test en `tools/tareas/`
- [ ] 1.2 `plan.toml`: marcar canceladas F5.12–F5.21 y F5.25 (Tauri, React, extensión de VS Code) citando ADR-0011
- [ ] 1.3 `AGENTS.md §5 y §4`: mapa con los crates y apps que existen (`pcode-ide`, `pcode-lsp`, `pcode-spec`, `apps/android`); quitar los que no
- [ ] 1.4 `docs/PLAN.md §2`: el IDE nativo pasa a «Dentro»; enlazar `openspec/README.md` como hoja de ruta
- [ ] 1.5 Ejecutar el `acepta` de F9.02–F9.16 y escribir cada `informes/F9.xx-*.md`; lo que falle vuelve a pendiente
- [ ] 1.6 Test `plan_y_repo_coherentes` en `tools/tareas/`: toda ruta de `toca` de una tarea hecha existe y todo crate de AGENTS.md §5 existe

## 2. Línea base de PublicBench

- [ ] 2.1 F0.03: verificar las CLIs externas y guardar sus salidas como fixtures
- [ ] 2.2 F0.04: construir `smoke` (20 tareas con commit base) en `bench/smoke.jsonl`
- [ ] 2.3 F3.13: `pcode bench` ejecuta un conjunto con cualquier backend y escribe JSON
- [ ] 2.4 Medir `smoke` con opencode y con `pcode`, mismo modelo; versionar `bench/base/publicbench.json`

## 3. IDEBench

- [ ] 3.1 `pcode-ide --medir <guion.json> --salida <res.json>`: reproduce eventos y registra ms por fotograma, primera ventana y PSS
- [ ] 3.2 Guiones en `bench/ide/`: `arranque`, `teclear-1000`, `desplazar`, `abrir-100mb`, `buscar-proyecto`
- [ ] 3.3 `tools/bench/idebench.py medir|comparar|presupuesto` con Xvfb si no hay pantalla (cierra F9.27)
- [ ] 3.4 Medición de VS Code (arranque y PSS por procesos) cuando `code` existe; si no, se omite y se dice
- [ ] 3.5 Medir en el equipo de referencia y actualizar la tabla de `docs/ligero.md §1`

## 4. Presupuesto en la CI

- [ ] 4.1 Trabajo `rendimiento` en `ci.yml`: compila `ligero`, ejecuta `rendimiento.py presupuesto` e `idebench.py presupuesto` (cierra F8.34 y F9.17)
- [ ] 4.2 `bench/base/ci.json` versionado y orden documentada para regenerarlo
- [ ] 4.3 `tools/studio/e2e.js` en la CI contra el demonio con `PCODE_MOCK_SCRIPT`
