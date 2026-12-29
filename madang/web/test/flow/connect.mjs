// The whole way from a real LDAP server to a login: the administrator makes a token, the connector sends the people, the plan
// is approved, and somebody new works. Skipped where there is no OpenLDAP server or no Python.
import assert from 'node:assert/strict';
import {spawn, spawnSync} from 'node:child_process';
import {mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {openTeam} from './team.mjs';

const CONNECTOR = fileURLToPath(new URL('../../../../connectors/ldap/', import.meta.url));
const [USERS, SALES] = ['00000000-0000-4000-8000-000000000090', '00000000-0000-4000-8000-000000000091'];
const PASSWORD = `new-${crypto.randomUUID()}`;

const found = spawnSync('python3', ['-c', 'import sys; from tests import server; sys.exit(0 if server.find() else 3)'], {cwd: CONNECTOR});
if (found.status !== 0) {
  console.log('skipped: there is no slapd here');
  process.exit(0);
}

const {office, team} = await openTeam('connect', ['root', 'admin']);
const {root, admin} = team;
const newcomer = await office.person('newcomer');
const folder = join(office.out, 'ldap');
mkdirSync(folder);
const ldap = spawn('python3', ['-m', 'tests.server', folder], {cwd: CONNECTOR, stdio: ['pipe', 'pipe', 'inherit']});
await new Promise((resolve, reject) => {
  ldap.stdout.once('data', resolve);
  ldap.once('exit', () => reject(new Error('no LDAP server')));
});
let token;

/** Runs the connector as cron would. The server lives in another process, so waiting for it here is fine. */
function connect(...more) {
  const {status, stdout, stderr} = spawnSync('python3', [join(CONNECTOR, 'madang-ldap'), '--config', join(folder, 'madang-ldap.ini'), ...more], {encoding: 'utf8'});
  assert.ok(!token || !(stdout + stderr).includes(token), 'the token is told');
  return {status, said: stdout + stderr};
}

function keep(words) {
  writeFileSync(join(folder, 'token'), `${words}\n`, {mode: 0o600});
}

/** `help` is the button in the warning that there is none. */
async function makeToken(button) {
  await root.press(button);
  if (button !== 'help') {
    await root.click('dialog[open] [data-kind="primary"]:not(dialog:not([open]) *)');
  }
  await root.shows(`dialog[open] ${root.at('token')} textarea`);
  token = await root.value(`dialog[open] ${root.at('token')} textarea`);
  assert.match(token, /^madang_\d+_[0-9a-f]{64}$/);
}

await office.work({
  async 'the ids of the groups are looked up'() {
    const path = join(folder, 'madang-ldap.ini');
    writeFileSync(path, readFileSync(path, 'utf8').replace('http://127.0.0.1:8901/', office.administration));
    const {status, said} = connect('groups');
    assert.equal(status, 0, said);
    assert.ok(said.includes(`${USERS}  madang-users`), said);
  },

  async 'a directory is set up and gets a token'() {
    await root.arrive();
    await root.visit('list/hr.directory');
    await root.press('new');
    await root.fill({name: '모의 LDAP', kind: 'ldap', account_group: USERS});
    const line = await root.addLine('right_ids', {name: 'Sales', key: SALES});
    await root.fillLine(line, {group_id: '전체 영업'});
    await root.save();
    await root.saved('hr.directory');
    await root.shot('no-token');
    await makeToken('help');
    await root.shot('token', {full: false});
    await root.run();
    await root.shot('has-token');
    assert.ok(!(await root.text('main')).includes(token), 'the token is still there');
  },

  async 'a wrong token opens nothing'() {
    keep(token.slice(0, -1) + (token.endsWith('0') ? '1' : '0'));
    const {status, said} = connect();
    assert.equal(status, 1);
    assert.match(said, /401/);
    keep(token);
  },

  async 'the office has no door for it'() {
    const answer = await fetch(new URL('/api/directory/begin', office.address), {
      method: 'POST', body: '{}', headers: {'Authorization': `Bearer ${token}`, 'Content-Type': 'application/json', 'X-Madang': '1'}});
    assert.equal(answer.status, 404);
  },

  async 'a look changes nothing'() {
    const {status, said} = connect('--dry-run');
    assert.equal(status, 0, said);
    assert.match(said, /김모의/);
    await root.visit('list/hr.employee');
    assert.ok(!(await root.rows()).some(row => row.includes('김모의')));
  },

  async 'the first plan waits, and is approved'() {
    const {status, said} = connect();
    assert.equal(status, 0, said);
    assert.match(said, /승인을 기다립니다/);
    await root.visit('list/hr.sync.run');
    await root.openRow('모의 LDAP');
    await root.shot('run');
    await root.press('run_approve');
    await root.run();
    assert.match(await root.toast(), /동기화를 적용했습니다/);
    assert.match(connect().said, /바뀐 것이 없습니다/);
  },

  async 'they are here, with what the directory says'() {
    await admin.arrive();
    await admin.visit('list/hr.employee');
    await admin.openRow('이모의');
    await admin.reads({manager_id: '김모의', department_id: '영업부', code: 'M2'});
    await admin.shot('employee');
  },

  async 'somebody new gets a password and works'() {
    await root.visit('list/res.users');
    await root.openRow('김모의');
    assert.match(await root.text('main'), /영업/);
    // Without a password the button stands in the warning that says so.
    await root.press('help');
    await root.fill({password: PASSWORD});
    await root.run();
    await newcomer.open('home');
    await newcomer.signIn('kim', PASSWORD);
    await newcomer.shown('home');
    await newcomer.shot('newcomer');
  },

  async 'a new token ends the old one'() {
    await root.visit('list/hr.directory');
    await root.openRow('모의 LDAP');
    await makeToken('run_renew_token');
    await root.run();
    assert.match(connect().said, /401/);
    keep(token);
    assert.equal(connect().status, 0);
  },

  async 'on a telephone nothing sticks out'() {
    await root.page.size(360);
    await root.visit('list/hr.directory');
    await root.openRow('모의 LDAP');
    await root.shot('phone-directory');
    await makeToken('run_renew_token');
    await root.shot('phone-token', {full: false});
    await root.run();
  },

  async 'nobody has logged a token, and the messages keep to the schema'() {
    assert.ok(!office.server.log.includes('madang_'), 'a token is in the log');
    office.checkMessages();
    root.quiet();
    admin.quiet();
    newcomer.quiet();
    ldap.stdin.end();
    await new Promise(resolve => ldap.once('exit', resolve));
    // Keys and passwords, though of no use to anybody.
    rmSync(folder, {recursive: true});
  },
});
