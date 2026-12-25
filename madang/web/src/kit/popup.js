// Popups live in the top layer (Popover API), so tables and dialogs cannot clip them. Positions go through CSSOM: the CSP allows that.
const GAP = 4;
const EDGE = 8;

/** Keeps an open popup next to its anchor. Returns a function that stops. */
export function anchor(popup, target, {align = 'start', match = false} = {}) {
  if (!popup.matches(':popover-open')) popup.showPopover();
  const place = () => {
    const box = target.getBoundingClientRect();
    if (match) popup.style.minWidth = `${Math.max(box.width, 200)}px`;
    popup.style.maxHeight = '';
    const {width, height} = popup.getBoundingClientRect();
    const below = innerHeight - box.bottom - GAP - EDGE;
    const above = box.top - GAP - EDGE;
    const under = height <= below || below >= above;
    popup.style.maxHeight = `${Math.max(120, under ? below : above)}px`;
    const left = align === 'end' ? box.right - width : box.left;
    popup.style.left = `${Math.max(EDGE, Math.min(left, innerWidth - width - EDGE))}px`;
    popup.style.top = `${under ? box.bottom + GAP : Math.max(EDGE, box.top - GAP - Math.min(height, above))}px`;
  };
  const content = new ResizeObserver(place); // results arrive after the popup has opened
  content.observe(popup);
  place();
  addEventListener('scroll', place, true);
  addEventListener('resize', place);
  return () => {
    content.disconnect();
    removeEventListener('scroll', place, true);
    removeEventListener('resize', place);
    if (popup.isConnected && popup.matches(':popover-open')) popup.hidePopover();
  };
}
