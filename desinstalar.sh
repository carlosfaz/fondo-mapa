#!/bin/sh
# Quita lo que puso instalar.sh. Tu fondo de XFCE nunca se modificó.
pkill -x fondo-mapa || true
rm -f "$HOME/.local/bin/fondo-mapa" "$HOME/.config/autostart/fondo-mapa.desktop"
rm -rf "$HOME/.local/share/fondo-mapa"
echo "Desinstalado."
