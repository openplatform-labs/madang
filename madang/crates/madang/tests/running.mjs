// Starts the program for a check: in a temporary folder, on a free port of 127.0.0.1. Whatever is left over at the end is
// stopped, and nothing else.
import {spawn} from 'node:child_process';
import {mkdtempSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';

// A debug build takes seconds to check a password.
const program = resolve(process.argv[2] ?? 'target/release/madang');
const assets = resolve(process.argv[3] ?? 'assets');
const running = new Set();

export const work = mkdtempSync(join(tmpdir(), 'madang-check-'));

/** `ready` gives the address of the office, `admin` is that of the administration from then on, `ended` its exit code or signal. */
export function start(args, env = {}) {
  const usual = {PATH: process.env.PATH, MADANG_ASSETS: assets, MADANG_PORT: '0', MADANG_ADMIN_PORT: '0'};
  const child = spawn(program, args, {env: {...usual, ...env}, stdio: ['pipe', 'pipe', 'pipe']});
  running.add(child);
  const it = {child, log: ''};
  it.ended = new Promise(done => child.on('close', (code, signal) => {
    running.delete(child);
    done(signal ?? code);
  }));
  it.ready = new Promise((done, fail) => {
    child.stderr.on('data', bytes => {
      it.log += bytes;
      const address = it.log.match(/ready at (http:\S+)\//);
      if (!address) return;
      it.admin = it.log.match(/administration at (http:\S+)\//)?.[1];
      done(address[1]);
    });
    void it.ended.then(how => fail(new Error(`ended with ${how}: ${it.log}`)));
  });
  it.ready.catch(() => {});
  return it;
}

process.on('exit', () => {
  for (const child of running) child.kill('SIGKILL');
  rmSync(work, {recursive: true, force: true});
});

/** Runs each check by its name, then `finish`, and ends this process. */
export async function run(checks, finish = () => {}) {
  let failed = 0;
  for (const [name, check] of Object.entries(checks)) {
    try {
      await check();
      console.log(`ok   ${name}`);
    } catch (error) {
      failed++;
      console.log(`FAIL ${name}\n${error.stack}`);
    }
  }
  await finish();
  process.exit(failed ? 1 : 0);
}
