// Geometry of charts. Values become numbers here only to place pixels; texts always come from the server.
const UNITS = [[1e12, '조'], [1e8, '억'], [1e4, '만']];

/** Round axis steps that cover [low, high] and always include zero. */
export function ticks(low, high, wanted = 4) {
  const min = Math.min(0, low);
  const max = Math.max(0, high);
  if (min === max) return [0, 1];
  const rough = (max - min) / wanted;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 2.5, 5, 10].map(f => f * power).find(s => s >= rough);
  const first = Math.floor(min / step);
  const last = Math.ceil(max / step);
  return Array.from({length: last - first + 1}, (_, i) => (first + i) * step);
}

/** 12500000 -> "1,250만". Used on the axis only. */
export function compact(value) {
  const [size, unit] = UNITS.find(([s]) => Math.abs(value) >= s) ?? [1, ''];
  return `${(value / size).toLocaleString('ko-KR', {maximumFractionDigits: 1})}${unit}`;
}

/** About how wide a text of 12 pixels is. A Korean letter takes twice the room of a digit. */
const letter = c => (c.codePointAt(0) >= 0x1100 ? 11 : 7);
export const textWidth = text => [...text].reduce((sum, c) => sum + letter(c), 0);

/** The text, or its beginning and three dots if there is no room for it. */
export function fit(text, room) {
  if (textWidth(text) <= room) return text;
  let left = room - letter('…');
  let kept = '';
  for (const c of text) {
    left -= letter(c);
    if (left < 0) break;
    kept += c;
  }
  return `${kept.trimEnd()}…`;
}

/** The text in at most two lines of at most `room`. */
function fold(text, room) {
  if (textWidth(text) <= room) return [text];
  const words = text.split(' ');
  for (let at = words.length - 1; at > 0; at -= 1) {
    const lines = [words.slice(0, at).join(' '), words.slice(at).join(' ')];
    if (lines.every(line => textWidth(line) <= room)) return lines;
  }
  return undefined;
}

/** The server writes months, quarters and days this way. */
const PERIOD = /^(\d+년) (.+)$/;

/** One or two lines for each name below a plot, or nothing if there is not enough room to keep them all. */
export function namesBelow(labels, room) {
  const folded = labels.map(label => fold(label, room));
  const periods = labels.map(label => PERIOD.exec(label));
  if (folded.every(lines => lines?.length === 1) || !periods.every(Boolean)) return folded.every(Boolean) ? folded : undefined;
  const isNew = i => periods[i] && periods[i][1] !== periods[i - 1]?.[1];
  // a year may reach below its neighbours, unless there is one too
  const fits = ([, year, rest], i) => textWidth(rest) <= room && textWidth(year) <= (isNew(i) && isNew(i + 1) ? room : 2 * room);
  return periods.every(fits) ? periods.map(([, year, rest], i) => [rest, isNew(i) ? year : '']) : undefined;
}

/** Path of one donut slice; fractions of a full turn, starting at the top. */
export function slice(from, to, outer, inner) {
  const point = (turn, r) => [r * Math.sin(turn * 2 * Math.PI), -r * Math.cos(turn * 2 * Math.PI)].map(n => n.toFixed(2)).join(' ');
  const end = Math.min(to, from + 0.99999); // a full circle needs two distinct ends
  const large = end - from > 0.5 ? 1 : 0;
  return `M${point(from, outer)}A${outer} ${outer} 0 ${large} 1 ${point(end, outer)}L${point(end, inner)}A${inner} ${inner} 0 ${large} 0 ${point(from, inner)}Z`;
}

/** A bar with rounded corners at its value end only. */
export function bar(x, width, base, top) {
  const r = Math.min(3, width / 2, Math.abs(base - top));
  const d = top <= base ? r : -r;
  return `M${x} ${base}V${top + d}Q${x} ${top} ${x + r} ${top}H${x + width - r}Q${x + width} ${top} ${x + width} ${top + d}V${base}Z`;
}
