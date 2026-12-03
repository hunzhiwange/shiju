#!/usr/bin/env python3
"""Apply reviewed session skill scan to exact CodeBuddy 2.179.3."""
import hashlib
import json
from pathlib import Path
import sys


def apply(root, patch):
    package = json.loads((root / 'package.json').read_bytes().decode('utf-8'))
    if (package['name'], package['version']) != ('@tencent-ai/codebuddy-code', patch['version']):
        raise SystemExit('CodeBuddy package identity mismatch')
    updates = []
    for row in patch['files']:
        path = root / row['path']
        raw = path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != row['sha256']:
            raise SystemExit('CodeBuddy source checksum mismatch: ' + row['path'])
        text = raw.decode('utf-8')
        for before, after in row['replacements']:
            if text.count(before) != 1:
                raise SystemExit('CodeBuddy patch context mismatch: ' + row['path'])
            text = text.replace(before, after)
        updates.append((path, text.encode('utf-8')))
    for path, raw in updates:
        # Windows text output would translate LF and depend on the active code page.
        path.write_bytes(raw)


if __name__ == '__main__':
    patch = json.loads(Path(__file__).with_name('patch.json').read_bytes().decode('utf-8'))
    apply(Path(sys.argv[1]), patch)
    print('Patched fixed CodeBuddy 2.179.3')
