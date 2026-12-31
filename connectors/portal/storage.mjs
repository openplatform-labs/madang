import {
  closeSync, constants, fstatSync, fsyncSync, ftruncateSync, lstatSync, mkdirSync,
  openSync, readFileSync, readdirSync, realpathSync, unlinkSync, writeFileSync,
} from 'node:fs';
import { randomUUID } from 'node:crypto';
import { dirname, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

export class Failure extends Error {}

const uid = process.getuid?.();
const privateMode = stat => stat.uid === uid && (stat.mode & 0o077) === 0;
const journalName = 'journal.jsonl';

export function privateFile(path, flags = constants.O_RDONLY) {
  const fd = openSync(path, flags | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const stat = fstatSync(fd);
    if (!stat.isFile() || !privateMode(stat) || stat.nlink !== 1) {
      throw new Failure('private_file_required');
    }
    return fd;
  } catch (error) {
    closeSync(fd);
    throw error;
  }
}

export function secret(path) {
  const fd = privateFile(path);
  try {
    if (fstatSync(fd).size > 8192) throw new Failure('bad_secret');
    const value = readFileSync(fd, 'utf8').trim();
    if (!/^[\x21-\x7e]+$/.test(value)) throw new Failure('bad_secret');
    return value;
  } finally {
    closeSync(fd);
  }
}

function syncDirectory(path) {
  const fd = openSync(path, constants.O_RDONLY | constants.O_DIRECTORY);
  try {
    fsyncSync(fd);
  } finally {
    closeSync(fd);
  }
}

export function initJournal(dir, connection) {
  mkdirSync(dir, { mode: 0o700 });
  const fd = openSync(join(dir, journalName), 'wx', 0o600);
  try {
    writeFileSync(fd, JSON.stringify({ version: 1, connection }) + '\n');
    fsyncSync(fd);
    syncDirectory(dir);
    syncDirectory(dirname(dir));
  } finally {
    closeSync(fd);
  }
}

function contenderIsLive(dir, name) {
  const match = /^claim-([1-9]\d*)-[a-f0-9-]{36}$/.exec(name);
  if (!match) return false;
  const pid = Number(match[1]);
  if (pid > 0x7fffffff) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    if (error.code === 'EPERM') return true;
    if (error.code !== 'ESRCH') throw error;
    try {
      unlinkSync(join(dir, name));
    } catch (unlinkError) {
      if (unlinkError.code !== 'ENOENT') throw unlinkError;
    }
    return false;
  }
}

export async function claimDirectory(path) {
  const dir = realpathSync(path);
  const stat = lstatSync(dir);
  if (!stat.isDirectory() || !privateMode(stat)) throw new Failure('private_directory_required');
  // Keep the same entry visible from before the scan until work is complete.
  // If two contenders see each other, withdraw and retry after a short delay.
  for (let tries = 0; tries < 5; tries++) {
    const name = `claim-${process.pid}-${randomUUID()}`;
    const marker = join(dir, name);
    closeSync(openSync(marker, 'wx', 0o600));
    let acquired = false;
    try {
      acquired = !readdirSync(dir).some(other => other !== name && contenderIsLive(dir, other));
      if (acquired) return { dir, release: () => unlinkSync(marker) };
    } finally {
      if (!acquired) unlinkSync(marker);
    }
    await delay(15 + Math.floor(Math.random() * 35));
  }
  throw new Failure('already_running');
}

const whole = value => Number.isSafeInteger(value) && value > 0;
const markFormat = /^[!-~]{1,998}$/;
const safeDigest = /^[a-f0-9]{64}$/;
const keyFormat = /^portal\/[a-f0-9]{64}$/;
export const stable = ({ no, mark }) => JSON.stringify([no, mark]);
export const attemptKey = ({ no, mark, attempt }) => JSON.stringify([no, mark, attempt]);

export function identity(message) {
  const { no, mark, attempt } = message ?? {};
  if (!whole(no) || typeof mark !== 'string' || !markFormat.test(mark) || !whole(attempt)) {
    throw new Failure('bad_madang_message');
  }
  return { no, mark, attempt };
}

export function openJournal(dir, connection) {
  const state = {
    last: { out: null, in: null }, leases: new Map(), sent: new Map(), conflicts: new Set(), retrying: new Map(),
  };
  const fd = privateFile(join(dir, journalName), constants.O_RDWR | constants.O_APPEND);
  const corrupt = () => { throw new Failure('bad_journal'); };

  function apply(event) {
    switch (event.type) {
      case 'seen':
        // Older journals recorded the proposed contents before Madang received them.
        if (!keyFormat.test(event.key) || !safeDigest.test(event.fingerprint)) corrupt();
        break;
      case 'in':
        if (!keyFormat.test(event.key) || !['service.portal', 'mail.reply'].includes(event.task)) corrupt();
        state.last.in = { task: event.task, key: event.key };
        break;
      case 'confirmed': {
        const sent = state.retrying.get(event.key);
        if (!sent) corrupt();
        state.sent.set(event.key, sent);
        state.retrying.delete(event.key);
        break;
      }
      case 'take':
        if (!Array.isArray(event.items) || !event.items.length || event.items.length > 10) corrupt();
        for (const item of event.items) {
          const lease = identity(item);
          const key = attemptKey(lease);
          if (!state.leases.has(key)) state.leases.set(key, { ...lease, phase: 'ready' });
          state.last.out = lease;
        }
        break;
      case 'put':
      case 'result':
      case 'ack': {
        const lease = state.leases.get(event.key);
        if (!lease) corrupt();
        if (event.type === 'put') {
          if (lease.phase !== 'ready') corrupt();
          lease.phase = 'putting';
        } else if (event.type === 'result') {
          if (lease.phase === 'result' && lease.end !== 'unsure') corrupt();
          if (!['sent', 'failed', 'unsure'].includes(event.end) ||
              !Object.hasOwn(reasons, event.reason)) corrupt();
          Object.assign(lease, { phase: 'result', end: event.end, reason: event.reason, acked: false });
          const stableKey = stable(lease);
          const reply = { no: lease.no, mark: lease.mark };
          if (event.end === 'sent') {
            state.sent.set(stableKey, reply);
            state.retrying.delete(stableKey);
          } else if (event.reason === 'reply_conflict') {
            state.conflicts.add(stableKey);
            state.retrying.delete(stableKey);
          } else if (event.reason === 'retry_unconfirmed' && !state.sent.has(stableKey)) {
            state.retrying.set(stableKey, reply);
          }
        } else if (lease.phase === 'result' && !lease.acked) {
          if (lease.end === 'unsure') lease.acked = true;
          else state.leases.delete(event.key);
        } else corrupt();
        break;
      }
      default: corrupt();
    }
  }

  try {
    const bytes = readFileSync(fd);
    const end = bytes.lastIndexOf(10) + 1;
    if (!end) corrupt();
    const [headerLine, ...lines] = bytes.subarray(0, end - 1).toString('utf8').split('\n');
    const header = JSON.parse(headerLine);
    if (header?.version !== 1 || header.connection !== connection) corrupt();
    for (const line of lines) apply(JSON.parse(line));
    if (end !== bytes.length) {
      ftruncateSync(fd, end);
      fsyncSync(fd);
    }
  } catch (error) {
    closeSync(fd);
    if (error instanceof Failure) throw error;
    throw new Failure('bad_journal');
  }

  return {
    state,
    add(event) {
      writeFileSync(fd, JSON.stringify(event) + '\n');
      fsyncSync(fd);
      apply(event);
    },
    close: () => closeSync(fd),
  };
}

export const reasons = {
  accepted: '고객 창구에 답을 올렸습니다.',
  missing_customer: '고객 창구에 이 주소로 등록된 고객이 없습니다.',
  invalid_reply: '고객 창구에서 제목이나 내용의 형식을 받지 않았습니다. 제목은 200자, 내용은 8,000자까지입니다.',
  reply_conflict: '고객 창구에 같은 발송 번호로 다른 답이 있습니다.',
  before_put: '고객 창구에 답을 올리기 전에 발송이 멈췄습니다.',
  expired: '답을 보낼 수 있는 시간이 지났습니다.',
  uncertain: '고객 창구가 답을 받았는지 아직 확인하지 못했습니다.',
  retry_unconfirmed: '고객 창구가 답을 받았는지 확인하지 못했습니다. 같은 발송 번호로 다시 시도합니다.',
  portal_paused: '고객 창구가 이 요청을 받아들이지 않았습니다.',
};
