# Contributing

Contributions, bug reports, and device bring-up notes are welcome.

## Reporting a problem

Open an issue with:

- Target hardware, display panel geometry (physical resolution and rotation), and kernel release (`uname -r`).
- Relevant boot command line (`omaboot.*` options) and `/run/omaboot/boot.log` with any personal details removed.
- What you expected and what happened.

Do not attach raw device images, partition dumps, private keys, or screenshots containing personal information.

## Making changes

1. Keep each pull request focused on one concern.
2. Keep the core `omaboot` binary free of external runtime crates unless there is a clear, discussed reason, so offline initramfs cross-builds stay small and auditable.
3. Do not add third-party trademarked logos, wordmarks, or brand assets.
4. Distinguish automated desktop/QEMU test results from physical hardware checks in your PR description.
5. Never run live `uinput`, keyboard-injection, ALSA, or PipeWire tests on an interactive desktop.

## Required local checks

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release --target x86_64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
python3 scripts/audit-public-tree.py
```

When changing PID 1 initramfs, Btrfs, `overlayfs`, or framebuffer behavior, also run the headless QEMU integration suite (`scripts/test-qemu.py`).
