/** An expression for the page: names what sticks out of the window, or is empty. */
export const OVERFLOW = `(() => {
  const inScroller = e => { for (let p = e.parentElement; p; p = p.parentElement) if (/auto|scroll|hidden/.test(getComputedStyle(p).overflowX)) return true; return false; };
  const wide = [...document.querySelectorAll('body *:not(.m-ghost, .m-ghost *)')].filter(e => { const b = e.getBoundingClientRect(); return b.width && b.right > innerWidth + 1 && !inScroller(e) && getComputedStyle(e).visibility !== 'hidden'; });
  if (document.documentElement.scrollWidth > innerWidth) return 'the page scrolls sideways';
  return wide.slice(0, 3).map(e => e.tagName.toLowerCase() + '.' + (e.getAttribute('class') ?? '')).join(', ');
})()`;
