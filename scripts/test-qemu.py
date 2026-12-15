#!/usr/bin/env python3
"""Headless QEMU integration test for Omaboot PID 1.

Builds an unprivileged GPT disk image with a real Btrfs partition (`PARTNAME=OMARCHY_ROOT`)
containing `/@` plus two Snapper snapshots (`@/.snapshots/1/snapshot` and
`@/.snapshots/2/snapshot`), boots the host x86_64 Linux kernel with the static
`x86_64-unknown-linux-musl` Omaboot initramfs under headless `qemu-system-x86_64`,
captures a live `/dev/fb0` QEMU screendump, and asserts:
  1. Omaboot starts as PID 1 and discovers `OMARCHY_ROOT` and both Snapper snapshots.
  2. Omaboot renders to real `/dev/fb0` (verified via QEMU screendump if `--screenshot` set).
  3. Omaboot mounts `/@` and executes native Rust `switch_root` into `/sbin/init`,
     which prints `OMABOOT_QEMU_SWITCH_ROOT_OK marker=default-root` and powers off cleanly.
"""

import argparse
import glob
import os
import pathlib
import shutil
import socket
import subprocess
import sys
import tempfile
import time


def find_host_kernel() -> pathlib.Path:
    uname_r = os.uname().release
    preferred = pathlib.Path(f"/usr/lib/modules/{uname_r}/vmlinuz")
    if preferred.is_file():
        return preferred
    candidates = sorted(glob.glob("/usr/lib/modules/*/vmlinuz"))
    if candidates:
        return pathlib.Path(candidates[-1])
    raise FileNotFoundError("no host vmlinuz found under /usr/lib/modules/*/vmlinuz")


def create_btrfs_gpt_disk(disk_path: pathlib.Path, test_init_bin: pathlib.Path, workdir: pathlib.Path) -> None:
    root_tree = workdir / "btrfs-tree"
    for sub in ("@", "@/.snapshots/1/snapshot", "@/.snapshots/2/snapshot"):
        (root_tree / sub / "sbin").mkdir(parents=True, exist_ok=True)
        (root_tree / sub / "etc").mkdir(parents=True, exist_ok=True)
        for d in ("dev", "proc", "sys", "run"):
            (root_tree / sub / d).mkdir(parents=True, exist_ok=True)
        init_dst = root_tree / sub / "sbin/init"
        shutil.copy2(test_init_bin, init_dst)
        init_dst.chmod(0o755)

    (root_tree / "@/etc/omaboot-test-marker").write_text("default-root\n")
    (root_tree / "@/.snapshots/1/snapshot/etc/omaboot-test-marker").write_text("snap-1\n")
    (root_tree / "@/.snapshots/2/snapshot/etc/omaboot-test-marker").write_text("snap-2\n")

    (root_tree / "@/.snapshots/1/info.xml").write_text(
        '<?xml version="1.0"?>\n'
        "<snapshot>\n"
        "  <type>single</type>\n"
        "  <num>1</num>\n"
        "  <date>2026-12-11 04:00:00</date>\n"
        "  <description>btrfs baseline</description>\n"
        "</snapshot>\n"
    )
    (root_tree / "@/.snapshots/2/info.xml").write_text(
        '<?xml version="1.0"?>\n'
        "<snapshot>\n"
        "  <type>pre</type>\n"
        "  <num>2</num>\n"
        "  <date>2026-12-15 01:00:00</date>\n"
        "  <description>before kernel test</description>\n"
        "</snapshot>\n"
    )

    # Create 128 MiB Btrfs partition image with real subvolumes (unprivileged).
    part_img = workdir / "root.btrfs"
    part_size_mib = 128
    with open(part_img, "wb") as f:
        f.truncate(part_size_mib * 1024 * 1024)

    subprocess.run(
        [
            "mkfs.btrfs",
            "-f",
            "-L",
            "OMARCHY_ROOT",
            "-r",
            str(root_tree),
            "-u",
            "rw:@",
            "-u",
            "ro:@/.snapshots/1/snapshot",
            "-u",
            "ro:@/.snapshots/2/snapshot",
            str(part_img),
        ],
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )

    # Wrap partition image in a GPT disk image with PARTNAME=OMARCHY_ROOT at 1 MiB offset.
    total_mib = part_size_mib + 2
    with open(disk_path, "wb") as f:
        f.truncate(total_mib * 1024 * 1024)

    sfdisk_script = (
        "label: gpt\n"
        "unit: sectors\n"
        f"start=2048, size={part_size_mib * 2048}, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name=OMARCHY_ROOT\n"
    )
    subprocess.run(
        ["sfdisk", str(disk_path)],
        input=sfdisk_script.encode("utf-8"),
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )

    # Copy Btrfs partition into sector 2048 (offset 1 MiB).
    with open(disk_path, "r+b") as dst, open(part_img, "rb") as src:
        dst.seek(2048 * 512)
        shutil.copyfileobj(src, dst)


def main() -> int:
    parser = argparse.ArgumentParser(description="Run headless QEMU integration test for Omaboot.")
    parser.add_argument("--omaboot-bin", required=True, type=pathlib.Path)
    parser.add_argument("--test-init-bin", required=True, type=pathlib.Path)
    parser.add_argument("--kernel", type=pathlib.Path, help="Optional x86_64 vmlinuz path")
    parser.add_argument("--screenshot", type=pathlib.Path, help="Optional path to save QEMU fb0 screendump PPM")
    parser.add_argument("--timeout", type=int, default=3, help="Omaboot menu countdown seconds")
    args = parser.parse_args()

    kernel = args.kernel or find_host_kernel()
    repo_root = pathlib.Path(__file__).resolve().parent.parent

    with tempfile.TemporaryDirectory(prefix="omaboot-qemu-") as tmp:
        work = pathlib.Path(tmp)
        initrd = work / "omaboot.cpio.gz"
        disk = work / "disk.img"
        mon_sock = work / "qemu-mon.sock"

        subprocess.run(
            [
                sys.executable,
                str(repo_root / "scripts/build-initramfs.py"),
                "--binary",
                str(args.omaboot_bin),
                "--output",
                str(initrd),
            ],
            check=True,
        )
        create_btrfs_gpt_disk(disk, args.test_init_bin, work)

        cmdline = (
            f"console=tty0 console=ttyS0,115200n8 rdinit=/init vga=0x318 "
            f"omaboot.timeout={args.timeout} panic=5"
        )
        qemu_cmd = [
            "qemu-system-x86_64",
            "-m",
            "512M",
            "-smp",
            "2",
            "-display",
            "none",
            "-vga",
            "std",
            "-no-reboot",
            "-kernel",
            str(kernel),
            "-initrd",
            str(initrd),
            "-append",
            cmdline,
            "-drive",
            f"file={disk},format=raw,if=virtio",
            "-serial",
            "stdio",
            "-monitor",
            f"unix:{mon_sock},server,nowait",
        ]
        if os.path.exists("/dev/kvm") and os.access("/dev/kvm", os.R_OK | os.W_OK):
            qemu_cmd.insert(1, "-enable-kvm")

        print(f"Booting headless QEMU with kernel {kernel}...")
        proc = subprocess.Popen(
            qemu_cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
        )

        output_lines = []
        dumped_screen = False
        deadline = time.monotonic() + 35.0
        assert proc.stdout is not None

        while time.monotonic() < deadline:
            line = proc.stdout.readline()
            if not line:
                if proc.poll() is not None:
                    break
                time.sleep(0.05)
                continue
            output_lines.append(line)
            if args.screenshot and not dumped_screen and "fb0 frame presented" in line:
                time.sleep(0.25)
                try:
                    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
                        s.settimeout(2.0)
                        s.connect(str(mon_sock))
                        s.sendall(f"screendump {args.screenshot}\n".encode("utf-8"))
                        time.sleep(0.35)
                        dumped_screen = args.screenshot.is_file()
                except OSError:
                    pass
            if "OMABOOT_QEMU_SWITCH_ROOT_OK" in line:
                break

        try:
            proc.wait(timeout=8)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()

        full_log = "".join(output_lines)
        for check_name, needle in [
            ("omaboot startup", "[omaboot] Omaboot "),
            ("root partition discovery", "discovered root=Some(\"/dev/vda1\")"),
            ("snapper snapshot discovery", "found 2 Snapper snapshot(s)"),
            ("menu lists snapshot #2", "[SNAP #2] Snapshot #2: before kernel test"),
            ("menu lists snapshot #1", "[SNAP #1] Snapshot #1: btrfs baseline"),
            ("btrfs mount", "mounted /dev/vda1 (btrfs"),
            ("switch_root target init", "OMABOOT_QEMU_SWITCH_ROOT_OK marker=default-root"),
        ]:
            if needle not in full_log:
                print(f"FAIL: missing {check_name} ({needle!r})", file=sys.stderr)
                print("--- QEMU LOG ---", file=sys.stderr)
                print(full_log, file=sys.stderr)
                return 1
            print(f"PASS: {check_name}")

        if args.screenshot:
            if not dumped_screen or not args.screenshot.is_file():
                print("FAIL: QEMU fb0 screendump missing", file=sys.stderr)
                return 1
            ppm = args.screenshot.read_bytes()
            nl1 = ppm.index(b"\n")
            nl2 = ppm.index(b"\n", nl1 + 1)
            nl3 = ppm.index(b"\n", nl2 + 1)
            rgb = ppm[nl3 + 1 :]
            # Verify Omaboot phosphor mint accent (#6ee7b7) is visibly drawn on real /dev/fb0.
            phosphor_hits = 0
            for i in range(0, len(rgb) - 2, 3):
                if rgb[i] == 0x6E and rgb[i + 1] == 0xE7 and rgb[i + 2] == 0xB7:
                    phosphor_hits += 1
            if phosphor_hits < 200:
                print(
                    f"FAIL: QEMU fb0 screendump missing Omaboot phosphor pixels (found {phosphor_hits})",
                    file=sys.stderr,
                )
                return 1
            print(f"PASS: QEMU fb0 visual pixels verified ({phosphor_hits} phosphor accent pixels)")

        return 0


if __name__ == "__main__":
    sys.exit(main())
