// The server still sends rows for module offers. Keep this choice here until
// the catalog has a list presentation hint.
export const pathOf = (location: string) => location.split('?')[0];
export function listPresentation(location: string) {
  return pathOf(location) === 'list/ir.module.offer' ? 'cards' : 'table';
}
