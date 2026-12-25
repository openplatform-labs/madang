import {html, nothing} from 'lit';
import {live} from 'lit/directives/live.js';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';

const VIEW = {table: '표', board: '보드', chart: '차트'};
const DELAY = 350;

export class FilterBar extends MElement {
  static tagName = 'm-filter-bar';
  static properties = {_typed: {state: true}};

  constructor() {
    super();
    this.width = new ResizeObserver(() => this.stack());
  }

  connectedCallback() {
    super.connectedCallback();
    this.width.observe(this);
    void document.fonts.ready.then(() => this.stack());
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    clearTimeout(this.timer);
    this.width.disconnect();
  }

  updated(changed) {
    super.updated(changed);
    this.stack();
  }

  /** Whether all conditions fit beside the search. */
  stack() {
    const bar = this.querySelector('.m-filter');
    if (!bar) return;
    bar.toggleAttribute('data-stacked', false);
    const row = bar.querySelector('.m-facet-row');
    bar.toggleAttribute('data-stacked', row.scrollWidth > row.clientWidth);
    this.fade();
  }

  /** On a telephone the conditions are one line to swipe. It fades out where there is more. */
  fade() {
    const row = this.querySelector('.m-facet-row');
    const after = row.scrollWidth - row.clientWidth - row.scrollLeft;
    row.toggleAttribute('data-before', row.scrollLeft > 1);
    row.toggleAttribute('data-after', after > 1);
  }

  query(name, value) {
    clearTimeout(this.timer);
    this.write(name, value);
    this.write('offset', 0);
    this.fire('onQuery');
  }

  type(text) {
    this._typed = text;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.commit(), DELAY);
  }

  commit() {
    const text = this._typed?.trim();
    if (text !== undefined && text !== (this.p.query ?? '')) this.query('query', text);
  }

  toggle(id) {
    const {facets = [], selected = []} = this.p;
    const on = new Set(selected);
    if (!on.delete(id)) on.add(id);
    this.query('selected', facets.map(f => f.id).filter(x => on.has(x)));
  }

  render() {
    const {p} = this;
    const selected = new Set(p.selected ?? []);
    const groups = Map.groupBy(p.facets ?? [], f => f.group ?? '');
    const views = p.views ?? [];
    return html`<div class="m-filter" role="group" aria-label="목록 조건">
      <label class="m-search">${icon('search')}<span class="m-hidden">${p.placeholder || '찾기'}</span>
        <input type="search" placeholder=${p.placeholder || '찾기'} .value=${live(this._typed ?? p.query ?? '')}
          @input=${e => this.type(e.target.value)}
          @keydown=${e => { if (e.key === 'Enter' && !e.isComposing) this.commit(); }}
          @blur=${() => { this.commit(); this._typed = undefined; }}></label>
      <div class="m-facet-row" @scroll=${this.fade}>
        ${[...groups.values()].map(list => html`<div class="m-facets">${list.map(f => this.renderFacet(f, selected.has(f.id)))}</div>`)}
      </div>
      <button type="button" class="m-link" data-clear ?data-idle=${!selected.size && !p.query} @click=${this.clear}>조건 지우기</button>
      ${p.groupOptions?.length || views.length > 1 ? html`<div class="m-filter-end">
        ${p.groupOptions?.length ? html`<label class="m-inline-select"><span>묶기</span><select data-group
          @change=${e => this.query('groupBy', e.target.value)}>
          <option value="" .selected=${!p.groupBy}>안 함</option>
          ${p.groupOptions.map(o => html`<option value=${o.value} .selected=${o.value === p.groupBy}>${o.label}</option>`)}</select></label>` : nothing}
        ${views.length > 1 ? html`<div class="m-views" role="group" aria-label="보기">${views.map(v => html`<button type="button" data-view=${v}
          aria-pressed=${v === p.view ? 'true' : 'false'} @click=${() => { if (v !== p.view) this.fire('onView', {view: v}); }}>${VIEW[v]}</button>`)}</div>` : nothing}</div>` : nothing}</div>`;
  }

  renderFacet(f, on) {
    return html`<button type="button" class="m-facet" data-facet=${f.id} aria-pressed=${on ? 'true' : 'false'}
      @click=${() => this.toggle(f.id)}>${f.label}${f.count === undefined ? nothing : html`<span class="m-facet-count">${f.count}</span>`}</button>`;
  }

  clear() {
    this._typed = undefined;
    this.write('query', '');
    this.query('selected', []);
    this.querySelector('input').focus();
  }
}
