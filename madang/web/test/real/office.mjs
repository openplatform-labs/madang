// The real program and the real page for an end-to-end check: a server on a temporary folder, one Chrome for each person,
// and a record of every answer. Usage of a check: node web/test/e2e-NAME.mjs [PROGRAM [ASSETS]], from the workspace.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {mkdirSync, rmSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {start, work} from '../../../crates/madang/tests/running.mjs';
import {launch} from '../cdp.mjs';
import {hands} from './hands.mjs';

const CHECK = fileURLToPath(new URL('../../tools/check-messages.mjs', import.meta.url));

/** `name` is the folder below `test/out` for pictures and messages. */
export async function openOffice(name, options = ['--demo']) {
  const out = fileURLToPath(new URL(`../out/${name}/`, import.meta.url));
  rmSync(out, {recursive: true, force: true});
  mkdirSync(join(out, 'messages'), {recursive: true});
  const password = `check-${crypto.randomUUID()}`;
  const args = ['--data', join(work, 'data'), ...options];
  const people = [];
  const servers = [start(args, {MADANG_ADMIN_PASSWORD: password})];
  const address = await servers[0].ready;
  const administration = servers[0].admin;

  const office = {
    out, password, address, administration,
    get server() { return servers.at(-1); },
    /** Someone at a browser of their own, at the office or at the administration. */
    async person(label, at = address) {
      const page = await launch(join(work, `chrome-${label}`));
      const answers = await record(page, join(out, 'messages', label));
      const person = {label, page, answers, ...hands(page, at, out)};
      people.push(person);
      await page.size(1280);
      await page.scheme('light');
      return person;
    },
    /** Ends the server as `how` says and starts it again on the same data and port. */
    async restart(how = 'SIGKILL') {
      office.server.child.kill(how);
      await office.server.ended;
      servers.push(start([...args, '--port', new URL(address).port, '--admin-port', new URL(administration).port]));
      await office.server.ready;
    },
    /** No server has logged an error or a warning. */
    clean() { for (const {log} of servers) assert.doesNotMatch(log, / (error|warn) /); },
    /** Every answer keeps to the A2UI schema and to our catalog. */
    checkMessages() {
      const files = people.flatMap(p => p.answers.files());
      assert.ok(files.length, 'nothing was recorded');
      const {status, stdout, stderr} = spawnSync(process.execPath, [CHECK, ...files], {encoding: 'utf8', maxBuffer: 1 << 26});
      assert.equal(status, 0, stdout.split('\n').filter(line => !line.startsWith('ok')).join('\n') + stderr);
      return files.length;
    },
    /** Goes through the steps in order and ends this process. Each step builds on those before it, so the first that fails is
     *  the last, and leaves a picture of what everyone sees. */
    async work(steps) {
      let failed = 0;
      for (const [name, step] of Object.entries(steps)) {
        try {
          await step();
          console.log(`ok   ${name}`);
        } catch (error) {
          failed = 1;
          console.log(`FAIL ${name}\n${error.stack}`);
          for (const {answers} of people) answers.files();
          for (const {label, page} of people) await page.shot(join(out, `failed-${label}.png`), {full: false}).catch(() => {});
          break;
        }
      }
      for (const {page} of people) await page.close();
      process.exit(failed);
    },
  };
  return office;
}

/** Writes the answers of each visit (one start of the page) to a file of its own, one per line. */
async function record(page, file) {
  const visits = [];
  let slow = 0;
  page.on('Fetch.requestPaused', async ({requestId, request, responseStatusCode, responseErrorReason}) => {
    if (responseErrorReason) return void page.send('Fetch.failRequest', {requestId, errorReason: responseErrorReason});
    const {body, base64Encoded} = await page.send('Fetch.getResponseBody', {requestId});
    const text = base64Encoded ? Buffer.from(body, 'base64').toString() : body;
    const {messages = []} = JSON.parse(request.postData ?? '{}');
    if (!messages.length || !visits.length) visits.push([]);
    visits.at(-1).push({status: responseStatusCode, asked: messages[0], text});
    if (slow) await page.sleep(slow);
    return void page.send('Fetch.continueRequest', {requestId}).catch(() => {});
  });
  await page.send('Fetch.enable', {patterns: [{urlPattern: '*/a2ui', requestStage: 'Response'}]});
  return {
    /** Holds every answer back for `ms`, as a slow line does. */
    delay(ms) { slow = ms; },
    /** The names of the actions sent since the page was opened. */
    sent: name => visits.at(-1).map(v => v.asked?.action).filter(a => a && (!name || a.name === name)),
    files: () => visits.map((visit, i) => {
      const path = `${file}-${String(i + 1).padStart(2, '0')}.jsonl`;
      writeFileSync(path, visit.filter(v => v.text.startsWith('{"messages"')).map(v => v.text).join('\n'));
      return path;
    }),
  };
}
