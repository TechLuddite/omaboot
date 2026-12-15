<p align="center">
  <img src="assets/omaboot-logo.svg" width="192" alt="Omaboot 8-bit smiley face monitor logo" />
</p>

# Omaboot

**Omaboot** is an independent, MIT-licensed Linux boot manager written in Rust for ARM64 handhelds and Btrfs Snapper systems. It runs inside a Linux initramfs (Architecture A), renders a framebuffer/DRM boot menu navigable by gamepad, volume buttons, touchscreen, or keyboard, and boots your target system via fast `switch_root` or `kexec_file_load`.

## Features

- **Risk-free handheld testing**: Packages as an Android `boot.img` v0 (`pagesize=4096`) testable over `fastboot boot` without touching device firmware (`abl_a`).
- **Btrfs Snapper snapshot selection**: Discovers `@/.snapshots/*/info.xml` entries, sorts newest-first, and boots any read-only snapshot directly with zero second-kernel boot delay via `switch_root`.
- **Multi-kernel `kexec` support**: Discovers Boot Loader Specification (`/boot/loader/entries/*.conf`) entries and standalone ESP kernel images (`/boot/KERNEL*`) for `kexec_file_load` handoff.
- **Built-in USB RAM recovery**: Launches a USB gadget SSH recovery shell (`192.168.77.2`) straight from the boot menu.
- **Zero external runtime dependencies**: Pure Rust `std` core binary with compiled-in 8x8 bitmap font and original 8-bit smiley face monitor pixel-art sprite.

## Quick start (desktop)

```bash
# Run all unit and offscreen render tests
cargo test

# Render an offscreen 1920x1080 boot menu preview (PPM)
cargo run -- --preview preview.ppm --width 1920 --height 1080

# Inspect a dry-run boot plan against local fixture directories
cargo run -- --dry-run --scan-snapshots /path/to/snapshots --scan-boot /path/to/boot

# Regenerate the 8-bit smiley face monitor SVG logo from src/logo.rs
cargo run -- --emit-logo-svg assets/omaboot-logo.svg --scale 8
```

## Architecture

See [docs/architecture.md](docs/architecture.md) for the Architecture A boot flow, kernel requirements (`CONFIG_KEXEC`, `CONFIG_KEXEC_FILE`, `CONFIG_DRM_MSM`, `CONFIG_BTRFS_FS`), input map, and Portal `fastboot boot` packaging script (`scripts/build-portal-bootimg.py`).

## License

MIT. See [LICENSE](LICENSE).
