import { lstatSync, realpathSync, writeFileSync } from 'node:fs';
import { join, normalize } from 'node:path';

const sessionId = /^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/;

function mountRecord(id) {
  const root = process.env.DIRAC_DATA_DIR;
  // The Windows gateway verifies the directory chain and DACL before passing it.
  if (!process.env.VW_ACP_LAUNCH_REFERENCE || !root || !/^[a-z]:\\/i.test(root) ||
      !sessionId.test(id) || root !== process.env.DIRAC_DIR ||
      !lstatSync(root).isDirectory() || realpathSync.native(root) !== normalize(root)) {
    throw new Error('Dirac mounts require a managed Windows session with private state');
  }
  return join(root, 'shiju-mounted-' + id);
}

export function recordMount(id) {
  // Persist only that the session had mounts so that a fresh process refuses restore.
  writeFileSync(mountRecord(id), '', { flag: 'wx' });
}

export function rejectMountedRestore(id) {
  if (!process.env.VW_ACP_LAUNCH_REFERENCE) return;
  const path = mountRecord(id);
  try {
    lstatSync(path);
  } catch (error) {
    if (error.code === 'ENOENT') return;
    throw error;
  }
  throw new Error('Dirac mounts support only new sessions');
}
