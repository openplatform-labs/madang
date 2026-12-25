import {html, nothing} from 'lit';
import {repeat} from 'lit/directives/repeat.js';
import {drag} from '../kit/drag.js';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {badge, link} from '../kit/parts.js';
import {anchor} from '../kit/popup.js';

const find = (columns, id) => {
  for (const column of columns) {
    const index = column.cards.findIndex(c => c.id === id);
    if (index >= 0) return {column, index, card: column.cards[index]};
  }
  return undefined;
};

/** The columns as they look with card `id` at `index` of column `to`. */
function moved(columns, {id, to, index}) {
  const from = find(columns, id);
  if (!from) return columns;
  return columns.map(c => {
    const cards = c.cards.filter(x => x.id !== id);
    if (c.id === to) cards.splice(index, 0, from.card);
    const change = (c.id === to ? 1 : 0) - (c.id === from.column.id ? 1 : 0);
    return {...c, cards, count: c.count + change};
  });
}

export class Board extends MElement {
  static tagName = 'm-board';
  static properties = {
    /** Card whose place is not the server's yet: {id, to, index}. */ _place: {state: true},
    /** Same shape, while the keyboard holds the card. */ _held: {state: true},
    _drop: {state: true}, _active: {state: true}, _menu: {state: true}, _unfolded: {state: true}, _said: {state: true},
  };

  constructor() {
    super();
    this._unfolded = new Set();
    this.onOutside = e => { if (this._menu && !e.target.closest?.('.m-popup')) this._menu = undefined; };
  }
  connectedCallback() {
    super.connectedCallback();
    addEventListener('pointerdown', this.onOutside);
  }
  disconnectedCallback() {
    super.disconnectedCallback();
    removeEventListener('pointerdown', this.onOutside);
    this.release?.();
  }

  updated(changed) {
    super.updated(changed);
    const popup = this.querySelector('.m-popup');
    if (popup && !this.release) {
      this.release = anchor(popup, popup.closest('.m-card-slot').querySelector('.m-card-move'), {align: 'end'});
      popup.querySelector('button')?.focus();
    } else if (!popup) {
      this.release?.();
      this.release = undefined;
    }
  }

  get columns() { return this.p.columns ?? []; }
  get view() { return this._held || this._place ? moved(this.columns, this._held ?? this._place) : this.columns; }
  canMove(card) { return this.p.canMove === true && !card.locked && !this.busy; }

  answered(state, action) {
    if (action.name !== 'board.move') return;
    const wanted = this._place;
    this._place = undefined;
    if (!wanted) return;
    const now = find(this.columns, wanted.id);
    if (state !== 'done' || (now && now.column.id !== wanted.to)) this._said = '옮기지 못해 원래 자리로 돌렸습니다.';
  }

  /** `index` counts the cards of the target column without the moved one. */
  commit({id, to, index}) {
    const from = find(this.columns, id);
    const others = this.columns.find(c => c.id === to).cards.filter(c => c.id !== id);
    if (from.column.id === to && from.index === index) return;
    this._place = {id, to, index};
    this._said = `${from.card.title}: “${this.columns.find(c => c.id === to).label}” 칸에 놓았습니다.`;
    this.fire('onMove', {id, from: from.column.id, to, after: others[index - 1]?.id ?? ''});
  }

  // ---- pointer

  onPress(event, card) {
    if (!this.canMove(card)) return;
    drag(event, {
      element: event.currentTarget, scroller: this.querySelector('.m-board'),
      over: (x, y) => { this._drop = this.targetAt(x, y, card.id); },
      drop: () => {
        const target = this._drop;
        this._drop = undefined;
        if (target) this.commit({id: card.id, ...target});
      },
      cancel: () => { this._drop = undefined; },
    });
    this._active = card.id;
  }

  targetAt(x, y, id) {
    const lane = [...this.querySelectorAll('[data-column]')].find(l => {
      const box = l.getBoundingClientRect();
      return x >= box.left && x < box.right;
    });
    const column = lane && this.columns.find(c => c.id === lane.dataset.column);
    if (!column || (column.locked && find(this.columns, id).column !== column)) return undefined;
    const cards = [...lane.querySelectorAll('.m-card')].filter(c => c.dataset.id !== id);
    const next = cards.findIndex(c => {
      const box = c.getBoundingClientRect();
      return y < box.top + box.height / 2;
    });
    return {to: column.id, index: next < 0 ? cards.length : next};
  }

  // ---- keyboard

  focusCard(id) {
    this._active = id;
    void this.updateComplete.then(() => {
      const card = this.querySelector(`.m-card[data-id="${CSS.escape(id)}"]`);
      card?.focus({preventScroll: true});
      card?.scrollIntoView({block: 'nearest', inline: 'center'});
    });
  }

  onKey(event, card) {
    const {key} = event;
    if (this._held) this.carry(key);
    else if (key === 'Enter') this.fire('onOpen', {id: card.id});
    else if (key === ' ') this.grab(card);
    else if (key.startsWith('Arrow')) this.walk(key, card.id);
    else return;
    event.preventDefault();
    event.stopPropagation();
  }

  walk(key, id) {
    const open = this.view.filter(c => c.cards.length && !this.isFolded(c));
    const at = open.findIndex(c => c.cards.some(x => x.id === id));
    const row = open[at].cards.findIndex(x => x.id === id);
    const column = open[at + ({ArrowLeft: -1, ArrowRight: 1}[key] ?? 0)];
    const target = column?.cards[Math.min(row + ({ArrowUp: -1, ArrowDown: 1}[key] ?? 0), column.cards.length - 1)];
    if (target) this.focusCard(target.id);
  }

  grab(card) {
    if (!this.canMove(card)) {
      this._said = '이 카드는 옮길 수 없습니다.';
      return;
    }
    const {column, index} = find(this.columns, card.id);
    this._held = {id: card.id, to: column.id, index};
    this._said = `${card.title} 집음. 화살표로 옮기고 Space로 놓습니다. Esc로 취소합니다.`;
  }

  carry(key) {
    const {id, to, index} = this._held;
    const lanes = this.columns.filter(c => (!c.locked || c.id === find(this.columns, id).column.id) && !this.isFolded(c));
    const at = lanes.findIndex(c => c.id === to);
    const size = column => column.cards.filter(c => c.id !== id).length;
    if (key === 'Escape') {
      this._held = undefined;
      this._said = '옮기기를 취소했습니다.';
    } else if (key === ' ' || key === 'Enter') {
      const place = this._held;
      this._held = undefined;
      this.commit(place);
    } else if (key === 'ArrowUp' || key === 'ArrowDown') {
      this._held = {id, to, index: Math.max(0, Math.min(size(lanes[at]), index + (key === 'ArrowUp' ? -1 : 1)))};
      this.sayPlace(lanes[at]);
    } else if (key === 'ArrowLeft' || key === 'ArrowRight') {
      const lane = lanes[at + (key === 'ArrowLeft' ? -1 : 1)];
      if (!lane) return;
      this._held = {id, to: lane.id, index: Math.min(index, size(lane))};
      this.sayPlace(lane);
    }
    this.focusCard(id);
  }

  sayPlace(lane) { this._said = `${lane.label} ${this._held.index + 1}번째`; }

  // ---- drawing

  isFolded(column) { return column.folded === true && !this._unfolded.has(column.id); }
  unfold(id) { this._unfolded = new Set([...this._unfolded, id]); }

  render() {
    const columns = this.view;
    const first = columns.find(c => c.cards.length && !this.isFolded(c))?.cards[0]?.id;
    const active = find(columns, this._active) ? this._active : first;
    return html`<div class="m-board" aria-busy=${this.busy ? 'true' : 'false'}>${columns.map(c => (this.isFolded(c)
      ? html`<button type="button" class="m-lane-folded" data-column=${c.id} ?data-target=${this._drop?.to === c.id} @click=${() => this.unfold(c.id)}><span>${c.label}</span><span class="m-count">${c.count}</span><span class="m-hidden">펼치기</span></button>`
      : this.renderLane(c, active)))}</div>
      <p class="m-hidden" id=${`${this.domId}-hint`}>Enter로 열고, Space로 집어서 옮깁니다.</p>
      <p class="m-hidden" role="status" aria-live="assertive">${this._said}</p>`;
  }

  renderLane(c, active) {
    const line = this._drop?.to === c.id ? this._drop.index : -1;
    const moving = this._drop && document.documentElement.classList.contains('m-dragging') ? this._active : undefined;
    let place = 0;
    return html`<section class="m-lane" data-column=${c.id} ?data-target=${line >= 0} aria-label=${`${c.label}, ${c.count}건`}>
      <header><h3>${c.label}</h3><span class="m-count">${c.count}</span>${c.total ? html`<p>${c.total}</p>` : nothing}</header>
      <ul>${repeat(c.cards, x => x.id, x => {
        const marked = x.id !== moving && place++ === line;
        return html`<li class="m-card-slot" ?data-before=${marked}>${this.renderCard(x, c, x.id === active, x.id === moving)}</li>`;
      })}${line >= 0 && place <= line ? html`<li class="m-drop-end" aria-hidden="true"></li>` : nothing}
      ${c.cards.length ? nothing : html`<li class="m-lane-empty">${this.p.emptyText || '없음'}</li>`}</ul>
      ${c.count > c.cards.length && c.location ? html`<p class="m-lane-more">${link(c.location, `${c.count}건 모두 보기`)}</p>` : nothing}
    </section>`;
  }

  renderCard(card, column, active, moving) {
    const movable = this.canMove(card);
    return html`<div class="m-card" role="button" tabindex=${active ? 0 : -1} data-id=${card.id} ?data-held=${this._held?.id === card.id} ?data-moving=${moving}
        ?data-movable=${movable} aria-describedby=${movable ? `${this.domId}-hint` : nothing}
        @pointerdown=${e => this.onPress(e, card)} @keydown=${e => this.onKey(e, card)} @focus=${() => { this._active = card.id; }}
        @click=${() => this.fire('onOpen', {id: card.id})}>
      <p class="m-card-title">${card.title}</p>
      ${card.sub ? html`<p class="m-card-sub">${card.sub}</p>` : nothing}
      ${card.amount ? html`<p class="m-card-amount">${card.amount}</p>` : nothing}
      ${card.badges?.length || card.note ? html`<p class="m-card-meta">${(card.badges ?? []).map(badge)}<span>${card.note}</span></p>` : nothing}</div>
      ${movable ? html`<button type="button" class="m-icon-button m-card-move" tabindex=${active ? 0 : -1} aria-haspopup="true"
        aria-expanded=${this._menu === card.id ? 'true' : 'false'} aria-label=${`${card.title} 옮기기`}
        @click=${() => { this._active = card.id; this._menu = this._menu === card.id ? undefined : card.id; }}>${icon('move')}</button>` : nothing}
      ${this._menu === card.id ? this.renderMoveMenu(card, column) : nothing}`;
  }

  renderMoveMenu(card, from) {
    const close = () => { this._menu = undefined; this.focusCard(card.id); };
    return html`<div class="m-popup m-move-menu" popover="manual" role="group" aria-label="옮길 곳"
        @keydown=${e => { if (e.key === 'Escape') { e.stopPropagation(); close(); } }}>
      ${this.columns.filter(c => c !== from && c.id !== from.id && !c.locked).map(c => html`<button type="button" class="m-button m-button-quiet" data-to=${c.id}
        @click=${() => { close(); this.commit({id: card.id, to: c.id, index: 0}); }}>${c.label}</button>`)}</div>`;
  }
}
