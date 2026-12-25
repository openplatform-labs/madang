// Usage: node tools/check-messages.mjs FILE...
// Each file is one session: a response {"messages":[...]}, an array of responses or messages, or one JSON value per line.
import {readFileSync} from 'node:fs';
import {createValidator} from './validator.mjs';

function parse(text) {
  try {
    return [JSON.parse(text)];
  } catch {
    return text.split('\n').filter(line => line.trim()).map(line => JSON.parse(line));
  }
}
const steps = value => {
  if (Array.isArray(value)) return value.some(v => v.messages) ? value.flatMap(steps) : [value];
  return [value.messages ?? [value]];
};

const files = process.argv.slice(2);
if (!files.length) {
  console.error('usage: node tools/check-messages.mjs FILE...');
  process.exit(2);
}
const validator = createValidator();
let failed = 0;
for (const file of files) {
  const session = validator.session();
  const problems = parse(readFileSync(file, 'utf8')).flatMap(steps).flatMap((messages, i) => session.check(messages).map(p => `response ${i}: ${p}`));
  failed += problems.length;
  console.log(problems.length ? `FAIL ${file}` : `ok   ${file}`);
  for (const p of new Set(problems)) console.log(`     ${p}`);
}
process.exitCode = failed ? 1 : 0;
