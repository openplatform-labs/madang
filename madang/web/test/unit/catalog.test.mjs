import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {Catalog} from '@a2ui/web_core';
import {buildCatalog} from '../../tools/gen-catalog.mjs';

const text = readFileSync(new URL('../../src/catalog.json', import.meta.url), 'utf8');

test('catalog.json is what the generator produces', () => {
  assert.deepEqual(JSON.parse(text), JSON.parse(JSON.stringify(buildCatalog())));
});

test('the official renderer loads the catalog and enforces its static schemas', () => {
  const catalog = Catalog.fromJson(JSON.parse(text));
  assert.equal(catalog.id, 'urn:madang:catalog:1');
  const table = catalog.components.get('DataTable').schema;
  assert.ok(table.safeParse({columns: [{field: 'a', label: 'b', type: 'money'}]}).success);
  assert.ok(!table.safeParse({columns: [{field: 'a', label: 'b', type: 'zz'}]}).success);
});
