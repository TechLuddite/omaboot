#!/bin/bash
# Install the Omaboot Plymouth theme and passwordless Omarchy theme-set hook.
# Run as root on the target Linux machine.
set -euo pipefail

USER_NAME="${1:-${SUDO_USER:-}}"
if [[ -z $USER_NAME ]]; then
  echo "Usage: sudo $0 <desktop-user> [omaboot-binary]" >&2
  exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OMABOOT_SRC="${2:-/usr/local/bin/omaboot}"
USER_HOME="$(getent passwd "$USER_NAME" | cut -d: -f6)"
ASSET_DIR="/var/lib/omaboot-plymouth"
THEME_DIR="/usr/share/plymouth/themes/omaboot"

if [[ -f $OMABOOT_SRC && $OMABOOT_SRC != "/usr/local/bin/omaboot" ]]; then
  install -m 0755 "$OMABOOT_SRC" /usr/local/bin/omaboot
fi

install -d -m 0755 "$THEME_DIR"
install -m 0644 "$SCRIPT_DIR/omaboot.plymouth" "$THEME_DIR/omaboot.plymouth"
install -m 0644 "$SCRIPT_DIR/omaboot.script" "$THEME_DIR/omaboot.script"

install -d -o "$USER_NAME" -g "$USER_NAME" -m 0755 "$ASSET_DIR"

HOOK_DIR="$USER_HOME/.config/omarchy/hooks/theme-set.d"
install -d -o "$USER_NAME" -g "$USER_NAME" -m 0755 "$HOOK_DIR"
install -o "$USER_NAME" -g "$USER_NAME" -m 0755 "$SCRIPT_DIR/80-omaboot-theme.sh" "$HOOK_DIR/80-omaboot-theme.sh"

# Render initial themed PNGs as the desktop user.
su - "$USER_NAME" -c "$HOOK_DIR/80-omaboot-theme.sh"

# Back up and switch /etc/plymouth/plymouthd.conf to Theme=omaboot.
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
BACKUP_DIR="$USER_HOME/.local/state/omaboot-plymouth/$STAMP"
install -d -o "$USER_NAME" -g "$USER_NAME" -m 0755 "$BACKUP_DIR"
if [[ -f /etc/plymouth/plymouthd.conf ]]; then
  cp -a /etc/plymouth/plymouthd.conf "$BACKUP_DIR/plymouthd.conf.bak"
  chown "$USER_NAME:$USER_NAME" "$BACKUP_DIR/plymouthd.conf.bak"
fi

cat > /etc/plymouth/plymouthd.conf <<'EOF'
[Daemon]
Theme=omaboot
ShowDelay=0
EOF

# Install DRM-hold handoff helper so Plymouth stays active across autologin
# and avoids a drm_lastclose console flash before the Wayland compositor starts.
USER_UID="$(id -u "$USER_NAME")"
install -d -m 0755 /usr/local/libexec
install -m 0755 "$SCRIPT_DIR/omaboot-plymouth-handoff" /usr/local/libexec/omaboot-plymouth-handoff

install -d -m 0755 /etc/systemd/system/plymouth-quit.service.d
cat > /etc/systemd/system/plymouth-quit.service.d/10-omaboot-retain.conf <<EOF
[Service]
Type=simple
RemainAfterExit=no
ExecStart=
ExecStart=-/usr/local/libexec/omaboot-plymouth-handoff $USER_UID
EOF

install -d -m 0755 /etc/systemd/system/plymouth-quit-wait.service.d
cat > /etc/systemd/system/plymouth-quit-wait.service.d/10-omaboot-nowait.conf <<'EOF'
[Service]
ExecStart=
ExecStart=/usr/bin/true
EOF

systemctl daemon-reload 2>/dev/null || true

echo "Installed Omaboot Plymouth theme, DRM handoff helper, and theme-set hook for $USER_NAME."
