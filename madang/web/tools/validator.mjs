// Validates A2UI messages against the official v1.0 schemas, our catalog, and the data shapes behind each binding.
import {readFileSync} from 'node:fs';
import Ajv2020 from 'ajv/dist/2020.js';
import addFormats from 'ajv-formats';
import {COMPONENTS} from './catalog-defs.mjs';

const read = path => JSON.parse(readFileSync(new URL(path, import.meta.url), 'utf8'));
const WIRE = 'https://a2ui.org/specification/v1_0/';

export const ACTIONS = [
  'nav.open', 'list.query', 'list.open', 'list.view', 'form.edit', 'form.change', 'form.save', 'form.discard', 'form.new',
  'record.action', 'board.move', 'days.move', 'dialog.submit', 'dialog.close', 'command.run', 'log.post', 'message.settle', 'todo.new', 'todo.close', 'follow.set', 'related.open', 'news.seen', 'draft.ask', 'draft.drop', 'auth.login', 'auth.logout',
];

/** Composes the catalog onto the wire schemas the way the specification's own test runner does. */
function compile(catalog) {
  const ajv = new Ajv2020({strict: false, allErrors: false, discriminator: false});
  addFormats(ajv);
  const outbound = read('../test/schema/agent_to_renderer.json');
  const common = read('../test/schema/common_types.json');
  outbound.$defs.Component = {
    allOf: [outbound.$defs.Component, {$ref: 'catalog.json#/$defs/anyComponent'}], unevaluatedProperties: false,
  };
  common.$defs.FunctionCall = {
    allOf: [common.$defs.FunctionCall, {oneOf: [{$ref: '#/$defs/IndexSystemFunction'}, {$ref: 'catalog.json#/$defs/anyFunction'}]}],
  };
  ajv.addSchema({...catalog, $id: `${WIRE}catalog.json`});
  ajv.addSchema(common);
  for (const name of ['renderer_to_agent', 'renderer_data_model', 'renderer_capabilities', 'catalog_definition']) {
    ajv.addSchema(read(`../test/schema/${name}.json`));
  }
  ajv.addSchema(outbound);
  return ajv;
}

const describe = errors => (errors ?? []).slice(-2).map(e => `${e.instancePath || '/'} ${e.message}`).join('; ');

/** For an unknown property or bad value the `oneOf` error is useless, so re-check one component against its own schema. */
function explainComponents(ajv, message) {
  const list = message.createSurface?.components ?? message.updateComponents?.components ?? [];
  const out = [];
  for (const c of list) {
    const {id, '@accessibility': _a, '@metadata': _m, '@catalogId': _c, ...body} = c;
    const check = ajv.getSchema(`${WIRE}catalog.json#/components/${c.component}`);
    if (!check) out.push(`component "${id}": unknown type ${c.component}`);
    else if (!check(body)) out.push(`component "${id}" (${c.component}): ${describe(check.errors)}`);
    const known = COMPONENTS[c.component]?.props;
    if (known) {
      for (const key of Object.keys(body)) {
        if (key !== 'component' && key !== '@checks' && !(key in known)) out.push(`component "${id}" (${c.component}): unknown property ${key}`);
      }
    }
  }
  return out;
}

const segments = path => path.split('/').slice(1).filter(s => s !== '').map(s => s.replace(/~1/g, '/').replace(/~0/g, '~'));
const lookup = (model, path) => segments(path).reduce((v, k) => (v === null || v === undefined ? undefined : v[k]), model);

function assign(model, path, value) {
  const keys = segments(path);
  if (!keys.length) return value ?? {};
  let at = model;
  for (const k of keys.slice(0, -1)) at = at[k] ??= {};
  if (value === null) delete at[keys.at(-1)];
  else at[keys.at(-1)] = value;
  return model;
}

const childIds = (component, props) => Object.entries(props).flatMap(([key, p]) => {
  const v = component[key];
  if (v === undefined) return [];
  if (p.kind === 'Child') return [v];
  if (p.kind === 'ChildList') return Array.isArray(v) ? v : [v.componentId];
  return [];
});
const BASIC_CHILDREN = {
  Row: {children: {kind: 'ChildList'}}, Column: {children: {kind: 'ChildList'}}, List: {children: {kind: 'ChildList'}},
  Card: {child: {kind: 'Child'}}, Button: {child: {kind: 'Child'}},
  Modal: {trigger: {kind: 'Child'}, content: {kind: 'Child'}},
};

export function createValidator() {
  const catalog = read('../src/catalog.json');
  const ajv = compile(catalog);
  const wire = name => ajv.getSchema(`${WIRE}${name}.json`);
  const shape = name => ajv.getSchema(`${WIRE}catalog.json#/$defs/${name}`);

  function checkSurface(id, surface) {
    const problems = [];
    const say = text => problems.push(`surface "${id}": ${text}`);
    const seen = new Set();
    const visit = cid => {
      if (seen.has(cid)) return;
      const c = surface.components.get(cid);
      if (!c) return say(`component "${cid}" is referenced but missing`);
      seen.add(cid);
      const props = COMPONENTS[c.component]?.props ?? BASIC_CHILDREN[c.component] ?? {};
      for (const next of childIds(c, props)) visit(next);
      for (const tab of c.tabs ?? []) visit(tab.child);
    };
    visit('root');
    for (const [cid, c] of surface.components) {
      if (!seen.has(cid)) say(`component "${cid}" is not reachable from root`);
      const def = COMPONENTS[c.component];
      if (!def) continue;
      for (const [key, p] of Object.entries(def.props)) checkProp(`${c.component} "${cid}".${key}`, c, key, p, surface, say);
    }
    return problems;
  }

  function checkProp(where, c, key, p, surface, say) {
    const raw = c[key];
    if (raw === undefined) return;
    if (p.kind === 'Action') {
      const name = raw.event?.name;
      if (name && !ACTIONS.includes(name)) say(`${where}: unknown action "${name}"`);
      return;
    }
    const path = raw?.['@path'];
    if (p.twoWay && path === undefined) return say(`${where}: a two-way property must be bound with @path`);
    if (path !== undefined && !path.startsWith('/')) return; // relative to a template item
    const value = path === undefined ? raw : lookup(surface.model, path);
    if (value === undefined) {
      if (p.required) say(`${where}: nothing at ${path}`);
      return;
    }
    if (p.kind !== 'DynamicValue' || raw?.['@call']) return;
    const check = shape(`${c.component}_${key}`);
    if (!check(value)) say(`${where} -> ${path ?? 'literal'}: ${describe(check.errors)}`);
  }

  /** A session applies messages in order, so later updates are checked against the state they produce. */
  function session() {
    const surfaces = new Map();
    const apply = m => {
      if (m.createSurface) {
        const {surfaceId, components = [], dataModel = {}} = m.createSurface;
        if (surfaces.has(surfaceId)) return `surface "${surfaceId}" already exists`;
        const twice = components.find((c, i) => components.findIndex(x => x.id === c.id) !== i);
        if (twice) return `component id "${twice.id}" is used twice`;
        surfaces.set(surfaceId, {components: new Map(components.map(c => [c.id, c])), model: structuredClone(dataModel)});
      } else if (m.updateComponents) {
        const s = surfaces.get(m.updateComponents.surfaceId);
        if (!s) return `surface "${m.updateComponents.surfaceId}" does not exist`;
        for (const c of m.updateComponents.components) s.components.set(c.id, c);
      } else if (m.updateDataModel) {
        const {surfaceId, path = '/', value} = m.updateDataModel;
        const s = surfaces.get(surfaceId);
        if (!s) return `surface "${surfaceId}" does not exist`;
        s.model = assign(s.model, path, structuredClone(value));
      } else if (m.deleteSurface) {
        surfaces.delete(m.deleteSurface.surfaceId);
      }
      return undefined;
    };
    return {
      check(messages) {
        const problems = [];
        const check = wire('agent_to_renderer');
        for (const [i, m] of messages.entries()) {
          if (!check(m)) {
            const detail = explainComponents(ajv, m);
            problems.push(...(detail.length ? detail : [describe(check.errors)]).map(t => `message ${i}: ${t}`));
          }
          const failed = apply(m);
          if (failed) problems.push(`message ${i}: ${failed}`);
        }
        for (const [id, s] of surfaces) problems.push(...checkSurface(id, s));
        return problems;
      },
    };
  }

  function checkRequest(body) {
    const problems = [];
    const test = (name, value, where) => {
      const check = wire(name);
      if (!check(value)) problems.push(`${where}: ${describe(check.errors)}`);
    };
    body.messages.forEach((m, i) => test('renderer_to_agent', m, `message ${i}`));
    test('renderer_capabilities', body.metadata.a2uiRendererCapabilities, 'capabilities');
    if (body.metadata.a2uiRendererDataModel) test('renderer_data_model', body.metadata.a2uiRendererDataModel, 'data model');
    return problems;
  }

  const checkCatalog = () => {
    const check = wire('catalog_definition');
    return check(catalog) ? [] : [describe(check.errors)];
  };
  const checkShape = (name, value) => {
    const check = shape(name);
    return check(value) ? [] : [describe(check.errors)];
  };
  return {session, checkRequest, checkCatalog, checkShape};
}
