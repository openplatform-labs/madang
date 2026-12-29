export function nextSort(sort: string, field: string): string {
  const [current, direction] = sort.split(' ');
  return `${field} ${current === field && direction === 'asc' ? 'desc' : 'asc'}`;
}

export function toggleFacet(facets: string[], selected: string[], id: string): string[] {
  return facets.filter(facet => facet === id ? !selected.includes(facet) : selected.includes(facet));
}

export function selectRows(selected: string[], ids: string[], on: boolean): string[] {
  const next = new Set(selected);
  for (const id of ids) on ? next.add(id) : next.delete(id);
  return [...next];
}

export function toggleRows(selected: string[], ids: string[], id: string, anchor?: string): string[] {
  const from = anchor ? ids.indexOf(anchor) : -1;
  const to = ids.indexOf(id);
  if (to < 0) return selected;
  const range = from < 0 ? [id] : ids.slice(Math.min(from, to), Math.max(from, to) + 1);
  return selectRows(selected, range, !selected.includes(id));
}

export function nextPage(offset: number, limit: number, total: number, step: number): number | undefined {
  const next = offset + step * limit;
  return limit > 0 && next >= 0 && next < total ? next : undefined;
}

export function moveRow(key: string, ids: string[], id: string): string | undefined {
  const at = ids.indexOf(id);
  if (key === 'Home') return ids[0];
  if (key === 'End') return ids.at(-1);
  if (key === 'ArrowUp') return ids[at - 1];
  if (key === 'ArrowDown') return ids[at + 1];
  return undefined;
}

export const isMinus = (value: unknown) => typeof value === 'string' && /^\s*[-−]/.test(value);
