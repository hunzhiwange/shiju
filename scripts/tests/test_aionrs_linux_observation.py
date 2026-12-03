"""Native image identity, ancestry and isolation evidence, without real processes."""
import hashlib
import os
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence.aionrs_linux_observation import proof, graph_proof


class ObservationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.proc = Path(self.temp.name)
        self.owner = self.process(100, 1, 1000)
        self.process(110, 100, 1100)
        self.process(120, 110, 1200)
        self.bridge, self.engine = b'reviewed-bridge', b'reviewed-native-engine'
        for pid, image in [(100, b'gateway'), (110, self.bridge), (120, self.engine)]:
            directory = self.proc / str(pid)
            (directory / 'exe').write_bytes(image)
            (directory / 'status').write_text(f'Uid:\t{os.getuid()}\t{os.getuid()}\t{os.getuid()}\t{os.getuid()}\n'
                'NoNewPrivs:\t1\nSeccomp:\t2\nSeccomp_filters:\t2\n')
            (directory / 'ns').mkdir()
            for name in ('user', 'net', 'pid'):
                (directory / 'ns' / name).symlink_to(f'{name}:[{pid}]')

    def process(self, pid, parent, start):
        path = self.proc / str(pid)
        path.mkdir(exist_ok=True)
        fields = ['S', str(parent), str(pid), str(pid)] + ['0'] * 15 + [str(start)]
        (path / 'stat').write_text(f'{pid} (native worker) ' + ' '.join(fields))
        return {'pid': pid, 'ppid': parent, 'start': start}

    def check(self):
        return proof(self.proc, 120, self.owner, os.getuid(),
            hashlib.sha256(self.bridge).hexdigest(), hashlib.sha256(self.engine).hexdigest())

    def test_private_copied_images_and_distinct_sessions_have_current_ancestry(self):
        self.assertEqual([p['pid'] for p in self.check()], [120, 110])

    def test_same_hash_engine_without_reviewed_bridge_is_rejected(self):
        (self.proc / '110/exe').write_bytes(b'unreviewed-host-program')
        with self.assertRaisesRegex(ValueError, 'bridge ancestor'):
            self.check()

    def test_unrelated_engine_and_reused_gateway_pid_are_rejected(self):
        self.process(120, 1, 1200)
        with self.assertRaisesRegex(ValueError, 'ancestry'):
            self.check()
        self.process(120, 110, 1200)
        self.process(100, 1, 1001)
        with self.assertRaisesRegex(ValueError, 'identity'):
            self.check()

    def test_missing_second_filter_or_private_network_is_rejected(self):
        status = self.proc / '120/status'
        previous = status.read_text()
        status.write_text(previous.replace('Seccomp_filters:\t2', 'Seccomp_filters:\t1'))
        with self.assertRaisesRegex(ValueError, 'seccomp'):
            self.check()
        status.write_text(previous)
        net = self.proc / '120/ns/net'
        net.unlink()
        net.symlink_to('net:[100]')
        with self.assertRaisesRegex(ValueError, 'namespace'):
            self.check()

    def test_modified_engine_and_other_user_bridge_are_rejected(self):
        (self.proc / '120/exe').write_bytes(b'changed-engine')
        with self.assertRaisesRegex(ValueError, 'native engine'):
            self.check()
        (self.proc / '120/exe').write_bytes(self.engine)
        (self.proc / '110/status').write_text('Uid:\t999999\t999999\t999999\t999999\n')
        with self.assertRaisesRegex(ValueError, 'another user'):
            self.check()


    def test_graph_requires_readonly_source_and_writable_private_index(self):
        mounts = self.proc / '120/mountinfo'
        valid = ('1 0 0:0 / /tmp/work ro - tmpfs tmpfs ro\n'
                 '2 1 0:0 / /tmp/work/.rustcodegraph rw - tmpfs tmpfs rw\n')
        mounts.write_text(valid)
        args = (self.proc, 120, self.owner, os.getuid(),
                hashlib.sha256(self.bridge).hexdigest(), hashlib.sha256(self.engine).hexdigest())
        self.assertEqual(graph_proof(*args)[0]['pid'], 120)
        for invalid in [valid.replace('/tmp/work ro', '/tmp/work rw'),
                        valid.replace('/tmp/work/.rustcodegraph rw', '/tmp/work/.rustcodegraph ro')]:
            mounts.write_text(invalid)
            with self.assertRaisesRegex(ValueError, 'mount mode'):
                graph_proof(*args)
