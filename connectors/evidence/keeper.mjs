// Keeps the hashes of all evidence where whoever can change Madang can't, and signs each once. It never forgets one: if
// Madang shows another hash for a number that it knows, it says so and signs nothing more until a person has looked.
import { sign } from 'node:crypto';
import { fitsDevice, SIGNED } from './check.mjs';
import { Failure } from './store.mjs';

const DAY = 24 * 3600 * 1000;
const isHash = text => typeof text === 'string' && /^[a-f0-9]{64}$/.test(text);

export function keeper({ ask, store, report, now = Date.now }) {
  const { state, add } = store;

  async function page(after) {
    const told = await ask('take', { after });
    if (told.on === false) return null;
    const heads = told.heads;
    if (!Array.isArray(heads) || !Array.isArray(told.signatures) ||
        heads.some(it => !Number.isSafeInteger(it?.no) || !isHash(it.hash))) {
      throw new Failure('bad_madang_response');
    }
    return told;
  }

  /** The first number for which Madang has another hash than we have, or none at all. */
  async function firstDifference() {
    let after = 0;
    const left = new Set(state.heads.keys());
    while (after < state.last) {
      const { heads } = await page(after);
      if (!heads.length) break;
      for (const { no, hash } of heads) {
        if (no <= state.last && state.heads.get(no) !== hash) return Math.min(no, ...left);
        left.delete(no);
      }
      after = heads.at(-1).no;
    }
    return left.size ? Math.min(...left) : null;
  }

  async function stop(no) {
    if (state.fork === null) add([{ type: 'fork', no }]);
    await ask('differs', { no: state.fork });
    throw new Failure(`other_hash_from=${state.fork}`);
  }

  function signed(own, no) {
    const hash = state.heads.get(no);
    const signature = sign('sha256', Buffer.from(SIGNED + hash), own.key).toString('base64url');
    return { no, hash, signature };
  }

  async function signAll(own) {
    const { print } = await ask('key', { algorithm: 'ES256', public: own.public });
    const count = state.last - state.signed;
    while (state.signed < state.last) {
      const all = [];
      let no = state.signed;
      while (no < state.last && all.length < 200) {
        no += 1;
        // One that was taken away, which a person knows.
        if (state.heads.has(no)) all.push(signed(own, no));
      }
      if (all.length) await ask('done', { print, signed: all });
      add([{ type: 'signed', no }]);
    }
    return count;
  }

  /** Takes what is new. Each has to follow from the one that we have. */
  async function takeAll() {
    for (;;) {
      const told = await page(state.last);
      if (!told) return false;
      if (!state.isLoose && state.last > 0 && told.here !== state.heads.get(state.last)) {
        await stop(await firstDifference() ?? state.last);
      }
      let last = state.last;
      let before = state.heads.get(last) ?? null;
      if (state.isLoose && told.heads.length) {
        const [first] = told.heads;
        [last, before] = [first.no - 1, first.previous];
      }
      for (const { no, hash, previous } of told.heads) {
        if (no !== last + 1 || previous !== before) await stop(no);
        [last, before] = [no, hash];
      }
      await checkSignatures(told.signatures);
      if (!told.heads.length) return true;
      // On the disk first: what was signed once must never be forgotten.
      add(told.heads.map(({ no, hash }) => ({ type: 'head', no, hash })));
    }
  }

  async function checkSignatures(waiting) {
    const checked = [];
    for (const it of waiting) {
      checked.push({ id: it.id, good: await fitsDevice({ ...it, place: null }, it, it.hash) });
    }
    if (checked.length) {
      await ask('done', { checked });
      report(`signatures=${checked.length} bad=${checked.filter(it => !it.good).length}`);
    }
  }

  async function run() {
    if (state.fork !== null) await stop(state.fork);
    // The key first, so that its own evidence is signed in the same round.
    const first = await page(0);
    if (!first) return report('off');
    await ask('key', { algorithm: 'ES256', public: store.own.public });
    await takeAll();
    if (now() - state.compared >= DAY) {
      const other = await firstDifference();
      if (other !== null) await stop(other);
      add([{ type: 'compared', at: now() }]);
    }
    const count = await signAll(store.own);
    await ask('same', { no: state.last });
    report(`last=${state.last} signed=${count}`);
  }

  return {
    run,

    /** After a backup was put back, or whatever else a person has found to be right. */
    async accept() {
      if (state.fork === null) throw new Failure('nothing_to_accept');
      const from = state.fork;
      add([{ type: 'accepted', from, at: now() }]);
      report(`accepted_from=${from}`);
      await run();
    },

    /** The old key signs the evidence of the new one, so that whoever knows the old one knows the new one too. */
    async newKey() {
      await run();
      const next = store.next();
      await ask('key', { algorithm: 'ES256', public: next.public });
      await takeAll();
      await signAll(store.own);
      store.turn();
      report('new_key');
    },

    /** To give away, so that others can compare their files with it. */
    heads: seller => ({
      format: 'madang-evidence-heads/1', seller, made: new Date(now()).toISOString(), heads: [...state.heads],
    }),
  };
}

