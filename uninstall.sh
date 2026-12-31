#!/usr/bin/env bash
# Quita naica de tu usuario en Linux o macOS, con sus ajustes.
set -euo pipefail
if [[ "$(uname)" == Darwin ]]; then
  rm -rf "$HOME/Library/Application Support/naica"
else
  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  rm -f "$data/applications/naica.desktop" "$data/icons/hicolor/"{scalable,16x16,22x22,24x24}/apps/naica.svg
  rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/naica"
fi
cargo uninstall --root "$HOME/.cargo" naica || true
echo "naica is uninstalled."
