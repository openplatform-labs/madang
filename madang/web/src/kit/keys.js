/** The letter of the key, also while a Korean keyboard is on and the browser reports ㄴ for S. */
export const letterOf = ({key, code = ''}) => (/^[a-z]$/i.test(key) ? key : code.replace('Key', '')).toLowerCase();

const MARKS = {Minus: '-_', Period: '.>', Slash: '/?', Space: '  '};
/** What a scanner has typed with this key, also while a Korean keyboard is on: it takes itself for an English one. Undefined
 *  for keys that stand in no code. */
export function typedBy({key, code = '', shiftKey}) {
  if (/^[ -~]$/.test(key)) return key;
  const letter = /^Key([A-Z])$/.exec(code)?.[1];
  if (letter) return shiftKey ? letter : letter.toLowerCase();
  if (!shiftKey && /^Digit\d$/.test(code)) return code.at(-1);
  return MARKS[code]?.[Number(shiftKey)];
}

export const SAVE_KEYS = /Mac|iP/.test(navigator.platform) ? '⌘S' : 'Ctrl+S';
