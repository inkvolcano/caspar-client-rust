"""Reconstruct the scripts the original client writes, from its source.

UpdateDialog::writeUpdaterScript, UpdateDialog::writeRestoreScript and
ClientRestart::restart build Windows batch files by string concatenation. The
same reconstruction tools/test-updater.py uses (read the `text +=` statements
in order, splice in the named values) produces them here with fixed paths, and
crates/caspar-updater/tests/scripts.rs requires the port to write the same
bytes.

    python3 updater_scripts.py /path/to/casparcg-client OUTDIR
"""

import io
import os
import re
import sys

SUBSTITUTIONS = {
    'installDir': r'C:\Program Files\CasparCG Client',
    'zip': r'C:\Program Files\CasparCG Client\updates\casparcg-client-v2.3.1-209-windows.zip',
    'folder': r'C:\Program Files\CasparCG Client\updates',
    'exe': r'C:\Program Files\CasparCG Client\casparcg-client.exe',
    'runningVersion': '2.3.1 build 208',
    'databaseFile': r'C:\Users\venue\.CasparCG\Client\Database.s3db',
}


def literal(text):
    # One escape at a time, left to right: "\\replaced" is a backslash and
    # "replaced", not a backslash and a carriage return. (test-updater.py
    # replaces in passes, which gets that wrong; none of its paths begin with
    # r or n, so it never showed.)
    escapes = {'r': '\r', 'n': '\n', '"': '"', '\\': '\\', 't': '\t'}
    return re.sub(r'\\(.)', lambda m: escapes.get(m.group(1), m.group(1)), text)


def reconstruct(body, names):
    unknown = set(re.findall(r'\+\s*([A-Za-z_]\w*)\s*(?:\+|;)', body)) - set(names)
    unknown -= {'QString', 'text'}
    if unknown:
        raise SystemExit('names this does not substitute: %s' % sorted(unknown))

    pattern = re.compile(r'"((?:[^"\\]|\\.)*)"'
                         r'|\b(' + '|'.join(re.escape(n) for n in names) + r')\b'
                         r'|\.arg\((\w+)\)')
    script = ''
    for statement in re.findall(r'text \+=(.*?);\s*\n', body, re.DOTALL):
        piece = ''
        for match in pattern.finditer(statement):
            lit, name, arg = match.group(1), match.group(2), match.group(3)
            if lit is not None:
                piece += literal(lit)
            elif name is not None:
                piece += names[name]
            else:
                piece = piece.replace('%1', names[arg])
        script += piece
    return script


def main():
    client, out = sys.argv[1], sys.argv[2]
    source = io.open(os.path.join(client, 'src', 'Widgets', 'UpdateDialog.cpp'), encoding='utf-8').read()

    for function, script_name, golden in (
            ('writeUpdaterScript', 'apply-update.cmd', 'updater.cmd'),
            ('writeRestoreScript', 'restore-previous.cmd', 'restore.cmd')):
        body = source[source.index('QString UpdateDialog::' + function):]
        body = body[:body.index('script.write(')]
        names = dict(SUBSTITUTIONS)
        # QDir::toNativeSeparators(scriptPath): the script names itself.
        body = body.replace('QDir::toNativeSeparators(scriptPath)', 'scriptPath')
        names['scriptPath'] = SUBSTITUTIONS['folder'] + '\\' + script_name
        io.open(os.path.join(out, golden), 'w', encoding='utf-8', newline='').write(reconstruct(body, names))

    restart = io.open(os.path.join(client, 'src', 'Widgets', 'ClientRestart.cpp'), encoding='utf-8').read()
    body = restart[restart.index('QString text;'):restart.index('QFile script(')]
    names = {'exe': SUBSTITUTIONS['exe'], 'pid': '14952'}
    io.open(os.path.join(out, 'restart.cmd'), 'w', encoding='utf-8', newline='').write(reconstruct(body, names))


if __name__ == '__main__':
    main()
