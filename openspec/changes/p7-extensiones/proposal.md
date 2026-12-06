## Why

El catálogo de extensiones es la razón por la que la gente no deja VS Code, y también la causa de su
peso y de su mayor agujero de seguridad: cada extensión es código Node con acceso total al sistema.
Reimplementar su API es inviable y heredaría los dos problemas. Hay que cubrir lo que las extensiones
aportan de verdad (lenguajes, temas, fragmentos, depuradores, herramientas) por vías estándar y
aisladas, y hacer que cambiarse no cueste nada.

## What Changes

- **Lo declarativo de un `.vsix`**: temas de color e iconos, gramáticas, fragmentos, configuración de
  lenguaje (paréntesis, comentarios) y atajos; desde un archivo o desde Open VSX. Lo ejecutable se
  ignora y se avisa (cierra F9.19, F9.20).
- **Paquetes de lenguaje**: gramática de tree-sitter + consultas + orden del servidor LSP + adaptador
  DAP + adaptador de tests, declarados en un manifiesto.
- **Plugins con permisos**: manifiesto con capacidades declaradas; se ejecutan como servidor MCP local
  dentro de una sandbox o como módulo WASM; pueden aportar tools, órdenes, paneles de texto y
  decoraciones (cierra F8.32).
- **Migración desde VS Code**: importar `settings.json`, atajos, fragmentos de usuario y la lista de
  extensiones, con un informe de equivalencias (qué queda cubierto y por qué vía).
- Gestor de extensiones en el IDE y `pcode ext instalar|listar|quitar|auditar`.

Fuera: ejecutar extensiones de VS Code que usen su API de Node; un mercado propio; webviews.

Éxito: las 20 extensiones de lenguaje y tema más usadas quedan cubiertas (declarativo o LSP/DAP), y
ningún plugin puede leer un archivo o abrir una conexión que no haya declarado.

## Capabilities

### New Capabilities
- `extensiones`: instalación, aislamiento y puntos de extensión del IDE y del agente.

### Modified Capabilities

Ninguna.

## Impact

- Nuevo crate `pcode-ext` (manifiesto, lectura de `.vsix`, registro, permisos); `pcode-server` (`ext.*`); `pcode-cli`.
- `pcode-ide`: temas, iconos, fragmentos y gestor; `pcode-text::syntax` carga gramáticas externas.
- Dependencia `wasmi` (intérprete WASM pequeño) con ADR; el `.vsix` es un zip: decidir en el ADR entre un lector mínimo propio o `zip`.
- Red: solo Open VSX y solo al instalar, a través de la política y con suma SHA-256 registrada.
