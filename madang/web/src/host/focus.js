// Focus and scroll position across a rebuilt screen.
const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';
const FIELD = ':is(m-input-field, m-record-picker) :is(input, select, textarea):not(:disabled, :read-only:not(select), [type="checkbox"])';

const inside = (root, selector) => [...root.querySelectorAll(selector)];

/** Remembers which control of which component has the focus, by component id and position, and a row of a table by its id. */
export function remember(root) {
  const place = {x: root.scrollLeft, y: window.scrollY};
  const active = document.activeElement;
  const component = root.contains(active) ? active.closest('[data-a2ui-id]') : null;
  if (component) Object.assign(place, {id: component.dataset.a2uiId, nth: inside(component, FOCUSABLE).indexOf(active), row: active.dataset.id});
  return place;
}

/** The remembered control in the screen as it is now. */
export function find(root, place) {
  const component = place.id && root.querySelector(`[data-a2ui-id="${CSS.escape(place.id)}"]`);
  if (!component) return undefined;
  const row = place.row && component.querySelector(`[data-id="${CSS.escape(place.row)}"]`);
  const controls = inside(component, FOCUSABLE);
  // Where a header has lost the button, its first control would only be the way out.
  return row || (controls[place.nth] ?? (component.matches('m-page-header') ? undefined : controls[0]));
}

export function restore(root, place) {
  window.scrollTo(place.x, place.y);
  if (!place.id || root.contains(document.activeElement)) return;
  const target = find(root, place);
  if (target) target.focus({preventScroll: true});
  else focusStart(root);
}

/** A form to fill in starts at its first field. On a touch screen that would open the keyboard over the form. */
export function focusStart(root) {
  const field = root.querySelector('m-action-bar') && matchMedia('(any-pointer: fine)').matches
    ? inside(root, FIELD).find(el => el.offsetParent !== null) : undefined;
  if (field) field.focus({preventScroll: true});
  else focusScreen(root);
}

/** A new screen starts at the top, and a screen reader starts at its heading. */
export function focusScreen(root) {
  const heading = root.querySelector('h1');
  if (!heading) return root.focus({preventScroll: true});
  heading.tabIndex = -1;
  heading.focus({preventScroll: true});
}

/** An error of a table as a whole leads to its first cell. */
export function focusFirstError(root) {
  const wrong = inside(root, '[aria-invalid="true"], m-line-items:has(> .m-error)').find(el => el.offsetParent !== null);
  const field = wrong?.querySelector('[aria-invalid="true"], [data-cell], [data-add]') ?? wrong;
  field?.scrollIntoView({block: 'center'});
  field?.focus({preventScroll: true});
  return Boolean(field);
}
