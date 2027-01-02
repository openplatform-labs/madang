// Writes `check.html`: the same checking in one file that opens from a disk, without a network. With `--check` it only says
// whether the file is the one that it would write.
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';

const near = name => fileURLToPath(new URL(name, import.meta.url));
const core = readFileSync(near('check.mjs'), 'utf8').replaceAll(/^export /gm, '');

const screen = `
const $ = id => document.getElementById(id);
const line = (tag, text, name = '') => {
  const made = document.createElement(tag);
  made.textContent = text;
  made.className = name;
  return made;
};
function list(title, texts, name) {
  if (!texts.length) return [];
  const all = document.createElement('ul');
  all.append(...[...new Set(texts)].map(text => line('li', text)));
  return [line('h2', title), Object.assign(all, { className: name })];
}
$('files').addEventListener('change', async event => {
  const files = [];
  for (const file of event.target.files) files.push({ name: file.name, text: await file.text() });
  const { ok, bad, notes, evidence, keys } = await check(files);
  const verdict = ok ? '증거 ' + evidence.length + '건의 내용이 그때 그대로입니다.' : '맞지 않는 것이 있습니다.';
  const all = [line('p', verdict, ok ? 'verdict good' : 'verdict bad'), ...list('맞지 않는 것', bad, 'bad')];
  for (const it of evidence) {
    const box = document.createElement('section');
    const text = JSON.stringify(it.document, null, 2);
    const more = document.createElement('details');
    more.append(line('summary', '내용 보기'), line('pre', text));
    box.append(line('h3', it.title), line('p', it.made + (it.reason ? ' · ' + it.reason : '')), line('p', it.hash, 'hash'));
    box.append(...it.signatures.map(signed => line('p', signed.text, signed.state)), more);
    all.push(box);
  }
  all.push(...list('열쇠의 지문', keys.map(key => (key.owner === 'customer' ? '고객 ' : '판매자 ') + key.print), 'hash'));
  all.push(...list('알아 둘 것', notes, ''));
  $('result').replaceChildren(...all);
});
`;
const script = `\n${core}${screen}`;
const hash = createHash('sha256').update(script).digest('base64');
const page = `<!DOCTYPE html>
<html lang="ko">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'sha256-${hash}'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>거래 증거 확인</title>
<style>
body { font: 16px/1.6 system-ui, sans-serif; max-width: 48rem; margin: 2rem auto; padding: 0 1rem; color: #161616; }
section { border-top: 1px solid #c6c6c6; padding: .5rem 0; }
h1 { font-size: 1.5rem; } h2 { font-size: 1.1rem; } h3 { font-size: 1rem; margin: .5rem 0 0; } p { margin: .25rem 0; }
.hash, pre { font: 13px/1.5 ui-monospace, monospace; overflow-wrap: anywhere; white-space: pre-wrap; }
.verdict { font-size: 1.25rem; padding: .75rem 1rem; border-left: 4px solid; }
.good { color: #0e6027; } .bad { color: #a2191f; } .word { color: #525252; }
</style>
</head>
<body>
<h1>거래 증거 확인</h1>
<p>받은 증거 파일을 고르십시오. 여러 개를 고르면 서로 견줍니다. 이 화면은 아무것도 밖으로 보내지 않고, 인터넷 없이도 됩니다.</p>
<p>내용이 적은 뒤에 바뀌지 않았는지만 봅니다. 적힌 것이 사실인지, 법으로 어떤 힘이 있는지는 말하지 않습니다.</p>
<p><label>증거 파일 <input id="files" type="file" multiple accept=".json,application/json"></label></p>
<div id="result" aria-live="polite"></div>
<script type="module">${script}</script>
</body>
</html>
`;
if (process.argv[2] === '--check') {
  const is = readFileSync(near('check.html'), 'utf8') === page;
  console.log(is ? 'same' : 'run: node connectors/evidence/page.mjs');
  process.exitCode = is ? 0 : 1;
} else {
  writeFileSync(near('check.html'), page);
}
