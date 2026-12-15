<p align="center">
  <img src="assets/omaboot-logo.svg" width="192" alt="Omaboot 8-bit smiley face monitor logo" />
</p>

# Omaboot

**Omaboot** is an independent, MIT-licensed Linux boot manager written in Rust for ARM64 handhelds and Btrfs Snapper systems. It runs inside a Linux initramfs (Architecture A), renders a framebuffer/DRM boot menu navigable by gamepad, volume buttons, touchscreen, or keyboard, and boots your target system via fast `switch_root` or `kexec_file_load`.

## Screenshots

### 1080p Boot Menu (`--preview`)

![Omaboot 1920x1080 boot menu showing the 8-bit smiley face monitor logo, Btrfs Snapper snapshots, BLS kexec entry, USB recovery, and gamepad/hardware key legend](assets/screenshot-menu-1080p.png)

### Live Linux PID 1 Framebuffer (Headless QEMU `/dev/fb0`)

![Omaboot running as Linux PID 1 in QEMU on real /dev/fb0 discovering Btrfs Snapper snapshots from a GPT disk image](assets/screenshot-qemu-live.png)

## Features

- **Risk-free handheld testing**: Packages as an Android `boot.img` v0 (`pagesize=4096`) testable over `fastboot boot` without touching device firmware (`abl_a`).
- **Btrfs Snapper snapshot selection with writable RAM overlay**: Discovers `@/.snapshots/*/info.xml` entries, sorts newest-first, loads `overlay.ko` via `finit_module` when needed, and boots read-only snapshots with a writable `tmpfs` upper layer via `switch_root` without modifying the snapshot on disk.
- **Multi-kernel `kexec` support**: Discovers Boot Loader Specification (`/boot/loader/entries/*.conf`) entries and standalone ESP kernel images (`/boot/KERNEL*`) for `kexec_file_load` handoff.
- **Built-in USB RAM recovery**: Launches a USB gadget SSH recovery shell (`192.168.77.2`) straight from the boot menu.
- **Auto-theming and unified Plymouth splash**: Reads the active desktop `colors.toml` (`@home/*/.local/state/omarchy/current/theme/colors.toml` or `/boot/omaboot-theme.toml`) directly at boot to recolor both the UI and the 8-bit smiley face monitor, paints a matching handoff splash across `switch_root`, and ships a matching Plymouth theme + `theme-set.d` hook (`plymouth/`) for continuous boot and shutdown styling.
- **Zero external runtime dependencies**: Pure Rust `std` core binary with compiled-in 8x8 bitmap font, PNG writer, and original 8-bit smiley face monitor pixel-art sprite.

## Quick start (desktop)

```bash
# Run all unit and offscreen render tests
cargo test

# Render an offscreen 1920x1080 boot menu preview (PPM)
cargo run -- --preview preview.ppm --width 1920 --height 1080

# Inspect a dry-run boot plan against local fixture directories
cargo run -- --dry-run --scan-snapshots /path/to/snapshots --scan-boot /path/to/boot

# Cross-compile static musl binaries (uses Rust built-in rust-lld, no C cross-compiler)
cargo build --release --target x86_64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl

# Run end-to-end headless QEMU PID 1 test (real Linux kernel + GPT/Btrfs Snapper + fb0 + switch_root)
cargo build --release --target x86_64-unknown-linux-musl --example qemu_test_init
python3 scripts/test-qemu.py \
  --omaboot-bin target/x86_64-unknown-linux-musl/release/omaboot \
  --test-init-bin target/x86_64-unknown-linux-musl/release/examples/qemu_test_init

# Overlay Omaboot onto an existing Portal Android boot.img v0 for safe `fastboot boot` testing
python3 scripts/build-initramfs.py \
  --binary target/aarch64-unknown-linux-musl/release/omaboot \
  --overlay-bootimg /path/to/KERNEL.img \
  --extra-cmdline "omaboot.timeout=5 omaboot.rotate=90" \
  --output omaboot-portal.img
```

## Architecture

See [docs/architecture.md](docs/architecture.md) for the Architecture A boot flow, kernel requirements (`CONFIG_KEXEC`, `CONFIG_KEXEC_FILE`, `CONFIG_DRM_MSM`, `CONFIG_BTRFS_FS`), input map, and Portal `fastboot boot` packaging script (`scripts/build-portal-bootimg.py`).

## License

MIT. See [LICENSE](LICENSE).
