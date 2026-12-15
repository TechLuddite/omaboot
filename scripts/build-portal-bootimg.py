#!/usr/bin/env python3
"""Package a Linux kernel+DTB and Omaboot initramfs into an Android boot.img v0.

Matches the Odin 2 Portal ROCKNIX ABL 1.1.8 layout (pagesize=4096,
kernel_offset=0x8000, ramdisk_offset=0x1000000, tags_offset=0x100) so the
resulting image can be tested risk-free via `fastboot boot`.
"""

import argparse
import hashlib
import pathlib
import struct
import sys

BOOT_MAGIC = b"ANDROID!"
PAGE_SIZE = 4096
BASE_ADDR = 0x00000000
KERNEL_OFFSET = 0x00008000
RAMDISK_OFFSET = 0x01000000
SECOND_OFFSET = 0x00000000
TAGS_OFFSET = 0x00000100
DEFAULT_OS_VERSION = 0x1A0001AA  # Android 13.0.0 / 2026-10 patch level (Qualcomm ABL v0)


def pad_to_page(data: bytes, page_size: int = PAGE_SIZE) -> bytes:
    rem = len(data) % page_size
    return data if rem == 0 else data + (b"\x00" * (page_size - rem))


def build_boot_image(
    kernel: bytes,
    ramdisk: bytes,
    cmdline: str,
    name: str = "",
    os_version: int = DEFAULT_OS_VERSION,
    second_addr: int = BASE_ADDR + SECOND_OFFSET,
) -> bytes:
    cmdline_bytes = cmdline.encode("ascii")
    if len(cmdline_bytes) > 511:
        raise ValueError("cmdline exceeds 511 ASCII bytes for Android boot.img v0")
    name_bytes = name.encode("ascii")[:15]

    sha = hashlib.sha1()
    sha.update(kernel)
    sha.update(struct.pack("<I", len(kernel)))
    sha.update(ramdisk)
    sha.update(struct.pack("<I", len(ramdisk)))
    sha.update(b"")
    sha.update(struct.pack("<I", 0))
    image_id = sha.digest().ljust(32, b"\x00")

    header = struct.pack(
        "<8s10I16s512s32s1024s",
        BOOT_MAGIC,
        len(kernel),
        BASE_ADDR + KERNEL_OFFSET,
        len(ramdisk),
        BASE_ADDR + RAMDISK_OFFSET,
        0,
        second_addr,
        BASE_ADDR + TAGS_OFFSET,
        PAGE_SIZE,
        0,  # header_version v0
        os_version,
        name_bytes.ljust(16, b"\x00"),
        cmdline_bytes.ljust(512, b"\x00"),
        image_id,
        b"\x00" * 1024,
    )
    return pad_to_page(header) + pad_to_page(kernel) + pad_to_page(ramdisk)


def main() -> int:
    parser = argparse.ArgumentParser(description="Build an Android boot.img v0 for Omaboot.")
    parser.add_argument("--kernel", required=True, type=pathlib.Path, help="Kernel Image (with appended DTB)")
    parser.add_argument("--ramdisk", required=True, type=pathlib.Path, help="Compressed initramfs cpio")
    parser.add_argument(
        "--cmdline",
        default="console=ttyMSM0,115200n8 earlycon root=PARTLABEL=OMARCHY_ROOT rw",
        help="Kernel command line",
    )
    parser.add_argument("--output", required=True, type=pathlib.Path, help="Output boot.img path")
    args = parser.parse_args()

    kernel_bytes = args.kernel.read_bytes()
    ramdisk_bytes = args.ramdisk.read_bytes()
    image = build_boot_image(kernel_bytes, ramdisk_bytes, args.cmdline)
    args.output.write_bytes(image)
    digest = hashlib.sha256(image).hexdigest()
    print(f"Wrote {args.output} ({len(image)} bytes, SHA256 {digest})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
