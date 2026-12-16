# Security

Please report security issues privately through GitHub's
[private vulnerability reporting](https://github.com/TechLuddite/omaboot/security/advisories/new)
rather than opening a public issue.

## Scope

Omaboot runs as PID 1 in an early-boot initramfs with root privileges before the
main operating system starts. Security-relevant areas include:

- Block device discovery, read-only Btrfs/ESP probing, and `mount` / `switch_root` handling (`src/runtime.rs`, `src/sys.rs`).
- Kernel module loading (`finit_module` for bundled `overlay.ko`) and `kexec_file_load` / Android `boot.img` v0 parsing (`src/bootimg.rs`, `src/bls.rs`).
- Snapper XML and `colors.toml` parsing on untrusted or corrupted filesystem inputs (`src/snapper.rs`, `src/theme.rs`).
- Plymouth theme asset updates (`/var/lib/omaboot-plymouth`) and the non-master DRM handoff helper (`plymouth/omaboot-plymouth-handoff`).

Omaboot does not replace verified boot (`AVB`/`vbmeta`) or Secure Boot enforcement. On unlocked ARM64 handhelds it relies on the device's physical possession model and optional USB recovery isolation.
