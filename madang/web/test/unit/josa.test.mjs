import assert from 'node:assert/strict';
import {test} from 'node:test';
import {josa} from '../../src/kit/josa.js';

test('a particle follows the sound before it', () => {
  const cases = [
    ["'제목'을(를) 입력하십시오.", "'제목'을 입력하십시오."],
    ["'거래처'을(를) 입력하십시오.", "'거래처'를 입력하십시오."],
    ["'종이 쇼핑백 (대)'은(는) 이미 6을(를) 보냈습니다.", "'종이 쇼핑백 (대)'는 이미 6을 보냈습니다."],
    ['모두 6만 반품할 수 있는데 12이(가) 됩니다.', '모두 6만 반품할 수 있는데 12가 됩니다.'],
    ['나머지는 OUT-7(으)로, 매출 환불(으)로, 견적(으)로', '나머지는 OUT-7로, 매출 환불로, 견적으로'],
    ['종이와(과) 상품와(과)', '종이와 상품과'],
  ];
  for (const [raw, shown] of cases) assert.equal(josa(raw), shown);
});

test('what can be read in two ways stays open, and other texts stay as they are', () => {
  assert.equal(josa("'Reams'을(를) 정하십시오."), "'Reams'을(를) 정하십시오.");
  assert.equal(josa('을(를)'), '을(를)');
  assert.equal(josa('이 화면을 떠납니다.'), '이 화면을 떠납니다.');
  assert.equal(josa(undefined), '');
});
