#!/bin/bash
# Todas las comprobaciones, con datos inventados y sin salir a la red.
#
#   ./verificar.sh              todo: formato, pruebas de Rust, recorridos y pantallas (cerca de una hora)
#   ./verificar.sh rapido       formato, pruebas de Rust y el recorrido básico
#   ./verificar.sh recorrido    los recorridos sobre el programa ya compilado, sin navegador
#   ./verificar.sh pantallas    las pantallas en un Chromium (necesita Node y playwright-core)
set -euo pipefail
cd "$(dirname "$0")"
export PYTHONDONTWRITEBYTECODE=1 BIN="$PWD/target/release/pulsepyme"

paso() { printf '\n── %s\n' "$*"; "$@"; }

compilar() {
  paso cargo fmt --check
  paso cargo test --locked --release
  paso cargo build --locked --release
}
recorrido() {
  paso python3 smoke.py
  paso python3 tests/permisos.py
  paso python3 tests/fichas.py 1000
  paso python3 tests/importacion.py
  paso python3 tests/integraciones/prueba_integraciones.py
  paso python3 tests/integraciones/prueba_local.py
  paso python3 tests/integraciones/prueba_relevo.py
  for x in tests/correo/test_simulador.py tests/correo/prueba_*.py; do paso env SIN_NAVEGADOR=1 python3 "$x"; done
}
pantallas() {
  for x in estreno avisos visual mobile; do paso node "tests/$x.cjs"; done
  for x in presupuesto redactor; do paso python3 "tests/correo/prueba_$x.py" navegador; done
}

case ${1:-todo} in
  rapido) compilar; paso python3 smoke.py ;;
  recorrido) recorrido ;;
  pantallas) pantallas ;;
  todo) compilar; recorrido; pantallas ;;
  *) sed -n '2,8p' "$0"; exit 2 ;;
esac
printf '\nTodo en orden.\n'
