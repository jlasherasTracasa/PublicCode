## Context

`docs/ligero.md §7` ya fija la postura: no hay anfitrión de extensiones; se lee lo declarativo de un
`.vsix` y lo demás llega por LSP, DAP y MCP. Este cambio lo concreta y añade plugins propios aislados.

## Goals / Non-Goals

**Goals:** cubrir lenguajes, temas y herramientas sin ejecutar código no confiable sin permisos; migración sin esfuerzo.
**Non-Goals:** compatibilidad con la API `vscode.*`; interfaces de plugin con HTML.

## Decisions

| Tema | Elegido | Por qué | Descartado |
|---|---|---|---|
| Gramáticas de los `.vsix` | son TextMate (expresiones Oniguruma): se admiten con un motor TextMate de apoyo **solo** si no hay gramática de tree-sitter para ese lenguaje | cobertura amplia sin renunciar al resaltado incremental | solo tree-sitter (deja fuera lenguajes minoritarios); solo TextMate (lento, sin estructura) |
| Motor de expresiones para TextMate | dependencia con retroreferencias y lookbehind, decidida en ADR-0015 (`fancy-regex` u `onig`) | la crate `regex` no las admite | traducir patrones a `regex`: pierde gramáticas |
| Plugins ejecutables | dos formas: servidor MCP local dentro de N1, o módulo WASM con `wasmi` | MCP ya existe y sirve para cualquier lenguaje; WASM para lo que debe ser rápido y portable | bibliotecas nativas cargadas en el proceso |
| Permisos | manifiesto con capacidades (`leer`, `escribir`, `red:<dominio>`, `ejecutar:<orden>`); se muestran al instalar; la política las atenúa, nunca las amplía | mismo modelo que el agente | confiar en el plugin |
| Qué puede aportar un plugin | tools para el agente, órdenes de la paleta, paneles de texto o árbol, decoraciones y diagnósticos | suficiente para linters, generadores, visores | interfaz arbitraria |
| Origen | archivo local u Open VSX; nunca el Marketplace de Microsoft (sus términos lo impiden fuera de sus productos) | legal y abierto | scraping del Marketplace |
| Integridad | SHA-256 de cada paquete en `.pcode/extensiones.lock`; `pcode extensiones auditar` lo comprueba | reproducible y revisable | confiar en la descarga |

## Risks / Trade-offs

- Las extensiones populares con lógica (GitLens, Docker, Jupyter) no se cubren → el informe de migración lo dice con claridad y apunta a lo equivalente (p5 para git) o a «sin equivalente».
- Un motor TextMate añade peso → característica de Cargo opcional, fuera del perfil ligero.
- `wasmi` es un intérprete: lento para cómputo pesado → es para pegamento; lo pesado va por MCP.
- Tres dependencias nuevas → un solo ADR-0015 con las tres.

## Open Questions

- ¿Cuadernos Jupyter? Propuesta: fuera de este cambio; se evalúa como paquete de lenguaje más adelante.
