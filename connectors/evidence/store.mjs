// The private files of the program: its key, and the list of all hashes that it has ever seen, which only grows.
import { createPrivateKey, createPublicKey, generateKeyPairSync, randomUUID } from 'node:crypto';
import {
  appendFileSync, closeSync, constants, existsSync, fstatSync, fsyncSync, mkdirSync, openSync, readFileSync, renameSync,
  unlinkSync, writeFileSync, writeSync,
} from 'node:fs';
import { join } from 'node:path';

export class Failure extends Error {}

const KEY = 'key.pem';
const NEXT = 'key.next.pem';
const LIST = 'heads.jsonl';
const LOCK = 'lock';

function readPrivate(path) {
  const fd = openSync(path, constants.O_RDONLY | constants.O_NOFOLLOW);
  try {
    const stat = fstatSync(fd);
    if (!stat.isFile() || stat.uid !== process.getuid() || (stat.mode & 0o077) !== 0) {
      throw new Failure(`private_file_required: ${path}`);
    }
    return readFileSync(fd, 'utf8');
  } finally {
    closeSync(fd);
  }
}

export function token(path) {
  const text = readPrivate(path).trim();
  if (!/^[\x21-\x7e]{1,500}$/.test(text)) throw new Failure('bad_token_file');
  return text;
}

function writeNew(path, text) {
  const fd = openSync(path, 'wx', 0o600);
  try {
    writeSync(fd, text);
    fsyncSync(fd);
  } finally {
    closeSync(fd);
  }
}

function newKey(path) {
  const { privateKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' });
  writeNew(path, privateKey.export({ type: 'pkcs8', format: 'pem' }));
}

function keyAt(path) {
  const key = createPrivateKey(readPrivate(path));
  const spki = createPublicKey(key).export({ type: 'spki', format: 'der' });
  return { key, public: spki.toString('base64url') };
}

export function init(dir) {
  mkdirSync(dir, { mode: 0o700 });
  newKey(join(dir, KEY));
  writeNew(join(dir, LIST), '');
}

/** One program at a time. A lock whose program is gone counts for nothing. */
function lock(dir) {
  const path = join(dir, LOCK);
  for (let tries = 0; tries < 2; tries++) {
    try {
      writeNew(path, String(process.pid));
      return () => unlinkSync(path);
    } catch (error) {
      if (error.code !== 'EEXIST') throw error;
    }
    const pid = Number(readFileSync(path, 'utf8'));
    let isThere = true;
    try {
      process.kill(pid, 0);
    } catch (error) {
      isThere = error.code === 'EPERM';
    }
    if (isThere && pid > 0) throw new Failure('already_running');
    renameSync(path, join(dir, `lock-${randomUUID()}.old`));
  }
  throw new Failure('already_running');
}

/** Everything that is on the disk, and the ways to add to it. */
export function open(dir) {
  const release = lock(dir);
  try {
    const path = join(dir, LIST);
    const state = { heads: new Map(), last: 0, signed: 0, fork: null, compared: 0, isLoose: false };
    const text = readPrivate(path);
    const whole = text.slice(0, text.lastIndexOf('\n') + 1);
    // The last line may have been cut off by a failure of the power. Whatever it was hasn't been told to anybody yet.
    if (whole.length !== text.length) writeFileSync(path, whole);
    for (const line of whole.split('\n').filter(Boolean)) take(state, JSON.parse(line));
    const fd = openSync(path, 'a');
    const add = entries => {
      if (!entries.length) return;
      appendFileSync(fd, entries.map(entry => `${JSON.stringify(entry)}\n`).join(''));
      fsyncSync(fd);
      for (const entry of entries) take(state, entry);
    };
    return {
      state, add, own: keyAt(join(dir, KEY)),
      /** The key that comes after this one. */
      next() {
        if (!existsSync(join(dir, NEXT))) newKey(join(dir, NEXT));
        return keyAt(join(dir, NEXT));
      },
      turn: () => renameSync(join(dir, NEXT), join(dir, KEY)),
      close() {
        closeSync(fd);
        release();
      },
    };
  } catch (error) {
    release();
    throw error;
  }
}

function take(state, entry) {
  switch (entry.type) {
    case 'head':
      state.heads.set(entry.no, entry.hash);
      state.last = entry.no;
      state.isLoose = false;
      break;
    case 'signed':
      state.signed = entry.no;
      break;
    case 'compared':
      state.compared = entry.at;
      break;
    case 'fork':
      state.fork = entry.no;
      break;
    // A person has said that the other hashes are right. Those from before stay in the file.
    case 'accepted':
      for (const no of state.heads.keys()) if (no >= entry.from) state.heads.delete(no);
      state.last = entry.from - 1;
      state.signed = Math.min(state.signed, state.last);
      state.fork = null;
      // What comes next needn't follow from what was there.
      state.isLoose = true;
      break;
    default:
      throw new Failure('unreadable_list');
  }
}
