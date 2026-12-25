#!/usr/bin/env python3
"""no-game-refs: csr is game-agnostic, and this gate keeps it that way.

It refuses commits, pull requests and pushes that name a specific game, its
publisher or studio, its characters or places, its title IDs or executables,
and it refuses game data files.

The names are not stored in this repository. tools/gate/blocked.txt holds, per
term, only its length and the SHA-256 of its normalized form. Hits are reported
by place and category, never with the matched text.

Matching. Text is folded (NFKD, accents dropped, leetspeak 0o 1i 3e 4a 5s 7t
@a $s) and read three ways: words (runs of letters and digits, and the parts of
camelCase or letter/digit words), words joined with up to three neighbours (when
only - . _ stand between them, or when they are letters spelled out one by one),
and the whole line squashed to letters and digits, in which terms of 6 or more
characters are also found inside other text.
blocked.txt flags: "token" = words and joined words only; "exact" = whole words
only. Terms under 6 characters never match inside other text.

Usage (anywhere inside the repository):
  scan.py --staged              the index against HEAD, and the branch name (pre-commit)
  scan.py --message-file FILE   a commit message (commit-msg)
  scan.py --range A..B          every commit in A..B: message, added lines, new paths, files
  scan.py --commit REV          one commit
  scan.py --patch-file FILE     a unified diff made with git diff --binary
  scan.py --env NAME            the text of environment variable NAME (pull request title, body, branch)
  scan.py --full                audit: every tracked file and every commit message of HEAD
Options: --repo DIR, --first-parent, --summary, --show-paths, --max-report N,
         --blocked FILE, --allow FILE, --files FILE
Exit status: 0 clean, 1 hits, 2 usage or git error.

A false positive is allowed with a key the report prints next to the hit
("line <hash>" for that line anywhere, "word <hash>" for that word anywhere),
added to tools/gate/allow.txt after the owner's review.
"""
import argparse
import base64
import bisect
import collections
import hashlib
import os
import re
import subprocess
import sys
import unicodedata
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
LEET = str.maketrans('013457@$', 'oieastas')
WORDS = re.compile(r'[A-Za-z0-9]+')
PARTS = re.compile(r'[A-Z]+(?=[A-Z][a-z])|[A-Z]?[a-z]+|[A-Z]+|[0-9]+')
SUBSTRING_MIN = 6
MAX_JOIN = 4
TIGHT = ('', '-', '.', '_')
LOOSE = ' \t.,-_*/|'
HEAD_BYTES = 8192
ZERO = '0' * 40

Entry = collections.namedtuple('Entry', 'length digest category mode')
Hit = collections.namedtuple('Hit', 'entry kind word')


def fold(text):
    """NFKD without accents, leetspeak folded. Case is kept (for camelCase parts)."""
    if not text.isascii():
        text = unicodedata.normalize('NFKD', text)
        text = ''.join(c for c in text if not unicodedata.combining(c))
    return text.translate(LEET)


def normalize(text):
    """The form a term is hashed in: folded, lowercase, letters and digits only."""
    return ''.join(WORDS.findall(fold(text))).lower()


def term_digest(norm):
    return hashlib.sha256(norm.encode('ascii')).digest()


def allow_key(kind, norm):
    """Key of an allowed word or line (domain-separated, so it never equals a term's hash)."""
    return hashlib.sha256((kind + ':' + norm).encode('ascii')).hexdigest()


def load_blocked(path):
    entries = []
    with open(path, encoding='utf-8') as f:
        for n, line in enumerate(f, 1):
            line = line.split('#', 1)[0].strip()
            if not line:
                continue
            fields = line.split()
            if len(fields) < 2 or not fields[0].isdigit() or not re.fullmatch(r'[0-9a-f]{64}', fields[1]):
                raise ValueError('%s:%d: expected "<length> <sha256> [category] [token|exact]"' % (path, n))
            mode, category = 'any', 'name'
            for x in fields[2:]:
                if x in ('token', 'exact'):
                    mode = x
                else:
                    category = x
            length = int(fields[0])
            if mode == 'any' and length < SUBSTRING_MIN:
                mode = 'token'
            entries.append(Entry(length, bytes.fromhex(fields[1]), category, mode))
    return entries


def load_allow(path):
    keys = set()
    if not path or not os.path.exists(path):
        return keys
    with open(path, encoding='utf-8') as f:
        for n, line in enumerate(f, 1):
            line = line.split('#', 1)[0].strip()
            if not line:
                continue
            fields = line.split()
            if len(fields) != 2 or fields[0] not in ('line', 'word') or not re.fullmatch(r'[0-9a-f]{64}', fields[1]):
                raise ValueError('%s:%d: expected "line <sha256>" or "word <sha256>"' % (path, n))
            keys.add((fields[0], fields[1]))
    return keys


def joinable(sep, left, right):
    """May two neighbouring words be read as one? Yes when only - . _ (or nothing, inside a
    camelCase word) stand between them, or when both are single characters with at most a few
    spaces or punctuation marks between them (letters spelled out one by one). Ordinary text
    like "set up" or code like f(xy, z) is not joined; long terms still match inside the
    squashed line."""
    if sep in TIGHT:
        return True
    return len(left) == 1 and len(right) == 1 and len(sep) <= 3 and not sep.strip(LOOSE)


class Gate:
    def __init__(self, entries, allow=()):
        self.by_digest = {e.digest: e for e in entries}
        self.word_lens = {e.length for e in entries}
        self.join_lens = {e.length for e in entries if e.mode != 'exact'}
        self.join_max = max(self.join_lens) if self.join_lens else 0
        self.sub_lens = sorted({e.length for e in entries if e.mode == 'any'})
        self.allow = set(allow)
        self._words = {}
        self._lines = {}

    def _lookup(self, s):
        e = self._words.get(s, False)
        if e is False:
            if len(self._words) > 400000:
                self._words.clear()
            e = self._words[s] = self.by_digest.get(term_digest(s))
        return e

    def analyze(self, line):
        """(hits, squashed line) for one line of text; hits are deduplicated per term."""
        cached = self._lines.get(line)
        if cached is not None:
            return cached
        folded = fold(line)
        ms = list(WORDS.finditer(folded))
        raw = [m.group() for m in ms]
        low = [w.lower() for w in raw]
        seps = [''] + [folded[ms[i - 1].end():ms[i].start()] for i in range(1, len(ms))]
        squashed = ''.join(low)
        found = {}

        def add(e, kind, word):
            if e is not None and e.digest not in found:
                found[e.digest] = Hit(e, kind, word)

        wl = self.word_lens
        for w in low:
            if len(w) in wl:
                add(self._lookup(w), 'word', w)
        parts, part_seps, split = [], [], False
        for w, lw, sep in zip(raw, low, seps):
            ps = PARTS.findall(w)
            if len(ps) > 1:
                split = True
                for n, p in enumerate(ps):
                    p = p.lower()
                    parts.append(p)
                    part_seps.append(sep if n == 0 else '')
                    if len(p) in wl:
                        e = self._lookup(p)
                        if e is not None and e.mode != 'exact':
                            add(e, 'part of a word', lw)
            else:
                parts.append(lw)
                part_seps.append(sep)
        if self.join_lens:
            for seq, sp in (((low, seps), (parts, part_seps)) if split else ((low, seps),)):
                n = len(seq)
                for i in range(n - 1):
                    s = seq[i]
                    for k in range(1, MAX_JOIN):
                        j = i + k
                        if j >= n or not joinable(sp[j], seq[j - 1], seq[j]):
                            break
                        s += seq[j]
                        if len(s) > self.join_max:
                            break
                        if len(s) in self.join_lens:
                            e = self._lookup(s)
                            if e is not None and e.mode != 'exact':
                                add(e, 'split spelling', None)
        if self.sub_lens and len(squashed) >= self.sub_lens[0]:
            b = squashed.encode('ascii')
            n = len(b)
            starts = None
            get, sha = self.by_digest.get, hashlib.sha256
            for L in self.sub_lens:
                if L > n:
                    break
                for j in range(n - L + 1):
                    e = get(sha(b[j:j + L]).digest())
                    if e is not None and e.mode == 'any' and e.digest not in found:
                        if starts is None:
                            starts, pos = [], 0
                            for w in low:
                                starts.append(pos)
                                pos += len(w)
                        i = bisect.bisect_right(starts, j) - 1
                        inside = starts[i] + len(low[i]) >= j + L
                        add(e, 'inside text', low[i] if inside else None)
        result = (list(found.values()), squashed)
        if len(self._lines) > 200000:
            self._lines.clear()
        self._lines[line] = result
        return result

    def check(self, line):
        """Hits that are not allowed, each with its allow keys."""
        hits, squashed = self.analyze(line)
        if not hits:
            return []
        line_key = allow_key('line', squashed)
        if ('line', line_key) in self.allow:
            return []
        out = []
        for h in hits:
            word_key = allow_key('word', h.word) if h.word else None
            if word_key and ('word', word_key) in self.allow:
                continue
            out.append((h, line_key, word_key))
        return out


class FileRules:
    def __init__(self, path):
        self.exts, self.magics, self.allow_paths = set(), [], []
        self.max_binary = 5 * 1024 * 1024
        with open(path, encoding='utf-8') as f:
            for n, line in enumerate(f, 1):
                line = line.split('#', 1)[0].strip()
                if not line:
                    continue
                fields = line.split()
                if fields[0] == 'ext':
                    self.exts.update(x.lower() if x.startswith('.') else '.' + x.lower() for x in fields[1:])
                elif fields[0] == 'magic' and len(fields) >= 3:
                    self.magics.append((int(fields[1], 0), bytes.fromhex(fields[2]), ' '.join(fields[3:]) or fields[2]))
                elif fields[0] == 'binary-max-mb' and len(fields) == 2:
                    self.max_binary = int(float(fields[1]) * 1024 * 1024)
                elif fields[0] == 'allow-path' and len(fields) == 2:
                    self.allow_paths.append(fields[1].lower())
                else:
                    raise ValueError('%s:%d: unknown line' % (path, n))

    def check(self, path, size, head):
        """Reasons a file may not be added (empty list = fine). head = its first bytes, or None."""
        reasons = []
        low = path.replace('\\', '/').lower()
        ext = os.path.splitext(low)[1]
        if ext in self.exts:
            reasons.append('game data file type (%s)' % ext)
        if head is not None and b'\0' in head[:8000]:
            for off, magic, label in self.magics:
                if head[off:off + len(magic)] == magic:
                    reasons.append('game data file (%s header)' % label)
            if size is not None and size > self.max_binary and not any(low.startswith(p) for p in self.allow_paths):
                reasons.append('binary file over %g MB' % (self.max_binary / 1048576.0))
        return reasons


class GitError(Exception):
    pass


class Repo:
    def __init__(self, path):
        self.path = path
        self._empty = None

    def run(self, *args, data=None, check=True):
        p = subprocess.run(['git', '-C', self.path, '-c', 'core.quotepath=off'] + list(args),
                           input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if check and p.returncode:
            raise GitError('git %s: %s' % (' '.join(args), p.stderr.decode('utf-8', 'replace').strip()))
        return p.stdout

    def empty_tree(self):
        if self._empty is None:
            self._empty = self.run('hash-object', '-t', 'tree', '--stdin', data=b'').decode().strip()
        return self._empty

    def blobs(self, shas):
        """{sha: (size, first bytes)} via one cat-file process."""
        out = {}
        shas = [s for s in dict.fromkeys(shas) if s and s != ZERO]
        if not shas:
            return out
        p = subprocess.Popen(['git', '-C', self.path, 'cat-file', '--batch'],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        try:
            for s in shas:
                p.stdin.write((s + '\n').encode())
                p.stdin.flush()
                header = p.stdout.readline().split()
                if len(header) < 3 or header[1] == b'missing':
                    continue
                size = int(header[2])
                head = p.stdout.read(min(size, HEAD_BYTES))
                left = size - len(head)
                while left > 0:
                    left -= len(p.stdout.read(min(left, 1 << 20)))
                p.stdout.read(1)
                out[s] = (size, head)
        finally:
            p.stdin.close()
            p.stdout.close()
            p.wait()
        return out

    def changes(self, a, b):
        """Changes from a to b (b None = the index): (added lines, new paths, files).

        added lines: [(path, line number, text)]; new paths: [path] (added, renamed or
        copied); files: [(path, blob sha)] for every file that is not deleted."""
        spec = ['--cached', a] if b is None else [a, b]
        common = ['--no-color', '--no-ext-diff', '--no-textconv', '-M']
        raw = self.run('diff', '--raw', '-z', '--no-abbrev', *common, *spec).split(b'\0')
        new_paths, files = [], []
        i = 0
        while i < len(raw) and raw[i].startswith(b':'):
            meta = raw[i].decode().split()
            status = meta[4][0]
            if status in 'RC':
                path = raw[i + 2]
                i += 3
            else:
                path = raw[i + 1]
                i += 2
            path = path.decode('utf-8', 'replace')
            if status == 'D' or meta[1] == '160000':
                continue
            if status in 'ARC':
                new_paths.append(path)
            files.append((path, meta[3]))
        added, _, _ = parse_patch(self.run('diff', '-U0', *common, *spec))
        return added, new_paths, files


def unquote(p):
    """A path as git prints it in a patch header (C-quoted when it has special characters)."""
    if p.startswith(b'"') and p.endswith(b'"'):
        p = p[1:-1].decode('unicode_escape').encode('latin-1')
    return p.decode('utf-8', 'replace')


def decode_binary_block(lines):
    """Content of a 'literal' block of a git binary patch (first bytes only)."""
    data = bytearray()
    for l in lines:
        if not l:
            break
        c = l[0:1]
        n = ord(c) - ord('A') + 1 if b'A' <= c <= b'Z' else ord(c) - ord('a') + 27
        data += base64.b85decode(l[1:].strip())[:n]
    try:
        return zlib.decompressobj().decompress(bytes(data), HEAD_BYTES)
    except zlib.error:
        return None


def parse_patch(data):
    """Added lines, new paths and binary files of a unified git diff."""
    lines = data.split(b'\n')
    added, new_paths, binaries = [], [], []
    path, is_new, in_hunk, line_no = None, False, False, 0

    def start_new():
        if path is not None and is_new and path not in new_paths:
            new_paths.append(path)

    i = 0
    while i < len(lines):
        l = lines[i]
        if l.startswith(b'diff --git '):
            start_new()
            h = l[11:]
            path, is_new, in_hunk = None, False, False
            if h.startswith(b'"'):
                m = re.match(rb'"(?:[^"\\]|\\.)*" ("(?:[^"\\]|\\.)*")$', h)
                if m:
                    path = unquote(m.group(1))[2:]
            else:
                half = h[(len(h) + 1) // 2:]
                if half.startswith(b'b/'):
                    path = half[2:].decode('utf-8', 'replace')
        elif not in_hunk:
            if l.startswith(b'+++ '):
                p = l[4:].rstrip(b'\r')
                if p != b'/dev/null':
                    path = unquote(p.split(b'\t')[0])[2:]
            elif l.startswith(b'rename to ') or l.startswith(b'copy to '):
                path = unquote(l.split(b' ', 2)[2].rstrip(b'\r'))
                is_new = True
            elif l.startswith(b'new file mode'):
                is_new = True
            elif l.startswith(b'GIT binary patch'):
                if i + 1 < len(lines) and lines[i + 1].startswith(b'literal '):
                    size = int(lines[i + 1].split()[1])
                    binaries.append((path, size, decode_binary_block(lines[i + 2:])))
                elif i + 1 < len(lines) and lines[i + 1].startswith(b'delta '):
                    binaries.append((path, None, None))
                while i + 1 < len(lines) and not lines[i + 1].startswith(b'diff --git '):
                    i += 1
            elif l.startswith(b'@@'):
                in_hunk = True
                m = re.match(rb'@@ -\d+(?:,\d+)? \+(\d+)', l)
                line_no = int(m.group(1)) if m else 0
        else:
            if l.startswith(b'@@'):
                m = re.match(rb'@@ -\d+(?:,\d+)? \+(\d+)', l)
                line_no = int(m.group(1)) if m else 0
            elif l.startswith(b'+'):
                added.append((path, line_no, l[1:].rstrip(b'\r').decode('utf-8', 'replace')))
                line_no += 1
            elif l.startswith(b' '):
                line_no += 1
        i += 1
    start_new()
    return added, new_paths, binaries


class Report:
    def __init__(self, gate, rules, max_report=200, summary=False, show_paths=False):
        self.gate, self.rules = gate, rules
        self.max_report, self.summary, self.show_paths = max_report, summary, show_paths
        self.hits = 0
        self.printed = 0
        self.checked = collections.Counter()
        self.by_category = collections.Counter()
        self.by_source = collections.Counter()
        self.by_place = collections.Counter()
        self.by_kind = collections.Counter()

    def shown(self, path):
        """A path as it may be printed: parts that hold a hit are hidden (unless --show-paths)."""
        if self.show_paths or path is None:
            return path if path is not None else '(unknown file)'
        out = []
        for part in path.split('/'):
            out.append('<hidden>' if self.gate.check(part) else part)
        return '/'.join(out)

    def _emit(self, text):
        self.hits += 1
        if not self.summary:
            if self.printed < self.max_report:
                print(text)
            self.printed += 1

    def text(self, source, place, where, text):
        """Scan one line. source: content/path/message/meta; place: grouping key (a file); where: printed place."""
        self.checked[source] += 1
        for h, line_key, word_key in self.gate.check(text):
            self.by_category[h.entry.category] += 1
            self.by_source[source] += 1
            self.by_kind[h.kind] += 1
            self.by_place[place] += 1
            keys = 'line %s' % line_key + (' | word %s' % word_key if word_key else '')
            self._emit('%s: %s name (%s, %d chars)  [allow key: %s]'
                       % (where, h.entry.category, h.kind, h.entry.length, keys))

    def lines(self, source, place, label, text):
        """Scan a multi-line text line by line, then as a whole (names split over lines)."""
        rows = text.splitlines()
        before = self.hits
        for n, row in enumerate(rows, 1):
            self.text(source, place, '%s:%d' % (label, n), row)
        if len(rows) > 1 and self.hits == before:
            self.text(source, place, '%s (whole text)' % label, ' '.join(rows))

    def file(self, path, size, head, label=None):
        self.checked['files'] += 1
        for reason in self.rules.check(path, size, head):
            self.by_category['game-file'] += 1
            self.by_source['file'] += 1
            self.by_place[self.shown(path)] += 1
            self._emit('%s: %s' % (label or self.shown(path), reason))

    def changes(self, added, new_paths, files, blobs, suffix=''):
        for path in new_paths:
            sp = self.shown(path)
            self.text('path', sp, '%s (file name)%s' % (sp, suffix), path)
        for path, n, text in added:
            sp = self.shown(path)
            self.text('content', sp, '%s:%d%s' % (sp, n, suffix), text)
        for path, sha in files:
            size, head = blobs.get(sha, (None, None))
            self.file(path, size, head, '%s%s' % (self.shown(path), suffix))

    def finish(self):
        if self.summary:
            print('hits: %d' % self.hits)
            for title, c in (('by category', self.by_category), ('by source', self.by_source),
                             ('by match', self.by_kind)):
                print('%s: %s' % (title, ', '.join('%s %d' % kv for kv in c.most_common()) or '-'))
            if self.by_place:
                print('top places:')
                for place, n in self.by_place.most_common(20):
                    print('  %5d  %s' % (n, place))
        elif self.printed > self.max_report:
            print('... and %d more' % (self.printed - self.max_report))
        checked = ', '.join('%s %d' % kv for kv in sorted(self.checked.items())) or 'nothing'
        if self.hits:
            print('no-game-refs: %d hit(s) (checked: %s).' % (self.hits, checked))
            print('csr is game-agnostic: no names of games, their publishers or studios, characters, places,')
            print('title IDs or executables, and no game files. A false positive? The owner may add its allow key')
            print('to tools/gate/allow.txt.')
            return 1
        print('no-game-refs: clean (checked: %s).' % checked)
        return 0


def read_message(path):
    with open(path, 'rb') as f:
        text = f.read().decode('utf-8', 'replace')
    out = []
    for line in text.splitlines():
        if line.startswith('# ') and '>8' in line and line.strip('# ').startswith('-'):
            break   # the scissors line of `git commit -v`: what follows is the diff, not the message
        if line.startswith('#'):
            continue
        out.append(line)
    return '\n'.join(out)


def scan_commits(repo, report, rev_args, first_parent):
    log = repo.run('log', '--format=%H %P%x00%B%x1e', *(['--first-parent'] if first_parent else []), *rev_args)
    records = [r for r in log.decode('utf-8', 'replace').split('\x1e') if r.strip()]
    for rec in reversed(records):
        head, _, body = rec.lstrip('\n').partition('\0')
        ids = head.split()
        c, parents = ids[0], ids[1:] or [repo.empty_tree()]
        if first_parent:
            parents = parents[:1]
        short = c[:10]
        report.lines('message', 'commit messages', 'commit %s message' % short, body)
        per = [repo.changes(p, c) for p in parents]
        added, new_paths, files = per[0]
        if len(per) > 1:
            # A merge: only what it adds against every parent (what no parent had).
            common = set((p, t) for p, _, t in added)
            paths, blobs_ = set(new_paths), set(files)
            for a, n, f in per[1:]:
                common &= set((p, t) for p, _, t in a)
                paths &= set(n)
                blobs_ &= set(f)
            added = [x for x in added if (x[0], x[2]) in common]
            new_paths = [p for p in new_paths if p in paths]
            files = [f for f in files if f in blobs_]
        report.changes(added, new_paths, files, repo.blobs(s for _, s in files), ' (commit %s)' % short)


def scan_full(repo, report):
    root = repo.run('rev-parse', '--show-toplevel').decode().strip()
    for raw in repo.run('ls-files', '-z').split(b'\0'):
        if not raw:
            continue
        path = raw.decode('utf-8', 'replace')
        sp = report.shown(path)
        report.text('path', sp, '%s (file name)' % sp, path)
        full = os.path.join(root, path)
        if not os.path.isfile(full):
            continue
        with open(full, 'rb') as f:
            data = f.read()
        report.file(path, len(data), data[:HEAD_BYTES])
        if b'\0' in data[:8000]:
            continue
        for n, line in enumerate(data.decode('utf-8', 'replace').splitlines(), 1):
            report.text('content', sp, '%s:%d' % (sp, n), line)
    if repo.run('rev-parse', '-q', '--verify', 'HEAD', check=False).strip():
        log = repo.run('log', '--format=%H%x00%B%x1e', 'HEAD').decode('utf-8', 'replace')
        for rec in log.split('\x1e'):
            if rec.strip():
                c, _, body = rec.lstrip('\n').partition('\0')
                report.lines('message', 'commit messages', 'commit %s message' % c[:10], body)


def main(argv=None):
    ap = argparse.ArgumentParser(description='no-game-refs gate (see the module docstring)')
    ap.add_argument('--repo', default='.')
    ap.add_argument('--staged', action='store_true')
    ap.add_argument('--message-file')
    ap.add_argument('--range', dest='rng')
    ap.add_argument('--commit')
    ap.add_argument('--patch-file', action='append', default=[])
    ap.add_argument('--env', action='append', default=[])
    ap.add_argument('--full', action='store_true')
    ap.add_argument('--first-parent', action='store_true')
    ap.add_argument('--summary', action='store_true')
    ap.add_argument('--show-paths', action='store_true')
    ap.add_argument('--max-report', type=int, default=200)
    ap.add_argument('--blocked', default=os.path.join(HERE, 'blocked.txt'))
    ap.add_argument('--allow', default=os.path.join(HERE, 'allow.txt'))
    ap.add_argument('--files', default=os.path.join(HERE, 'files.txt'))
    a = ap.parse_args(argv)
    try:
        sys.stdout.reconfigure(errors='replace')
    except AttributeError:
        pass
    if not (a.staged or a.message_file or a.rng or a.commit or a.patch_file or a.env or a.full):
        ap.error('nothing to scan')
    try:
        gate = Gate(load_blocked(a.blocked), load_allow(a.allow))
        rules = FileRules(a.files)
    except (OSError, ValueError) as e:
        print('no-game-refs: %s' % e, file=sys.stderr)
        return 2
    report = Report(gate, rules, a.max_report, a.summary, a.show_paths)
    repo = Repo(a.repo)
    try:
        if a.message_file:
            report.lines('message', 'commit message', 'commit message', read_message(a.message_file))
        for name in a.env:
            value = os.environ.get(name, '')
            report.lines('meta', name, name, value)
        for pf in a.patch_file:
            with open(pf, 'rb') as f:
                added, new_paths, binaries = parse_patch(f.read())
            report.changes(added, new_paths, [], {})
            for path, size, head in binaries:
                report.file(path or '(unknown file)', size, head)
            for path in set(p for p, _, _ in added) | set(new_paths):
                if path and not any(path == b[0] for b in binaries):
                    report.file(path, None, None)
        if a.staged:
            base = 'HEAD' if repo.run('rev-parse', '-q', '--verify', 'HEAD', check=False).strip() else repo.empty_tree()
            added, new_paths, files = repo.changes(base, None)
            report.changes(added, new_paths, files, repo.blobs(s for _, s in files))
            branch = repo.run('symbolic-ref', '--short', '-q', 'HEAD', check=False).decode('utf-8', 'replace').strip()
            if branch:
                report.text('meta', 'branch name', 'branch name', branch)
        if a.rng:
            scan_commits(repo, report, [a.rng], a.first_parent)
        if a.commit:
            scan_commits(repo, report, ['-1', a.commit], a.first_parent)
        if a.full:
            scan_full(repo, report)
    except (GitError, OSError) as e:
        print('no-game-refs: %s' % e, file=sys.stderr)
        return 2
    return report.finish()


if __name__ == '__main__':
    sys.exit(main())
