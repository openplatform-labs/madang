import assert from 'node:assert/strict';
import test from 'node:test';
import {download, MOST, ORIGIN} from '../../src/kit/download.js';

const URL_ = `${ORIGIN}someone/modules/HEAD/store.json`;
const never = new AbortController().signal;
const gives = (body, status = 200) => async () => new Response(body, {status});

test('a text arrives as it is', async () => {
  const text = '\uFEFF{"가": 1}\r\n ';
  let asked;
  const got = await download(URL_, never, async (url, options) => {
    asked = {url, ...options};
    return new Response(text);
  });
  assert.equal(got, text);
  assert.equal(asked.url, URL_);
  assert.equal(asked.credentials, 'omit');
  assert.equal(asked.referrerPolicy, 'no-referrer');
  assert.equal(asked.redirect, 'error');
});

test('only one place is asked', async () => {
  const refuses = () => assert.fail('asked');
  for (const url of [undefined, '', '/a2ui', 'https://raw.githubusercontent.com.evil.example/a', 'http://raw.githubusercontent.com/a']) {
    await assert.rejects(download(url, never, refuses), /받을 수 없는 주소/);
  }
});

test('what goes wrong is said in words', async () => {
  await assert.rejects(download(URL_, never, gives('', 404)), /공개 저장소/);
  await assert.rejects(download(URL_, never, gives('', 429)), /몇 분 뒤/);
  await assert.rejects(download(URL_, never, gives('', 500)), /500/);
  await assert.rejects(download(URL_, never, async () => { throw new TypeError('x'); }), /닿지 못했습니다/);
  await assert.rejects(download(URL_, never, gives(new Uint8Array([0xff, 0xfe]))), /글로 된 파일이 아닙니다/);
  await assert.rejects(download(URL_, never, gives('a'.repeat(MOST + 1))), /512 KiB/);
  assert.equal((await download(URL_, never, gives('a'.repeat(MOST)))).length, MOST);
});
