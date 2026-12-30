#!/usr/bin/env python3
"""Build a pinned Alpine source archive. No shell, compilation or tar extraction."""
import argparse
import base64
import gzip
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import tarfile

HERE = Path(__file__).resolve().parent
LOCK_HASH = "2a3c4eb564b9f730cbd8199e7176b32ab45ebf31bf11a300f6567fe969a20f9e"
LINK = "aports/main/alpine-baselayout/alpine-baselayout.post-upgrade"
TARGET = "alpine-baselayout.post-install"


def check(ok, label):
    if not ok:
        raise ValueError(label)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def verify_bytes(data, info, label):
    check(len(data) == info["bytes"] and sha(data) == info["sha256"], label)
    if "git" in info:
        header = b"blob " + str(len(data)).encode() + b"\0"
        check(hashlib.sha1(header + data).hexdigest() == info["git"], "Git " + label)
    if "sha512" in info:
        check(hashlib.sha512(data).hexdigest() == info["sha512"], "SHA512 " + label)


def build_inputs(lock):
    raw = (HERE / "build.tsv").read_bytes()
    check(sha(raw) == lock["build_sha256"], "build.tsv")
    return raw


def load():
    raw = (HERE / "alpine.lock.json").read_bytes()
    check(sha(raw) == LOCK_HASH, "alpine.lock.json")
    lock = json.loads(raw)
    packages = (HERE / "packages.tsv").read_bytes()
    check(sha(packages) == lock["packages_sha256"], "packages.tsv")
    lines = packages.decode().splitlines()
    check(len(lines) == 32 and len(lock["origins"]) == 22 and len(lock["sources"]) == 21, "scope")
    check(lock["architectures"] == {"arm64": "aarch64", "amd64": "x86_64"}, "architectures")
    installed = set()
    for line in lines:
        name, version, license_id, origin, commit = line.split("\t")
        installed.add(origin)
        entry = lock["origins"][origin]
        check((version, commit) == (entry["version"], entry["commit"]), name)
    extra = set()
    for line in build_inputs(lock).decode().splitlines():
        origin, version, license_id, commit = line.split("\t")
        entry = lock["origins"][origin]
        check((version, commit, license_id) == (entry["version"], lock["origins"]["busybox"]["commit"], "ISC"), origin)
        check(entry["commit"] == commit, origin)
        extra.add(origin)
    check(len(installed) == 20 and extra == {"skalibs", "utmps"} and
          installed | extra == set(lock["origins"]), "build dependencies")
    return lock, raw, packages


def recipe_url(pkg, commit):
    return ("https://gitlab.alpinelinux.org/api/v4/projects/alpine%2Faports/"
            f"repository/archive.tar.gz?sha={commit}&path=main%2F{pkg}")


def source_url(name):
    if name == "skalibs-2.14.5.0.tar.gz":
        return "https://skarnet.org/software/skalibs/" + name
    return "https://distfiles.alpinelinux.org/distfiles/v3.24/" + name


def spdx_url(name):
    return "https://api.github.com/repos/spdx/license-list-data/contents/text/" + name + ".txt?ref=v3.27.0"


def cached(cache, url, cap, allow_network):
    target = cache / sha(url.encode())
    check(not target.is_symlink(), "cache link")
    if target.exists():
        check(target.is_file() and target.stat().st_size <= cap, "cache size")
        return target.read_bytes()
    check(allow_network, "missing offline input " + url)
    cmd = ["curl", "-q", "--proto", "=https", "--silent", "--fail", "--connect-timeout", "10",
           "--max-time", "180", "--max-filesize", str(cap), "--write-out", "%{http_code}", url]
    result = subprocess.run(cmd, env={"PATH": "/usr/bin:/bin"}, capture_output=True, check=False)
    check(result.returncode == 0 and result.stdout[-3:] == b"200", "download " + url)
    data = result.stdout[:-3]
    check(0 < len(data) <= cap, "size " + url)
    with target.open("xb") as out:
        out.write(data)
    return data


def recipe_files(pkg, info, archive):
    commit = info["commit"]
    prefix = f"aports-{commit}-{commit}-main-{pkg}/main/{pkg}/"
    with gzip.GzipFile(fileobj=io.BytesIO(archive)) as gz:
        body = gz.read(8 * 1024 * 1024)
    check(len(body) < 8 * 1024 * 1024, "recipe size")
    result = {}
    with tarfile.open(fileobj=io.BytesIO(body), mode="r:") as tar:
        for member in tar:
            if member.isdir() and prefix.startswith(member.name + "/"):
                continue
            name = member.name[len(prefix):]
            check(member.name.startswith(prefix) and name in info["files"] and name not in result, pkg)
            expected = info["files"][name]
            if "link" in expected:
                check(member.issym() and member.linkname == expected["link"] == TARGET, "recipe link")
                data = member.linkname.encode()
            else:
                check(member.isfile() and member.size == expected["bytes"], name)
                data = tar.extractfile(member).read()
            verify_bytes(data, expected, name)
            result[name] = data
    check(result.keys() == info["files"].keys(), "missing files " + pkg)
    return result


def gather(lock, cache, allow_network):
    if allow_network:
        cache.mkdir(exist_ok=True, mode=0o700)
    files = {}
    for pkg, info in lock["origins"].items():
        url = recipe_url(pkg, info["commit"])
        archive = cached(cache, url, 1800000, allow_network)
        for name, data in recipe_files(pkg, info, archive).items():
            files[f"aports/main/{pkg}/{name}"] = data
    for name, info in lock["sources"].items():
        data = cached(cache, source_url(name), info["bytes"], allow_network)
        verify_bytes(data, info, name)
        files["distfiles/" + name] = data
    for name, info in lock["spdx"].items():
        record = json.loads(cached(cache, spdx_url(name), 150000, allow_network))
        check(record["path"] == f"text/{name}.txt" and record["sha"] == info["git"], name)
        data = base64.b64decode(record["content"])
        verify_bytes(data, info, name)
        files[f"licenses/{name}.txt"] = data
    return files


def verify_inputs(lock, files):
    expected_paths = set()
    for pkg, info in lock["origins"].items():
        prefix = "aports/main/" + pkg + "/"
        recipe = files[prefix + "APKBUILD"].decode()
        version, release = info["version"].split("-r")
        for field in ("pkgname=" + pkg, "pkgver=" + version, "pkgrel=" + release):
            check(field in recipe.splitlines(), "package metadata " + pkg)
        expected = {}
        for name, entry in info["files"].items():
            verify_bytes(files[prefix + name], entry, name)
            expected_paths.add(prefix + name)
            if "sha512" in entry:
                expected[name] = entry["sha512"]
        for name, entry in lock["sources"].items():
            if entry["origin"] == pkg:
                check(name not in expected, name)
                verify_bytes(files["distfiles/" + name], entry, name)
                expected_paths.add("distfiles/" + name)
                expected[name] = entry["sha512"]
        pairs = re.findall(r"^([0-9a-f]{128})  (\S+)$", recipe, re.M)
        check(len(expected) == len(pairs) and {n: h for h, n in pairs} == expected, "APKBUILD " + pkg)
    for name, entry in lock["spdx"].items():
        key = "licenses/" + name + ".txt"
        expected_paths.add(key)
        verify_bytes(files[key], entry, key)
    return expected_paths


def notices(lock, files):
    collected = {}
    for pkg in lock["origins"]:
        wanted = {e["path"]: e for e in lock["notices"] if e["origin"] == pkg}
        for path, entry in wanted.items():
            if "/" not in path:
                key = "aports/main/" + pkg + "/" + path
                data = files[key][:entry["bytes"]]
                verify_bytes(data, entry, path)
                collected[(pkg, path)] = (key, data)
        for name, source in lock["sources"].items():
            if source["origin"] != pkg or ".tar." not in name:
                continue
            with tarfile.open(fileobj=io.BytesIO(files["distfiles/" + name]), mode="r|*") as tar:
                for member in tar:
                    path = member.name
                    if path not in wanted:
                        continue
                    check(member.isfile() and (pkg, path) not in collected, path)
                    entry = wanted[path]
                    size = entry["bytes"]
                    check(member.size == size or entry["kind"] == "header", path)
                    data = tar.extractfile(member).read(size)
                    verify_bytes(data, entry, path)
                    collected[(pkg, path)] = ("distfiles/" + name + " / " + path, data)
    check(len(collected) == len(lock["notices"]), "notice count")
    return collected


def documentation(lock, raw, packages, files):
    texts = notices(lock, files)
    notice = bytearray((HERE / "NOTICE-header.txt").read_bytes() + b"\n")
    notice.extend(packages)
    notice.extend("\nCompléments de construction de BusyBox (origine, version, licence, révision aports)\n".encode())
    notice.extend(build_inputs(lock))
    for (pkg, path), (location, data) in sorted(texts.items()):
        notice.extend(f"\n=== {pkg} / {location}\nSHA-256 {sha(data)}\n\n".encode())
        notice.extend(data)
        notice.extend(b"\n")
    for name in sorted(lock["spdx"]):
        data = files["licenses/" + name + ".txt"]
        notice.extend(f"\n=== SPDX v3.27.0 / {name} / texte de référence\nSHA-256 {sha(data)}\n\n".encode())
        notice.extend(data)
        notice.extend(b"\n")
    sources = ["origin\tversion\tfile\tsha512\turl"]
    for pkg, info in lock["origins"].items():
        sources.append("\t".join((pkg, info["version"], "aports/main/" + pkg, "-", recipe_url(pkg, info["commit"]))))
    for name, info in lock["sources"].items():
        pkg = info["origin"]
        sources.append("\t".join((pkg, lock["origins"][pkg]["version"], "distfiles/" + name,
                                  info["sha512"], source_url(name))))
    return {"build.tsv": build_inputs(lock), "NOTICE.txt": bytes(notice), "packages.tsv": packages, "alpine.lock.json": raw,
            "sources.tsv": ("\n".join(sources) + "\n").encode(), "README.fr.md": (HERE / "README.fr.md").read_bytes()}


def finish(lock, raw, packages, files):
    check(set(files) == verify_inputs(lock, files), "unexpected input")
    files.update(documentation(lock, raw, packages, files))
    files["SHA256SUMS"] = "".join(f"{sha(data)}  {path}\n" for path, data in sorted(files.items())
                                    if path != LINK).encode()


def archive(files, out):
    with tarfile.open(fileobj=out, mode="w|", format=tarfile.USTAR_FORMAT) as tar:
        for path, data in sorted(files.items()):
            item = tarfile.TarInfo(path)
            item.mtime = 0
            if path == LINK:
                check(data == TARGET.encode(), "link target")
                item.type = tarfile.SYMTYPE
                item.mode = 0o777
                item.linkname = TARGET
                tar.addfile(item)
            else:
                item.size = len(data)
                item.mode = 0o644
                tar.addfile(item, io.BytesIO(data))


class Digest:
    def __init__(self):
        self.hash = hashlib.sha256()

    def write(self, data):
        self.hash.update(data)
        return len(data)


def verify(artifact, lock, raw, packages):
    names = {f"aports/main/{pkg}/{name}" for pkg, meta in lock["origins"].items() for name in meta["files"]}
    names.update("distfiles/" + name for name in lock["sources"])
    names.update("licenses/" + name + ".txt" for name in lock["spdx"])
    supplied = {}
    files = {}
    expected_docs = {"build.tsv", "SHA256SUMS", "NOTICE.txt", "README.fr.md", "packages.tsv", "alpine.lock.json", "sources.tsv"}
    check(artifact.stat().st_size <= 100000000, "artifact too large")
    with tarfile.open(artifact, mode="r:") as tar:
        for member in tar:
            path = member.name
            check(path in names or path in expected_docs, "unexpected file")
            check(path not in supplied and path not in files, "duplicate member")
            if path == LINK:
                check(member.issym() and member.linkname == TARGET, "invalid symbolic link")
                files[path] = TARGET.encode()
            else:
                check(member.isfile() and 0 <= member.size <= 60000000, "invalid member")
                data = tar.extractfile(member).read()
                if path in expected_docs:
                    supplied[path] = data
                else:
                    files[path] = data
    check(files.keys() == names, "incomplete archive")
    finish(lock, raw, packages, files)
    check(supplied == {n: files[n] for n in expected_docs}, "documentation changed")
    canonical = Digest()
    archive(files, canonical)
    digest = hashlib.sha256()
    with artifact.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    check(canonical.hash.digest() == digest.digest(), "archive order, padding or metadata changed")
    print("Verified", len(files), "entries. SHA-256", digest.hexdigest())
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--build", type=Path)
    mode.add_argument("--check", type=Path)
    parser.add_argument("--from-archive", type=Path, help="rebuild offline from a verified archive")
    parser.add_argument("--cache", type=Path, default=Path("cache"))
    parser.add_argument("--download", action="store_true", help="download missing public inputs when building")
    parser.add_argument("--notices", type=Path, help="copy the assembled NOTICE.txt to a new file")
    args = parser.parse_args()
    if args.check and (args.download or args.notices or args.from_archive):
        parser.error("check mode is offline and read-only")
    lock, raw, packages = load()
    if args.build:
        if args.from_archive:
            if args.download:
                parser.error("--from-archive is offline")
            files = verify(args.from_archive, lock, raw, packages)
        else:
            files = gather(lock, args.cache, args.download)
            finish(lock, raw, packages, files)
        with args.build.open("xb") as out:
            archive(files, out)
        verify(args.build, lock, raw, packages)
        if args.notices:
            with args.notices.open("xb") as out:
                out.write(files["NOTICE.txt"])
    else:
        verify(args.check, lock, raw, packages)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, tarfile.TarError, OSError, EOFError) as error:
        print("Rejected:", str(error) if isinstance(error, ValueError) else type(error).__name__, file=sys.stderr)
        raise SystemExit(1)
