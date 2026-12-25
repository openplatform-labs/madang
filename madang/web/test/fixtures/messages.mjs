// Small helpers to write A2UI messages in fixtures.
export const CATALOG_ID = 'urn:madang:catalog:1';
export const at = path => ({'@path': path});
export const event = (name, context) => ({event: context ? {name, context} : {name}});
export const create = (surfaceId, components, dataModel, extra = {}) =>
  ({version: '1.0', createSurface: {surfaceId, catalogId: CATALOG_ID, ...extra, components, dataModel}});
export const remove = surfaceId => ({version: '1.0', deleteSurface: {surfaceId}});
export const put = (surfaceId, path, value) => ({version: '1.0', updateDataModel: {surfaceId, path, value}});
export const answer = (functionCallId, value) => ({version: '1.0', agentFunctionResponse: {functionCallId, value}});

/** The full list state travels with every list.query, so the server keeps none. */
export const listContext = list => ({
  list, q: at('/query/q'), facets: at('/query/facets'), group: at('/query/group'), sort: at('/query/sort'),
  offset: at('/query/offset'), open: at('/query/open'), view: at('/query/view'),
});
