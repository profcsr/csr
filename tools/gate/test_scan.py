#!/usr/bin/env python3
"""Tests of the no-game-refs gate. Run: python tools/gate/test_scan.py

Every term here is made up; the real list exists only as hashes in blocked.txt.
"""
import contextlib
import hashlib
import io
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import scan  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))

# made-up terms: (term as written, category, flag)
FAKE = [
    ('zorblax quux', 'alpha', ''),      # long: also inside other text
    ('w1bb3l', 'alpha', ''),            # long once folded (wibbel), written in leetspeak
    ('qzv', 'beta', 'token'),           # short: words and split spellings only
    ('mellowfin', 'beta', 'token'),     # long but token-only
    ('kexo2', 'gamma', 'exact'),        # whole words only
]


def blocked_text(terms):
    rows = []
    for term, cat, flag in terms:
        norm = scan.normalize(term)
        rows.append('%d %s %s %s' % (len(norm), hashlib.sha256(norm.encode()).hexdigest(), cat, flag))
    return '# test list\n' + '\n'.join(rows) + '\n'


FILES = """ext .ytd .rpf
magic 0 52504637 RPF7
binary-max-mb 5
allow-path assets/
"""


def fake_gate(allow=()):
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, 'b.txt')
        with open(p, 'w') as f:
            f.write(blocked_text(FAKE))
        return scan.Gate(scan.load_blocked(p), allow)


def cats(gate, line):
    return sorted(h.entry.category for h, _, _ in gate.check(line))


class Normalize(unittest.TestCase):
    def test_fold(self):
        self.assertEqual(scan.normalize('Zórblax-QUUX'), 'zorblaxquux')
        self.assertEqual(scan.normalize('W1BB3L'), 'wibbel')
        self.assertEqual(scan.normalize('ＺＯＲ'), 'zor')          # full-width letters
        self.assertEqual(scan.normalize('p@$$ 0 7'), 'passot')


class Matching(unittest.TestCase):
    def setUp(self):
        self.g = fake_gate()

    def test_long_term_variants(self):
        for line in ('zorblaxquux', 'Z o r b l a x  q u u x', 'Z0RBL4X-QUUX', 'zórblax quux',
                     'ｚｏｒｂｌａｘ quux', 'fooZorblaxQuuxBar', 'x_zorblaxquux_y',
                     'zor.blax.quux', 'a wibbel b', 'W1BB3L'):
            self.assertEqual(cats(self.g, line), ['alpha'], line)

    def test_inside_text_only_for_long_terms(self):
        self.assertEqual(cats(self.g, 'prefixzorblaxquuxsuffix'), ['alpha'])
        self.assertEqual(cats(self.g, 'aqzvb'), [])
        self.assertEqual(cats(self.g, 'mellowfins'), [])

    def test_token_terms(self):
        for line in ('qzv', 'the QZV build', 'q z v', 'q.z.v', 'abc_qzv', 'QzvMode'):
            self.assertEqual(cats(self.g, line), ['beta'], line)
        self.assertEqual(cats(self.g, 'mellow-fin'), ['beta'])
        self.assertEqual(cats(self.g, 'MellowFin'), ['beta'])
        self.assertEqual(cats(self.g, 'Q. Z. V.'), ['beta'])

    def test_ordinary_text_is_not_joined(self):
        for line in ('mellow fin', 'qz v', 'pick(qz, v, w)', 'pick(qz(v, w), v)', 'q z, then v'):
            self.assertEqual(cats(self.g, line), [], line)

    def test_exact_terms(self):
        self.assertEqual(cats(self.g, 'kexo2'), ['gamma'])
        self.assertEqual(cats(self.g, 'it.kexo(2)'), [])
        self.assertEqual(cats(self.g, 'kexo 2'), [])
        self.assertEqual(cats(self.g, 'kexo2s'), [])

    def test_clean_text(self):
        for line in ('', 'fn main() { println!("hello"); }', 'zorbla quu', 'q v z', 'storage of quux'):
            self.assertEqual(cats(self.g, line), [], line)

    def test_allowlist(self):
        hits = self.g.check('see qzv here')
        _, line_key, word_key = hits[0]
        self.assertEqual(cats(fake_gate({('line', line_key)}), 'see qzv here'), [])
        self.assertEqual(cats(fake_gate({('line', line_key)}), 'see qzv there'), ['beta'])
        self.assertEqual(cats(fake_gate({('word', word_key)}), 'any qzv line'), [])
        self.assertEqual(cats(fake_gate({('word', word_key)}), 'any q z v line'), ['beta'])

    def test_allow_key_differs_from_term_hash(self):
        norm = scan.normalize('qzv')
        self.assertNotEqual(scan.allow_key('word', norm), hashlib.sha256(norm.encode()).hexdigest())


class Files(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        p = os.path.join(self.d, 'files.txt')
        with open(p, 'w') as f:
            f.write(FILES)
        self.r = scan.FileRules(p)

    def tearDown(self):
        shutil.rmtree(self.d)

    def test_extension(self):
        self.assertTrue(self.r.check('data/Pack.YTD', 10, b'x'))
        self.assertTrue(self.r.check('a.rpf', None, None))
        self.assertFalse(self.r.check('src/main.rs', 10, b'fn main() {}'))

    def test_magic_only_in_binary(self):
        self.assertTrue(self.r.check('blob.bin', 100, b'RPF7\0\0\0\1'))
        self.assertFalse(self.r.check('notes.txt', 100, b'RPF7 is mentioned in this text'))

    def test_big_binary(self):
        big = 6 * 1024 * 1024
        self.assertTrue(self.r.check('dump.bin', big, b'\0\1\2'))
        self.assertFalse(self.r.check('assets/font.ttf', big, b'\0\1\2'))
        self.assertFalse(self.r.check('shader.hlsl', big, b'float4 main() {}'))
        self.assertFalse(self.r.check('small.bin', 1000, b'\0\1\2'))


def git_available():
    return shutil.which('git') is not None


@unittest.skipUnless(git_available(), 'git not found')
class GitModes(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.repo = os.path.join(self.d, 'r')
        os.mkdir(self.repo)
        self.env = dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM='1',
                        GIT_AUTHOR_NAME='t', GIT_AUTHOR_EMAIL='t@example.invalid',
                        GIT_COMMITTER_NAME='t', GIT_COMMITTER_EMAIL='t@example.invalid')
        self.git('init', '-q')
        self.git('config', 'core.autocrlf', 'false')
        self.lists = {}
        for name, text in (('blocked', blocked_text(FAKE)), ('allow', ''), ('files', FILES)):
            p = self.lists[name] = os.path.join(self.d, name + '.txt')
            with open(p, 'w') as f:
                f.write(text)

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def git(self, *args):
        return subprocess.run(['git', '-C', self.repo] + list(args), env=self.env, check=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout.decode().strip()

    def write(self, path, data):
        full = os.path.join(self.repo, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, 'wb') as f:
            f.write(data if isinstance(data, bytes) else data.encode())

    def commit(self, msg):
        self.git('add', '-A')
        self.git('commit', '-q', '-m', msg)
        return self.git('rev-parse', 'HEAD')

    def run_scan(self, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = scan.main(['--repo', self.repo, '--blocked', self.lists['blocked'], '--allow', self.lists['allow'],
                            '--files', self.lists['files']] + list(args))
        return rc, out.getvalue()

    def test_range_reports_only_new_content(self):
        self.write('old.txt', 'an old qzv line\n')
        base = self.commit('first')
        self.write('old.txt', 'an old qzv line\nclean\nnew zorblaxquux line\n')
        self.write('mellowfin/readme.txt', 'clean\n')
        self.write('data/x.rpf', b'RPF7\0\0')
        head = self.commit('add things\n\nabout q z v')
        rc, out = self.run_scan('--range', '%s..%s' % (base, head))
        self.assertEqual(rc, 1)
        self.assertIn('old.txt:3 (commit', out)
        self.assertNotIn('old.txt:1 ', out)
        self.assertIn('commit %s message:3' % head[:10], out)
        self.assertIn('<hidden>/readme.txt (file name)', out)
        self.assertIn('game data file type (.rpf)', out)
        self.assertIn('RPF7 header', out)
        for term, _, _ in FAKE:
            self.assertNotIn(scan.normalize(term), out.lower().replace(' ', ''))
        rc, _ = self.run_scan('--range', '%s..%s' % (base, base))
        self.assertEqual(rc, 0)

    def test_merge_reports_only_its_own_changes(self):
        self.write('a.txt', 'clean\n')
        base = self.commit('first')
        main = self.git('symbolic-ref', '--short', 'HEAD')
        self.git('switch', '-q', '-c', 'side')
        self.write('b.txt', 'side qzv\n')
        self.commit('side')
        self.git('switch', '-q', main)
        self.write('c.txt', 'clean main\n')
        self.commit('main')
        self.git('merge', '-q', '--no-edit', 'side')
        rc, out = self.run_scan('--range', '%s..HEAD' % base)
        self.assertEqual(rc, 1)
        self.assertEqual(out.count('b.txt:1 '), 1, out)   # from the side commit, not again from the merge

    def test_staged_and_message(self):
        self.write('a.txt', 'clean\n')
        self.commit('first')
        self.write('a.txt', 'clean\nkexo2\n')
        self.git('add', '-A')
        rc, out = self.run_scan('--staged')
        self.assertEqual(rc, 1)
        self.assertIn('a.txt:2:', out)
        msg = os.path.join(self.d, 'msg')
        with open(msg, 'w') as f:
            f.write('A clean subject\n\n# a comment line about qzv is ignored\n')
        self.assertEqual(self.run_scan('--message-file', msg)[0], 0)
        with open(msg, 'w') as f:
            f.write('Subject about Mellow-Fin\n')
        self.assertEqual(self.run_scan('--message-file', msg)[0], 1)

    def test_patch_file(self):
        self.write('a.txt', 'clean\n')
        self.commit('first')
        self.write('a.txt', 'clean\nzorblaxquux\n')
        self.write('blob.bin', b'RPF7\0\0\0' + bytes(range(256)) * 8)
        self.git('add', '-A')
        patch = os.path.join(self.d, 'p.patch')
        with open(patch, 'wb') as f:
            f.write(subprocess.run(['git', '-C', self.repo, 'diff', '--cached', '--binary'], env=self.env,
                                   stdout=subprocess.PIPE, check=True).stdout)
        rc, out = self.run_scan('--patch-file', patch)
        self.assertEqual(rc, 1)
        self.assertIn('a.txt:2:', out)
        self.assertIn('blob.bin: game data file (RPF7 header)', out)

    def test_env_text(self):
        os.environ['GATE_TEST_TITLE'] = 'Fix the zor\nblax quux menu'
        try:
            rc, out = self.run_scan('--env', 'GATE_TEST_TITLE')
        finally:
            del os.environ['GATE_TEST_TITLE']
        self.assertEqual(rc, 1)
        self.assertIn('(whole text)', out)


class NoPlaintext(unittest.TestCase):
    """The gate's own files must not contain any blocked term: every word, part, joined word and
    window of every line is hashed against the real blocked.txt."""

    def gate_files(self):
        paths = []
        for d in (HERE, os.path.join(ROOT, '.githooks')):
            for name in sorted(os.listdir(d)):
                p = os.path.join(d, name)
                if os.path.isfile(p):
                    paths.append(p)
        paths.append(os.path.join(ROOT, '.github', 'workflows', 'no-game-refs.yml'))
        return [p for p in paths if os.path.exists(p)]

    def test_blocked_list_is_valid(self):
        entries = scan.load_blocked(os.path.join(HERE, 'blocked.txt'))
        self.assertTrue(entries)
        scan.load_allow(os.path.join(HERE, 'allow.txt'))
        scan.FileRules(os.path.join(HERE, 'files.txt'))

    def test_no_blocked_term_in_gate_files(self):
        gate = scan.Gate(scan.load_blocked(os.path.join(HERE, 'blocked.txt')))
        files = self.gate_files()
        self.assertGreaterEqual(len(files), 6)
        for p in files:
            with open(p, encoding='utf-8') as f:
                for n, line in enumerate(f, 1):
                    self.assertEqual(gate.analyze(line)[0], [], '%s:%d' % (os.path.basename(p), n))
            self.assertEqual(gate.analyze(os.path.relpath(p, ROOT).replace(os.sep, '/'))[0], [], p)


if __name__ == '__main__':
    unittest.main()
