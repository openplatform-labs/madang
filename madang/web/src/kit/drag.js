// Pointer dragging shared by Board and LineItems: threshold, ghost, edge scrolling, cancel with Escape.
const START = 6;
const EDGE = 56;

/**
 * Follows one press. `options.element` is what moves, `over(x, y)` is told where the pointer is,
 * `drop()` or `cancel()` ends it. A finger scrolls instead, unless `touch` is set: that is for small handles with
 * `touch-action: none`. Whole cards leave it out and offer a menu.
 */
export function drag(event, {element, scroller, over, drop, cancel, touch = false}) {
  if (event.button !== 0 || (event.pointerType === 'touch' && !touch)) return;
  const start = {x: event.clientX, y: event.clientY};
  const box = element.getBoundingClientRect();
  let ghost;
  let point = start;
  let frame;

  const begin = () => {
    ghost = element.cloneNode(true);
    ghost.removeAttribute('id');
    ghost.setAttribute('aria-hidden', 'true');
    ghost.classList.add('m-ghost');
    ghost.style.width = `${box.width}px`;
    document.body.append(ghost);
    document.documentElement.classList.add('m-dragging');
    frame = requestAnimationFrame(tick);
  };
  const tick = () => {
    const area = scroller.getBoundingClientRect();
    const pull = (at, low, high) => (at < low + EDGE ? -12 : at > high - EDGE ? 12 : 0);
    scroller.scrollBy(pull(point.x, area.left, area.right), 0);
    window.scrollBy(0, pull(point.y, 0, innerHeight));
    over(point.x, point.y);
    frame = requestAnimationFrame(tick);
  };
  const move = e => {
    point = {x: e.clientX, y: e.clientY};
    if (!ghost && Math.hypot(point.x - start.x, point.y - start.y) < START) return;
    if (!ghost) begin();
    ghost.style.left = `${box.left + point.x - start.x}px`;
    ghost.style.top = `${box.top + point.y - start.y}px`;
    over(point.x, point.y);
  };
  const end = finish => {
    for (const [type, listener] of listeners) removeEventListener(type, listener, true);
    cancelAnimationFrame(frame);
    document.documentElement.classList.remove('m-dragging');
    if (!ghost) return;
    ghost.remove();
    addEventListener('click', swallow, {capture: true, once: true}); // the release of a drag is not a click
    setTimeout(() => removeEventListener('click', swallow, true));
    finish();
  };
  const swallow = e => { e.stopPropagation(); e.preventDefault(); };
  const listeners = [
    ['pointermove', move], ['pointerup', () => end(drop)], ['pointercancel', () => end(cancel)],
    ['keydown', e => { if (e.key === 'Escape') { e.stopPropagation(); end(cancel); } }],
  ];
  for (const [type, listener] of listeners) addEventListener(type, listener, true);
}
