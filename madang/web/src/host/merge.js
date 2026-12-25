// Three-way merge of JSON values. A form keeps what the user typed while a request was under way:
// `base` was sent, `mine` is what the form holds now, `theirs` is what the server answered.
const isObject = v => typeof v === 'object' && v !== null && !Array.isArray(v);
const isKeyed = v => Array.isArray(v) && v.every(x => isObject(x) && typeof x.id === 'string');

export function same(a, b) {
  if (a === b) return true;
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((v, i) => same(v, b[i]));
  if (!isObject(a) || !isObject(b)) return false;
  const keys = Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every(k => k in b && same(a[k], b[k]));
}

export function merge(base, mine, theirs) {
  if (same(base, mine)) return theirs;
  if (isObject(base) && isObject(mine) && isObject(theirs)) return mergeObject(base, mine, theirs);
  if (isKeyed(base) && isKeyed(mine) && isKeyed(theirs)) return mergeRows(base, mine, theirs);
  return mine;
}

function mergeObject(base, mine, theirs) {
  const out = {};
  for (const key of new Set([...Object.keys(theirs), ...Object.keys(mine)])) {
    const value = merge(base[key], mine[key], theirs[key]);
    if (value !== undefined) out[key] = value;
  }
  return out;
}

function mergeRows(base, mine, theirs) {
  const byId = rows => new Map(rows.map(r => [r.id, r]));
  const [inBase, inMine, inTheirs] = [byId(base), byId(mine), byId(theirs)];
  const kept = theirs
    .filter(r => inMine.has(r.id) || !inBase.has(r.id))
    .map(r => (inBase.has(r.id) ? merge(inBase.get(r.id), inMine.get(r.id), r) : r));
  const out = movedByUser(base, mine) ? inMyOrder(kept, mine) : kept;
  mine.forEach((row, i) => {
    if (inBase.has(row.id) || inTheirs.has(row.id)) return;
    const before = i === 0 ? -1 : out.findIndex(r => r.id === mine[i - 1].id);
    out.splice(i === 0 || before >= 0 ? before + 1 : out.length, 0, row);
  });
  return out;
}

function movedByUser(base, mine) {
  const ids = rows => new Set(rows.map(r => r.id));
  const [inBase, inMine] = [ids(base), ids(mine)];
  const before = base.filter(r => inMine.has(r.id)).map(r => r.id);
  const after = mine.filter(r => inBase.has(r.id)).map(r => r.id);
  return before.some((id, i) => id !== after[i]);
}

function inMyOrder(rows, mine) {
  const place = new Map(mine.map((r, i) => [r.id, i]));
  let last = -1;
  const keyed = rows.map(r => {
    last = place.get(r.id) ?? last; // a row only the server knows stays behind its neighbour
    return [last, r];
  });
  return keyed.sort((a, b) => a[0] - b[0]).map(([, r]) => r);
}

/** The smallest set of [path, value] writes that turns `from` into `to`. */
export function writes(from, to, path = '') {
  if (same(from, to)) return [];
  if (!isObject(from) || !isObject(to)) return [[path || '/', to]];
  const out = [];
  for (const key of new Set([...Object.keys(from), ...Object.keys(to)])) {
    out.push(...writes(from[key], to[key], `${path}/${key.replace(/~/g, '~0').replace(/\//g, '~1')}`));
  }
  return out;
}
