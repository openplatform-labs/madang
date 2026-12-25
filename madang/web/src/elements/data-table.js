import {html, nothing} from 'lit';
import {repeat} from 'lit/directives/repeat.js';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {padding} from '../kit/decimal.js';
import {letterOf} from '../kit/keys.js';
import {badge, toneOf} from '../kit/parts.js';

const isNumeric = c => c.type === 'number' || c.type === 'money';
/** The browser would break a number such as S2612-00012 at its hyphen. */
const isWord = value => typeof value === 'string' && value.length <= 20 && !/\s/.test(value);
const isMinus = (value, c) => isNumeric(c) && typeof value === 'string' && value.startsWith('-');
/** Sums in several currencies stand below each other. */
const parts = sum => (typeof sum === 'string' ? sum.split(' · ') : []);

export class DataTable extends MElement {
  static tagName = 'm-data-table';
  static properties = {_active: {state: true}, _failed: {state: true}};

  accessibilityTarget() { return this.querySelector('table'); }

  waiting() { this._failed = false; }
  answered(state, action) { this._failed = state === 'failed' && action.name === 'list.query'; }

  get rows() {
    const {groups, rows, openGroups = []} = this.p;
    if (!Array.isArray(groups)) return rows ?? [];
    return groups.filter(g => openGroups.includes(g.key)).flatMap(g => g.rows ?? []);
  }

  /** Writes view state first; the action's context reads it back through the same paths. */
  query(changes) {
    for (const [name, value] of Object.entries(changes)) this.write(name, value);
    this.fire('onQuery');
  }

  sortBy(field) {
    const [current, direction] = (this.p.sort ?? '').split(' ');
    this.query({sort: `${field} ${current === field && direction !== 'desc' ? 'desc' : 'asc'}`, offset: 0});
  }

  turn(step) {
    const {offset = 0, limit = 0, total = 0} = this.p;
    const next = offset + step * limit;
    if (!limit || next < 0 || (next >= total && step > 0)) return;
    this._active = undefined;
    this.query({offset: next});
  }

  toggleGroup(key) {
    const open = this.p.openGroups ?? [];
    this.query({openGroups: open.includes(key) ? open.filter(k => k !== key) : [...open, key]});
  }

  // ---- selection

  select(ids, on) {
    const next = new Set(this.p.selection ?? []);
    for (const id of ids) on ? next.add(id) : next.delete(id);
    this.write('selection', [...next]);
  }

  toggleRow(id, range) {
    const ids = this.rows.map(r => r.id);
    const on = !(this.p.selection ?? []).includes(id);
    const from = range ? ids.indexOf(this.lastToggled) : -1;
    const to = ids.indexOf(id);
    this.select(from < 0 ? [id] : ids.slice(Math.min(from, to), Math.max(from, to) + 1), on);
    this.lastToggled = id;
  }

  // ---- keyboard and mouse

  focusRow(id) {
    this._active = id;
    void this.updateComplete.then(() => this.querySelector(`tr[data-id="${CSS.escape(id)}"]`)?.focus());
  }

  onRowKey(event, id) {
    if (event.target !== event.currentTarget) return;
    const ids = this.rows.map(r => r.id);
    const i = ids.indexOf(id);
    const to = {ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: ids.length - 1}[event.key];
    if (to !== undefined) {
      if (ids[to] === undefined) return;
      if (event.shiftKey && this.p.selectable) this.select([id, ids[to]], true);
      this.focusRow(ids[to]);
    } else if (event.key === 'Enter') this.open(id);
    else if (event.key === ' ' && this.p.selectable) this.toggleRow(id, event.shiftKey);
    else if (letterOf(event) === 'a' && (event.metaKey || event.ctrlKey) && this.p.selectable) this.select(ids, true);
    else if (event.key === 'PageDown') this.turn(1);
    else if (event.key === 'PageUp') this.turn(-1);
    else return;
    event.preventDefault();
  }

  onRowClick(event, id) {
    if (event.target.closest('input, button, a, .m-check')) return;
    if (String(getSelection()).trim()) return; // the user is copying text
    this._active = id;
    this.open(id, event.target.closest('td')?.dataset.field);
  }

  /** `field` is the cell that was pressed. In a report each figure may have records of its own behind it. */
  open(id, field = '') { this.fire('onOpen', {id, field}); }

  // ---- drawing

  render() {
    const {p} = this;
    const columns = p.columns ?? [];
    const grouped = Array.isArray(p.groups);
    const rows = this.rows;
    const ids = rows.map(r => r.id);
    const chosen = new Set(p.selection ?? []);
    const chosenHere = ids.filter(id => chosen.has(id)).length;
    const active = ids.includes(this._active) ? this._active : ids[0];
    const empty = grouped ? !p.groups.length : !rows.length;
    const numeric = columns.filter(isNumeric);
    this.pads = Object.fromEntries(numeric.map(c => [c.field, padding([...rows.map(r => r.cells[c.field]), ...parts(p.totals?.[c.field])])]));
    const isStatement = !p.selectable && numeric.length > 1 && numeric.length === columns.length - 1;
    const row = r => this.renderRow(r, columns, chosen.has(r.id), r.id === active);
    return html`
      ${this._failed ? html`<div class="m-inline-error" role="alert">${icon('warn')}<p>목록을 불러오지 못했습니다. 이전 결과를 보고 있습니다.</p>
        <button type="button" class="m-button" @click=${() => this.fire('onQuery')}>다시 불러오기</button></div>` : nothing}
      <div class="m-table-wrap" aria-busy=${this.busy ? 'true' : 'false'}>
      <table class="m-table" role="grid" data-shape=${isStatement ? 'statement' : 'records'} aria-rowcount=${p.total ?? rows.length} aria-multiselectable=${p.selectable ? 'true' : nothing}>
        <thead role="rowgroup"><tr role="row">
          ${p.selectable ? html`<th role="columnheader" class="m-check"><input type="checkbox" aria-label="이 쪽의 행 모두 고르기" ?disabled=${!ids.length}
            .checked=${ids.length > 0 && chosenHere === ids.length} .indeterminate=${chosenHere > 0 && chosenHere < ids.length}
            @change=${e => this.select(ids, e.target.checked)}></th>` : nothing}
          ${columns.map(c => this.renderHeading(c))}</tr></thead>
        ${empty ? nothing : grouped
          ? p.groups.map(g => html`<tbody role="rowgroup">${this.renderGroup(g, columns)}${this.isOpen(g) ? repeat(g.rows ?? [], r => r.id, row) : nothing}</tbody>`)
          : html`<tbody role="rowgroup">${repeat(rows, r => r.id, row)}</tbody>`}
        ${Object.keys(p.totals ?? {}).length && !empty ? html`<tfoot role="rowgroup">${this.renderSums('합계', p.totals, columns, 'm-totals-row')}</tfoot>` : nothing}
      </table>
      ${empty ? html`<div class="m-empty"><p>${p.emptyText || '보여 줄 것이 없습니다.'}</p>${p.emptyAction ? this.renderNode(p.emptyAction) : nothing}</div>` : nothing}
      </div>
      ${this.renderPager()}
      ${chosen.size ? html`<div class="m-bulk" role="region" aria-label="고른 행"><p role="status"><strong>${chosen.size}</strong>개 고름</p>
        <button type="button" class="m-link" data-unselect @click=${() => this.write('selection', [])}>고르기 취소</button>
        <div class="m-bulk-actions">${(p.bulkActions ?? []).map(a => this.renderNode(a))}</div></div>` : nothing}`;
  }

  isOpen(group) { return (this.p.openGroups ?? []).includes(group.key); }

  renderHeading(c) {
    const [field, direction] = (this.p.sort ?? '').split(' ');
    const sorted = c.sortable && field === c.field ? (direction === 'desc' ? 'descending' : 'ascending') : undefined;
    return html`<th role="columnheader" class=${this.cellClass(c)} aria-sort=${sorted ?? (c.sortable ? 'none' : nothing)}>${c.sortable
      ? html`<button type="button" data-sort=${c.field} @click=${() => this.sortBy(c.field)}><span>${c.label}</span>${icon(sorted === 'descending' ? 'down' : 'up')}</button>`
      : c.label}</th>`;
  }

  cellClass(c) {
    return `${isNumeric(c) ? 'm-num' : ''} ${c.hideNarrow ? 'm-hide-narrow' : ''} ${c.unitOf ? 'm-unit-cell' : ''} m-type-${c.type ?? 'text'}`;
  }

  renderRow(r, columns, chosen, active) {
    const {selectable} = this.p;
    return html`<tr role="row" data-id=${r.id} data-tone=${r.tone ? toneOf(r.tone) : nothing} tabindex=${active ? 0 : -1}
        aria-selected=${selectable ? String(chosen) : nothing} ?data-opens=${this.has('onOpen')}
        @keydown=${e => this.onRowKey(e, r.id)} @click=${e => this.onRowClick(e, r.id)} @focus=${() => { this._active = r.id; }}>
      ${selectable ? html`<td role="gridcell" class="m-check"><input type="checkbox" tabindex="-1" aria-label=${`${r.cells[columns[0]?.field] ?? ''} 고르기`}
        .checked=${chosen} @click=${e => { e.stopPropagation(); this.toggleRow(r.id, e.shiftKey); }}></td>` : nothing}
      ${columns.map(c => html`<td role="gridcell" class=${this.cellClass(c)} data-field=${c.field} data-label=${c.label} ?data-word=${isWord(r.cells[c.field])}
        ?data-minus=${isMinus(r.cells[c.field], c)} data-pad=${this.pad(r.cells[c.field], c)}>${this.renderCell(r.cells[c.field], c)}${this.renderUnit(r, c, columns)}</td>`)}</tr>`;
  }

  /** On a telephone the unit stands behind its number, elsewhere in a column of its own. */
  renderUnit(r, c, columns) {
    const unit = r.cells[c.field] && columns.find(u => u.unitOf === c.field);
    return unit ? html`<span class="m-unit">${r.cells[unit.field]}</span>` : nothing;
  }

  pad(value, c) { return (parts(value).length === 1 && this.pads[c.field]?.(value)) || nothing; }

  /** Sums of several currencies stand below each other, each with its point below the others. */
  renderSum(sum, c) {
    const each = parts(sum);
    return each.length > 1 ? each.map(one => html`<span class="m-sum" data-pad=${this.pad(one, c)}>${one}</span>`) : sum ?? '';
  }

  renderCell(value, c) {
    if (c.type === 'badge' && typeof value !== 'string') return Array.isArray(value) ? value.map(badge) : badge(value);
    if (c.type === 'check') return value ? html`${icon('check')}<span class="m-hidden">예</span>` : html`<span class="m-hidden">아니요</span>`;
    // The title says what a full table cuts off.
    return value && (c.type ?? 'text') === 'text' && !isWord(value) ? html`<span class="m-text" title=${value}>${value}</span>` : value ?? '';
  }

  renderGroup(g, columns) {
    const open = this.isOpen(g);
    return this.renderSums(html`<button type="button" data-group=${g.key} aria-expanded=${open ? 'true' : 'false'}
      @click=${() => this.toggleGroup(g.key)}>${icon(open ? 'down' : 'right')}<span>${g.label}</span><span class="m-group-count">${g.count}건</span></button>`,
    g.totals ?? {}, columns, 'm-group-row');
  }

  /** A label over the leading columns, then the sums under their own columns. What a small window hides of the leading ones
   *  has a cell of its own that goes with it. */
  renderSums(label, sums, columns, className) {
    const first = columns.findIndex((c, i) => i > 0 && sums[c.field] !== undefined);
    const lead = first < 0 ? columns.length : first;
    const hiding = columns.slice(1, lead).filter(c => c.hideNarrow);
    return html`<tr role="row" class=${className}>
      <th role="rowheader" scope="row" colspan=${lead - hiding.length + (this.p.selectable ? 1 : 0)}>${label}</th>
      ${hiding.map(() => html`<td role="gridcell" class="m-hide-narrow"></td>`)}
      ${columns.slice(lead).map(c => html`<td role="gridcell" class=${this.cellClass(c)} data-label=${c.label} ?data-minus=${isMinus(sums[c.field], c)}
        data-pad=${this.pad(sums[c.field], c)}>${this.renderSum(sums[c.field], c)}</td>`)}</tr>`;
  }

  renderPager() {
    const {offset = 0, limit = 0, total = 0, groups} = this.p;
    if (Array.isArray(groups) || !limit || total <= limit) return nothing;
    const text = value => value.toLocaleString('ko-KR');
    return html`<nav class="m-pager" aria-label="쪽"><span role="status">${text(offset + 1)}–${text(Math.min(offset + limit, total))} / ${text(total)}건</span>
      <button type="button" class="m-icon-button" data-page="prev" aria-label="이전 쪽" ?disabled=${offset <= 0} @click=${() => this.turn(-1)}>${icon('left')}</button>
      <button type="button" class="m-icon-button" data-page="next" aria-label="다음 쪽" ?disabled=${offset + limit >= total} @click=${() => this.turn(1)}>${icon('right')}</button></nav>`;
  }
}
