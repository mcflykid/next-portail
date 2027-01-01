#!/usr/bin/env python3
"""Compare a single-platform saved OCI image with the two pinned Alpine/Caddy bases."""
import argparse
import bz2
import gzip
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import re
import struct
import sys
import tarfile

HERE = Path(__file__).resolve().parent
LOCK = "fe6f393807a64eda1cbcf4213c30a97e7e6d46bb9bce8d928426671dbf13cc27"


def need(ok, what):
    if not ok:
        raise ValueError(what)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def locked(name, digest):
    data = (HERE / name).read_bytes()
    need(sha(data) == digest, name)
    return data


def ref(digest):
    need(re.fullmatch(r"sha256:[0-9a-f]{64}", digest), "digest format")
    return digest[7:]


def file_data(archive, member, limit):
    need(member.isfile() and 0 < member.size <= limit, "file type or size")
    data = archive.extractfile(member).read(limit + 1)
    need(len(data) == member.size, "short input")
    return data


def blob(archive, desc, limit):
    digest = ref(desc["digest"])
    data = file_data(archive, archive.getmember("blobs/sha256/" + digest), limit)
    need(len(data) == desc["size"] and sha(data) == digest, "blob")
    return data


def unpack(data):
    if data.startswith(b"\x1f\x8b"):
        with gzip.GzipFile(fileobj=io.BytesIO(data)) as stream:
            data = stream.read(128 * 1024 * 1024)
    need(len(data) < 128 * 1024 * 1024, "layer size")
    return data


def safe(name):
    path = PurePosixPath(name)
    need(path.parts and not path.is_absolute() and ".." not in path.parts, "path")
    return str(path)


def observe(args, target, requested):
    source = args.image
    need(source.is_file() and not source.is_symlink() and source.stat().st_size <= 512 * 1024 * 1024, "archive size")
    with source.open("rb") as stream:
        h = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
        need(h.hexdigest() == args.sha256, "archive SHA-256")
        stream.seek(0)
        with tarfile.open(fileobj=stream, mode="r:") as image:
            names = image.getnames()
            need(len(names) == len(set(names)), "duplicate archive entry")
            index = json.loads(file_data(image, image.getmember("index.json"), 256 * 1024))
            need(len(index["manifests"]) == 1, "single-platform export required")
            desc = index["manifests"][0]
            digest = ref(desc["digest"])
            if args.manifest:
                need(digest == args.manifest, "manifest SHA-256")
            doc = json.loads(blob(image, desc, 256 * 1024))
            cfg = json.loads(blob(image, doc["config"], 512 * 1024))
            need((cfg["os"], cfg["architecture"]) == ("linux", args.arch), "architecture")
            layers = doc["layers"]
            diffs = cfg["rootfs"]["diff_ids"]
            need(5 <= len(layers) == len(diffs) <= 64, "layer count")
            if "manifest.json" in names:
                rows = json.loads(file_data(image, image.getmember("manifest.json"), 256 * 1024))
                path = lambda d: "blobs/sha256/" + ref(d["digest"])
                need(len(rows) == 1 and rows[0]["Config"] == path(doc["config"]) and
                     rows[0]["Layers"] == [path(d) for d in layers], "Docker and OCI disagree")
            actual = {}
            base_files = set()
            ancestors = {str(parent) for name in requested for parent in PurePosixPath(name).parents}
            repacked = []
            for i, (layer, diff) in enumerate(zip(layers, diffs)):
                data = unpack(blob(image, layer, 128 * 1024 * 1024))
                need(sha(data) == ref(diff), "diff ID")
                if i < 5:
                    expected = target["layers"][i]
                    need(expected["diff_id"] == ref(diff), "base layer " + str(i + 1))
                    if expected["blob"] != ref(layer["digest"]):
                        need(not args.strict_compression, "base blob " + str(i + 1))
                        repacked.append(i + 1)
                with tarfile.open(fileobj=io.BytesIO(data), mode="r:") as contents:
                    for m in contents:
                        if m.isdir() and m.name in ("", "."):
                            continue
                        name = safe(m.name)
                        need(not any(part.startswith(".wh.") for part in PurePosixPath(name).parts), "whiteout")
                        if name in ancestors:
                            need(m.isdir(), "protected parent")
                        if i < 5:
                            if not m.isdir() and name != "etc/caddy/Caddyfile":
                                base_files.add(name)
                            ancestors.update(str(p) for p in PurePosixPath(name).parents)
                        else:
                            need(name not in base_files, "base file replaced")
                        if name in requested:
                            need(name not in actual and i >= 5, "duplicate notice")
                            base_files.add(name)
                            ancestors.update(str(p) for p in PurePosixPath(name).parents)
                        if name in target["files"] or name in requested:
                            actual[name] = file_data(contents, m, 64 * 1024 * 1024)
            for name, info in target["files"].items():
                data = actual[name]
                need(len(data) == info["bytes"] and sha(data) == info["sha256"], "base file hash")
            for name, expected in requested.items():
                need(name in actual and sha(actual[name]) == expected, "notice missing or changed")
            return actual, {"manifest": digest, "config": ref(doc["config"]["digest"]),
                            "layers": len(layers), "repacked": repacked}


def packages(files, lock, kind):
    need(files["etc/alpine-release"].strip() == lock["alpine"].encode(), "Alpine version")
    need(files["etc/apk/arch"].strip() == kind.encode(), "APK architecture")
    rows = []
    for record in files["lib/apk/db/installed"].decode().strip().split("\n\n"):
        fields = {}
        for line in record.splitlines():
            if line[1:2] == ":" and line[0] in "PVLocA":
                need(line[0] not in fields, "duplicate APK field")
                fields[line[0]] = line[2:]
        need(fields["A"] == kind, "package architecture")
        rows.append(tuple(fields[k] for k in "PVLoc"))
    listing = "".join("\t".join(row) + "\n" for row in sorted(rows)).encode()
    need(len(rows) == 32 and listing == locked("packages.tsv", lock["packages_sha256"]), "APK inventory")


def busybox(binary, lock, kind):
    need(binary[:6] == b"\x7fELF\x02\x01", "ELF format")
    off = struct.unpack_from("<Q", binary, 40)[0]
    width, count = struct.unpack_from("<HH", binary, 58)
    sections = [struct.unpack_from("<IIQQQQIIQQ", binary, off + i * width) for i in range(count)]
    dynamic, = [h for h in sections if h[1] == 6]
    strings = sections[dynamic[6]]
    libs = []
    for at in range(dynamic[4], dynamic[4] + dynamic[5], dynamic[9]):
        tag, value = struct.unpack_from("<qQ", binary, at)
        if tag == 1:
            libs.append(binary[strings[4] + value:].split(b"\0", 1)[0])
    need(libs == [f"libc.musl-{kind}.so.1".encode()], "BusyBox DT_NEEDED")
    for path in (b"/run/utmps/.utmpd-socket", b"/run/utmps/.wtmpd-socket"):
        need(path in binary, "utmps socket reference")
    configs = []
    for match in re.finditer(rb"h1\x31\x41\x59\x26\x53\x59", binary):
        try:
            bz = bz2.BZ2Decompressor()
            data = bz.decompress(b"BZ" + binary[match.start():], max_length=150000)
        except OSError:
            continue
        if bz.eof and data.startswith((b"# CONFIG_", b"CONFIG_")):
            configs.append(data)
    need(len(configs) == 1 and len(configs[0].splitlines()) == 1084 and
         sha(configs[0]) == lock["busybox_config_sha256"], "BusyBox configuration")


def go_string(data):
    size = 0
    for i, byte in enumerate(data[:10]):
        size |= (byte & 127) << (7 * i)
        if byte < 128:
            end = i + 1 + size
            need(end <= len(data), "Go string length")
            return data[i + 1:end], data[end:]
    raise ValueError("Go string encoding")


def caddy(binary, lock, arch):
    marker = binary.index(b"\xff Go buildinf:")
    need(binary[marker + 15] & 2, "Go build info")
    version, rest = go_string(binary[marker + 32:])
    payload, _ = go_string(rest)
    lines = payload[16:-16].decode().splitlines()
    need(version == b"go1.27.3" and "path\tcaddy" in lines and
         [s for s in lines if s.startswith("mod\t")] == ["mod\tcaddy\t(devel)\t"], "main module")
    need(not any(s.startswith("=>\t") for s in lines), "replacement module")
    for setting in ("GOOS=linux", "CGO_ENABLED=0", "GOARCH=" + arch,
                    "GOAMD64=v1" if arch == "amd64" else "GOARM64=v8.0"):
        need("build\t" + setting in lines, "Go settings")
    deps = [s[4:] for s in lines if s.startswith("dep\t")]
    # Le verrou rend explicite la somme de module avant sa version et son nom.
    need(all(s.count("\t") == 2 for s in deps), "Go module format")
    observed = "".join("\t".join(reversed(s.split("\t"))) + "\n" for s in deps).encode()
    need(len(deps) == 147 and observed == locked("go-modules.lock", lock["go_lock_sha256"]), "Go modules")
    rows = locked("roots.tsv", lock["roots_sha256"]).decode().splitlines()
    need(len(rows) == 117, "root count")
    return rows


def certificates(binary, rows, lock, start):
    block = binary[start:start + 125976]
    need(sha(block) == lock["bundle_sha256"] and binary.count(block) == 1, "fallback bundle")
    cursor = 0
    for line in rows:
        digest, offset, length = line.split("\t")
        need(int(offset) == cursor and sha(block[cursor:cursor + int(length)]) == digest, "certificate")
        cursor += int(length)
    need(cursor == len(block), "certificate coverage")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arch", choices=("amd64", "arm64"), required=True)
    parser.add_argument("--image", type=Path, required=True)
    parser.add_argument("--sha256", required=True, help="archive digest, 64 lowercase hex digits")
    parser.add_argument("--manifest", help="expected exported image manifest digest, 64 lowercase hex digits")
    parser.add_argument("--strict-compression", action="store_true", help="also require identical compressed base blobs")
    parser.add_argument("--alpine-notice", help="in-image path for the exact Alpine notice")
    parser.add_argument("--go-notice", help="in-image path for the exact Caddy/Go notice")
    args = parser.parse_args()
    lock = json.loads(locked("targets.json", LOCK))
    target = lock["platforms"][args.arch]
    requested = {}
    for value, key in ((args.alpine_notice, "alpine_notice_sha256"), (args.go_notice, "go_notice_sha256")):
        if value:
            path = safe(value.lstrip("/"))
            need(path not in requested and path not in target["files"], "duplicate path")
            requested[path] = lock[key]
    files, proof = observe(args, target, requested)
    packages(files, lock, target["apk_arch"])
    busybox(files["bin/busybox"], lock, target["apk_arch"])
    data = files["usr/bin/caddy"]
    rows = caddy(data, lock, args.arch)
    start = {"amd64": 50197440, "arm64": 46565952}[args.arch]
    certificates(data, rows, lock, start)
    proof.update({"platform": "linux/" + args.arch, "archive": args.sha256,
                  "base_files": len(target["files"]), "packages": 32, "busybox_options": 1084,
                  "modules": 147, "certificates": 117, "notices_checked": len(requested)})
    print(json.dumps(proof, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, IndexError, struct.error, OSError, EOFError, tarfile.TarError) as exc:
        # Keep diagnostics independent of image strings and host paths.
        print("Rejected:", type(exc).__name__, file=sys.stderr)
        raise SystemExit(1)
