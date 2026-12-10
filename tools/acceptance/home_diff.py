#!/usr/bin/env python3
"""Everything written to disk (work item 415): diff two client home folders.

After the same scripted show and a quit (tools/acceptance/run.py), the C++
client's home and the Rust client's home must hold the same things: database
rows and schema, auto-save and recovery files, as-run logs, recent files,
layout rows, Template Push settings, crash and temp files, file names and
permissions.

    tools/acceptance/home_diff.py <C++ home> <Rust home> [--base <home both started from>]

Every file is compared after normalising what differs between two runs of the
same client (clock times, process ids, the home path itself): see NORMALISE.
A difference the port keeps on purpose is listed in home-differences.txt with
the DIFFERENCES.md entry that gives the reason; everything else fails.

run.py calls snapshot() and compare() after the cpp and rust phases and writes
the result into docs/acceptance.md; this file also runs on its own.
"""

import argparse
import fnmatch
import hashlib
import os
import re
import sqlite3
import stat
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ALLOWED = os.path.join(HERE, 'home-differences.txt')

# Clock and process values that differ between two runs of the same client.
# Order matters: longer forms first.
NORMALISE = [
    # 2026-12-10T14:15:16.123+01:00, 2026-12-10 14:15:16,123, 2026-12-10 14:15:16
    (re.compile(r'\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:[.,]\d{1,6})?(?:Z|[+-]\d{2}:?\d{2})?'), '<datetime>'),
    (re.compile(r'\d{4}-\d{2}-\d{2}'), '<date>'),
    (re.compile(r'\b\d{2}:\d{2}:\d{2}(?:[.,:]\d{1,3})?\b'), '<time>'),
    # Unix epoch seconds or milliseconds (QDateTime::toSecsSinceEpoch / toMSecsSinceEpoch).
    (re.compile(r'\b1[6-9]\d{8}(?:\d{3})?\b'), '<epoch>'),
]

# Names whose digits are a clock or a pid.
NAME_NORMALISE = [
    (re.compile(r'\d{4}-\d{2}-\d{2}(?:[ _T]\d{2}[-.:]?\d{2}[-.:]?\d{2})?'), '<date>'),
    (re.compile(r'(?<=[-.])\d{2,7}(?=\.(?:ini|tmp|lock)$)'), '<pid>'),
]

# Columns that hold a clock value (a row's time of creation or of change).
CLOCK_COLUMNS = {'Timestamp', 'CreatedAt', 'UpdatedAt', 'LastOpened', 'Time', 'Date'}


def norm_text(text, home):
    text = text.replace(home, '<HOME>')
    for pattern, repl in NORMALISE:
        text = pattern.sub(repl, text)
    return text


def norm_name(rel):
    for pattern, repl in NAME_NORMALISE:
        rel = pattern.sub(repl, rel)
    return rel


def is_sqlite(path):
    try:
        with open(path, 'rb') as f:
            return f.read(16) == b'SQLite format 3\x00'
    except OSError:
        return False


def sqlite_dump(path, home):
    """{'schema': [...], 'table <name>': [rows as text]} with clock columns masked."""
    out = {}
    db = sqlite3.connect('file:%s?mode=ro' % path, uri=True)
    try:
        out['schema'] = sorted(norm_text(r[0], home)
                               for r in db.execute("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL"))
        tables = [r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")]
        for table in tables:
            cursor = db.execute('SELECT * FROM "%s"' % table.replace('"', '""'))
            names = [d[0] for d in cursor.description]
            rows = []
            for row in cursor:
                cells = []
                for name, value in zip(names, row):
                    if name in CLOCK_COLUMNS and value not in (None, ''):
                        value = '<clock>'
                    elif isinstance(value, bytes):
                        value = 'blob:%d:%s' % (len(value), hashlib.sha256(value).hexdigest()[:12])
                    elif isinstance(value, str):
                        value = norm_text(value, home)
                    cells.append('%s=%r' % (name, value))
                rows.append(', '.join(cells))
            # Row order is not a stored fact (no ORDER BY in either client's reads of these
            # tables), but the Id values are: they stay in the text.
            out['table ' + table] = sorted(rows)
        out['pragma user_version'] = [str(db.execute('PRAGMA user_version').fetchone()[0])]
        out['pragma journal_mode'] = [str(db.execute('PRAGMA journal_mode').fetchone()[0])]
    finally:
        db.close()
    return out


def read_text(path, home):
    with open(path, 'rb') as f:
        raw = f.read()
    if b'\x00' in raw[:4096]:
        return None, raw
    try:
        text = raw.decode('utf-8')
    except UnicodeDecodeError:
        return None, raw
    return norm_text(text, home).splitlines(), raw


def snapshot(home):
    """{normalised relative path: entry} for everything under home."""
    home = os.path.abspath(home)
    entries = {}
    for root, dirs, files in os.walk(home):
        dirs.sort()
        for name in sorted(dirs) + sorted(files):
            path = os.path.join(root, name)
            rel = os.path.relpath(path, home)
            st = os.lstat(path)
            entry = {'real': rel, 'mode': stat.S_IMODE(st.st_mode)}
            if stat.S_ISLNK(st.st_mode):
                entry['type'] = 'link'
                entry['target'] = norm_text(os.readlink(path), home)
            elif stat.S_ISDIR(st.st_mode):
                entry['type'] = 'dir'
            else:
                entry['type'] = 'file'
                entry['size'] = st.st_size
                if is_sqlite(path):
                    entry['kind'] = 'sqlite'
                    entry['content'] = sqlite_dump(path, home)
                else:
                    lines, raw = read_text(path, home)
                    entry['sha'] = hashlib.sha256(raw).hexdigest()[:12]
                    if lines is None:
                        entry['kind'] = 'binary'
                    else:
                        entry['kind'] = 'text'
                        entry['lines'] = lines
                        entry['bom'] = raw.startswith(b'\xef\xbb\xbf')
                        entry['crlf'] = b'\r\n' in raw
                        entry['final_newline'] = raw.endswith(b'\n')
            key = norm_name(rel)
            while key in entries:      # two names that normalise alike: keep both
                key += '+'
            entries[key] = entry
    return entries


def load_allowed(path=ALLOWED):
    """[(pattern, aspect, difference id)] from home-differences.txt."""
    allowed = []
    if not os.path.exists(path):
        return allowed
    with open(path, encoding='utf-8') as f:
        for line in f:
            line = line.split('#', 1)[0].strip()
            if not line:
                continue
            pattern, aspect, ident = line.split(None, 2)
            allowed.append((pattern, aspect, ident.strip()))
    return allowed


def excused(allowed, rel, aspect):
    for pattern, a, ident in allowed:
        if fnmatch.fnmatchcase(rel, pattern) and (a == '*' or a == aspect):
            return ident
    return None


def diff_lines(a, b, limit=12):
    import difflib
    out = list(difflib.unified_diff(a, b, 'C++', 'Rust', lineterm='', n=1))[2:]
    return out[:limit] + (['... (%d more lines)' % (len(out) - limit)] if len(out) > limit else [])


def compare(cpp, rust, base=None, allowed=None):
    """[{'path', 'aspect', 'detail', 'excused'}] for every way the two homes differ.

    With base (the home both started from), a file neither client touched is
    reported as such so the report can say what each client wrote.
    """
    allowed = load_allowed() if allowed is None else allowed
    found = []

    def add(rel, aspect, detail):
        found.append({'path': rel, 'aspect': aspect, 'detail': detail, 'excused': excused(allowed, rel, aspect)})

    inside = {}   # a folder only one home has: what is in it counts on the folder's row
    for rel in sorted(set(cpp) | set(rust)):
        a, b = cpp.get(rel), rust.get(rel)
        if a is None or b is None:
            parent = next((d for d in inside if rel.startswith(d + os.sep)), None)
            if parent is not None:
                inside[parent][1] += 1
                continue
        if a is None:
            add(rel, 'only-rust', '%s only in the Rust home' % b['type'])
            if b['type'] == 'dir':
                inside[rel] = [found[-1], 0]
            continue
        if b is None:
            add(rel, 'only-cpp', '%s only in the C++ home' % a['type'])
            if a['type'] == 'dir':
                inside[rel] = [found[-1], 0]
            continue
        if a['type'] != b['type']:
            add(rel, 'type', 'C++ %s, Rust %s' % (a['type'], b['type']))
            continue
        if a['mode'] != b['mode']:
            add(rel, 'mode', 'C++ %o, Rust %o' % (a['mode'], b['mode']))
        if a['type'] == 'link' and a['target'] != b['target']:
            add(rel, 'target', 'C++ -> %s, Rust -> %s' % (a['target'], b['target']))
        if a['type'] != 'file':
            continue
        if a.get('kind') != b.get('kind'):
            add(rel, 'kind', 'C++ %s, Rust %s' % (a.get('kind'), b.get('kind')))
            continue
        if a['kind'] == 'sqlite':
            for part in sorted(set(a['content']) | set(b['content'])):
                x, y = a['content'].get(part, []), b['content'].get(part, [])
                if x != y:
                    aspect = 'schema' if part == 'schema' else part
                    add(rel, aspect, diff_lines(x, y))
        elif a['kind'] == 'text':
            for flag in ('bom', 'crlf', 'final_newline'):
                if a[flag] != b[flag]:
                    add(rel, flag, 'C++ %s, Rust %s' % (a[flag], b[flag]))
            if a['lines'] != b['lines']:
                add(rel, 'content', diff_lines(a['lines'], b['lines']))
        elif a['sha'] != b['sha']:
            add(rel, 'content', 'binary: C++ %d bytes %s, Rust %d bytes %s' % (a['size'], a['sha'], b['size'], b['sha']))
    for item, count in inside.values():
        if count:
            item['detail'] += ', with %d entries inside' % count
    if base is not None:
        for item in found:
            if item['aspect'] in ('only-cpp', 'only-rust') and item['path'] in base:
                item['detail'] += ' (it was in the home both started from)'
    return found


def written(before, after):
    """Paths a client created or changed, against the home it started from."""
    out = []
    for rel in sorted(after):
        b = before.get(rel)
        a = after[rel]
        if b is None:
            out.append((rel, 'new'))
        elif a['type'] == 'file' and (a.get('sha'), a.get('content'), a['mode']) != (b.get('sha'), b.get('content'), b['mode']):
            out.append((rel, 'changed'))
    out += [(rel, 'removed') for rel in sorted(set(before) - set(after))]
    return out


def collapse(written_paths):
    """{path: state}, with what is inside a new folder counted on the folder's row."""
    out, new_dirs = {}, []
    for rel, state in written_paths:
        parent = next((d for d in new_dirs if rel.startswith(d + os.sep)), None)
        if parent is not None:
            out[parent][1] += 1
            continue
        out[rel] = [state, 0]
        if state == 'new':
            new_dirs.append(rel)
    return {rel: state if not inside else '%s (%d inside)' % (state, inside)
            for rel, (state, inside) in out.items()}


def report(found, cpp_written=None, rust_written=None):
    """Markdown lines for docs/acceptance.md."""
    lines = []
    if cpp_written is not None:
        lines += ['What each client wrote to its home during the show day and quit (names normalised):', '',
                  '| Path | C++ | Rust |', '|---|---|---|']
        c, r = collapse(cpp_written), collapse(rust_written)
        for rel in sorted(set(c) | set(r)):
            lines.append('| `%s` | %s | %s |' % (rel, c.get(rel, ''), r.get(rel, '')))
        lines.append('')
    failing = [f for f in found if not f['excused']]
    kept = [f for f in found if f['excused']]
    lines.append('Differences that fail: %s' % ('none.' if not failing else len(failing)))
    for f in failing:
        lines += ['', '- `%s` (%s)' % (f['path'], f['aspect'])]
        detail = f['detail']
        if isinstance(detail, list):
            lines += ['', '  ```diff'] + ['  ' + d for d in detail] + ['  ```']
        else:
            lines[-1] += ': ' + detail
    lines += ['', 'Differences kept on purpose: %s' % ('none.' if not kept else '')]
    if kept:
        lines += ['', '| Path | What | DIFFERENCES.md entry, or where it is checked |', '|---|---|---|']
        for f in kept:
            detail = f['detail'] if isinstance(f['detail'], str) else f['aspect']
            lines.append('| `%s` | %s | `%s` |' % (f['path'], detail.replace('|', '\\|'), f['excused']))
    return lines


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('cpp')
    parser.add_argument('rust')
    parser.add_argument('--base')
    args = parser.parse_args()
    cpp, rust = snapshot(args.cpp), snapshot(args.rust)
    base = snapshot(args.base) if args.base else None
    found = compare(cpp, rust, base)
    cw = written(base, cpp) if base else None
    rw = written(base, rust) if base else None
    print('\n'.join(report(found, cw, rw)))
    return 1 if any(not f['excused'] for f in found) else 0


if __name__ == '__main__':
    sys.exit(main())
