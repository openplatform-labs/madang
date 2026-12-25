import test from 'node:test';
import assert from 'node:assert/strict';
import {createValidator} from '../../tools/validator.mjs';
import {EXAMPLES} from '../fixtures/examples.mjs';
import {create, event, put} from '../fixtures/messages.mjs';

const validator = createValidator();
const check = (...messages) => validator.session().check(messages).join('\n');
const table = change => {
  const message = structuredClone(EXAMPLES.DataTable);
  change(message.createSurface.components[0], message.createSurface.dataModel, message.createSurface);
  return check(message);
};

test('mistakes in a component are named', () => {
  assert.match(table(root => { root.colour = 'red'; }), /"root" \(DataTable\).*colour/);
  assert.match(table(root => { delete root.columns; }), /columns/);
  assert.match(table(root => { root.onQuery = event('list.reload'); }), /unknown action "list.reload"/);
  assert.match(table(root => { root.sort = 'date asc'; }), /two-way property must be bound/);
  assert.match(check(create('main', [{id: 'root', component: 'Tabel'}], {})), /unknown type Tabel/);
});

test('mistakes in the tree are named', () => {
  assert.match(table((root, _model, surface) => { surface.components.pop(); }), /"create" is referenced but missing/);
  assert.match(table(root => { delete root.emptyAction; }), /"create" is not reachable/);
  assert.match(table((root, _model, surface) => { surface.components[1].id = 'root'; }), /"root" is used twice/);
});

test('data behind a path must have the documented shape, also after an update', () => {
  assert.match(table((_root, model) => { model.rows[0].cells.total = 3630000; }), /rows -> \/rows/);
  assert.match(table((_root, model) => { delete model.rows; }) || 'nothing', /nothing/);
  assert.match(check(EXAMPLES.DataTable, put('main', '/rows', [{cells: {}}])), /rows -> \/rows/);
  assert.equal(check(EXAMPLES.DataTable, put('main', '/total', 0), put('main', '/rows', [])), '');
});

test('surfaces are created once and updated only while they exist', () => {
  assert.match(check(EXAMPLES.Totals, EXAMPLES.Totals), /already exists/);
  assert.match(check(put('main', '/rows', [])), /does not exist/);
});
