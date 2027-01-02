// node connectors/evidence/check-file.mjs FILE... [--key PRINT]...
import { readFileSync } from 'node:fs';
import { basename } from 'node:path';
import { check } from './check.mjs';

const files = [];
const trusted = [];
const args = process.argv.slice(2);
while (args.length) {
  const arg = args.shift();
  if (arg === '--key') trusted.push(args.shift() ?? '');
  else files.push(arg);
}
if (!files.length) {
  console.error('usage: node check-file.mjs FILE... [--key PRINT]...');
  process.exit(2);
}
let read;
try {
  read = files.map(path => ({ name: basename(path), text: readFileSync(path, 'utf8') }));
} catch (error) {
  console.error(`읽을 수 없습니다: ${error.path ?? error.message}`);
  process.exit(2);
}
// What is in a file may say anything, also to a terminal.
const say = text => console.log(String(text).replace(/[\u0000-\u001f\u007f-\u009f]/g, ' '));
const { ok, bad, notes, evidence, keys } = await check(read, trusted);
for (const it of evidence) {
  say(`${it.title}  ${it.made}  ${it.hash}`);
  if (it.reason) say(`    ${it.reason}`);
  for (const signed of it.signatures) say(`    ${signed.text}`);
}
for (const key of keys) say(`열쇠(${key.owner === 'customer' ? '고객' : '판매자'}) ${key.print}`);
for (const note of new Set(notes)) say(`알아 둘 것: ${note}`);
for (const text of bad) say(`맞지 않음: ${text}`);
say(ok ? `증거 ${evidence.length}건의 내용이 그때 그대로입니다.` : '맞지 않는 것이 있습니다.');
process.exitCode = ok ? 0 : 1;
