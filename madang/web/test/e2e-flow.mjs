// A day in the demo company, on the real program and in the real page: each person works at a browser of their own with the
// rights of their role, and at the end of each part the books agree with the goods and with themselves.
// Usage: node web/test/e2e-flow.mjs [PROGRAM [ASSETS [PART...]]], from the workspace, for all parts or for some of them.
// A part is a program in `flow/` and needs no other. Pictures are left in web/test/out/flow/PART.
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';

const PARTS = ['sell', 'buy', 'back', 'deposit', 'parts', 'dollar', 'people', 'sync', 'connect', 'todo', 'job', 'budget', 'claim', 'outlook', 'related', 'segment', 'shop'];
/** Each part has a server and three or four browsers. */
const AT_ONCE = 2;

const [program = 'target/release/madang', assets = 'assets', ...asked] = process.argv.slice(2);
const waiting = asked.length ? asked : [...PARTS];
const unknown = waiting.filter(part => !PARTS.includes(part));
if (unknown.length) {
  console.error(`no part ${unknown.join(', ')}; there are ${PARTS.join(', ')}`);
  process.exit(2);
}

/** Tells what a part says once it is over, so that the parts don't talk at the same time. */
function run(part) {
  const began = Date.now();
  const file = fileURLToPath(new URL(`flow/${part}.mjs`, import.meta.url));
  const child = spawn(process.execPath, [file, program, assets]);
  let said = '';
  for (const stream of [child.stdout, child.stderr]) stream.on('data', data => { said += data; });
  return new Promise(resolve => child.on('close', code => {
    console.log(`${part}, ${((Date.now() - began) / 1000).toFixed(1)} s\n${said.trimEnd()}\n`);
    resolve(code === 0);
  }));
}

let failed = 0;
async function work() {
  for (let part = waiting.shift(); part; part = waiting.shift()) {
    if (!await run(part)) failed += 1;
  }
}
await Promise.all(Array.from({length: AT_ONCE}, work));
console.log(failed ? `${failed} parts failed` : 'all parts work');
process.exitCode = failed ? 1 : 0;
