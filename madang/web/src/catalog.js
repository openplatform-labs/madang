// catalog.json is the single source of the schemas; the code is attached to it here.
import {Catalog, copyLoadedDefinition} from '@a2ui/web_core';
import {basicCatalog} from '@a2ui/web_core/catalogs/basic/v1';
import definition from './catalog.json';
import {ELEMENTS} from './elements/index.js';

export function createCatalog() {
  const schema = Catalog.fromJson(definition);
  const components = [...schema.components.values()].map(api => {
    const element = ELEMENTS[api.name];
    if (!element) return basicCatalog.components.get(api.name);
    const implementation = {
      name: api.name, schema: api.schema, allowedParents: api.allowedParents, allowedChildren: api.allowedChildren,
      tagName: element.tagName, element,
    };
    copyLoadedDefinition(api, implementation);
    return implementation;
  });
  const functions = [...schema.functions.values()].map(f => basicCatalog.functions.get(f.name) ?? f);
  return schema.withEntries(components, functions);
}
