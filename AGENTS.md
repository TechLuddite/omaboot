# Working on Omaboot

## Product and branding boundary

Omaboot is an independent, MIT-licensed Linux boot manager built around a Linux
initramfs, framebuffer/DRM UI, Btrfs Snapper snapshot selection, and `kexec`
handoff (Architecture A).

- Use the name **Omaboot** and the original 8-bit smiley face monitor logo in
  `assets/omaboot-logo.svg` and `src/logo.rs`.
- Do not include third-party trademarked wordmarks, logos, or brand assets.
- Keep zero external runtime dependencies in the core `omaboot` binary where
  practical so offline initramfs cross-builds stay small and auditable.

## Device safety

- Test on ARM64 handhelds via `fastboot boot` first. Never flash `abl_a`,
  `abl_b`, or overwrite a working `/boot/KERNEL` without explicit owner
  approval and a verified backup.
- Never run live `uinput`, keyboard-injection, ALSA, or PipeWire tests on an
  interactive desktop. Run unit tests (`cargo test`), offscreen framebuffer
  renders (`omaboot --preview`), and isolated QEMU boot tests instead.
- Keep device dumps, private SSH keys, credentials, and machine-specific boot
  images out of Git.
