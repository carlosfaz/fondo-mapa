#!/bin/sh
# Instala para el usuario actual. Con --autoarranque se inicia con la sesión.
set -e
cd "$(dirname "$(readlink -f "$0")")"
PAQUETES="build-essential libgl-dev libx11-dev libxrandr-dev libxext-dev zlib1g-dev"

falta=""
command -v cargo >/dev/null || falta="$falta cargo(https://rustup.rs)"
command -v cc >/dev/null || falta="$falta cc"
if [ -n "$falta" ]; then
  echo "Falta:$falta"
  echo "En Debian/Ubuntu: sudo apt install $PAQUETES"
  exit 1
fi
if ! cargo build --release; then
  echo "No compiló. En Debian/Ubuntu: sudo apt install $PAQUETES"
  exit 1
fi
install -Dm755 target/release/fondo-mapa "$HOME/.local/bin/fondo-mapa"
mkdir -p "$HOME/.local/share/fondo-mapa"
cp assets/mapa.bin.gz assets/relieve.pgm.gz assets/letras.pgm.gz "$HOME/.local/share/fondo-mapa/"
# -n: no pisa los ajustes que ya hayas cambiado
cp -n assets/fondo-mapa.conf "$HOME/.local/share/fondo-mapa/"
if [ "$1" = "--autoarranque" ]; then
  mkdir -p "$HOME/.config/autostart"
  printf '[Desktop Entry]\nType=Application\nName=Fondo Mapa\nExec="%s"\n' "$HOME/.local/bin/fondo-mapa" > "$HOME/.config/autostart/fondo-mapa.desktop"
  echo "Arrancará al iniciar sesión."
fi
if [ -z "$DISPLAY" ]; then
  echo "Instalado. No hay sesión gráfica: ábrelo desde el escritorio."
  exit 0
fi
if pgrep -x fondo-giro >/dev/null; then
  echo "Aviso: fondo-giro también está en marcha y se verá según cuál esté encima. Para dejar solo fondo-mapa: pkill -x fondo-giro"
fi
pkill -x fondo-mapa || true
for i in 1 2 3 4 5 6 7 8 9 10; do pgrep -r R,S,D -x fondo-mapa >/dev/null || break; sleep 0.1; done
setsid -f "$HOME/.local/bin/fondo-mapa" >/dev/null 2>&1
echo "En marcha: cambia de área de trabajo y verás el vuelo. Parar: pkill -x fondo-mapa"
echo "Ajustes: $HOME/.local/share/fondo-mapa/fondo-mapa.conf (se leen al arrancar)"
