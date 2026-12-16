#!/usr/bin/env python3
"""Offline public-tree audit for Omaboot.

Rejects tracked binary boot images, private keys, personal host paths, or
accidental bytecode/temp artifacts before commit or release.
"""

import pathlib
import re
import subprocess
import sys

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent

FORBIDDEN_EXTENSIONS = {
    ".img",
    ".cpio",
    ".gz",
    ".zst",
    ".ko",
    ".ppm",
    ".pyc",
    ".pem",
    ".key",
    ".p12",
}

FORBIDDEN_PATTERNS = [
    (re.compile(r"/home/[a-zA-Z0-9._-]+/"), "personal /home/<user>/ path"),
    (re.compile(r"/srv/projects/"), "local /srv/projects/ path"),
    (re.compile(r"BEGIN (?:OPENSSH|RSA|EC|PRIVATE) PRIVATE KEY"), "private key material"),
    (re.compile(r"\b172\.20\.\d+\.\d+\b"), "private LAN IP"),
    (re.compile(r"odin2portal\.local"), "machine-specific mDNS hostname"),
]

BINARY_EXTENSIONS = {".png", ".jpg", ".jpeg", ".webp", ".ico"}


def main() -> int:
    tracked = (
        subprocess.check_output(["git", "ls-files", "-z"], cwd=REPO_ROOT)
        .decode("utf-8")
        .split("\x00")
    )
    tracked = [p for p in tracked if p]

    failures = []
    for rel in tracked:
        path = REPO_ROOT / rel
        if any(rel.endswith(ext) for ext in FORBIDDEN_EXTENSIONS):
            failures.append(f"{rel}: forbidden tracked artifact extension")
            continue
        if path.suffix.lower() in BINARY_EXTENSIONS:
            continue
        if rel == "scripts/audit-public-tree.py":
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            failures.append(f"{rel}: unexpected binary or unreadable tracked file")
            continue
        for lineno, line in enumerate(text.splitlines(), start=1):
            for rx, label in FORBIDDEN_PATTERNS:
                if rx.search(line):
                    failures.append(f"{rel}:{lineno}: {label}")

    if failures:
        print("Public-tree audit FAILED:", file=sys.stderr)
        for item in failures:
            print(f"  - {item}", file=sys.stderr)
        return 1

    print(f"Public-tree audit passed: {len(tracked)} tracked files clean.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
