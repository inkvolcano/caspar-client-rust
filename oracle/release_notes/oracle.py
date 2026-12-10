"""Run the original tools/release-notes.py over prepared changelog diffs.

    python3 oracle.py <casparcg-client checkout> <dir of *.diff>

For each <case>.diff writes <case>.golden beside it: exactly what the original's
notes_since() returns for that diff (no trailing newline added). The original
module is loaded unchanged; only its git() is replaced so that the diff comes
from the file instead of from a repository.
"""

import importlib.util
import io
import os
import sys

client, cases = sys.argv[1], sys.argv[2]
spec = importlib.util.spec_from_file_location(
    'release_notes', os.path.join(client, 'tools', 'release-notes.py'))
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)

for name in sorted(os.listdir(cases)):
    if not name.endswith('.diff'):
        continue
    # newline='' keeps \r and other line breaks as they are, as git's output would.
    diff = io.open(os.path.join(cases, name), encoding='utf-8', newline='').read()
    mod.base_commit = lambda build: 'base'
    mod.git = lambda *args, _diff=diff: _diff
    out = mod.notes_since(0)
    with io.open(os.path.join(cases, name[:-5] + '.golden'), 'w', encoding='utf-8', newline='') as f:
        f.write(out)
    print('%-40s %d bytes' % (name, len(out)))
