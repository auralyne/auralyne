// Cross-platform `npm run tauri <args>` wrapper.
// Windows: dev-tauri.bat loads the MSVC environment (vcvars64) first.
// Linux/macOS: straight passthrough to the Tauri CLI.
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);

const isWin = process.platform === 'win32';
const cmd = isWin ? 'cmd.exe' : 'npx';
const cmdArgs = isWin
  ? ['/d', '/s', '/c', 'scripts\\windows\\dev-tauri.bat', ...args]
  : ['tauri', ...args];

const child = spawn(cmd, cmdArgs, { cwd: root, stdio: 'inherit', shell: false });
child.on('exit', (code, signal) => {
  if (signal) process.kill(process.pid, signal);
  process.exit(code ?? 1);
});
