# Omaboot Architecture (Architecture A)

## Overview

Omaboot uses **Architecture A**: a small Linux kernel + initramfs boot manager rather than replacing the Qualcomm UEFI/ABL bootloader (`abl_a`).

On ARM64 handhelds such as the AYN Odin 2 Portal (SM8550, ROCKNIX ABL 1.1.8, FAT32 ESP on `sda17`, Btrfs root on `sda18`), Architecture A has three practical advantages:

1. **Zero brick risk during development**: Every build can be tested over USB with `fastboot boot omaboot.img` before installing anything to `/boot/KERNEL`.
2. **Full hardware reuse**: Mainline Linux already provides display (`CONFIG_DRM_MSM`, `CONFIG_DRM_FBDEV_EMULATION`), Btrfs (`CONFIG_BTRFS_FS`), gamepad/touch/button `evdev` drivers, USB gadget Ethernet (`192.168.77.2`), and `kexec` (`CONFIG_KEXEC`, `CONFIG_KEXEC_FILE`).
3. **Fast path for snapshots**: Booting the default `/@` subvolume or any Snapper snapshot (`/@/.snapshots/<N>/snapshot`) on the same kernel uses `mount` + `switch_root` directly without reloading a second kernel.

## Boot flow

```text
Device ABL (slot A, untouched)
  -> loads Android boot.img v0 (Linux kernel + Omaboot initramfs)
    -> mounts Btrfs top-level root read-only to scan @/.snapshots/*/info.xml
    -> mounts FAT32 ESP read-only to scan /boot/loader/entries/*.conf and /boot/KERNEL*
    -> renders DRM/KMS or /dev/fb0 menu with 8-bit smiley face monitor logo
    -> waits for countdown or evdev input (D-pad, Volume, Power, Touch, Keyboard)
      1. Default /@ or Snapper snapshot  -> mount subvol + switch_root /newroot /sbin/init
      2. Alternate kernel (BLS / ESP)    -> kexec_file_load + reboot(LINUX_REBOOT_CMD_KEXEC)
      3. USB RAM Recovery Shell          -> USB gadget 192.168.77.2 + recovery sshd
      4. Reboot / Power off              -> sync + reboot syscall
```

## Required kernel config

Verified built-in on the Odin 2 Portal `7.4.0-rc4-npu-ll-portal-clean+` kernel on 2026-12-15:

- `CONFIG_KEXEC_CORE=y`
- `CONFIG_KEXEC=y`
- `CONFIG_KEXEC_FILE=y`
- `CONFIG_DRM_MSM=y`
- `CONFIG_DRM_FBDEV_EMULATION=y`
- `CONFIG_FRAMEBUFFER_CONSOLE=y`
- `CONFIG_BTRFS_FS=y`

## Input mapping

All navigation works with hardware controls present at early boot:

| Action | Gamepad | Hardware keys | Keyboard |
|---|---|---|---|
| Move up | D-pad Up / Hat0Y `-1` | Volume Up | Up Arrow |
| Move down | D-pad Down / Hat0Y `+1` | Volume Down | Down Arrow |
| Boot selected | A (`BTN_SOUTH`) / Start | Power | Enter |
| Cancel / Back | B (`BTN_EAST`) | | Escape |
| Pause countdown | Any mapped key | Any mapped key | Space |
| USB recovery | Menu entry | Menu entry | `R` |

## Testing policy

- Desktop unit tests (`cargo test`) cover Snapper XML parsing, BLS/ESP discovery, `evdev` decoding, menu state transitions, boot execution plans, logo grid invariants, and offscreen PPM rendering.
- Never run live `uinput`, keyboard injection, ALSA, or PipeWire tests on an interactive desktop.
- Hardware tests on a physical handheld start with `fastboot boot` over USB and require explicit device-owner approval before modifying `/boot/KERNEL` or rebooting.
