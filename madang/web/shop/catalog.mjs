// Writes catalog.json: the parts that a screen file may use, and what each of them takes. The front refuses anything else.
import {writeFileSync} from 'node:fs';

const common = name => ({$ref: `common_types.json#/$defs/${name}`});
const TEXT = common('DynamicString'), VALUE = common('DynamicValue'), ACTION = common('Action'), CHILDREN = common('ChildList'), FLAG = {type: 'boolean'};
const parts = {
  Column: {children: CHILDREN},
  Row: {children: CHILDREN},
  Title: {text: TEXT},
  Notice: {title: TEXT, text: TEXT, tone: {type: 'string', enum: ['info', 'warn']}},
  Top: {title: TEXT, me: VALUE, basket: VALUE, location: TEXT, onLeave: ACTION},
  Login: {error: TEXT, onLogin: ACTION},
  Join: {error: TEXT, onJoin: ACTION},
  Search: {text: TEXT, onFind: ACTION},
  Shelf: {goods: VALUE, basket: VALUE, shape: {type: 'string', enum: ['rows', 'cards']}, codes: FLAG, onChange: ACTION, onPage: ACTION},
  Basket: {lines: VALUE, sum: VALUE, places: VALUE, wish: VALUE, brief: FLAG, me: VALUE, onSend: ACTION, onAsk: ACTION, onQuote: ACTION, onDrop: ACTION},
  Orders: {list: VALUE},
  Order: {it: VALUE, me: VALUE, onAgain: ACTION},
  Approvals: {list: VALUE},
  Approval: {it: VALUE, onAccept: ACTION, onReturn: ACTION, onTakeBack: ACTION},
  Quotes: {list: VALUE},
  Quote: {it: VALUE, onAccept: ACTION, onAsk: ACTION, onSay: ACTION, onDecline: ACTION},
  People: {it: VALUE, invited: VALUE, onSave: ACTION, onInvite: ACTION, onRule: ACTION},
  Proofs: {list: VALUE, order: VALUE},
  Evidence: {it: VALUE, onSign: ACTION},
  Shipments: {list: VALUE, me: VALUE, onReceive: ACTION},
  Invoices: {list: VALUE},
  Account: {me: VALUE, error: TEXT, onPassword: ACTION},
  Keys: {me: VALUE, list: VALUE, onAdd: ACTION, onEnd: ACTION},
};
const components = Object.fromEntries(Object.entries(parts).map(([name, properties]) =>
  [name, {type: 'object', properties: {component: {const: name}, ...properties}, required: ['component']}]));
const id = 'urn:madang:shop:1';
const catalog = {
  $schema: 'https://json-schema.org/draft/2020-12/schema', $id: id, protocolVersion: '1.0', catalogId: id, title: 'Shop', components, functions: {},
  $defs: {anyComponent: {oneOf: Object.keys(components).map(name => ({$ref: `#/components/${name}`})), discriminator: {propertyName: 'component'}}, anyFunction: {}},
};
writeFileSync(new URL('catalog.json', import.meta.url), `${JSON.stringify(catalog, null, 1)}\n`);
