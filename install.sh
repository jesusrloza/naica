#!/usr/bin/env bash
# Instala naica en Linux o macOS para tu usuario; repítelo para actualizar. En Windows: install.ps1
set -euo pipefail
cd "$(dirname "$0")"
bin="$HOME/.cargo/bin/naica"
cargo install --locked --path . --root "$HOME/.cargo"
if [[ "$(uname)" == Darwin ]]; then
  echo "Done: run naica."
  exit
fi

data="${XDG_DATA_HOME:-$HOME/.local/share}"
icons="$data/icons/hicolor"
install -Dm644 assets/naica.svg "$icons/scalable/apps/naica.svg"
# En pequeño, el símbolo lleva menos detalle.
for size in 16 22 24; do
  install -Dm644 assets/naica-small.svg "$icons/${size}x$size/apps/naica.svg"
done
# GNOME solo relee los iconos si cambia la fecha de esta carpeta.
touch "$icons"
install -Dm644 naica.desktop "$data/applications/naica.desktop"
# La sesión gráfica no siempre tiene ~/.cargo/bin en el PATH.
sed -i "s|^Exec=.*|Exec=\"$bin\" %F|" "$data/applications/naica.desktop"
echo "Done: look for naica in your applications."
