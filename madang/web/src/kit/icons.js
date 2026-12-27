// Our own icon set: a 20-unit grid, 1.5 strokes, square joints. Decorative only; meaning is always in the text.
import {html, svg} from 'lit';

const SHAPES = {
  // stages of work
  today: svg`<path d="M3 16.5h14M5.5 16.5a4.5 4.5 0 0 1 9 0M10 9V6M4.7 11.2 2.8 9.3M15.3 11.2l1.9-1.9"/>`,
  lead: svg`<path d="M10 17V9.5M10 11C10 7.7 7.6 5.5 4 5.5 4 9 6.4 11 10 11ZM10 9.5C10 6.5 12 4 16 4c0 3.6-2.4 5.5-6 5.5"/>`,
  sale: svg`<path d="M4.5 3h11v14l-2.750-1.7L10 17l-2.750-1.7L4.5 17zM7.5 7h5M7.5 10.5h5"/>`,
  purchase: svg`<path d="M3 5.5h14l-1.5 8h-11zM7 5.5 8.5 2.5M13 5.5 11.5 2.5M8 8.5v2.5M12 8.5v2.5M6 17h8"/>`,
  stock: svg`<path d="M2.5 17V7.5L10 3l7.5 4.5V17M6 17v-6.5h8V17M6 13.7h8"/>`,
  ledger: svg`<path d="M4 3.5h12v13H4zM7.5 3.5v13M10 7.5h3.5M10 10.5h3.5"/>`,
  base: svg`<path d="M3.5 3.5h13v13h-13zM3.5 7.8h13M3.5 12.2h13M9 5.7h2M9 10h2M9 14.4h2"/>`,
  users: svg`<path d="M7.500 4a2.600 2.600 0 1 0 0 5.200 2.600 2.600 0 0 0 0-5.200M2.500 16v-1a4 4 0 0 1 4-3.500h2a4 4 0 0 1 4 3.500v1M12.500 4.200a2.600 2.600 0 0 1 0 4.800M14.500 11.800a4 4 0 0 1 3 3.200v1"/>`,
  sync: svg`<path d="M3 8h13M13 4.500 16.500 8M17 12H4M7 15.500 3.500 12"/>`,
  company: svg`<path d="M4 17V3.500h8V17M12 8.500h4.500V17M2.500 17h15M6.700 7h2.600M6.700 10h2.600M6.700 13h2.600"/>`,
  module: svg`<path d="M3 7.500h4.200a2 2 0 1 1 3.600 0H14v3.200a2 2 0 1 1 0 3.600V17H3z"/>`,
  // actions
  plus: svg`<path d="M10 4v12M4 10h12"/>`,
  edit: svg`<path d="M4 16l.8-3.5L13.5 3.8l2.7 2.7L7.5 15.2zM11.5 5.8l2.7 2.7"/>`,
  copy: svg`<path d="M7 7h9.5v9.5H7zM13 7V3.5H3.5V13H7"/>`,
  trash: svg`<path d="M3.5 5.5h13M8 5.5V3.5h4v2M5.5 5.5l.7 11h7.6l.7-11M8.5 8.5v5M11.5 8.5v5"/>`,
  check: svg`<path d="M4 10.5l4 4L16 6"/>`,
  close: svg`<path d="M5 5l10 10M15 5L5 15"/>`,
  refresh: svg`<path d="M15.8 8A6.2 6.2 0 1 0 16.2 11M16 4v4h-4"/>`,
  lock: svg`<path d="M4.5 9h11v7.5h-11zM7 9V6.5a3 3 0 0 1 6 0V9M10 12v1.7"/>`,
  send: svg`<path d="M3 4l14.5 6L3 16l2.2-6zM5.2 10h6"/>`,
  archive: svg`<path d="M3 4h14v3.5H3zM4.5 7.5v9h11v-9M8 11h4"/>`,
  link: svg`<path d="M8.5 4H4v12h12v-4.5M11.5 4H16v4.5M16 4 9.5 10.5"/>`,
  truck: svg`<path d="M2.5 5h9v9h-9zM11.5 8h3.5l2.5 3v3h-6M4.5 14a1.7 1.7 0 1 0 3.4 0M12.5 14a1.7 1.7 0 1 0 3.4 0"/>`,
  money: svg`<path d="M2.5 5.5h15v9h-15zM10 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4M5 10h.5M14.5 10h.5"/>`,
  undo: svg`<path d="M7 4 3.5 7.5 7 11M3.5 7.5H12a4.2 4.2 0 0 1 0 8.5H7"/>`,
  // interface
  search: svg`<path d="M9 4a5 5 0 1 0 0 10A5 5 0 0 0 9 4M12.7 12.7 16.5 16.5"/>`,
  table: svg`<path d="M3 4h14v12H3zM3 8h14M3 12h14M8 8v8"/>`,
  board: svg`<path d="M3 4h3.7v12H3zM8.2 4h3.7v8H8.2zM13.3 4H17v10h-3.7z"/>`,
  chart: svg`<path d="M3 16.5h14M5.5 16.5V10M10 16.5V4M14.5 16.5V7.5"/>`,
  up: svg`<path d="M5 12.5l5-5 5 5"/>`,
  down: svg`<path d="M5 7.5l5 5 5-5"/>`,
  left: svg`<path d="M12.5 5l-5 5 5 5"/>`,
  right: svg`<path d="M7.5 5l5 5-5 5"/>`,
  more: svg`<path d="M4.5 10h.01M10 10h.01M15.5 10h.01" stroke-width="2.6" stroke-linecap="round"/>`,
  drag: svg`<path d="M7.5 5h.01M12.5 5h.01M7.5 10h.01M12.5 10h.01M7.5 15h.01M12.5 15h.01" stroke-width="2.2" stroke-linecap="round"/>`,
  move: svg`<path d="M3 10h14M6 7l-3 3 3 3M14 7l3 3-3 3"/>`,
  menu: svg`<path d="M3 5.5h14M3 10h14M3 14.5h14"/>`,
  warn: svg`<path d="M10 3 18 16.5H2zM10 8v4M10 14.2v.3"/>`,
  info: svg`<path d="M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14M10 9v4.5M10 6.3v.3"/>`,
  person: svg`<path d="M10 3.5a3 3 0 1 0 0 6 3 3 0 0 0 0-6M4 16.5c0-3.3 2.5-5 6-5s6 1.7 6 5"/>`,
  section: svg`<path d="M3 5h14M3 9h9M3 13h9M3 17h5"/>`,
  note: svg`<path d="M4 3.5h12v9L12 16.5H4zM12 16.5v-4h4M7 7.5h6M7 10.5h3"/>`,
};

export const icon = name => html`<svg class="m-icon" viewBox="0 0 20 20" aria-hidden="true" focusable="false">${SHAPES[name]}</svg>`;
