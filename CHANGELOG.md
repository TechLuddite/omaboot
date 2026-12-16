# Changelog

All notable changes to Omaboot are documented in this file.

## [0.1.0] (2026-12-15)

Initial public release of Omaboot (Architecture A Linux DRM/KMS and `kexec` boot manager in Rust).

### Added

- Zero-dependency Rust PID 1 initramfs runtime (`src/runtime.rs`, `src/sys.rs`) supporting static `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` builds via `rust-lld` with no C cross-compiler.
- Original 24x22 8-bit smiley face CRT monitor logo in `src/logo.rs` and `assets/omaboot-logo.svg`.
- Stride- and rotation-aware `/dev/fb0` framebuffer renderer (`src/fbdev.rs`, `src/render.rs`, `src/font.rs`) with portrait handheld panel rotation (`omaboot.rotate=90|180|270`), synchronous DRM `fb_write` flush, and `KD_GRAPHICS` splash retention across `switch_root`.
- Btrfs Snapper `@/.snapshots/*/info.xml` discovery (`src/snapper.rs`) and writable RAM `overlayfs` booting for read-only snapshots (`finit_module` loading of bundled `overlay.ko` plus RAM `/etc/fstab` root entry patching).
- Boot Loader Specification (`/boot/loader/entries/*.conf`) and standalone ESP Android `boot.img` v0 discovery and extraction (`src/bls.rs`, `src/bootimg.rs`) for `kexec_file_load`.
- Non-blocking multiplexed `evdev` and optional serial console input (`src/evdev.rs`, `src/input.rs`) for handheld gamepads, volume/power keys, keyboards, and touchscreen row hit-testing.
- Live `colors.toml` auto-theming (`src/theme.rs`) reading `@home/*/.local/state/omarchy/current/theme/colors.toml` directly from mounted Btrfs top-level root (or `/boot/omaboot-theme.toml`), recoloring both UI and 8-bit monitor for dark and light themes.
- Built-in zero-dependency PNG encoder (`src/png.rs`) and matching Plymouth theme (`plymouth/`) with portrait pre-rotated sprites, passwordless `theme-set.d` hook, and non-master DRM fd handoff helper (`omaboot-plymouth-handoff`).
- Android `boot.img` v0 packer (`scripts/build-portal-bootimg.py`), initramfs/overlay builder with `--quiet-boot` (`scripts/build-initramfs.py`), and dual-scenario headless QEMU PID 1 integration harness (`scripts/test-qemu.py`).

### Verified

- Desktop: `cargo test` (29/29), `cargo clippy --all-targets -- -D warnings`, static `x86_64` and `aarch64` musl release builds, and headless QEMU (`default-root` + `snapshot-overlay`, 11/11 checks).
- Reference hardware (AYN Odin 2 Portal, SM8550, Linux `7.4.0-rc4`, Btrfs + Snapper): verified RAM `fastboot boot` and internal `/boot/KERNEL` boot for default `/@`, writable `overlayfs` Snapper snapshot `#1`, USB RAM recovery (`192.168.77.2`), live dark theme switching (`ristretto`, `tokyo-night`, `kanagawa`), and zero-console-text handoff into Hyprland.
