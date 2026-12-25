#!/usr/bin/env python3
"""Vendor-gate audit of the native renderer (csr rule: AMD fixes are vendor-gated, NVIDIA keeps upstream behaviour).

Two reports, read-only, standard library only, no GPU:

1. Sites: every vendor branch in native/crates/**/*.rs (`is_amd(`, `== AMD`, `0x1002`, `amd: bool` parameters, `if amd`,
   `0x10de`/`NVIDIA`, `HUSTLER_AMD_*` switches) with its kind: `if/else` (both branches), `if` (additive: the non-AMD path
   runs the code after the block, untouched), `expr` (a value that differs per vendor), `param` (a function told the
   vendor), `const`/`test`. An `if` whose AMD block ends in `return`/`continue`/`break` is listed as `if-exit`: the
   non-AMD path is the code after it, which must be upstream's.

2. Upstream diff: every hunk of `git diff <upstream>...<ref> -- native/` (merge base to ref, as a PR shows it) with a
   verdict:
     gated     the hunk's added lines name the vendor (an AMD marker), or it lies inside a function that takes or asks the
               vendor (looked up in the new file);
     derived   it uses a value that the same file sets from a vendor marker (`let amd = ...`, `split: split_of(.., amd)`):
               gated if that value's non-AMD default is upstream's (checked by hand once, then --allow);
     decl      only `use`/`mod` lines, struct fields, attributes or counter names: no behaviour of its own;
     test      only tests (a *_tests.rs file, or below `#[cfg(test)]`);
     text      only comments, docs or blank lines;
     REVIEW    none of the above: code reachable on NVIDIA. Each needs to be an intended all-vendor fix (named in the
               commit body), or it is a gap in the gating.
   Exit status 1 when any REVIEW hunk is not listed in --allow (a file of `path:line-of-hunk-header-text` keys, one per
   line, '#' comments), so CI can hold the line once the list is reviewed.

Usage:
  python -I tools/vendor-gate-audit.py [--repo .] [--upstream upstream/main] [--ref HEAD] [--markdown out.md]
                                       [--allow tools/vendor-gate-allow.txt] [--sites-only | --diff-only]
"""
import argparse
import os
import re
import subprocess
import sys

AMD = re.compile(r'is_amd\s*\(|\bcard::AMD\b|[=!]=\s*(?:card::|rig::)?AMD\b|\bAMD\s*[=!]=|0x1002\b|\bamd\s*:\s*bool\b|\bif\s+!?amd\b|'
                 r'&&\s*!?amd\b|\|\|\s*!?amd\b|\bamd\s*&&|\.amd\b|HUSTLER_AMD_|LARP_AMD_|\bAmd[A-Z]\w*|\bamd_\w+\s*\(|\bcard::amd\s*\(|\bamd\s*\(\s*\)')
NVIDIA = re.compile(r'0x10de\b|\bNVIDIA\b\s*[=!]=|[=!]=\s*(?:\w+::)?NVIDIA\b|\.nvidia\b|\bnvidia\s*:\s*bool\b|is_nvidia\s*\(', re.I)
FN = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:unsafe\s+)?(?:extern\s+"[^"]*"\s+)?fn\s+(\w+)')
COMMENT = re.compile(r'^\s*(//|/\*|\*|\*/)')


def git(repo, *a):
    return subprocess.run(['git', '-C', repo, '-c', 'core.quotepath=off', *a], check=True, capture_output=True).stdout.decode('utf-8', 'replace')


def rust_files(root):
    for d, _, files in os.walk(root):
        if os.sep + 'target' in d:
            continue
        for f in files:
            if f.endswith('.rs'):
                yield os.path.join(d, f)


def test_from(lines):
    """The first line of `#[cfg(test)]` code (a file's tests module), or len(lines)."""
    for i, l in enumerate(lines):
        if l.strip() == '#[cfg(test)]':
            return i
    return len(lines)


def block_end(lines, i):
    """The line where the block opened on line i closes (brace count), or i."""
    depth, seen = 0, False
    for j in range(i, min(len(lines), i + 400)):
        s = re.sub(r'"(?:[^"\\]|\\.)*"', '""', lines[j].split('//')[0])
        for c in s:
            if c == '{':
                depth += 1; seen = True
            elif c == '}':
                depth -= 1
                if seen and depth == 0:
                    return j
    return i


def kind_of(lines, i, tests_at, path):
    l = lines[i]
    if path.endswith('_tests.rs') or i >= tests_at or '#[test]' in ''.join(lines[max(0, i - 3):i]):
        return 'test'
    if re.search(r'\bconst\s+\w+\s*:', l):
        return 'const'
    if re.search(r'\bfn\s+\w+.*\bamd\s*:\s*bool', l) or re.search(r'\bfn\s+\w+.*\bnvidia\s*:\s*bool', l):
        return 'param'
    if re.search(r'\bif\b', l):
        end = block_end(lines, i)
        after = lines[end] if end < len(lines) else ''
        nxt = lines[end + 1] if end + 1 < len(lines) else ''
        body = ''.join(lines[i:end + 1])
        if re.search(r'\}\s*else\b', after) or re.match(r'\s*else\b', nxt):
            return 'if/else'
        if re.search(r'=\s*if\b|\(\s*if\b|=>\s*if\b', l):
            return 'expr'
        if re.search(r'\b(return|continue|break)\b', body):
            return 'if-exit'
        return 'if'
    if re.search(r'\bmatch\b', l):
        return 'match'
    return 'expr'


def sites(repo):
    out = []
    root = os.path.join(repo, 'native', 'crates')
    for path in sorted(rust_files(root)):
        with open(path, encoding='utf-8', errors='replace') as f:
            lines = f.read().splitlines()
        tests_at = test_from(lines)
        rel = os.path.relpath(path, repo).replace(os.sep, '/')
        for i, l in enumerate(lines):
            if COMMENT.match(l):
                continue
            code = l.split('//')[0]
            vendor = 'amd' if AMD.search(code) else 'nvidia' if NVIDIA.search(code) else None
            if vendor:
                out.append((rel, i + 1, vendor, kind_of(lines, i, tests_at, rel), l.strip()[:110]))
    return out


def hunks(repo, upstream, ref):
    base = git(repo, 'merge-base', upstream, ref).strip()
    diff = git(repo, 'diff', '-U0', '--no-color', f'{base}', ref, '--', 'native')
    path, cur = None, None
    for line in diff.splitlines():
        if line.startswith('diff --git '):
            if cur:
                yield cur
            cur = None
            path = line.split(' b/', 1)[1] if ' b/' in line else None
        elif line.startswith('@@'):
            if cur:
                yield cur
            m = re.match(r'@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@(.*)', line)
            cur = {'path': path, 'at': int(m.group(1)), 'n': int(m.group(2) or 1), 'head': m.group(3).strip(), 'add': [], 'del': []}
        elif cur is not None and line.startswith('+') and not line.startswith('+++'):
            cur['add'].append(line[1:])
        elif cur is not None and line.startswith('-') and not line.startswith('---'):
            cur['del'].append(line[1:])
    if cur:
        yield cur


def enclosing_fn(lines, at):
    """The function around line `at` (1-based) of the new file: its first line and text up to the hunk."""
    for i in range(min(at - 1, len(lines) - 1), -1, -1):
        if FN.match(lines[i]):
            end = block_end(lines, i)
            return i, '\n'.join(lines[i:max(end, at) + 1])
    return None, ''


DECL = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:use\s|mod\s|#\[|\w+\s*:\s*[\w:<>\[\];, &\'()]+,?\s*$|\w+,\s*$|[}{)\]]+[,;]?\s*$)')
DERIVED = re.compile(r'(?:let\s+(?:mut\s+)?(\w+)|(?:self\.|\b)(\w+)\s*:)\s*[^;]*$')


def derived_names(lines):
    """Identifiers that a line with a vendor marker gives a value to."""
    names = set()
    for l in lines:
        code = l.split('//')[0]
        if AMD.search(code):
            m = re.search(r'let\s+(?:mut\s+)?(\w+)\s*(?::[^=]*)?=', code) or re.search(r'(?:self\.)?(\w+)\s*:\s*[^,]*\bamd\b', code) or re.search(r'(?:self\.)?(\w+)\s*=[^=]', code)
            if m and m.group(1) not in ('amd', 'if', 'on', 'v'):
                names.add(m.group(1))
    return names


def verdict(repo, ref, h, cache):
    path = h['path']
    if not path or not path.endswith('.rs'):
        return 'text' if all(not l.strip() or not path or not path.endswith('.rs') for l in h['add']) else 'REVIEW'
    if path.endswith('_tests.rs'):
        return 'test'
    changed = h['add'] + h['del']
    if all(not l.strip() or COMMENT.match(l) for l in changed):
        return 'text'
    if any(AMD.search(l.split('//')[0]) for l in changed):
        return 'gated'
    if all(not l.strip() or COMMENT.match(l) or DECL.match(l) for l in changed):
        return 'decl'
    if path not in cache:
        try:
            cache[path] = git(repo, 'show', f'{ref}:{path}').splitlines()
        except subprocess.CalledProcessError:
            cache[path] = []
    lines = cache[path]
    if h['at'] - 1 >= test_from(lines):
        return 'test'
    _, body = enclosing_fn(lines, h['at'])
    if body and AMD.search(body):
        return 'gated'
    names = derived_names(lines)
    if names and any(re.search(r'\b(?:%s)\b' % '|'.join(map(re.escape, names)), l.split('//')[0]) for l in h['add']):
        return 'derived'
    return 'REVIEW'


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--repo', default='.')
    ap.add_argument('--upstream', default='upstream/main')
    ap.add_argument('--ref', default='HEAD')
    ap.add_argument('--markdown')
    ap.add_argument('--allow')
    ap.add_argument('--sites-only', action='store_true')
    ap.add_argument('--diff-only', action='store_true')
    a = ap.parse_args()
    md = []
    rc = 0
    if not a.diff_only:
        s = sites(a.repo)
        counts = {}
        for _, _, v, k, _ in s:
            counts[(v, k)] = counts.get((v, k), 0) + 1
        md.append('## Vendor sites in native/crates\n')
        md.append('| vendor | kind | count |\n|---|---|---|')
        md += ['| %s | %s | %d |' % (v, k, n) for (v, k), n in sorted(counts.items())]
        md.append('\n| file:line | vendor | kind | code |\n|---|---|---|---|')
        md += ['| %s:%d | %s | %s | `%s` |' % (p, n, v, k, c.replace('|', '\\|').replace('`', "'")) for p, n, v, k, c in s if k != 'test']
    if not a.sites_only:
        allow = set()
        if a.allow and os.path.exists(a.allow):
            with open(a.allow, encoding='utf-8') as f:
                allow = {l.strip() for l in f if l.strip() and not l.startswith('#')}
        cache, rows, tally = {}, [], {}
        for h in hunks(a.repo, a.upstream, a.ref):
            v = verdict(a.repo, a.ref, h, cache)
            key = '%s:%s' % (h['path'], h['head'])
            if v == 'REVIEW' and key in allow:
                v = 'allowed'
            tally[v] = tally.get(v, 0) + 1
            rows.append((h['path'], h['at'], v, len(h['add']), len(h['del']), h['head'][:70]))
        md.append('\n## Diff vs upstream (%s...%s, native/)\n' % (a.upstream, a.ref))
        md.append('| verdict | hunks |\n|---|---|')
        md += ['| %s | %d |' % kv for kv in sorted(tally.items())]
        md.append('\n| file:line | verdict | +/- | context |\n|---|---|---|---|')
        md += ['| %s:%d | %s | +%d/-%d | %s |' % (p, n, v, ad, de, hd.replace('|', '\\|')) for p, n, v, ad, de, hd in rows if v in ('REVIEW', 'allowed', 'derived', 'gated')]
        if tally.get('REVIEW'):
            rc = 1
    text = '\n'.join(md) + '\n'
    if a.markdown:
        with open(a.markdown, 'w', encoding='utf-8') as f:
            f.write(text)
        print('written %s' % a.markdown)
        print('\n'.join(l for l in md if l.startswith('| ') and l.count('|') == 3 or l.startswith('##')))
    else:
        sys.stdout.write(text)
    return rc


if __name__ == '__main__':
    sys.exit(main())
