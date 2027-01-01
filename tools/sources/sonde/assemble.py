#!/usr/bin/env python3
"""Complément Alpine de Next Sonde. Python standard, aucun APKBUILD exécuté."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import runpy

HERE = Path(__file__).resolve().parent
BASE = HERE.parent / "kit" / "assemble.py"
LOCK = "fd3741201cec35ad8bf1029cbadb4ff8578da9cb56cdae70d3ce9c1554ed00b1"
KIT = "79eb00234a04461f770d70c8a7d7b51ef6354010397fd4d90a76d7a3cd7b2138"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", required=True, type=Path)
    parser.add_argument("--network", action="store_true")
    parser.add_argument("--build", required=True, type=Path)
    parser.add_argument("--notices", required=True, type=Path)
    args = parser.parse_args()
    raw = (HERE / "sources.lock.json").read_bytes()
    if sha256(raw).hexdigest() != LOCK or sha256(BASE.read_bytes()).hexdigest() != KIT:
        raise SystemExit("Recette ou kit différent de la référence.")
    kit = runpy.run_path(str(BASE))
    lock = json.loads(raw)
    packages = (HERE / "packages.tsv").read_bytes()
    kit["check"](kit["sha"](packages) == lock["packages_sha256"], "packages.tsv")
    files = kit["gather"](lock, args.cache, args.network)
    kit["check"](set(files) == kit["verify_inputs"](lock, files), "sources")
    notice = bytearray(
        "Next Sonde · Alpine Linux 3.24.4 · linux/amd64, linux/arm64\n"
        "Les paquets communs sont couverts par alpine-3.24.4-NOTICE.txt et "
        "alpine-3.24.4-sources.tar. Le complément alpine-3.24.4-sonde-sources.tar "
        "contient les sources, recettes et correctifs de GCC (libgcc et libstdc++) "
        "et smartmontools. Voir THIRD_PARTY.md à la racine du dépôt.\n\n"
        "Paquet, version, licence déclarée, origine, révision aports\n".encode())
    notice.extend(packages)
    for _, (name, data) in sorted(kit["notices"](lock, files).items()):
        notice.extend(("\n=== " + name + " ===\n").encode())
        notice.extend(data)
        notice.extend(b"\n")
    files.update({"packages.tsv": packages, "sources.lock.json": raw, "NOTICE.txt": bytes(notice)})
    files["SHA256SUMS"] = "".join(f'{kit["sha"](data)}  {name}\n'
                                  for name, data in sorted(files.items())).encode()
    with args.build.open("xb") as out:
        kit["archive"](files, out)
    with args.notices.open("xb") as out:
        out.write(notice)
    for path in (args.build, args.notices):
        print(path.name, path.stat().st_size, kit["sha"](path.read_bytes()))


if __name__ == "__main__":
    main()
