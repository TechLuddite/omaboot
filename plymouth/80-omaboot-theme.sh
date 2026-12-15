#!/bin/bash
# Omarchy theme-set.d hook: re-render Omaboot's Plymouth boot/shutdown splash
# sprites whenever the desktop theme changes. Passwordless (writes only to
# user-owned /var/lib/omaboot-plymouth).
set -euo pipefail

OMABOOT_BIN="${OMABOOT_BIN:-/usr/local/bin/omaboot}"
PLYMOUTH_ASSETS_DIR="${OMABOOT_PLYMOUTH_DIR:-/var/lib/omaboot-plymouth}"

[[ -x $OMABOOT_BIN ]] || exit 0
[[ -d $PLYMOUTH_ASSETS_DIR && -w $PLYMOUTH_ASSETS_DIR ]] || exit 0

COLORS_TOML=""
for candidate in \
  "$HOME/.local/state/omarchy/current/theme/colors.toml" \
  "$HOME/.config/omarchy/current/theme/colors.toml"; do
  if [[ -f $candidate ]]; then
    COLORS_TOML="$candidate"
    break
  fi
done

if [[ -n $COLORS_TOML ]]; then
  "$OMABOOT_BIN" --render-plymouth-dir "$PLYMOUTH_ASSETS_DIR" --colors-toml "$COLORS_TOML" >/dev/null 2>&1 || true
else
  "$OMABOOT_BIN" --render-plymouth-dir "$PLYMOUTH_ASSETS_DIR" >/dev/null 2>&1 || true
fi
