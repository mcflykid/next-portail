#!/usr/bin/env python3
"""Exercise offline reproducibility and rejection of altered data on a temporary copy."""
import argparse
import hashlib
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
SOURCES = "36b766d8b177c258fb621fe93cf2f6eddfdccdd82ff4adb751f2d0b57b40fdd3"
ALPINE = "d23ed663c769c640c2a30ecea7e3d9f9313b6b1b666a943efa5687f9beb27a88"
GO = "b61ef67bff95d57a38b1e14abf873407944bebace21c0a7a3a6e96158f82d8e1"


def verify(path, expected):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    if digest.hexdigest() != expected:
        raise SystemExit("Incorrect SHA-256")


def run(expected, *params):
    cmd = [sys.executable, "-B", "-I", str(HERE / "assemble.py"), *map(str, params)]
    result = subprocess.run(cmd, capture_output=True, check=False)
    if result.returncode != expected or (expected == 1 and not result.stderr.startswith(b"Rejected:")):
        raise SystemExit("Unexpected result from assemble.py")


def mutations(archive):
    with tarfile.open(archive, mode="r:") as contents:
        offsets = {name: contents.getmember(name).offset_data for name in (
            "aports/main/busybox/busyboxconfig", "aports/main/busybox/APKBUILD",
            "aports/main/busybox/busybox.trigger", "aports/main/ca-certificates/ca-certificates.trigger",
            "distfiles/apk-tools-v3.0.9.tar.gz", "distfiles/busybox-1.37.0.tar.bz2",
            "distfiles/utmps-0.1.3.2.tar.gz", "distfiles/skalibs-2.14.5.0.tar.gz",
            "aports/main/utmps/APKBUILD", "aports/main/skalibs/APKBUILD",
            "build.tsv", "alpine.lock.json", "licenses/MPL-2.0.txt", "NOTICE.txt", "SHA256SUMS")}
        link = contents.getmember("aports/main/alpine-baselayout/alpine-baselayout.post-upgrade")
        offsets["symlink"] = link.offset + 157
        offsets["padding"] = archive.stat().st_size - 1
    for name, pos in offsets.items():
        with archive.open("r+b") as output:
            output.seek(pos)
            original = output.read(1)
            try:
                output.seek(pos)
                output.write(bytes([original[0] ^ 1]))
                output.flush()
                run(1, "--check", archive)
                print("Rejected", name, flush=True)
            finally:
                output.seek(pos)
                output.write(original)
    verify(archive, SOURCES)
    run(0, "--check", archive)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--cache", type=Path)
    source.add_argument("--from-archive", type=Path)
    parser.add_argument("--go-notice", type=Path)
    args = parser.parse_args()
    if args.go_notice:
        verify(args.go_notice, GO)
    if args.from_archive:
        verify(args.from_archive, SOURCES)
    with tempfile.TemporaryDirectory(prefix="alpine-test-", dir=".") as scratch:
        archive = Path(scratch) / "sources.tar"
        notice = Path(scratch) / "NOTICE.txt"
        mode = ["--cache", args.cache] if args.cache else ["--from-archive", args.from_archive]
        run(0, "--build", archive, "--notices", notice, *mode)
        verify(archive, SOURCES)
        verify(notice, ALPINE)
        mutations(archive)
        print("Verified archive and notice. All 17 mutations rejected.")


if __name__ == "__main__":
    main()
