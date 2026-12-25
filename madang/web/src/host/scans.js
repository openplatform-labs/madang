// With the Korean input method on, the code that a scanner types into an input arrives as other letters: ㅔ차 for PCK. The
// browser still says which keys they were.
import {typedBy} from '../kit/keys.js';
import {LEAST} from '../kit/scan.js';

/** Milliseconds between two keys. Nobody types a whole word and the Enter behind it like that. */
const PAUSE = 50;
/** Until then the input method has put down its last letter, and has sent the Enter again if it does so. */
const SETTLE = 60;
const SCANNED_INTO = '[data-cell], [role="combobox"]';
/** Words of letters alone stay what they are: a quick writer is not to find his 니다 as "slek". */
const CODE = /[\d-]/;

const isEnter = ({key, code}) => key === 'Enter' || code === 'Enter' || code === 'NumpadEnter';

/** Puts the code in the place of what the input method has made of it, and passes the Enter on. */
export function watchScannedText() {
  let scan;
  let isSettling = false;
  const hold = event => {
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  const settle = ({input, before, code, after}) => {
    isSettling = false;
    if (document.activeElement !== input) return;
    input.value = before + code + after;
    input.dispatchEvent(new Event('input', {bubbles: true}));
    input.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', code: 'Enter', bubbles: true, cancelable: true}));
  };
  addEventListener('keydown', event => {
    const {key, target, timeStamp} = event;
    if (isSettling && isEnter(event)) return hold(event);
    if (key === 'Shift' || event.code.startsWith('Shift')) return;
    if (scan && (scan.input !== target || timeStamp - scan.last > PAUSE)) scan = undefined;
    if (isEnter(event)) {
      const done = scan;
      scan = undefined;
      if (!done?.isChanged || done.code.length < LEAST || !CODE.test(done.code)) return;
      isSettling = true;
      setTimeout(settle, SETTLE, done);
      return hold(event);
    }
    const typed = event.metaKey || event.ctrlKey || event.altKey ? undefined : typedBy(event);
    if (!typed || !target.matches?.('input, textarea') || !target.matches(SCANNED_INTO)) {
      scan = undefined;
      return;
    }
    const {value, selectionStart, selectionEnd} = target;
    scan ??= {input: target, before: value.slice(0, selectionStart), after: value.slice(selectionEnd), code: '', isChanged: false};
    scan.code += typed;
    scan.isChanged ||= typed !== key;
    scan.last = timeStamp;
  }, true);
}
