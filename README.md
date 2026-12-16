<p align="center">
  <img src="assets/omaboot-logo.svg" width="192" alt="Omaboot 8-bit smiley face monitor logo" />
</p>

# Omaboot

Omaboot is an independent, MIT-licensed Linux boot manager written in zero-dependency Rust for ARM64 handhelds and Btrfs Snapper systems. It runs as PID 1 inside an initramfs (Architecture A), renders a framebuffer boot menu navigable by gamepad, hardware keys, touchscreen, or keyboard, and boots your target system through fast `switch_root` or `kexec_file_load`.

Omaboot is an independent project and is not affiliated with or endorsed by Omarchy or the Omacom Foundation.

## Screenshots

### 1080p Boot Menu (`--preview`)

![Omaboot 1920x1080 boot menu showing the 8-bit smiley face monitor logo, Btrfs Snapper snapshots, BLS kexec entry, USB recovery, and hardware key legend](assets/screenshot-menu-1080p.png)

### Live `colors.toml` Auto-Theming (Dark and Light)

Rendered directly by `omaboot --preview --colors-toml` across `tokyo-night` (top left), `kanagawa` (top right), `ristretto` (bottom left), and `catppuccin-latte` (bottom right). Both the UI and the 8-bit smiley face monitor recolor automatically at boot.

![Omaboot 2x2 theme comparison showing tokyo-night, kanagawa, ristretto, and catppuccin-latte palettes](assets/screenshot-themes-grid.png)

### Matching Plymouth Boot and Shutdown Splashes

Generated directly by `omaboot --render-plymouth-dir` (`tokyo-night` boot splash on the left, `ristretto` shutdown splash on the right) and updated automatically on theme switch without `sudo`.

![Omaboot Plymouth boot and shutdown splash cards in tokyo-night and ristretto palettes](assets/screenshot-splash-pair.png)

### Live Linux PID 1 Framebuffer (Headless QEMU `/dev/fb0`)

Captured from a real Linux kernel running Omaboot as PID 1 inside QEMU against a GPT disk with Btrfs `@` and read-only Snapper snapshots.

![Omaboot running as Linux PID 1 in QEMU on real /dev/fb0 discovering Btrfs Snapper snapshots from a GPT disk image](assets/screenshot-qemu-live.png)

## Capabilities

- Risk-free handheld bring-up: packages as an Android `boot.img` v0 (`pagesize=4096`) testable over `fastboot boot` without touching device firmware (`abl_a`).
- Btrfs Snapper selection with writable RAM overlay: discovers `@/.snapshots/*/info.xml` newest first, loads bundled `overlay.ko` via `finit_module` when needed, and boots read-only snapshots with a writable `tmpfs` upper layer via `switch_root` while leaving the on-disk snapshot untouched.
- Multi-kernel `kexec` support: discovers Boot Loader Specification (`/boot/loader/entries/*.conf`) entries and standalone ESP kernel images (`/boot/KERNEL*`) for `kexec_file_load` handoff.
- Built-in USB RAM recovery: launches an in-ramdisk USB gadget SSH shell (`192.168.77.2`) straight from the boot menu.
- Direct `colors.toml` auto-theming and Plymouth handoff: reads `@home/*/.local/state/omarchy/current/theme/colors.toml` (or `/boot/omaboot-theme.toml`) directly at boot, holds `KD_GRAPHICS` across `switch_root`, and ships a matching Plymouth theme, passwordless `theme-set.d` hook, and non-master DRM fd handoff helper (`plymouth/`).
- Zero external runtime crates: pure Rust `std` binary with built-in 8x8 ASCII bitmap font, PNG encoder, and original 24x22 8-bit smiley face monitor artwork.

## Controls

| Action | Gamepad | Hardware keys | Keyboard |
|---|---|---|---|
| Move up | D-pad Up / Hat0Y `-1` | Volume Up | Up Arrow |
| Move down | D-pad Down / Hat0Y `+1` | Volume Down | Down Arrow |
| Boot selected | A (`BTN_SOUTH`) / Start | Power | Enter |
| Cancel / Back | B (`BTN_EAST`) | | Escape |
| Pause countdown | Any mapped key | Any mapped key | Space |
| USB recovery | Menu entry | Menu entry | `R` |

Touchscreen taps map directly onto menu rows.

## Kernel command line options

| Parameter | Default | Description |
|---|---|---|
| `omaboot.root=<PARTNAME\|/dev/...>` | `OMARCHY_ROOT` | GPT partition name or block device for the Btrfs root |
| `omaboot.boot=<PARTNAME\|/dev/...>` | `OMARCHY_BOOT` | GPT partition name or block device for the FAT32 ESP |
| `omaboot.subvol=<subvol>` | `/@` | Default Btrfs subvolume booted by entry `0` |
| `omaboot.timeout=<seconds>` | `3` | Auto-boot countdown in seconds (`0` disables timeout) |
| `omaboot.select=<index>` | `0` | Initial highlighted menu row |
| `omaboot.rotate=<0\|90\|180\|270>` | `0` | Counter-clockwise rotation for portrait handheld panels |
| `omaboot.init=<path>` | `/sbin/init` | Init binary executed inside `/newroot` |
| `omaboot.recovery=1` | off | Skip the menu and jump straight into `/bootstrap-init` |
| `omaboot.console_input=1` | off | Accept serial `/dev/console` input alongside `evdev` |
| `quiet` | off | Suppress `/dev/console` boot lines while keeping `/run/omaboot/boot.log` |

## Quick start (desktop and QEMU)

Requires Rust with `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` targets installed (cross-linking uses Rust's built-in `rust-lld` with no C cross-compiler).

```bash
# Run all unit, theme, PNG, and offscreen render tests
cargo test

# Render an offscreen 1920x1080 boot menu preview (optional --colors-toml)
cargo run -- --preview preview.ppm --width 1920 --height 1080

# Inspect a dry-run boot plan against local fixture directories
cargo run -- --dry-run --scan-snapshots /path/to/snapshots --scan-boot /path/to/boot

# Cross-compile static musl release binaries
cargo build --release --target x86_64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl

# Run end-to-end headless QEMU PID 1 test (default-root + writable snapshot-overlay)
cargo build --release --target x86_64-unknown-linux-musl --example qemu_test_init
python3 scripts/test-qemu.py \
  --omaboot-bin target/x86_64-unknown-linux-musl/release/omaboot \
  --test-init-bin target/x86_64-unknown-linux-musl/release/examples/qemu_test_init
```

## Packaging for an ARM64 handheld (`fastboot boot`)

Overlay Omaboot onto an existing Android `boot.img` v0 while preserving the base kernel, DTB, BusyBox tools, and `/bootstrap-init` recovery path:

```bash
python3 scripts/build-initramfs.py \
  --binary target/aarch64-unknown-linux-musl/release/omaboot \
  --overlay-bootimg /path/to/KERNEL.img \
  --overlay-module /path/to/overlay.ko \
  --quiet-boot \
  --extra-cmdline "omaboot.timeout=3 omaboot.rotate=90" \
  --output omaboot-handheld.img

# Test from RAM first without modifying internal storage
fastboot boot omaboot-handheld.img
```

## Plymouth theme and auto-update hook

To keep boot and shutdown screens styled to match your active desktop theme with zero console flash before the Wayland compositor starts:

```bash
sudo plymouth/install-plymouth.sh <desktop-user> target/aarch64-unknown-linux-musl/release/omaboot
```

This installs `/usr/share/plymouth/themes/omaboot`, configures `/var/lib/omaboot-plymouth` owned by `<desktop-user>`, installs `~/.config/omarchy/hooks/theme-set.d/80-omaboot-theme.sh` so theme switches re-render PNG assets without `sudo`, and enables `/usr/local/libexec/omaboot-plymouth-handoff` on `plymouth-quit.service`.

## Hardware verification status

Verified on 2026-12-15 on an AYN Odin 2 Portal (SM8550, ROCKNIX ABL 1.1.8, mainline Linux `7.4.0-rc4`, Btrfs + Snapper):

- RAM `fastboot boot` and internal `/boot/KERNEL` boot into `/@`
- Writable RAM `overlayfs` boot of read-only Snapper snapshot `#1`
- Hardware D-pad, `A` button, and timeout navigation
- USB RAM recovery (`192.168.77.2`)
- Live dark auto-theming across `ristretto`, `tokyo-night`, and `kanagawa`
- Zero-console-text handoff through Plymouth and into Hyprland plus clean shutdown splash

## Documentation and project files

- [docs/architecture.md](docs/architecture.md): Architecture A boot flow, `overlayfs` snapshot design, Plymouth DRM handoff, and kernel config requirements
- [CHANGELOG.md](CHANGELOG.md): Release history and verified test coverage
- [CONTRIBUTING.md](CONTRIBUTING.md): Contribution rules, required local checks, and desktop testing safety rules
- [SECURITY.md](SECURITY.md): Security boundary and private reporting instructions
- [CREDITS.md](CREDITS.md): Linux interfaces, formats, and original artwork notes
- [LICENSE](LICENSE): MIT license
