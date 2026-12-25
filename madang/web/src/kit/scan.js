// A barcode scanner is a keyboard: it types a code much faster than anybody could, and then Enter.
import {typedBy} from './keys.js';

const PAUSE = 80;
export const LEAST = 4;

/** Calls `read(code)` for what is scanned while no input has the focus; it returns whether the code was for it. Without
 *  this the keys would be lost, and the Enter would press whatever button has the focus. Returns a function that ends it. */
export function watchScans(read) {
  let code = '';
  let last = 0;
  const onKey = event => {
    const {key, timeStamp} = event;
    if (timeStamp - last > PAUSE) code = '';
    last = timeStamp;
    if (key === 'Shift') return;
    if (event.metaKey || event.ctrlKey || event.altKey || event.target.closest?.('input, textarea, select, [contenteditable]')) code = '';
    else if (typedBy(event)) code += typedBy(event);
    else {
      if (key === 'Enter' && code.length >= LEAST) {
        event.preventDefault();
        if (read(code)) event.stopImmediatePropagation();
      }
      code = '';
    }
  };
  addEventListener('keydown', onKey, true);
  return () => removeEventListener('keydown', onKey, true);
}

const same = text => text.trim().toLowerCase();
/** Nobody can tell a short number from a quantity. */
const QUANTITY = /^\d{1,7}$/;

/** The code among `codes` that a scanner has typed into a cell. A number may stand before it: whoever types a quantity and
 *  scans the next thing leaves both in one cell. Returns {code, before} or undefined. */
export function codeIn(text, codes, isNumber) {
  const typed = same(text);
  if (!isNumber) {
    const code = codes.find(it => same(it) === typed);
    return code && {code, before: ''};
  }
  const ends = codes.filter(it => same(it).length >= LEAST && !QUANTITY.test(same(it)) && typed.endsWith(same(it)));
  const code = ends.sort((a, b) => b.length - a.length)[0];
  if (!code) return undefined;
  const before = typed.slice(0, typed.length - same(code).length);
  return /^[\d.,]*$/.test(before) ? {code, before} : undefined;
}

/** Whether this can only have come from a scanner, although it was typed where a number belongs. */
export function isStrayCode(text) {
  const typed = same(text);
  return /^\d{8,}$/.test(typed) || (/^[!-~]{4,}$/.test(typed) && !/^[-\d.,]+$/.test(typed));
}
