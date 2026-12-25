// Writes docs/CATALOG.md from the component definitions and the validated examples.
import {readFileSync, writeFileSync} from 'node:fs';
import {COMPONENTS, FUNCTIONS} from './catalog-defs.mjs';
import {SHAPES} from './catalog-shapes.mjs';
import {EXAMPLES} from '../test/fixtures/examples.mjs';

const TYPE = {
  DynamicString: '문자열', DynamicNumber: '숫자', DynamicBoolean: 'boolean', DynamicStringList: '문자열 배열',
  Child: 'component id', ChildList: 'component id 배열',
  'static boolean': 'boolean (고정)', 'static string': '문자열 (고정)', 'static object': '객체 (고정)',
};
const cell = text => text.replace(/\|/g, '\\|').replace(/\n/g, ' ');

function typeOf(p) {
  if (p.kind === 'DynamicValue') return `\`${p.shape}\``;
  if (p.kind === 'static list') return `\`${p.shape}\` (고정)`;
  if (p.kind === 'enum') return p.values.map(v => `\`${v}\``).join(', ');
  if (p.kind === 'static enum list') return `${p.values.map(v => `\`${v}\``).join(', ')}의 배열 (고정)`;
  if (p.kind === 'integer') return `정수 ${p.min}~${p.max} (고정)`;
  return TYPE[p.kind];
}

function propTable(props) {
  const rows = Object.entries(props).filter(([, p]) => p.kind !== 'Action').map(([key, p]) => {
    const marks = [p.required && '필수', p.twoWay && '양방향'].filter(Boolean).join(', ');
    return `| \`${key}\` | ${cell(typeOf(p))} | ${marks} | ${cell(p.doc)} |`;
  });
  return rows.length ? ['| property | 값 | | 설명 |', '|---|---|---|---|', ...rows].join('\n') : '';
}

function actionTable(props) {
  const rows = Object.entries(props).filter(([, p]) => p.kind === 'Action').map(([key, p]) => {
    const adds = Object.entries(p.adds).map(([k, d]) => `\`${k}\`: ${d}`).join('<br>') || '-';
    return `| \`${key}\` | \`${p.event}\` | ${cell(adds)} | ${p.required ? '필수. ' : ''}${cell(p.doc)} |`;
  });
  return rows.length ? ['| Action | 보통 쓰는 행동 | 더하는 key | 설명 |', '|---|---|---|---|', ...rows].join('\n') : '';
}

/** One component or data key per line: short enough to read, still valid JSON. */
function example(message) {
  const {components, dataModel, ...head} = message.createSurface;
  const lines = items => items.map(i => `      ${i}`).join(',\n');
  return [
    '{', '  "version": "1.0",', '  "createSurface": {',
    ...Object.entries(head).map(([k, v]) => `    ${JSON.stringify(k)}: ${JSON.stringify(v)},`),
    '    "components": [', lines(components.map(c => JSON.stringify(c))), '    ],',
    '    "dataModel": {', lines(Object.entries(dataModel).map(([k, v]) => `${JSON.stringify(k)}: ${JSON.stringify(v)}`)), '    }',
    '  }', '}',
  ].filter(line => line !== '').join('\n');
}

function shapeType(s) {
  if (s.$ref) return s.$ref.split('/').pop();
  if (s.enum) return s.enum.map(v => `"${v}"`).join(' | ');
  if (s.anyOf) return s.anyOf.map(shapeType).join(' | ');
  if (s.type === 'array') return `${shapeType(s.items).includes(' ') ? `(${shapeType(s.items)})` : shapeType(s.items)}[]`;
  if (s.type === 'object' && s.properties) return `{${Object.entries(s.properties).map(([k, v]) => `${k}${s.required?.includes(k) ? '' : '?'}: ${shapeType(v)}`).join(', ')}}`;
  if (s.type === 'object') return `{[field]: ${s.additionalProperties ? shapeType(s.additionalProperties) : 'any'}}`;
  return s.type;
}

function shapeDoc(name, s) {
  if (!s.properties) return `**${name}** = \`${cell(shapeType(s))}\`. ${s.description ?? ''}`;
  const rows = Object.entries(s.properties).map(([k, v]) =>
    `| \`${k}\` | \`${cell(shapeType(v))}\` | ${s.required.includes(k) ? '필수' : ''} | ${cell(v.description ?? '')} |`);
  return [`**${name}**: ${s.description}`, '', '| key | 값 | | 설명 |', '|---|---|---|---|', ...rows].join('\n');
}

const shapesOf = def => {
  const found = [];
  const visit = value => {
    if (!value || typeof value !== 'object') return;
    if (value.$ref) return add(value.$ref.split('/').pop());
    Object.values(value).forEach(visit);
  };
  const add = name => {
    if (!SHAPES[name] || found.includes(name)) return;
    found.push(name);
    visit(SHAPES[name]);
  };
  for (const p of Object.values(def.props)) (p.shape ?? '').split(/[^A-Za-z]+/).forEach(add);
  return found;
};

const SHARED = ['Tone', 'Decimal', 'Ref', 'Option', 'BadgeValue'];

function actionList() {
  const rows = new Map();
  const add = (name, where, adds) => {
    if (!rows.has(name)) rows.set(name, {where: [], adds: new Set()});
    rows.get(name).where.push(where);
    for (const key of Object.keys(adds)) rows.get(name).adds.add(key);
  };
  add('nav.open', '링크, 뒤로 가기, 주소', {location: ''});
  for (const [name, def] of Object.entries(COMPONENTS)) {
    for (const p of Object.values(def.props)) if (p.kind === 'Action') add(p.event, name, p.adds);
  }
  for (const [name, where] of [['form.edit', 'ActionButton'], ['form.save', 'ActionButton'], ['form.discard', 'ActionButton'], ['form.new', 'ActionButton'], ['dialog.submit', 'ActionButton']]) add(name, where, {});
  return [...rows].map(([name, r]) => `| \`${name}\` | ${[...new Set(r.where)].join(', ')} | ${[...r.adds].map(k => `\`${k}\``).join(', ') || '-'} |`).join('\n');
}

const intro = readFileSync(new URL('catalog-intro.md', import.meta.url), 'utf8')
  .replace('{{count}}', Object.keys(COMPONENTS).length).replace('{{actions}}', actionList());

const parts = [intro.trim(), '', '## 5. 공통 자료 모양', '', ...SHARED.flatMap(name => [shapeDoc(name, SHAPES[name]), ''])];
parts.push('## 6. Component', '');
for (const [name, def] of Object.entries(COMPONENTS)) {
  parts.push(`### ${name}`, '', def.doc, '');
  if (def.checkable) parts.push('`@checks`를 쓸 수 있다.', '');
  for (const table of [propTable(def.props), actionTable(def.props)]) if (table) parts.push(table, '');
  for (const shape of shapesOf(def).filter(s => !SHARED.includes(s))) parts.push(shapeDoc(shape, SHAPES[shape]), '');
  parts.push('```json', example(EXAMPLES[name]), '```', '');
}
parts.push('## 7. 함수', '',
  'client가 `callAgentFunction`으로 부르고 서버가 같은 `functionCallId`의 `agentFunctionResponse`로 답한다. action이 아니다.', '');
for (const [name, def] of Object.entries(FUNCTIONS)) {
  const rows = Object.entries(def.args).map(([k, a]) => `| \`${k}\` | \`${shapeType(a.schema)}\` | ${a.required ? '필수' : ''} | ${a.doc} |`);
  const hit = def.returns.replace('[]', '');
  parts.push(`### ${name}`, '', def.doc, '', '| 인자 | 값 | | 설명 |', '|---|---|---|---|', ...rows, '', `반환: \`${def.returns}\``, '', shapeDoc(hit, SHAPES[hit]), '');
}
parts.push('```json',
  '{"version":"1.0","callAgentFunction":{"surfaceId":"main","functionCallId":"c1","callFunction":{"@call":"recordSearch","catalogId":"urn:madang:catalog:1","args":{"source":"sale.order/partner_id","query":"누리","limit":8}}}}',
  '```', '', '```json',
  '{"version":"1.0","agentFunctionResponse":{"functionCallId":"c1","value":[{"id":"9","label":"누리테크","detail":"124-81-00998, 성남"}]}}',
  '```', '');
writeFileSync(new URL('../../../docs/CATALOG.md', import.meta.url), parts.join('\n'));
console.log(`docs/CATALOG.md: ${Object.keys(COMPONENTS).length} components`);
