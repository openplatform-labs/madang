const BOX = ':is(m-input-field, m-record-picker) :is(input, select, textarea)';

/** Enter in a box goes on to the next one, as people here know it from the programs of their office. Past the last box
 * stands `end`. Whatever has a use of its own for the key, such as a list of hits or a line, has taken it before. */
export function advance(event, end) {
  const {target} = event;
  if (event.key !== 'Enter' || event.defaultPrevented || event.isComposing) return;
  if (event.shiftKey || event.altKey || event.metaKey || event.ctrlKey) return;
  if (!target.matches?.(BOX) || target.matches('textarea') || target.closest('dialog, .m-lines')) return;
  event.preventDefault();
  if (event.repeat) return;
  const stops = target.closest('a2ui-surface').querySelectorAll(`${BOX}, [data-add="item"]`);
  const after = [...stops].filter(stop => target.compareDocumentPosition(stop) & Node.DOCUMENT_POSITION_FOLLOWING);
  const next = after.find(stop => stop.offsetParent && !stop.disabled && !stop.readOnly && !stop.closest('.m-lines'));
  (next ?? end)?.focus();
}
