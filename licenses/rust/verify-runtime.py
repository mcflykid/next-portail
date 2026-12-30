#!/usr/bin/env python3
"""Rapprochement de notices de Rust 1.101.0 Linux musl, sans compilation."""
import argparse
import collections
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
import tomllib

HERE = Path(__file__).resolve().parent
LOCK = 'd7e725ee5611471263e82abecd6638e3e30c2285c1e6d31f0549678ee1ba62d5'
TEXT = 'rust-runtime.txt'
CHANNEL = 'channel-rust-1.101.0.toml'
MUSL = 'musl-1.2.5.tar.gz'
RUST_SRC = 'rust-src-1.101.0.tar.xz'
LIB = 'rust-src/lib/rustlib/src/rust/library/'
VENDOR = ('addr2line adler2 cfg-if foldhash getopts gimli hashbrown libc memchr '
          'miniz_oxide object rustc-demangle rustc-literal-escaper').split()


def require(value, message):
    if not value:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def locked():
    data = (HERE / 'runtime.lock.json').read_bytes()
    require(sha(data) == LOCK, 'verrou modifié')
    return json.loads(data)


def check_source(path, spec):
    require(not path.is_symlink() and path.is_file() and path.stat().st_size == spec['bytes'],
            'source manquante ou taille différente pour ' + path.name)
    with path.open('rb') as stream:
        require(hashlib.file_digest(stream, 'sha256').hexdigest() == spec['sha256'],
                'empreinte différente pour ' + path.name)


def prepare(cache, lock, fetch):
    if fetch:
        cache.mkdir(parents=True, exist_ok=True)
    for name, spec in lock['sources'].items():
        path = cache / name
        if fetch and not path.exists():
            # Les URL, tailles et empreintes sont couvertes par le verrou. Ni compte ni redirection.
            with tempfile.TemporaryDirectory(dir=cache) as folder:
                dest = Path(folder) / name
                subprocess.run(['curl', '-q', '-fsS', '--proto', '=https', '--connect-timeout', '15',
                                '--max-time', '240', '--max-filesize', str(spec['bytes']),
                                '-o', str(dest), spec['url']], check=True, env={})
                check_source(dest, spec)
                path.hardlink_to(dest)
        check_source(path, spec)


def signatures(cache, lock):
    for name, data, key in [('rust', CHANNEL, 'rust-key.gpg.ascii'), ('musl', MUSL, 'musl-key.asc')]:
        with tempfile.TemporaryDirectory() as home:
            ring = str(Path(home) / 'public.gpg')
            subprocess.run(['gpg', '--no-options', '--homedir', home, '--batch', '--dearmor',
                            '--output', ring, str(cache / key)], capture_output=True, check=True)
            result = subprocess.run(['gpgv', '--homedir', home, '--keyring', ring, '--status-fd', '1',
                                     str(cache / (data + '.asc')), str(cache / data)],
                                    capture_output=True, check=True)
            fingerprints = re.findall(rb'^\[GNUPG:\] VALIDSIG ([A-F0-9]+) ', result.stdout, re.M)
            require(fingerprints == [lock[name + '_fingerprint'].encode()], 'signature inattendue pour ' + name)


def archive(path, wanted):
    # Aucun fichier de l’archive n’est extrait sur le disque ni exécuté.
    prefix = path.name.removesuffix('.tar.xz').removesuffix('.tar.gz') + '/'
    seen = set()
    with tarfile.open(path, 'r|*') as tar:
        for member in tar:
            if not member.isfile():
                continue
            require(member.name.startswith(prefix), 'préfixe inattendu')
            name = member.name[len(prefix):]
            if wanted(name):
                require(name not in seen and member.size <= 32 << 20, 'membre inattendu')
                seen.add(name)
                yield name, tar.extractfile(member).read()


def rust_distribution(cache, lock, notices):
    channel = (cache / CHANNEL).read_bytes()
    require((cache / 'rust.sha256').read_text().split() == [sha(channel), CHANNEL], 'somme du canal')
    metadata = tomllib.loads(channel.decode())
    packages = metadata['pkg']
    require(metadata['date'] == lock['rust_date'] and packages['rustc']['git_commit_hash'] == lock['rust_commit'],
            'version du canal Rust')
    for target in lock['targets']:
        for package, platform in [('rustc', target), ('rust-std', target), ('rust-src', '*')]:
            spec = packages[package]['target'][platform]
            source = lock['sources'][spec['xz_url'].split('/')[-1]]
            require((source['url'], source['sha256']) == (spec['xz_url'], spec['xz_hash']), 'archive hors canal')

        std = cache / ('rust-std-1.101.0-' + target + '.tar.xz')
        prefix = 'rust-std-' + target + '/lib/rustlib/' + target + '/lib/'
        actual = {}
        wanted = lambda name: name in ['git-commit-hash', 'builder-config'] or (
            name.startswith(prefix) and (name.endswith('.rlib') or '/self-contained/' in name))
        for name, data in archive(std, wanted):
            if name == 'git-commit-hash':
                require(data.decode() == lock['rust_commit'], 'révision Rust')
            elif name == 'builder-config':
                cfg = tomllib.loads(data.decode())
                require(cfg['target'][target]['crt-static'] is False, 'paramètre de construction du compilateur')
            else:
                leaf = name.removeprefix(prefix)
                actual[leaf] = sha(data)
                if leaf == 'self-contained/libc.a':
                    require(b'\x001.2.5\x00' in data, 'identifiant musl absent')
        require(actual == lock['targets'][target], 'inventaire de cible différent')

        compiler = cache / ('rustc-1.101.0-' + target + '.tar.xz')
        folder = 'rustc/share/doc/rust/'
        files = {folder + n for n in ('COPYRIGHT-library.html', 'COPYRIGHT.html',
                                      'licenses/Unicode-3.0.txt', 'licenses/LLVM-exception.txt')}
        doc = dict(archive(compiler, files.__contains__))
        require(sha(doc[folder+'COPYRIGHT-library.html']) == lock['copyright_library_sha256']
                and sha(doc[folder+'COPYRIGHT.html']) == lock['copyright_toolchain_sha256'], 'rapports Rust')
        for name in sorted(files):
            if name.endswith('.txt'):
                notices[doc[name]].add(name)


def rust_sources(cache, notices):
    cargo = (cache / 'pinned-library-Cargo.lock').read_bytes()
    packages = {p['name']: p for p in tomllib.loads(cargo.decode())['package']}
    external = {'vendor/' + name + '-' + packages[name]['version']: name for name in VENDOR}
    modules = {'std', 'core', 'alloc', 'std_detect', 'unwind', 'panic_unwind', 'backtrace',
               'compiler-builtins/compiler-builtins', 'compiler-builtins/libm'} | set(external)
    folders = modules | {'compiler-builtins', 'portable-simd', 'stdarch', 'stdarch/crates/core_arch',
                         'portable-simd/crates/core_simd'}
    paths = tuple(d + '/src/' for d in sorted(folders))
    labels, checksums, included = {}, {}, {}
    root_files = {'COPYRIGHT', 'LICENSE-MIT', 'LICENSE-APACHE'}
    header = rb'/\*.*?\*/|(?:^[ \t]*//[^\n]*\n)+'
    marks = rb'\bcopyright\b|SPDX-License-Identifier|Permission to use|Redistribution and use|Licensed under'
    for name, data in archive(cache / RUST_SRC, lambda n: n in root_files or n.startswith(LIB)):
        if name in root_files:
            notices[data].add('rust-src/' + name)
            continue
        rel = name.removeprefix(LIB)
        folder, _, file = rel.rpartition('/')
        if rel == 'Cargo.lock':
            require(data == cargo, 'verrou de la bibliothèque standard différent')
        if folder in modules and file == 'Cargo.toml':
            p = tomllib.loads(data.decode())['package']
            version = p['version'] if p['version'] != '0.0.0' else 'Rust 1.101.0'
            labels[folder] = (p['name'], version, p['license'])
            if folder in external:
                require((external[folder], packages[external[folder]]['version']) == (p['name'], version),
                        'version intégrée différente')
        if folder in external and file == '.cargo-checksum.json':
            checksums[folder] = json.loads(data)
        if folder in folders and re.fullmatch(r'(?:COPYING|UNLICENSE|COPYRIGHT|NOTICE|LICENSE)(?:[-.].+)?', file, re.I):
            notices[data].add('library/' + rel)
            if folder in external:
                included.setdefault(folder, {})[file] = sha(data)
        if rel.startswith(paths) and rel.endswith(('.rs', '.c', '.h', '.S')) and not rel.endswith('/fuchsia.rs'):
            for block in re.findall(header, data, re.S | re.M):
                if re.search(marks, block, re.I):
                    notices[block].add('library/' + rel + ' (mention source)')
    require(set(labels) == modules and set(included) == set(external), 'couverture des modules Rust')
    for folder, files in included.items():
        spec = checksums[folder]
        require(spec['package'] == packages[external[folder]]['checksum'], 'somme du paquet Rust')
        require(all(spec['files'][file] == h for file, h in files.items()), 'somme de notice Rust')
    return sorted(labels.values())


def native_sources(cache, lock, notices):
    gitlink = json.loads((cache / 'rust-llvm.json').read_bytes())
    require(gitlink['type'] == 'submodule' and gitlink['sha'] == lock['llvm_commit'], 'révision LLVM')
    for key, path in [('llvm-compiler-rt-LICENSE.TXT', 'compiler-rt/LICENSE.TXT'),
                      ('llvm-compiler-rt-CREDITS.TXT', 'compiler-rt/CREDITS.TXT'),
                      ('llvm-libunwind-LICENSE.TXT', 'libunwind/LICENSE.TXT')]:
        notices[(cache / key).read_bytes()].add('llvm-project/' + path)
    prefixes = ('src/', 'crt/', 'arch/', 'include/', 'compat/', 'ldso/')
    marks = rb'copyright|licen[cs]e|public domain|permission to use|warranty|all rights reserved'
    for name, data in archive(cache / MUSL, lambda n: n == 'COPYRIGHT' or n.startswith(prefixes)):
        if name == 'COPYRIGHT':
            notices[data].add('musl-1.2.5/COPYRIGHT')
            continue
        pattern = rb'/\*.*?\*/'
        require(not re.search(marks, re.sub(pattern, b'', data, flags=re.S), re.I), 'mention musl hors bloc')
        for block in re.findall(pattern, data, re.S):
            if re.search(marks, block, re.I):
                notices[block].add('musl-1.2.5/' + name + ' (mention source)')


def assemble(cache, lock):
    notices = collections.defaultdict(set)
    rust_distribution(cache, lock, notices)
    labels = rust_sources(cache, notices)
    native_sources(cache, lock, notices)
    lines = [
        'Avis de la bibliothèque standard Rust et des composants natifs de ses cibles Linux musl',
        'Rust 1.101.0, x86_64-unknown-linux-musl et aarch64-unknown-linux-musl',
        '',
        'Ce recueil accompagne les composants fournis pour la liaison sur ces deux cibles.',
        'Les bibliothèques et mentions recensées couvrent aussi des variantes et des outils',
        'qui peuvent être absents du binaire produit. Les dépendances Cargo propres à chaque',
        'application et les paquets du système se traitent séparément.',
        '',
        'Rust 1.101.0 — https://github.com/rust-lang/rust/tree/' + lock['rust_commit'],
        'https://static.rust-lang.org/dist/channel-rust-1.101.0.toml',
        'LLVM 23.1.8 — https://github.com/rust-lang/llvm-project/tree/' + lock['llvm_commit'],
        'musl 1.2.5 — https://musl.libc.org/releases/musl-1.2.5.tar.gz',
        'Recette et correctifs — https://github.com/rust-lang/rust/blob/' + lock['rust_commit'] +
        '/src/ci/docker/scripts/musl-toolchain.sh',
        '',
        'Bibliothèque standard, code inclus et dépendances de la distribution',
        'Les expressions de licence reprennent les déclarations des manifestes amont.',
        'Les composants internes de version 0.0.0 sont repérés par la version de Rust.',
        '',
    ]
    for name, version, license_id in labels:
        lines.append('  ' + name + ' ' + version + ' — ' + license_id)
    lines += [
        '',
        'Rust, portable-simd et stdarch — mentions des distributions Rust',
        'library/core/src/unicode — 1991-2024 Unicode, Inc., Unicode-3.0, sauf mod.rs',
        'library/backtrace — 2014 Alex Crichton et The Rust Project Developers',
        'library/std/src/sync/mpmc — 2019 The Crossbeam Project Developers et The Rust Project Developers',
        'Composants sous exception LLVM — 2003-2019 University of Illinois at Urbana-Champaign',
        'LLVM compiler-rt et libunwind — avis LLVM et termes historiques fournis avec ces projets',
        'musl — bibliothèque C et objets de démarrage, avec les mentions des sources amont',
        '',
        'Textes originaux regroupés par contenu identique. Chaque bloc indique les fichiers concernés.',
    ]
    chunks = [('\n'.join(lines) + '\n').encode()]
    for content, paths in sorted(notices.items(), key=lambda item: (min(item[1]), sha(item[0]))):
        chunks.append(('\n' + '=' * 78 + '\n' + '\n'.join(sorted(paths)) + '\n\n').encode())
        chunks.extend([content, b'\n'])
    result = b''.join(chunks)
    result.decode('utf-8')
    return result, len(notices), sum(map(len, notices.values()))


def probe(file, lock):
    lines = file.read_text().splitlines()
    def field(name):
        values = [line.removeprefix(name) for line in lines if line.startswith(name)]
        require(len(values) == 1, 'champ de sonde absent ou dupliqué')
        return values[0]
    banner = 'rustc ' + lock['rust'] + ' (' + lock['rust_commit'][:9] + ' 2026-12-22)'
    require(len(lines) == 24 and lines[0] == banner and field('binary: ') == 'rustc'
            and field('commit-date: ') == '2026-12-22', 'bannière ou relevé incohérent')
    target = field('host: ')
    require(target in lock['targets'] and field('release: ') == lock['rust']
            and field('LLVM version: ') == lock['llvm'] and field('commit-hash: ') == lock['rust_commit'],
            'compilateur inattendu')
    require(field('target_arch=') == '"' + target.split('-')[0] + '"' and field('target_env=') == '"musl"'
            and lines.count('target_feature="crt-static"') == 1, 'configuration de cible différente')
    pattern = r'self-contained/[^/]+|lib(?:std|compiler_builtins|unwind)-[0-9a-f]+\.rlib'
    expected = {path: h for path, h in lock['targets'][target].items() if re.fullmatch(pattern, path)}
    actual, prefixes = {}, set()
    for line in lines:
        match = re.fullmatch(r'([0-9a-f]{64})  (/.*)/rustlib/([^/]+)/lib/(.+)', line)
        if match:
            digest, prefix, triple, name = match.groups()
            prefixes.add(prefix)
            require(len(prefixes) == 1, 'répertoires de bibliothèques différents')
            require(triple == target and name not in actual, 'fichier de sonde incohérent')
            actual[name] = digest
        elif re.match(r'[0-9a-fA-F]{64}\s', line):
            raise ValueError('ligne de somme inattendue')
    require(actual == expected and len(actual) == 14, 'empreintes du constructeur différentes')
    print(target + ' — 14 empreintes conformes et crt-static actif')
    return target


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cache', type=Path, help='reconstruire depuis les sources conservées localement')
    parser.add_argument('--fetch', action='store_true', help='télécharger les sources manquantes du verrou')
    parser.add_argument('--signatures', action='store_true', help='vérifier les deux signatures avec GnuPG')
    parser.add_argument('--emit', type=Path, help='écrire un nouveau fichier après reconstruction complète')
    parser.add_argument('--probe', type=Path, action='append', default=[], help='contrôler un relevé de cible')
    args = parser.parse_args()
    require(args.cache or not (args.fetch or args.signatures or args.emit), 'fournir --cache')
    lock = locked()
    if args.cache:
        prepare(args.cache, lock, args.fetch)
        if args.signatures:
            signatures(args.cache, lock)
            print('Signatures Rust et musl vérifiées')
        result, count, references = assemble(args.cache, lock)
        require(sha(result) == lock['notices_sha256'], 'reconstruction différente')
        print(str(len(lock['sources'])) + ' sources, 2 cibles, ' + str(count) + ' avis, ' +
              str(references) + ' références contrôlées')
        if args.emit:
            with args.emit.open('xb') as f:
                f.write(result)
    if not args.emit:
        require(sha((HERE / TEXT).read_bytes()) == lock['notices_sha256'], 'recueil différent')
    targets = [probe(file, lock) for file in args.probe]
    require(len(targets) == len(set(targets)), 'cible dupliquée')
    print('SHA-256 du recueil conforme au verrou')


if __name__ == '__main__':
    try:
        main()
    except (OSError, KeyError, ValueError, tarfile.TarError, subprocess.SubprocessError) as error:
        print('Échec du rapprochement. ' + (str(error) if type(error) is ValueError else type(error).__name__),
              file=sys.stderr)
        sys.exit(1)
