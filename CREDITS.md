# Credits

Omaboot is an independent MIT-licensed project written in Rust with zero external crate dependencies.

## Standards and Linux interfaces

- **Linux kernel**: `fbdev`, DRM/KMS, `evdev`, `Btrfs`, `overlayfs`, `finit_module`, `switch_root`, and `kexec_file_load`.
- **Snapper**: Btrfs `@/.snapshots/*/info.xml` snapshot metadata format.
- **Boot Loader Specification (UAPI Group)**: `/boot/loader/entries/*.conf` boot entry specification.
- **Android Boot Image v0**: AOSP `bootimg.h` header format used by Qualcomm ABL and ARM64 handheld bootloaders.
- **Plymouth**: `script` theme engine for continuous post-`switch_root` boot and shutdown splashes.
- **Omarchy `colors.toml` format**: supported as an optional input file format for automatic theme color matching. Omaboot is an independent project and is not affiliated with or endorsed by Omarchy or the Omacom Foundation.

## Artwork and font

- The 24x22 8-bit smiley face monitor logo (`src/logo.rs`, `assets/omaboot-logo.svg`) is original MIT-licensed artwork created for Omaboot.
- The 8x8 ASCII bitmap glyphs in `src/font.rs` follow standard 8x8 monochrome console bitmap conventions for ASCII 32..=126.
