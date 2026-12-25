// Checks what our tests have sent to the browser against the official A2UI schema and our catalog.
// Usage: node crates/mui/tests/validate.mjs [CRATE]...     (from the workspace, `mui` if no crate is given)
//
// It runs the tests of the crates. A test hands in its messages with `Browser::save(env!("CARGO_TARGET_TMPDIR"), name)`.
// `MADANG_WEB` names another folder than `web` with the tools and their `node_modules`.
import {spawnSync} from 'node:child_process';
import {existsSync, readdirSync, rmSync} from 'node:fs';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const workspace = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const web = process.env.MADANG_WEB ?? join(workspace, 'web');
const crates = process.argv.slice(2).length ? process.argv.slice(2) : ['mui'];

function run(command, args, options = {}) {
  const done = spawnSync(command, args, {cwd: workspace, stdio: 'inherit', ...options});
  if (done.error) throw done.error;
  return done;
}

if (!existsSync(join(web, 'node_modules'))) {
  console.error(`${web}/node_modules is missing. Set MADANG_WEB to a web folder after "npm install".`);
  process.exit(2);
}
const metadata = run('cargo', ['metadata', '--no-deps', '--format-version', '1'], {stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 28});
const folder = join(JSON.parse(metadata.stdout).target_directory, 'tmp', 'a2ui');
rmSync(folder, {recursive: true, force: true});

const tests = run('cargo', ['test', '-q', ...crates.flatMap(name => ['-p', name])]);
if (tests.status !== 0) process.exit(tests.status ?? 1);
const files = existsSync(folder) ? readdirSync(folder).sort().map(name => join(folder, name)) : [];
if (!files.length) {
  console.error('no test has saved its messages');
  process.exit(1);
}
process.exit(run('node', [join(web, 'tools/check-messages.mjs'), ...files]).status ?? 1);
