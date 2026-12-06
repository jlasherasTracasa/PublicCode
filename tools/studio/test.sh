#!/usr/bin/env bash
# tools/studio/test.sh: tests de los módulos de Studio con el runner nativo de Node (sin npm).
set -euo pipefail
cd "$(dirname "$0")/../.."
command -v node >/dev/null 2>&1 || { echo "falta node (>= 22)" >&2; exit 1; }
node -e 'process.exit(Number(process.versions.node.split(".")[0]) >= 22 ? 0 : 1)' || { echo "hace falta node >= 22" >&2; exit 1; }
exec node --test "crates/pcode-server/web/studio/test/*.test.js"
