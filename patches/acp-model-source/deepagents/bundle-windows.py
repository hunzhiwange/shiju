"""Fold the reviewed Windows helpers into the fixed CLI; no npm or supplier code runs."""
import re
from pathlib import Path
import runpy
import sys

HERE = Path(__file__).resolve().parent


def bundle(package):
    original_argv = sys.argv
    try:
        sys.argv = ['apply.py', str(package)]
        runpy.run_path(str(HERE / 'apply.py'), run_name='__main__')
        sys.argv = ['apply-windows.py', str(package)]
        runpy.run_path(str(HERE / 'apply-windows.py'), run_name='__main__')
    finally:
        sys.argv = original_argv
    dist = package / 'dist'
    # Each helper keeps its own lexical scope and aliases. Hoist only its fixed
    # imports; reject unfamiliar syntax rather than guessing at module semantics.
    namespaces = []
    imports = []
    exports = {}
    for index, name in enumerate(('guard', 'linux-mcp', 'mcp', 'skills')):
        source = (dist / f'shiju-{name}.mjs').read_text(encoding='utf-8')
        bindings = []
        for line in source.splitlines():
            match = re.fullmatch(r'import (.+) from "([^"]+)";', line)
            if not match:
                if line.startswith('import '):
                    raise ValueError('Unrecognized reviewed helper import')
                continue
            names, module = match.groups()
            if module == './shiju-linux-mcp.mjs':
                bindings.append('const { linuxSelection, runProjectedMcp } = shijuHelper1;')
            else:
                alias = f'shijuImport{len(imports)}'
                imports.append(f'import * as {alias} from "{module}";')
                bindings.append(f'const {names} = {alias};' if names.startswith('{')
                                else f'const {names} = {alias}.default;')
            source = source.replace(line + '\n', '', 1)
        public = re.findall(r'export (?:async )?function (\w+)\(', source)
        source = source.replace('export async function ', 'async function ').replace('export function ', 'function ')
        if 'export ' in source:
            raise ValueError('Unrecognized reviewed helper export')
        namespaces.append(f'const shijuHelper{index} = (() => {{\n' + '\n'.join(bindings)
                          + '\n' + source + '\nreturn { ' + ', '.join(public) + ' };\n})();\n')
        exports[name] = (index, public)
    entry = dist / 'cli.js'
    source = entry.read_text(encoding='utf-8')
    for name in ('guard', 'mcp', 'skills'):
        index, public = exports[name]
        pattern = r'import \{ [^\n]+ \} from "\./shiju-' + name + r'\.mjs";\n'
        source, count = re.subn(pattern, '', source)
        if count != 1:
            raise ValueError('Reviewed CLI helper import mismatch')
    # Initialization precedes the upstream CLI main routine. Arguments are
    # assembled in-process only from the private host file, never from CLI flags.
    startup = (HERE / 'windows-startup.mjs').read_text(encoding='utf-8')
    header = '\n'.join(imports) + '\n' + ''.join(namespaces)
    header += '\n'.join(f'const {{ {", ".join(exports[name][1])} }} = shijuHelper{exports[name][0]};'
                        for name in ('guard', 'mcp', 'skills')) + '\n' + startup
    source = source.replace('import fs from "node:fs";\n', 'import fs from "node:fs";\n' + header, 1)
    source = re.sub(r'(?m)[ \t]+$', '', source)
    entry.write_bytes(source.encode('utf-8'))
    # Only the CLI is retained in the install recipe; development helpers and
    # Python transports are not part of this Windows process's executable tree.
    for file in dist.glob('shiju-*'):
        file.unlink()


if __name__ == '__main__':
    if len(sys.argv) != 2:
        raise SystemExit('usage: bundle-windows.py <private staged package>')
    bundle(Path(sys.argv[1]))
