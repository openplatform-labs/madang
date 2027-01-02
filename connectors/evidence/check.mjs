// Checks evidence without anybody's help: no network, no package, nothing but what every browser and Node have. The same
// text is in `check.html`, which `page.mjs` writes, so that somebody with only a browser can do it too.
//
// It shows that what is in a file hasn't been changed since it was written down and signed. It doesn't show that it was
// true, or what it means in law.

const FILE = 'madang-evidence-file/1';
const HEADS = 'madang-evidence-heads/1';
const TEXT = 'madang-evidence/1';
/** What we sign is this with the hash behind it, so that a signature can't be taken for one of something else. */
export const SIGNED = 'madang-sign/1 ';

const ways = {
  ES256: [{ name: 'ECDSA', namedCurve: 'P-256' }, { name: 'ECDSA', hash: 'SHA-256' }],
  EdDSA: [{ name: 'Ed25519' }, { name: 'Ed25519' }],
  RS256: [{ name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' }, { name: 'RSASSA-PKCS1-v1_5' }],
};
const utf8 = text => new TextEncoder().encode(text);
const hex = bytes => [...bytes].map(byte => byte.toString(16).padStart(2, '0')).join('');

export async function sha256(bytes) {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
}

export function bytesOf(text) {
  if (typeof text !== 'string' || !/^[A-Za-z0-9_-]+$/.test(text)) throw new Error('not base64url');
  const plain = atob(text.replaceAll('-', '+').replaceAll('_', '/'));
  // Some bits of the last letter may mean nothing. Only the one way to write it counts.
  if (btoa(plain).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '') !== text) throw new Error('not base64url');
  return Uint8Array.from(plain, letter => letter.charCodeAt(0));
}

/** The two numbers of an ECDSA signature side by side, as browsers want them. Devices write them as DER. */
function sideBySide(der) {
  const out = new Uint8Array(64);
  if (der[0] !== 0x30 || der[1] !== der.length - 2) throw new Error('not DER');
  let at = 2;
  for (const end of [32, 64]) {
    const length = der[at + 1];
    if (der[at] !== 0x02 || !(length > 0) || at + 2 + length > der.length) throw new Error('not DER');
    let number = der.subarray(at + 2, at + 2 + length);
    while (number.length > 32 && number[0] === 0) number = number.subarray(1);
    if (number.length > 32) throw new Error('not DER');
    out.set(number, end - number.length);
    at += 2 + length;
  }
  if (at !== der.length) throw new Error('not DER');
  return out;
}

/** Whether `signature` is of `bytes` with this key. Anything that can't be read is not. */
export async function fits(algorithm, publicKey, signature, bytes) {
  try {
    const [kind, way] = ways[algorithm];
    const key = await crypto.subtle.importKey('spki', bytesOf(publicKey), kind, false, ['verify']);
    const told = bytesOf(signature);
    return await crypto.subtle.verify(way, key, algorithm === 'ES256' ? sideBySide(told) : told, bytes);
  } catch {
    return false;
  }
}

/** Whether a device of `key` has signed just this hash, for its place, and has made sure of its owner. */
export async function fitsDevice(key, signed, hash) {
  try {
    const device = bytesOf(signed.device);
    const client = bytesOf(signed.client);
    const said = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(client));
    if (said.type !== 'webauthn.get' || hex(bytesOf(said.challenge)) !== hash) return false;
    if (key.place && hex(device.subarray(0, 32)) !== hex(await sha256(utf8(key.place)))) return false;
    if ((device[32] & 5) !== 5) return false;
    const around = await sha256(client);
    const all = new Uint8Array(device.length + around.length);
    all.set(device);
    all.set(around, device.length);
    return await fits(key.algorithm, key.public, signed.signature, all);
  } catch {
    return false;
  }
}

const kinds = {
  quote: '고객이 수락한 것', order: '확정한 주문', delivery: '납품 확인', invoice: '청구서', key: '서명 열쇠',
};

/**
 * `files` are `{name, text}`. Gives `{ok, bad, notes, evidence, keys}`: `bad` is what doesn't fit, `notes` is what nobody can
 * tell from these files. `trusted` are prints of keys that the reader knows from elsewhere.
 */
export async function check(files, trusted = []) {
  const bad = [];
  const notes = [];
  const evidence = [];
  const keys = new Map();
  // By who sells and by number, from all files.
  const known = new Map();
  const meet = (name, seller, no, hash) => {
    const place = `${seller}/${no}`;
    const other = known.get(place);
    if (other && other.hash !== hash) {
      bad.push(`${no}번의 내용이 '${other.name}'과 '${name}'에서 다릅니다. 둘 가운데 하나는 나중에 다시 만든 것입니다.`);
    }
    if (!other) known.set(place, { hash, name });
  };
  const heads = [];
  for (const { name, text } of files) {
    let file;
    try {
      file = JSON.parse(text);
    } catch {
      file = null;
    }
    if (file?.format === HEADS && Array.isArray(file.heads)) {
      heads.push({ name, file });
    } else if (file?.format === FILE && Array.isArray(file.evidence) && Array.isArray(file.keys)) {
      await one(name, file);
    } else {
      bad.push(`'${name}'은(는) 거래 증거 파일이 아닙니다.`);
    }
  }
  for (const { name, file } of heads) {
    for (const [no, hash] of file.heads) meet(name, file.seller, no, hash);
  }
  return { ok: bad.length === 0 && evidence.length > 0, bad, notes, evidence, keys: [...keys.values()] };

  async function one(name, file) {
    const own = new Map();
    for (const key of file.keys) {
      let print = '';
      try {
        print = hex(await sha256(bytesOf(key.public)));
      } catch {
        // Then it is no key, and has no print.
      }
      if (!print || print !== key.print) bad.push(`'${name}': 열쇠의 지문이 열쇠와 맞지 않습니다.`);
      else own.set(print, { ...key, isWritten: false, isTrusted: trusted.includes(print) });
    }
    const here = [];
    for (const item of file.evidence) {
      const hash = typeof item.text === 'string' ? hex(await sha256(utf8(item.text))) : '';
      let told;
      try {
        told = JSON.parse(item.text);
      } catch {
        told = null;
      }
      if (told?.format !== TEXT || !Number.isSafeInteger(told.no)) {
        bad.push(`'${name}': 읽을 수 없는 증거가 있습니다.`);
        continue;
      }
      const title = `${told.no}번 ${kinds[told.kind] ?? told.kind} ${told.document?.number ?? ''} (판 ${told.edition})`;
      if (hash !== item.hash) bad.push(`${title}: 내용이 해시와 맞지 않습니다. 누가 고쳤습니다.`);
      meet(name, told.seller?.mark, told.no, hash);
      here.push({ title, told, hash, item, signatures: [] });
      const key = told.kind === 'key' && told.document?.state === 'used' ? told.document : null;
      for (const mine of own.values()) if (key?.public === mine.public) mine.isWritten = true;
    }
    const byHash = new Map(here.map(it => [it.hash, it]));
    const byNo = new Map(here.map(it => [it.told.no, it]));
    let apart = 0;
    for (const { title, told } of here) {
      const before = byNo.get(told.no - 1);
      if (before && told.previous !== before.hash) bad.push(`${title}: 바로 앞 증거와 이어지지 않습니다.`);
      if (!before && told.no > 1) apart += 1;
      for (const hash of [told.former, ...(told.deal ?? [])].filter(Boolean)) {
        const other = byHash.get(hash);
        if (other && other.told.no >= told.no) bad.push(`${title}: 뒤의 것을 앞의 것이라고 합니다.`);
        if (!other && !told.deal?.includes(hash)) notes.push(`${title}: 앞 판이 이 파일에 없습니다.`);
      }
    }
    if (apart > 0) {
      notes.push(`'${name}': 다른 거래의 증거가 사이에 있어 ${apart}곳은 이어졌는지 이 파일로는 볼 수 없습니다.`);
    }
    for (const it of here) {
      for (const signed of it.item.signatures ?? []) {
        const who = signed.owner === 'customer' ? '고객' : '판매자';
        if (signed.way === 'click') {
          it.signatures.push({ who, state: 'word', text: `${who}이 화면에서 확인했다고 적혀 있습니다. 서명이 아니라 판매자의 기록입니다.` });
          continue;
        }
        const key = own.get(signed.key);
        const isGood = key && key.owner === signed.owner && (signed.owner === 'customer'
          ? await fitsDevice(key, signed, it.hash)
          : await fits(key.algorithm, key.public, signed.signature, utf8(SIGNED + it.hash)));
        if (!isGood) bad.push(`${it.title}: ${who}의 서명이 맞지 않습니다.`);
        it.signatures.push({
          who, state: isGood ? 'good' : 'bad', key: signed.key,
          text: isGood ? `${who}의 서명이 맞습니다.` : `${who}의 서명이 맞지 않습니다.`,
        });
      }
      evidence.push({
        file: name, title: it.title, no: it.told.no, hash: it.hash, made: it.told.made, reason: it.told.reason,
        document: it.told.document, seller: it.told.seller, buyer: it.told.buyer, signatures: it.signatures,
      });
    }
    for (const [print, key] of own) {
      keys.set(print, key);
      if (!key.isWritten) notes.push(`열쇠 ${print.slice(0, 16)}…: 언제 등록했는지 이 파일에 없습니다.`);
      if (!key.isTrusted) {
        notes.push(`열쇠 ${print.slice(0, 16)}…: 정말 ${key.owner === 'customer' ? '고객' : '판매자'}의 것인지는 지문을 그 사람에게 따로 물어야 압니다.`);
      }
    }
  }
}
