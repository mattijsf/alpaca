# SPDX-License-Identifier: GPL-3.0-or-later
"""Build a native-compatible MAKI helper, then compile only project-owned sources."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib

from art import ROOT

HERE = Path(__file__).resolve().parent


def compiler():
    studio = Path(os.environ.get('WALKIT_STUDIO', ROOT.parent / 'walkit-studio')).resolve()
    # Ask Cargo which artifacts it built. Never pick an old rlib from target/*/deps.
    result = subprocess.run(['cargo', 'build', '--locked', '--lib', '--message-format=json-render-diagnostics'],
                            cwd=studio, check=True, stdout=subprocess.PIPE)
    artifacts = {}
    floors = {'walkit_studio': (0, 2, 1), 'walkit': (1, 3, 1)}
    for line in result.stdout.splitlines():
        item = json.loads(line)
        if item['reason'] != 'compiler-artifact':
            continue
        name = item['target']['name']
        if name not in floors:
            continue
        manifest = Path(item['manifest_path'])
        version = tomllib.loads(manifest.read_text())['package']['version']
        if tuple(map(int, version.split('.'))) < floors[name]:
            raise RuntimeError(f'{name} {version} is too old for native MAKI')
        print(f'{name} {version} from {manifest}')
        artifacts[name] = next(Path(f) for f in item['filenames'] if f.endswith('.rlib'))
    helper = ROOT / 'target/wal/compile'
    helper.parent.mkdir(parents=True, exist_ok=True)
    # Use Studio's Rust toolchain for both Cargo and rustc. Replace a stale helper
    # only after the new executable passes its native bytecode probe.
    with tempfile.TemporaryDirectory(dir=helper.parent) as tmp:
        exe = Path(tmp) / 'compile'
        subprocess.run(['rustc', '--edition=2021', HERE / 'compile.rs',
                        '-L', f'dependency={artifacts["walkit"].parent}',
                        '--extern', f'walkit={artifacts["walkit"]}',
                        '--extern', f'walkit_studio={artifacts["walkit_studio"]}',
                        '-o', exe], cwd=studio, check=True)
        subprocess.run([exe, '--check'], check=True)
        exe.replace(helper)
    return helper


def script(files, name, source):
    """Compile the exact bytes shipped in this archive."""
    with tempfile.TemporaryDirectory() as work:
        staged = Path(work) / (name + '.m')
        staged.write_bytes(source)
        subprocess.run([compiler(), staged], check=True)
        code = staged.with_suffix('.maki').read_bytes()
    files['scripts/' + name + '.m'] = source
    files['scripts/' + name + '.maki'] = code
