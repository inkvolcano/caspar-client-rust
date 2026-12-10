#!/usr/bin/env python3
"""Build and run the original client's own test suites on Linux, as a reference.

    oracle/suites/run.py /path/to/casparcg-client [options] [suite ...]

    --out DIR      where binaries, logs and results go (default oracle/suites/build)
    --list         print the suites and how each would be built, then stop
    --no-qttest    skip src/Tests (the QtTest binary, which needs the whole client built)
    --only-qttest  run only src/Tests
    --jobs N       parallel compiles (default: CPU count)
    --timeout S    per-suite run timeout in seconds (default 300)
    --windows      on Windows: run only the suites that drive cmd.exe scripts

Nothing in the original is ported or edited. Each tools/test-<name>.bat is read
as the specification of its build: the sources, include folders, defines, moc'd
headers, generated files, Qt libraries and working directory it names are
translated from MSVC to g++ and Qt 6 on Linux. So a suite added or changed in the
original is picked up without touching this script.

Results go to OUT/results.json, OUT/summary.md and OUT/logs/<suite>.log. The exit
status is 0 only if every suite that ran built and reported no failures; suites
that cannot run on Linux are listed as skipped with the reason (see SKIPS).
"""

import argparse
import concurrent.futures
import glob
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))

# Suites that are not run here, and why. Everything else is built and run.
SKIPS = {
    # Not a suite: a manual probe that takes media files on its command line.
    'test-mediaprobe': 'a manual probe for media files, not a suite (check-all.py does not run it)',
    # These two run Windows batch scripts with cmd.exe; the windows job in
    # .github/workflows/oracle.yml runs them instead.
    'test-updater': 'drives install-update.cmd through cmd.exe: run by the Windows job',
    'test-bootstrap': 'drives install-update.cmd through cmd.exe: run by the Windows job',
}

# Sources added to a suite's build here, with the reason. Each one is a place where
# the original's .bat no longer builds as written, on any platform.
EXTRA_SOURCES = {
    'test-server': ['stubs/live-run-sheet.cpp'],
    'test-push': ['stubs/live-run-sheet.cpp'],
}

# Assertions expected to fail here, by suite and exact wording, with the reason.
# A run passes when a suite's failures are exactly these: a new failure, or one of
# these starting to pass, is reported. src/Tests entries are "Class::function()".
WINDOWS_PATHS = 'Windows behaviour: QDir treats a backslash as a separator only on Windows'
WINDOWS_COMPARE = 'Windows behaviour: paths compare case-insensitively with either slash'
QUEUED_OSC = ('fails in the original on every platform: OSC control messages are '
              'dispatched with a queued call since build 321, and the test counts '
              'before the event loop runs')
HOTKEY_INDEX = ('fails in the original on every platform: setInvokeHotkeyIndex(1) is '
                'ignored on a command with no invokes, so the round trip reads 0')
KNOWN_FAILURES = {
    'test-install': {
        'a windows-style path lands where a forward-slash one would': WINDOWS_PATHS,
        'a deeper file too': WINDOWS_PATHS,
        'no backslash in the key: css\\deep\\a.css': WINDOWS_PATHS,
        'the pack does not hold exactly what it should': WINDOWS_PATHS,
    },
    'test-serverprocess': {
        'the same file written two ways is the same': WINDOWS_COMPARE,
        'the scanner is beside the server': WINDOWS_COMPARE,
    },
    'src/Tests': {
        'TemplateCommandTest::xmlRoundtripAllProperties()': HOTKEY_INDEX,
        'OscPacketGuardTest::aValidMessageStillArrives()': QUEUED_OSC,
        'OscPacketGuardTest::aValidMessageAfterABadOneStillArrives()': QUEUED_OSC,
    },
}


def apply_known(result, seen):
    """Turn 'failed' into 'passed-except-known' when the failures are exactly the known ones."""
    expected = KNOWN_FAILURES.get(result['suite'])
    if not expected or result['status'] not in ('failed', 'passed'):
        return
    if sorted(seen) == sorted(expected):
        result['status'] = 'passed-except-known'
        result['known_failures'] = {k: expected[k] for k in sorted(expected)}
    else:
        result['status'] = 'failed'
        result['unexpected'] = sorted(set(seen) - set(expected))
        result['no_longer_failing'] = sorted(set(expected) - set(seen))


WINDOWS_SUITES = {'test-updater', 'test-bootstrap'}

# check-all.py's network suites: they start servers on spare ports and need PHP.
NETWORK = {'test-server', 'test-push', 'test-pull', 'test-github'}

QT_MODULES = ['QtCore', 'QtGui', 'QtWidgets', 'QtNetwork', 'QtSql', 'QtCore5Compat',
              'QtWebSockets', 'QtMultimedia', 'QtTest', 'QtConcurrent', 'QtXml']


def qt_paths():
    def var(name, default):
        try:
            out = subprocess.run(['pkg-config', '--variable=' + name, 'Qt6Core'],
                                 capture_output=True, text=True, check=True).stdout.strip()
            return out or default
        except (OSError, subprocess.CalledProcessError):
            return default

    inc = var('includedir', '/usr/include/x86_64-linux-gnu/qt6')
    libexec = var('libexecdir', '/usr/lib/qt6/libexec')
    moc = os.path.join(libexec, 'moc')
    if not os.access(moc, os.X_OK):
        moc = shutil.which('moc-qt6') or '/usr/lib/qt6/libexec/moc'
    return inc, moc


# --------------------------------------------------------------------------------
# Reading a .bat


def logical_lines(text):
    """Join ^-continued lines; drop comments and blank lines."""
    out, cur = [], ''
    for raw in text.splitlines():
        line = raw.rstrip()
        if line.endswith('^'):
            cur += line[:-1] + ' '
            continue
        cur += line
        stripped = cur.strip()
        cur = ''
        if not stripped or re.match(r'(?i)^(rem\b|@echo|::)', stripped):
            continue
        out.append(stripped)
    return out


class Spec:
    def __init__(self, name):
        self.name = name
        self.moc = []          # (header, output)
        self.generated = {}    # path -> text
        self.sources = []
        self.includes = []
        self.defines = []
        self.libs = []
        self.build_cwd = None
        self.run_cwd = None
        self.python = None     # a .bat that only runs a python script

    def describe(self):
        if self.python:
            return 'python ' + self.python
        return '%d sources, moc %d, libs %s, run in %s' % (
            len(self.sources), len(self.moc), ' '.join(self.libs) or '-', self.run_cwd)


def parse_bat(path, client, out):
    """Turn tools/<name>.bat into a Spec, with paths resolved for this machine."""
    name = os.path.splitext(os.path.basename(path))[0]
    tools = os.path.join(client, 'tools')
    spec = Spec(name)
    # check-all.py starts every .bat from the repository root, so that is where a
    # relative path points until the script changes directory.
    cwd = client

    def subst(s):
        s = s.replace('%HERE%', tools + '/').replace('%~dp0', tools + '/')
        s = s.replace('%OUT%', out)
        s = s.replace('\\\\', '\\').replace('\\', '/')
        return s

    def resolve(p):
        p = subst(p.strip('"'))
        if p.startswith('%QT%'):
            return None
        p = os.path.normpath(p if os.path.isabs(p) else os.path.join(cwd, p))
        return p

    with open(path, encoding='utf-8', errors='replace') as f:
        lines = logical_lines(f.read())

    for line in lines:
        low = line.lower()
        m = re.match(r'(?i)^python3?\s+(\S+)', line)
        if m:
            spec.python = resolve(m.group(1))
            continue
        m = re.match(r'(?i)^cd\s+(?:/d\s+)?(.+)$', line)
        if m:
            cwd = resolve(m.group(1))
            if spec.sources:
                spec.run_cwd = cwd
            else:
                spec.build_cwd = cwd
            continue
        m = re.match(r'^(>>?)\s*"?([^"\s]+)"?\s+echo\s?(.*)$', line)
        if m:
            target = resolve(m.group(2))
            prev = spec.generated.get(target, '') if m.group(1) == '>>' else ''
            spec.generated[target] = prev + m.group(3) + '\n'
            continue
        if '\\moc.exe' in low:
            parts = shlex.split(line.replace('\\', '/'), posix=True)
            header = resolve(parts[1])
            output = resolve(parts[parts.index('-o') + 1])
            spec.moc.append((header, output))
            continue
        if re.match(r'(?i)^cl\s', line):
            parse_cl(line, spec, resolve)
            continue

    if spec.run_cwd is None:
        spec.run_cwd = cwd
    spec.sources += [os.path.join(HERE, p) for p in EXTRA_SOURCES.get(name, [])]
    return spec


def parse_cl(line, spec, resolve):
    # Drop output redirection: build output is always captured here.
    line = re.sub(r'\s+>\s*"[^"]*"\s*2>&1\s*$', '', line)
    tokens = re.findall(r'"[^"]*"|\S+', line)[1:]
    linking = False
    i = 0
    while i < len(tokens):
        t = tokens[i]
        i += 1
        if t.lower() == '/link':
            linking = True
            continue
        if linking:
            m = re.match(r'(?i)^(Qt6\w+)\.lib$', t)
            if m:
                spec.libs.append(m.group(1))
            elif t.lower().endswith('.lib'):
                spec.libs.append('#' + t)  # a Windows system library: ignored on Linux
            continue
        if t.startswith('/I'):
            p = t[2:] or tokens[i]
            if not t[2:]:
                i += 1
            r = resolve(p)
            if r:
                spec.includes.append(r)
            continue
        if t.startswith('/D'):
            spec.defines.append(t[2:].strip('"'))
            continue
        if t.startswith('/') or t.startswith('-'):
            continue
        r = resolve(t)
        if r and re.search(r'\.(cpp|c|cc)$', r):
            if any(c in r for c in '*?'):
                spec.sources.extend(sorted(glob.glob(r)))
            else:
                spec.sources.append(r)


# --------------------------------------------------------------------------------
# Building and running


def sh(cmd, cwd, log, timeout=None, env=None):
    log.write('$ ' + ' '.join(shlex.quote(c) for c in cmd) + '\n')
    log.flush()
    try:
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           text=True, errors='replace', timeout=timeout, env=env)
    except subprocess.TimeoutExpired as e:
        text = e.stdout or ''
        if isinstance(text, bytes):
            text = text.decode('utf-8', 'replace')
        log.write(text + '\n[timed out after %ss]\n' % timeout)
        return None, text
    log.write(p.stdout)
    return p.returncode, p.stdout


def compile_suite(spec, client, out, qtinc, moc):
    """Returns (ok, binary) and writes the build half of the log."""
    os.makedirs(out, exist_ok=True)
    logpath = os.path.join(out, 'build.log')
    with open(logpath, 'w') as log:
        for path, text in spec.generated.items():
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, 'w') as f:
                f.write(text)
            log.write('generated %s\n' % path)
        for header, output in spec.moc:
            code, _ = sh([moc, header, '-o', output], spec.build_cwd or out, log)
            if code != 0:
                return False, None

        binary = os.path.join(out, spec.name)
        qt = [qtinc] + [os.path.join(qtinc, m) for m in QT_MODULES]
        libs = [l for l in spec.libs if not l.startswith('#')]
        # Qt6Core5Compat etc. are named the same on Linux; QtTest and QtGui pull
        # in nothing extra. -ffunction-sections/--gc-sections is the stand-in for
        # MSVC's /Gy /OPT:REF, which several suites rely on to drop functions that
        # reach parts of the client they do not build.
        cmd = (['g++', '-std=c++17', '-fPIC', '-O1', '-g0', '-w', '-pthread',
                '-ffunction-sections', '-fdata-sections']
               + ['-D' + d for d in spec.defines]
               + ['-I' + i for i in spec.includes]
               + ['-I' + i for i in qt]
               + ['-o', binary] + spec.sources
               + ['-Wl,--gc-sections']
               + ['-l' + l for l in libs])
        code, _ = sh(cmd, spec.build_cwd or out, log)
        return code == 0, binary


OK = ('passed', 'stood-down', 'passed-except-known')
COUNT = re.compile(r'(\d+) passed, (\d+) failed')


def run_suite(spec, client, outroot, qtinc, moc, timeout):
    out = os.path.join(outroot, 'work', spec.name)
    logdir = os.path.join(outroot, 'logs')
    os.makedirs(logdir, exist_ok=True)
    result = {'suite': spec.name, 'network': spec.name in NETWORK}
    started = time.time()

    env = dict(os.environ)
    env.setdefault('QT_QPA_PLATFORM', 'offscreen')
    env['TEMP'] = env['TMP'] = os.path.join(out, 'tmp')
    os.makedirs(env['TEMP'], exist_ok=True)

    if spec.python:
        cmd, ok, binary = [sys.executable, spec.python], True, None
    else:
        ok, binary = compile_suite(spec, client, out, qtinc, moc)
        cmd = [binary]
    result['build_seconds'] = round(time.time() - started, 1)

    runlog = os.path.join(out, 'run.log')
    if not ok:
        result.update(status='build-failed', passed=0, failed=0)
        output = ''
    else:
        t0 = time.time()
        with open(runlog, 'w') as log:
            code, output = sh(cmd, spec.run_cwd, log, timeout=timeout, env=env)
        result['run_seconds'] = round(time.time() - t0, 1)
        result['exit_code'] = code
        m = COUNT.findall(output or '')
        if m:
            result['passed'] = int(m[-1][0])
            result['failed'] = int(m[-1][1])
        else:
            result['passed'] = result['failed'] = 0
        if code is None:
            result['status'] = 'timeout'
        elif not m:
            result['status'] = 'no-count'
        elif result['failed'] == 0 and code == 0:
            result['status'] = 'passed' if result['passed'] else 'stood-down'
        else:
            result['status'] = 'failed'
        result['fail_lines'] = [l.strip() for l in (output or '').splitlines()
                                if l.strip().startswith('FAIL')][:200]
        apply_known(result, [re.sub(r'^FAIL\s+', '', l) for l in result['fail_lines']])

    with open(os.path.join(logdir, spec.name + '.log'), 'w') as log:
        for part in ('build.log', 'run.log'):
            p = os.path.join(out, part)
            if os.path.exists(p):
                log.write('==== %s ====\n' % part)
                with open(p, errors='replace') as f:
                    log.write(f.read())
    return result


# --------------------------------------------------------------------------------
# src/Tests: the QtTest binary, built with the client's own CMake


def run_qttest(client, outroot, jobs, timeout):
    build = os.path.join(outroot, 'qttest')
    logdir = os.path.join(outroot, 'logs')
    os.makedirs(build, exist_ok=True)
    os.makedirs(logdir, exist_ok=True)
    result = {'suite': 'src/Tests', 'network': False}
    started = time.time()
    with open(os.path.join(logdir, 'src-Tests.log'), 'w') as log:
        code, _ = sh(['cmake', '-S', os.path.join(client, 'src'), '-B', build,
                      '-DCMAKE_BUILD_TYPE=Release'], build, log)
        if code == 0:
            code, _ = sh(['cmake', '--build', build, '--target', 'casparcg_tests',
                          '-j', str(jobs)], build, log)
        result['build_seconds'] = round(time.time() - started, 1)
        if code != 0:
            result.update(status='build-failed', passed=0, failed=0)
            return result
        binary = os.path.join(build, 'Tests', 'casparcg_tests')
        env = dict(os.environ)
        env.setdefault('QT_QPA_PLATFORM', 'offscreen')
        t0 = time.time()
        code, output = sh([binary], build, log, timeout=timeout, env=env)
    result['run_seconds'] = round(time.time() - t0, 1)
    result['exit_code'] = code
    # QtTest prints one "Totals: N passed, M failed, ..." line per test class.
    totals = re.findall(r'Totals: (\d+) passed, (\d+) failed, (\d+) skipped', output or '')
    result['passed'] = sum(int(t[0]) for t in totals)
    result['failed'] = sum(int(t[1]) for t in totals)
    result['skipped'] = sum(int(t[2]) for t in totals)
    result['classes'] = re.findall(r'\*{9} Start testing of (\w+) \*{9}', output or '')
    result['fail_lines'] = [l.strip() for l in (output or '').splitlines()
                            if l.startswith('FAIL!')][:200]
    if code is None:
        result['status'] = 'timeout'
    elif not totals:
        result['status'] = 'no-count'
    elif result['failed'] == 0 and code == 0:
        result['status'] = 'passed'
    else:
        result['status'] = 'failed'
    apply_known(result, [re.match(r'FAIL!\s*:\s*(\S+)', l).group(1) for l in result['fail_lines']])
    return result


# --------------------------------------------------------------------------------


def summary_md(results, skipped, commit):
    lines = ['# Original client test suites on Linux', '',
             'Original commit: `%s`' % commit, '',
             '| Suite | Status | Passed | Failed | Build s | Run s |',
             '|---|---|---:|---:|---:|---:|']
    for r in results:
        lines.append('| %s | %s | %d | %d | %s | %s |' % (
            r['suite'], r['status'], r.get('passed', 0), r.get('failed', 0),
            r.get('build_seconds', ''), r.get('run_seconds', '')))
    for name, why in sorted(skipped.items()):
        lines.append('| %s | skipped | | | | |' % name)
    tp = sum(r.get('passed', 0) for r in results)
    tf = sum(r.get('failed', 0) for r in results)
    lines += ['', '**%d assertions passed, %d failed.**' % (tp, tf), '']
    if skipped:
        lines += ['Skipped:', ''] + ['- `%s`: %s' % kv for kv in sorted(skipped.items())] + ['']
    known = [r for r in results if r.get('known_failures')]
    if known:
        lines += ['## Known failures (expected)', '']
        for r in known:
            for k, why in r['known_failures'].items():
                lines.append('- %s: `%s` - %s' % (r['suite'], k, why))
        lines.append('')
    bad = [r for r in results if r['status'] not in OK]
    if bad:
        lines += ['## Not passing', '']
        for r in bad:
            lines.append('### %s (%s)' % (r['suite'], r['status']))
            for l in r.get('fail_lines', [])[:40]:
                lines.append('    ' + l)
            for l in r.get('no_longer_failing', []):
                lines.append('    now passes (was a known failure): ' + l)
            lines.append('')
    return '\n'.join(lines) + '\n'


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('client')
    ap.add_argument('suites', nargs='*')
    ap.add_argument('--out', default=os.path.join(HERE, 'build'))
    ap.add_argument('--list', action='store_true')
    ap.add_argument('--no-qttest', action='store_true')
    ap.add_argument('--only-qttest', action='store_true')
    ap.add_argument('--jobs', type=int, default=os.cpu_count() or 2)
    ap.add_argument('--timeout', type=int, default=300)
    ap.add_argument('--windows', action='store_true')
    args = ap.parse_args()

    try:
        sys.stdout.reconfigure(line_buffering=True)
    except AttributeError:
        pass

    client = os.path.abspath(args.client)
    out = os.path.abspath(args.out)
    qtinc, moc = qt_paths()
    tools = os.path.join(client, 'tools')

    specs, skipped = [], {}
    for bat in sorted(glob.glob(os.path.join(tools, 'test-*.bat'))):
        name = os.path.splitext(os.path.basename(bat))[0]
        if args.suites and name not in args.suites:
            continue
        if args.windows:
            if name not in WINDOWS_SUITES:
                continue
        elif name in SKIPS:
            skipped[name] = SKIPS[name]
            continue
        specs.append(parse_bat(bat, client, os.path.join(out, 'work', name)))

    if args.list:
        for s in specs:
            print('  %-24s %s' % (s.name, s.describe()))
        for k, v in sorted(skipped.items()):
            print('  %-24s SKIP  %s' % (k, v))
        return 0

    try:
        commit = subprocess.run(['git', '-C', client, 'rev-parse', 'HEAD'],
                                capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        commit = 'unknown'

    results = []
    if not args.only_qttest:
        # Building is the slow part and each suite has its own folder, so suites
        # build in parallel. The network suites pick spare ports themselves.
        with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
            futs = {pool.submit(run_suite, s, client, out, qtinc, moc, args.timeout): s
                    for s in specs}
            for fut in concurrent.futures.as_completed(futs):
                r = fut.result()
                results.append(r)
                print('  %-24s %-12s %4d passed %4d failed' % (
                    r['suite'], r['status'], r.get('passed', 0), r.get('failed', 0)))
    if not args.no_qttest and not args.suites and not args.windows:
        print('  src/Tests: building the client libraries with CMake...')
        r = run_qttest(client, out, args.jobs, args.timeout)
        results.append(r)
        print('  %-24s %-12s %4d passed %4d failed' % (
            r['suite'], r['status'], r.get('passed', 0), r.get('failed', 0)))

    results.sort(key=lambda r: r['suite'])
    with open(os.path.join(out, 'results.json'), 'w') as f:
        json.dump({'original_commit': commit, 'results': results, 'skipped': skipped}, f, indent=1)
    with open(os.path.join(out, 'summary.md'), 'w') as f:
        f.write(summary_md(results, skipped, commit))

    tp = sum(r.get('passed', 0) for r in results)
    tf = sum(r.get('failed', 0) for r in results)
    bad = [r['suite'] for r in results if r['status'] not in OK]
    for r in results:
        if r['status'] in OK:
            continue
        print('\n%s (%s)' % (r['suite'], r['status']))
        for l in r.get('fail_lines', []):
            print('    ' + l)
        for l in r.get('no_longer_failing', []):
            print('    now passes (was a known failure): ' + l)
        if r['status'] in ('build-failed', 'no-count', 'timeout'):
            log = os.path.join(out, 'logs', r['suite'].replace('/', '-') + '.log')
            if os.path.exists(log):
                with open(log, errors='replace') as f:
                    tail = f.read().splitlines()[-40:]
                print('    ' + '\n    '.join(tail))
    print('\n%d assertions passed, %d failed; %d suites not passing%s' % (
        tp, tf, len(bad), (': ' + ', '.join(bad)) if bad else ''))
    print('results: %s' % os.path.join(out, 'summary.md'))
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
