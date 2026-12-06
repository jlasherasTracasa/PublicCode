## Why

El catálogo de extensiones es la razón por la que la gente no deja VS Code, y también la causa de su
peso y de su mayor agujero de seguridad: cada extensión es código Node con acceso total al sistema.
Reimplementar su API es inviable y heredaría los dos problemas. Hay que cubrir lo que las extensiones
aportan de verdad (lenguajes, temas, fragmentos, depuradores, herramientas) por vías estándar y
aisladas, y hacer que cambiarse no cueste nada.

## What Changes

- **Lo declarativo de un `.vsix`**: temas de color e iconos, gramáticas, fragmentos, configuración de
  lenguaje (paréntesis, comentarios) y atajos; desde un archivo o desde Open VSX. Lo ejecutable se
  ignora y se avisa. Ya hecho en main (F9.19, F9.20, F9.40, ADR-0012); aquí se completa (sintaxis, iconos,
  paradas de fragmentos, configuración de lenguaje).
- **Paquetes de lenguaje**: gramática de tree-sitter + consultas + orden del servidor LSP + adaptador
  DAP + adaptador de tests, declarados en un manifiesto.
- **Plugins con permisos**: manifiesto con capacidades declaradas; se ejecutan como servidor MCP local
  dentro de una sandbox o como módulo WASM; pueden aportar tools, órdenes, paneles de texto y
  decoraciones (cierra F8.32).
- **Migración desde VS Code**: importar `settings.json`, atajos, fragmentos de usuario y la lista de
  extensiones, con un informe de equivalencias (qué queda cubierto y por qué vía).
- Gestor de extensiones en el IDE y `pcode extensiones … auditar`.

Fuera: ejecutar extensiones de VS Code que usen su API de Node; un mercado propio; webviews.

Éxito: las 20 extensiones de lenguaje y tema más usadas quedan cubiertas (declarativo o LSP/DAP), y
ningún plugin puede leer un archivo o abrir una conexión que no haya declarado.

## Capabilities

### New Capabilities
- `extensiones`: instalación, aislamiento y puntos de extensión del IDE y del agente.

### Modified Capabilities

Ninguna.

## Impact

- Se amplía `pcode-extensions` (manifiesto de plugins, registro, permisos); `pcode-server` (`ext.*`); `pcode-cli`.
- `pcode-ide`: temas, iconos, fragmentos y gestor; `pcode-text::syntax` carga gramáticas externas.
- Dependencia `wasmi` (intérprete WASM pequeño) con ADR-0015; el `.vsix` se sigue abriendo con `unzip` del sistema.
- Red: solo Open VSX y solo al instalar, a través de la política y con suma SHA-256 registrada.
