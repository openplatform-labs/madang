// The server writes "을(를)" because it does not know what stands before it. On the screen the right one is chosen.
const CLOSING = /['"’”)\]\s]+$/;
const DIGIT_FINAL = {0: true, 1: 'ㄹ', 3: true, 6: true, 7: 'ㄹ', 8: 'ㄹ'}; // as they are read: 영, 일, 삼, 육, 칠, 팔
const FORMS = {'을(를)': ['을', '를'], '은(는)': ['은', '는'], '이(가)': ['이', '가'], '와(과)': ['과', '와'], '(으)로': ['으로', '로']};
const ANY = /을\(를\)|은\(는\)|이\(가\)|와\(과\)|\(으\)로/g;

/** Whether a word ends in a consonant, 'ㄹ' for that one, or undefined for letters that can be read in more than one way. */
function final(word) {
  const last = word.replace(CLOSING, '').at(-1) ?? '';
  if (/\d/.test(last)) return DIGIT_FINAL[last] ?? false;
  if (!/[가-힣]/.test(last)) return undefined;
  const place = (last.codePointAt(0) - 0xac00) % 28;
  return place === 8 ? 'ㄹ' : place > 0;
}

export const josa = text => (text ?? '').replace(ANY, (both, at, all) => {
  const end = final(all.slice(0, at));
  if (end === undefined) return both;
  const [closed, open] = FORMS[both];
  return end && !(end === 'ㄹ' && both === '(으)로') ? closed : open;
});
