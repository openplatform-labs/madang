// Which components are waiting for an answer. Elements subscribe to their own key to show it.
const busy = new Map();
const listeners = new Map();

const keyOf = (surfaceId, componentId) => `${surfaceId} ${componentId}`;

export function report(message, state) {
  const source = message?.action;
  if (!source) return;
  const key = keyOf(source.surfaceId, source.sourceComponentId);
  const count = (busy.get(key) ?? 0) + (state === 'busy' ? 1 : -1);
  if (count > 0) busy.set(key, count);
  else busy.delete(key);
  for (const listener of listeners.get(key) ?? []) listener(state, source);
}

export const isBusy = (surfaceId, componentId) => busy.has(keyOf(surfaceId, componentId));

export function subscribe(surfaceId, componentId, listener) {
  const key = keyOf(surfaceId, componentId);
  if (!listeners.has(key)) listeners.set(key, new Set());
  listeners.get(key).add(listener);
  return () => {
    listeners.get(key)?.delete(listener);
    if (!listeners.get(key)?.size) listeners.delete(key);
  };
}
