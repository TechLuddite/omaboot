#!/usr/bin/env python3
"""Build an Omaboot initramfs (.cpio.gz) or overlay Omaboot onto a Portal boot.img v0.

Modes:
  1. Standalone initramfs:
     build-initramfs.py --binary target/x86_64-unknown-linux-musl/release/omaboot \
                        --output initramfs.cpio.gz

  2. Overlay onto an existing proven Portal Android boot.img v0 (preserves kernel+DTB,
     BusyBox, /bootstrap-init USB RAM recovery, and kernel cmdline; installs omaboot as /init):
     build-initramfs.py --binary target/aarch64-unknown-linux-musl/release/omaboot \
                        --overlay-bootimg /path/to/KERNEL.7.4-rc4-npu-ll-btrfs.img \
                        --output omaboot-portal.img
"""

import argparse
import gzip
import hashlib
import os
import pathlib
import shutil
import struct
import subprocess
import sys
import tempfile

import importlib.util

_BOOTIMG_SPEC = importlib.util.spec_from_file_location(
    "build_portal_bootimg",
    pathlib.Path(__file__).resolve().parent / "build-portal-bootimg.py",
)
assert _BOOTIMG_SPEC and _BOOTIMG_SPEC.loader
bootimg_lib = importlib.util.module_from_spec(_BOOTIMG_SPEC)
_BOOTIMG_SPEC.loader.exec_module(bootimg_lib)


def parse_boot_img_v0(data: bytes):
    if len(data) < 576 or data[:8] != b"ANDROID!":
        raise ValueError("input is not an Android boot.img v0")
    (
        _magic,
        ksize,
        _kaddr,
        rsize,
        _raddr,
        _ssize,
        saddr,
        _tags,
        page_size,
        hdr_ver,
        os_ver,
        name_raw,
        cmdline_raw,
    ) = struct.unpack("<8s10I16s512s", data[:576])
    if hdr_ver != 0:
        raise ValueError(f"unsupported header version {hdr_ver}")

    def align(n: int) -> int:
        return ((n + page_size - 1) // page_size) * page_size

    k_off = page_size
    r_off = k_off + align(ksize)
    kernel = data[k_off : k_off + ksize]
    ramdisk = data[r_off : r_off + rsize]
    cmdline = cmdline_raw.split(b"\x00", 1)[0].decode("ascii", "replace")
    name = name_raw.split(b"\x00", 1)[0].decode("ascii", "replace")
    return kernel, ramdisk, cmdline, name, os_ver, saddr


def pack_cpio_gz(root_dir: pathlib.Path, out_path: pathlib.Path) -> bytes:
    # Use find -print0 so directory symlinks (bin -> usr/bin, sbin -> usr/sbin, lib -> usr/lib)
    # are preserved faithfully in the newc cpio archive.
    names = subprocess.check_output(["find", ".", "-print0"], cwd=root_dir)
    cpio_proc = subprocess.run(
        ["cpio", "--quiet", "--null", "-H", "newc", "-o", "--owner=0:0"],
        cwd=root_dir,
        input=names,
        capture_output=True,
        check=True,
    )
    gz_bytes = gzip.compress(cpio_proc.stdout, compresslevel=6, mtime=0)
    out_path.write_bytes(gz_bytes)
    return gz_bytes


def stage_overlay_module(root: pathlib.Path, mod_path: pathlib.Path) -> None:
    if (root / "lib").is_symlink():
        mod_dir = root / "usr/lib/modules"
    else:
        mod_dir = root / "lib/modules"
    mod_dir.mkdir(parents=True, exist_ok=True)
    dst = mod_dir / "overlay.ko"
    if mod_path.suffix == ".zst":
        raw = subprocess.check_output(["zstd", "-dc", str(mod_path)])
        dst.write_bytes(raw)
    else:
        shutil.copy2(mod_path, dst)
    dst.chmod(0o644)


def build_standalone(
    binary: pathlib.Path,
    out_path: pathlib.Path,
    overlay_module: pathlib.Path | None,
) -> None:
    with tempfile.TemporaryDirectory(prefix="omaboot-initrd-") as tmp:
        root = pathlib.Path(tmp)
        for d in ("dev", "proc", "sys", "run", "newroot"):
            (root / d).mkdir(parents=True, exist_ok=True)
        init_dst = root / "init"
        shutil.copy2(binary, init_dst)
        init_dst.chmod(0o755)
        if overlay_module:
            stage_overlay_module(root, overlay_module)
        gz = pack_cpio_gz(root, out_path)
        sha = hashlib.sha256(gz).hexdigest()
        print(f"Wrote standalone initramfs {out_path} ({len(gz)} bytes, SHA256 {sha})")


def build_overlay(
    binary: pathlib.Path,
    base_bootimg: pathlib.Path,
    out_path: pathlib.Path,
    extra_cmdline: str,
    overlay_module: pathlib.Path | None,
    quiet_boot: bool,
) -> None:
    raw_img = base_bootimg.read_bytes()
    kernel, ramdisk_gz, cmdline, name, os_ver, saddr = parse_boot_img_v0(raw_img)
    if ramdisk_gz[:2] != b"\x1f\x8b":
        raise ValueError("expected gzip-compressed ramdisk inside base boot.img")
    cpio_raw = gzip.decompress(ramdisk_gz)

    with tempfile.TemporaryDirectory(prefix="omaboot-overlay-") as tmp:
        root = pathlib.Path(tmp)
        subprocess.run(
            ["cpio", "--quiet", "-idm", "--no-absolute-filenames"],
            cwd=root,
            input=cpio_raw,
            check=True,
        )
        old_init = root / "init"
        if old_init.exists():
            shutil.move(str(old_init), str(root / "init.legacy"))
        shutil.copy2(binary, old_init)
        old_init.chmod(0o755)
        if overlay_module:
            stage_overlay_module(root, overlay_module)

        ramdisk_out = root.parent / "ramdisk.cpio.gz"
        new_ramdisk = pack_cpio_gz(root, ramdisk_out)

    tokens = cmdline.split()
    if quiet_boot:
        tokens = [t for t in tokens if not t.startswith("loglevel=") and t != "quiet"]
        tokens.extend(
            [
                "quiet",
                "loglevel=0",
                "logo.nologo",
                "vt.global_cursor_default=0",
                "rd.udev.log_level=3",
                "systemd.show_status=false",
                "splash",
            ]
        )
    if extra_cmdline:
        tokens.extend(extra_cmdline.split())
    final_cmdline = " ".join(tokens)
    new_boot = bootimg_lib.build_boot_image(
        kernel,
        new_ramdisk,
        final_cmdline,
        name=name,
        os_version=os_ver,
        second_addr=saddr,
    )
    out_path.write_bytes(new_boot)
    sha = hashlib.sha256(new_boot).hexdigest()
    print(f"Wrote overlay boot.img {out_path} ({len(new_boot)} bytes, SHA256 {sha})")
    print(f"cmdline: {final_cmdline}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Build Omaboot initramfs or Portal overlay boot.img.")
    parser.add_argument("--binary", required=True, type=pathlib.Path, help="Static omaboot ELF binary")
    parser.add_argument("--overlay-bootimg", type=pathlib.Path, help="Existing Portal Android boot.img v0")
    parser.add_argument("--overlay-module", type=pathlib.Path, help="Optional overlay.ko or overlay.ko.zst for read-only snapshot boot")
    parser.add_argument("--quiet-boot", action="store_true", help="Suppress Tux logo and kernel console lines (quiet loglevel=0 logo.nologo splash)")
    parser.add_argument("--extra-cmdline", default="", help="Extra kernel cmdline parameters")
    parser.add_argument("--output", required=True, type=pathlib.Path, help="Output file path")
    args = parser.parse_args()

    if not args.binary.is_file():
        print(f"Missing omaboot binary: {args.binary}", file=sys.stderr)
        return 1

    if args.overlay_bootimg:
        build_overlay(args.binary, args.overlay_bootimg, args.output, args.extra_cmdline, args.overlay_module, args.quiet_boot)
    else:
        build_standalone(args.binary, args.output, args.overlay_module)
    return 0


if __name__ == "__main__":
    sys.exit(main())
