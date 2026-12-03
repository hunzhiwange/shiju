"""Deferred tests for DeepAgents' exact install closure and private startup boundary."""
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
MANAGED = ROOT / 'crates/libs/acp-agent-registry/src/managed_runtime'
sys.path.insert(0, str(ROOT / 'scripts'))
import prepare_deepagents_windows as prepare


class DeepAgentsWindowsComponents(unittest.TestCase):
    def test_both_architectures_pin_the_complete_dependency_closure_without_model_support(self):
        contract = json.loads(prepare.CONTRACT.read_text())
        lock = json.loads((MANAGED / 'deepagents-lock.json').read_text())
        expected_inputs = {hashlib.sha256(name.encode()).hexdigest()[:16] + '.tgz'
                           for name in lock['packages'] if name}
        patch = MANAGED / 'windows/deepagents.patch'
        for arch in ('x86_64', 'aarch64'):
            target = contract[arch]
            self.assertEqual(target['status'], 'reviewed')
            self.assertFalse(target['session_model'] or target['cli_local'])
            self.assertEqual(target['args'], [])
            self.assertEqual(target['patch_sha256'], hashlib.sha256(patch.read_bytes()).hexdigest())
            components = target['archive_components']
            self.assertEqual({prepare.input_name(c) for c in components}, expected_inputs)
            outputs = [p for c in components for p in c['members'].values()]
            self.assertEqual(len(outputs), len(set(outputs)))
            self.assertEqual(set(target['files']) - set(outputs),
                             {target['bin'], target['bin'].rsplit('/', 1)[0] + '/LICENSE'})
            self.assertEqual([p for p in target['files'] if p.endswith(('.exe', '.dll', '.node'))],
                             [target['bin']])
            self.assertIn(target['script'], target['original'])
            self.assertNotEqual(target['original'][target['script']], target['files'][target['script']])
            self.assertFalse(any(p.endswith(('.map', '.py')) for p in outputs))

    def test_integrity_failure_creates_no_runtime_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            inputs = base / 'inputs'
            inputs.mkdir()
            (inputs / 'node-x86_64.zip').write_bytes(b'corrupted input')
            with self.assertRaisesRegex(ValueError, 'input size or checksum mismatch'):
                prepare.prepare(inputs, base / 'output', 'x86_64')
            self.assertFalse((base / 'output').exists())

    def test_pnpm_paths_do_not_admit_traversal_or_arbitrary_at_components(self):
        safe = prepare.component_module().safe_path
        self.assertTrue(safe('node_modules/pkg/dist/node_modules/.pnpm/queue@1.0.0/node_modules/queue/index.js'))
        for path in ('node_modules/pkg@1.0/index.js', 'node_modules/.pnpm/../escape.js',
                     'node_modules/.pnpm/p@1/CON.js', 'node_modules/.pnpm/pkg@1/../escape.js'):
            self.assertFalse(safe(path))

    @unittest.skipUnless(shutil.which('node'), 'requires Node for the deferred JS boundary tests')
    def test_startup_binds_private_model_workspace_and_rejects_overrides(self):
        startup = (ROOT / 'patches/acp-model-source/deepagents/windows-startup.mjs').read_text()
        harness = r'''
const vm = require('node:vm');
const path = require('node:path').win32;
const source = JSON.parse(process.argv[1]);
const changes = JSON.parse(process.argv[2]);
const config = {model:'selected-model', reference:'vw-session-model:'+'a'.repeat(64), workspace:'C:\\workspace'};
Object.assign(config, changes.settings ?? {});
const env = {SHIJU_DEEPAGENTS_CONFIG:'C:\\private\\deepagents.json', OPENAI_BASE_URL:'http://127.0.0.1:23456/v1',
 OPENAI_API_KEY:'b'.repeat(64), VW_ACP_LAUNCH_REFERENCE:'vw-session-model:'+'a'.repeat(64), HOME:'C:\\inherited'};
Object.assign(env, changes.env ?? {});
const child = {platform:'win32',argv:['node.exe','C:\\runtime\\cli.js'],env,cwd:()=> 'C:\\workspace'};
if (changes.extra) child.argv.push('--model','other');
const fs = {realpathSync:p=>p,lstatSync:()=>({isFile:()=>true}),readFileSync:()=>JSON.stringify(config)};
try { vm.runInNewContext(source,{process:child,fs,path,URL});
 console.log(JSON.stringify({ok:true,args:child.argv,home:env.HOME,config:env.SHIJU_DEEPAGENTS_CONFIG}));
} catch {console.log(JSON.stringify({ok:false}));}
'''
        scenarios = ({}, {'extra': True}, {'settings': {'model': 'other model'}},
                     {'settings': {'workspace': 'C:\\other'}}, {'settings': {'reference': 'stale'}},
                     {'env': {'OPENAI_BASE_URL': 'https://remote.invalid/v1'}},
                     {'env': {'OPENAI_API_KEY': 'supplier-account-key'}},
                     {'env': {'SHIJU_DEEPAGENTS_CONFIG': 'C:\\private\\other.json'}})
        for index, changes in enumerate(scenarios):
            reply = subprocess.run(['node', '-e', harness, json.dumps(startup), json.dumps(changes)],
                                   capture_output=True, text=True, check=True, timeout=10)
            actual = json.loads(reply.stdout)
            self.assertEqual(actual['ok'], index == 0, changes)
            if index == 0:
                self.assertEqual(actual['args'][-4:], ['--model', 'openai:selected-model', '--workspace', 'C:\\workspace'])
                self.assertIsNone(actual.get('config'))
                self.assertEqual(actual['home'], '\\\\?\\C:\\private')


if __name__ == '__main__':
    unittest.main()
