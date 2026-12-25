// Decimal strings, handled as text. Amounts never pass through a JavaScript number.
const CANONICAL = /^-?\d+(\.\d+)?$/;

export const isDecimal = text => CANONICAL.test(text);

/** "1234567.5" -> "1,234,567.5", or "1,234,567.50" if there are to be at least two digits. Text that is not a decimal is
 *  returned unchanged. */
export function groupDigits(text, atLeast = 0) {
  if (!CANONICAL.test(text ?? '')) return text ?? '';
  const [whole, some = ''] = text.replace('-', '').split('.');
  const fraction = some.padEnd(atLeast, '0');
  const grouped = whole.replace(/\B(?=(\d{3})+$)/g, ',');
  return `${text.startsWith('-') ? '-' : ''}${grouped}${fraction && `.${fraction}`}`;
}

/** The part of a shown amount that starts at its decimal point: ".50" of "$5.50". */
const tail = text => /\.\d+$/.exec(text ?? '')?.[0] ?? '';

/** What has to follow each of these amounts so that their points stand below each other. */
export function padding(texts) {
  const longest = Math.max(0, ...texts.map(text => tail(text).length));
  return text => (text && longest ? `.${'0'.repeat(longest - 1)}`.slice(tail(text).length) : '');
}

/**
 * Reads what a person typed: full-width digits, grouping commas, spaces, a currency sign, ".5" and "5." are accepted.
 * Returns {value} with a canonical decimal, or {value, error} with the text as typed.
 */
export function readDecimal(typed, digits) {
  const text = typed.normalize('NFKC').replace(/[,\s₩\\]/g, '').replace(/[−–]/g, '-');
  if (text === '') return {value: ''};
  const m = /^(-?)(\d*)(?:\.(\d*))?$/.exec(text);
  if (!m || (!m[2] && !m[3])) return {value: typed, error: '숫자를 입력하십시오.'};
  const fraction = (m[3] ?? '').replace(/0+$/, '');
  if (digits !== undefined && fraction.length > digits) {
    return {value: typed, error: digits === 0 ? '소수는 입력할 수 없습니다.' : `소수 ${digits}자리까지 입력할 수 있습니다.`};
  }
  const whole = m[2].replace(/^0+(?=\d)/, '') || '0';
  const zero = whole === '0' && !fraction;
  return {value: `${m[1] && !zero ? '-' : ''}${whole}${fraction ? `.${fraction}` : ''}`};
}
