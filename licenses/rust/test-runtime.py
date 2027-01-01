"""Vérification hors ligne des relevés synthétiques des deux constructeurs."""
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
import re
import runpy
import tempfile
import unittest

runtime = runpy.run_path(str(Path(__file__).with_name('verify-runtime.py')))


def report(lock, target):
    lines = [
        'rustc 1.101.0 (4fe83d837 2026-12-22)', 'binary: rustc',
        'commit-hash: ' + lock['rust_commit'], 'commit-date: 2026-12-22',
        'host: ' + target, 'release: 1.101.0', 'LLVM version: 23.1.8',
        'target_arch="' + target.split('-')[0] + '"', 'target_env="musl"', 'target_feature="crt-static"',
    ]
    for name, digest in lock['targets'][target].items():
        if re.fullmatch(r'self-contained/[^/]+|lib(?:std|compiler_builtins|unwind)-[0-9a-f]+\.rlib', name):
            lines.append(digest + '  /fixture/rustlib/' + target + '/lib/' + name)
    return '\n'.join(lines) + '\n'


class Probes(unittest.TestCase):
    def test_strict_provenance(self):
        lock = runtime['locked']()
        with tempfile.TemporaryDirectory() as root:
            data = Path(root) / 'probe.txt'
            for target in lock['targets']:
                text = report(lock, target)
                data.write_text(text)
                with redirect_stdout(StringIO()):
                    self.assertEqual(runtime['probe'](data, lock), target)
                for case, altered in [
                    ('bannière', text.replace('rustc 1.101.0', 'rustc 1.90.0')),
                    ('date', text.replace('commit-date: 2026-12-22', 'commit-date: 2026-12-23')),
                    ('outil', text.replace('binary: rustc', 'binary: cargo')),
                    ('préfixe', text.replace('/fixture/', '/second/', 1)),
                    ('supplément', text + 'rustc 1.99.0\n'),
                    ('troncature', text.rsplit('\n', 2)[0] + '\n'),
                    ('doublon', text + 'host: ' + target + '\n'),
                ]:
                    with self.subTest(target=target, case=case):
                        self.assertNotEqual(altered, text)
                        data.write_text(altered)
                        with redirect_stdout(StringIO()), self.assertRaises(ValueError):
                            runtime['probe'](data, lock)


if __name__ == '__main__':
    unittest.main()
