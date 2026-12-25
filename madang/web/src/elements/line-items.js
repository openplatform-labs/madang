import {html, nothing} from 'lit';
import {live} from 'lit/directives/live.js';
import {repeat} from 'lit/directives/repeat.js';
import {groupDigits, readDecimal} from '../kit/decimal.js';
import {drag} from '../kit/drag.js';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {josa} from '../kit/josa.js';
import {badge, errorText, link, requiredMark} from '../kit/parts.js';
import {EMPTY_REF} from '../kit/record-input.js';
import {codeIn, isStrayCode, watchScans} from '../kit/scan.js';

const isNumeric = c => c.kind === 'number' || c.kind === 'money';
const isItem = line => (line.kind ?? 'item') === 'item'; // and no section or note, which is only a text
const shownNumber = (value, c) => groupDigits(String(value ?? ''), c.kind === 'money' ? c.digits : 0);
const BLANK = {record: EMPTY_REF, records: [], check: false};
const isLocked = (line, c) => c.readonly === true || line.readonly?.includes(c.field) === true;
const DAY = /^\d{4}-\d\d-\d\d/;
const KIND_NAME = {item: '줄', section: '구역', note: '메모'};
/** The widths of columns in relation to each other. Together they fill the table, or the browser would give the rest to the tools. */
const SHARE = {narrow: 10, wide: 32};
const USUAL = {number: 11, money: 13, check: 9, records: 21};
const shareOf = c => SHARE[c.width] ?? USUAL[c.kind] ?? 16;
/** A table with many columns scrolls sideways before a column has no room for its value. */
const PER_SHARE = 6.4;
let serial = 0;

export class LineItems extends MElement {
  static tagName = 'm-line-items';
  static properties = {
    /** The cell being typed in: {row, field, text}. Its text wins over whatever arrives from the server. */ _typing: {state: true},
    _drop: {state: true}, _dragged: {state: true}, _said: {state: true}, _missed: {state: true},
  };

  get lines() { return this.p.lines ?? []; }
  get editable() { return this.p.readonly !== true; }
  allows(what) { return this.editable && this.p[what] !== false; }

  constructor() {
    super();
    this.searches = new Map();
  }

  /** One stable function per cell, so that a redraw does not restart a search. */
  searchFor(column, row) {
    const key = `${row} ${column.field}`;
    if (!this.searches.has(key)) {
      this.searches.set(key, (args, signal) => this.ask('recordSearch', {source: column.source ?? '', row, ...args}, signal));
    }
    return this.searches.get(key);
  }

  connectedCallback() {
    super.connectedCallback();
    this.unwatch = watchScans(code => {
      const isOurs = this.codes.length > 0;
      if (isOurs) this.goTo(code);
      return isOurs;
    });
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.unwatch();
  }

  // ---- changes

  change(lines, row, op, field = '') {
    this.edit('lines', lines);
    this.fire('onChange', {row, field, op});
  }

  setCell(row, field, value) {
    return this.lines.map(l => (l.id === row ? {...l, cells: {...l.cells, [field]: value}} : l));
  }

  put(row, field, value) { this.change(this.setCell(row, field, value), row, 'set', field); }

  add(kind, after) {
    const row = {id: this.newId(), kind, cells: kind === 'item' ? structuredClone(this.p.newLine ?? {}) : {[this.p.titleField]: ''}};
    const lines = [...this.lines];
    const at = after === undefined ? lines.length : lines.findIndex(l => l.id === after) + 1;
    lines.splice(at, 0, row);
    this.change(lines, row.id, 'add');
    this._said = `${KIND_NAME[kind]} 추가: ${at + 1}번째`;
    this.focusCell(row.id);
  }

  /** Two of one line, such as what came in two lots. What nobody can edit is the same in both. */
  split(line) {
    const cells = Object.fromEntries((this.p.columns ?? []).map(c => [c.field, isLocked(line, c) ? line.cells[c.field] : BLANK[c.kind] ?? '']));
    const {readonly, codes} = line;
    const row = {id: this.newId(), of: line.of || line.id, cells, ...(readonly && {readonly}), ...(codes && {codes})};
    const at = this.lines.findIndex(l => l.id === line.id) + 1;
    this.change(this.lines.toSpliced(at, 0, row), row.id, 'split');
    this._said = `${at}번째 줄을 나누었습니다.`;
    this.focusCell(row.id);
  }

  newId() { return `new_${Date.now().toString(36)}_${++serial}`; }

  remove(row) {
    const at = this.lines.findIndex(l => l.id === row);
    const next = this.lines[at + 1] ?? this.lines[at - 1];
    this.change(this.lines.filter(l => l.id !== row), row, 'remove');
    this._said = `${at + 1}번째 줄을 지웠습니다.`;
    void this.updateComplete.then(() => (next
      ? this.querySelector(`[data-row="${CSS.escape(next.id)}"] [data-remove]`) ?? this.querySelector('[data-add]')
      : this.querySelector('[data-add]'))?.focus());
  }

  /** `to` counts the lines without the moved one. */
  move(row, to) {
    const from = this.lines.findIndex(l => l.id === row);
    const rest = this.lines.filter(l => l.id !== row);
    const at = Math.max(0, Math.min(rest.length, to));
    if (at === from) return false;
    rest.splice(at, 0, this.lines[from]);
    this.change(rest, row, 'move');
    this._said = `${at + 1}번째로 옮겼습니다.`;
    return true;
  }

  // ---- typing

  onFocus(event, line, c) {
    this.before = line.cells[c.field] ?? '';
    this._typing = {row: line.id, field: c.field, text: undefined};
    if (isNumeric(c)) void this.updateComplete.then(() => event.target.select());
  }

  onInput(event, line, c) {
    this._missed = undefined;
    const text = event.target.value;
    this._typing = {row: line.id, field: c.field, text};
    const value = isNumeric(c) ? readDecimal(text, c.digits).value : text;
    this.edit('lines', this.setCell(line.id, c.field, value));
  }

  finish(row, field) {
    const value = this.lines.find(l => l.id === row)?.cells[field] ?? '';
    if (value === this.before) return;
    this.before = value;
    this.fire('onChange', {row, field, op: 'set'});
  }

  onBlur(line, c) {
    this.finish(line.id, c.field);
    if (this._typing?.row === line.id && this._typing.field === c.field) this._typing = undefined;
  }

  // ---- barcodes

  get codes() { return this.editable ? this.lines.flatMap(l => l.codes ?? []) : []; }

  /** Enter behind a code that a scanner has typed into a cell. It is no value of the cell, which gets back what it had. */
  takeCode(text, line, c) {
    if (!this.codes.length || c.kind === 'record' || c.kind === 'records') return false;
    const found = codeIn(text, this.codes, isNumeric(c));
    if (!found && !(isNumeric(c) && isStrayCode(text))) return false;
    const value = found?.before ? readDecimal(found.before, c.digits).value : this.before;
    this._typing = {row: line.id, field: c.field, text: undefined};
    if (value !== this.before) this.put(line.id, c.field, value);
    else this.edit('lines', this.setCell(line.id, c.field, value));
    this.before = value;
    this.goTo(found?.code ?? text.trim());
    return true;
  }

  /** To the line of a code: where a text is still missing, or else to its number. */
  goTo(code) {
    const lines = this.lines.filter(l => l.codes?.some(it => it.toLowerCase() === code.toLowerCase()));
    this._missed = lines.length ? undefined : code;
    if (!lines.length) {
      void this.updateComplete.then(() => document.activeElement?.select?.());
      return;
    }
    const open = l => (this.p.columns ?? []).filter(c => !isLocked(l, c));
    const missing = l => open(l).find(c => !isNumeric(c) && !this.readText(l.cells[c.field], c));
    const line = lines.find(missing) ?? lines[0];
    const cell = missing(line) ?? open(line).findLast(isNumeric) ?? open(line)[0];
    if (!cell) return;
    if (line.single && isNumeric(cell) && !Number(line.cells[cell.field])) this.put(line.id, cell.field, '1');
    this.focusCell(line.id, cell.field);
  }

  // ---- keyboard

  focusCell(row, field) {
    void this.updateComplete.then(async () => {
      const cells = [...this.querySelectorAll(`[data-row="${CSS.escape(row)}"] [data-cell]`)];
      const cell = cells.find(c => c.dataset.cell === field) ?? cells[0];
      await cell?.updateComplete;
      cell?.focus();
    });
  }

  onKey(event, line, c) {
    if (event.isComposing || event.defaultPrevented) return;
    const {key} = event;
    const at = this.lines.findIndex(l => l.id === line.id);
    if (event.altKey && (key === 'ArrowUp' || key === 'ArrowDown')) {
      if (this.allows('canReorder') && this.move(line.id, at + (key === 'ArrowUp' ? -1 : 1))) this.focusCell(line.id, c.field);
    } else if (key === 'Enter' && !event.shiftKey && !event.metaKey && !event.ctrlKey) {
      if (this.takeCode(event.target.value ?? '', line, c)) {
        event.preventDefault();
        return;
      }
      this.finish(line.id, c.field);
      const columns = this.p.columns ?? [];
      const missing = isItem(line) && columns.slice(columns.indexOf(c) + 1).find(o => isNumeric(o) && !isLocked(line, o) && !this.readText(line.cells[o.field], o));
      const next = this.lines.slice(at + 1).find(l => !isLocked(l, c)) ?? this.lines[at + 1];
      if (missing) this.focusCell(line.id, missing.field);
      else if (next) this.focusCell(next.id, c.field);
      else if (this.allows('canAdd')) this.add('item');
      else return; // a dialog goes on to its button
    } else if (isNumeric(c) && (key === 'ArrowUp' || key === 'ArrowDown')) {
      const next = this.lines[at + (key === 'ArrowUp' ? -1 : 1)];
      if (next) this.focusCell(next.id, c.field);
    } else return;
    event.preventDefault();
  }

  onHandleKey(event, line) {
    const step = {ArrowUp: -1, ArrowDown: 1}[event.key];
    if (!step) return;
    event.preventDefault();
    this.move(line.id, this.lines.findIndex(l => l.id === line.id) + step);
    void this.updateComplete.then(() => this.querySelector(`[data-row="${CSS.escape(line.id)}"] .m-handle`)?.focus());
  }

  onHandlePress(event, line) {
    const row = event.currentTarget.closest('[data-row]');
    drag(event, {
      element: row, scroller: this.querySelector('.m-table-wrap'), touch: true,
      over: (_x, y) => {
        const rows = [...this.querySelectorAll('[data-row]')].filter(r => r.dataset.row !== line.id);
        const next = rows.findIndex(r => {
          const box = r.getBoundingClientRect();
          return y < box.top + box.height / 2;
        });
        this._dragged = line.id;
        this._drop = next < 0 ? rows.length : next;
      },
      drop: () => {
        const to = this._drop;
        this._drop = this._dragged = undefined;
        this.move(line.id, to);
      },
      cancel: () => { this._drop = this._dragged = undefined; },
    });
  }

  // ---- drawing

  render() {
    const {p, lines} = this;
    const columns = p.columns ?? [];
    const tools = this.editable;
    const moves = this.allows('canReorder');
    const problem = p.error || p.validationErrors?.[0];
    const helps = tools ? columns.filter(c => c.help) : [];
    const all = columns.reduce((sum, c) => sum + shareOf(c), 0);
    let place = 0;
    return html`<div class="m-table-wrap"><table class="m-table m-lines" ?data-editable=${tools} ?data-moves=${moves} .style=${tools ? `--least: ${all * PER_SHARE}px` : ''}>
      <thead role="rowgroup"><tr role="row">${moves ? html`<th class="m-tool" role="columnheader"><span class="m-hidden">순서</span></th>` : nothing}
        ${columns.map(c => html`<th role="columnheader" class=${isNumeric(c) ? 'm-num' : ''} ?data-screen-only=${c.screenOnly} .style=${tools ? `width: ${(shareOf(c) / all) * 100}%` : ''}><span class="m-line-head">${c.label}${tools ? requiredMark(c.required) : nothing}</span></th>`)}
        ${tools ? html`<th class="m-tool" role="columnheader"><span class="m-hidden">지우기</span></th>` : nothing}</tr></thead>
      <tbody role="rowgroup">${repeat(lines, l => l.id, (l, i) => {
        const marked = this._drop !== undefined && l.id !== this._dragged && place++ === this._drop;
        return this.renderLine(l, i, columns, tools, marked);
      })}</tbody></table>
      ${lines.length ? nothing : html`<p class="m-empty">${p.emptyText || '줄이 없습니다.'}</p>`}</div>
      ${errorText(`${this.domId}-lines-error`, problem)}
      <div role="alert">${this._missed ? html`<p class="m-error">${josa(`“${this._missed}”은(는) 이 표에 없는 코드입니다.`)}</p>` : nothing}</div>
      ${helps.map(c => html`<p class="m-help" id=${this.helpId(c)}><b>${c.label}</b> ${c.help}</p>`)}
      ${this.allows('canAdd') ? html`<div class="m-line-adds">
        <button type="button" class="m-button m-button-quiet" data-add="item" @click=${() => this.add('item')}>${icon('plus')}<span>줄 추가</span></button>
        ${p.sections ? html`<button type="button" class="m-button m-button-quiet" data-add="section" @click=${() => this.add('section')}>${icon('section')}<span>구역</span></button>
          <button type="button" class="m-button m-button-quiet" data-add="note" @click=${() => this.add('note')}>${icon('note')}<span>메모</span></button>` : nothing}</div>` : nothing}
      <p class="m-hidden" role="status">${this._said}</p>`;
  }

  renderLine(line, index, columns, tools, marked) {
    const kind = line.kind ?? 'item';
    const number = index + 1;
    const content = kind === 'item'
      ? columns.map(c => html`<td role="cell" class="${isNumeric(c) ? 'm-num' : ''} m-kind-${c.kind ?? 'text'}" data-label=${c.label} ?data-screen-only=${c.screenOnly} ?data-day=${DAY.test(line.cells[c.field])} ?data-empty=${!this.readText(line.cells[c.field], c)}
        ?data-locked=${tools && isLocked(line, c)}>${this.renderCell(line, c, number)}</td>`)
      : this.renderText(line, kind, columns, number);
    return html`<tr role="row" data-row=${line.id} data-line=${kind} ?data-single=${line.single} ?data-before=${marked} ?data-moving=${this._dragged === line.id}>
      ${this.allows('canReorder') ? html`<td class="m-tool" role="cell"><button type="button" class="m-icon-button m-handle"
        aria-label=${`${number}번째 줄 순서 바꾸기. 위아래 화살표로 옮깁니다.`} @keydown=${e => this.onHandleKey(e, line)} @pointerdown=${e => this.onHandlePress(e, line)}>${icon('drag')}</button></td>` : nothing}
      ${content}
      ${tools ? html`<td class="m-tool" role="cell">${this.renderTool(line, number)}</td>` : nothing}</tr>
      ${kind === 'item' ? this.renderProblems(line, columns, tools) : nothing}`;
  }

  renderTool(line, number) {
    if (line.of || (this.allows('canRemove') && !line.fixed)) {
      return html`<button type="button" class="m-icon-button" data-remove aria-label=${`${number}번째 줄 지우기`} @click=${() => this.remove(line.id)}>${icon('close')}</button>`;
    }
    return this.p.canSplit && !line.fixed ? html`<button type="button" class="m-icon-button" data-split title="줄 나누기"
      aria-label=${`${number}번째 줄 나누기`} @click=${() => this.split(line)}>${icon('plus')}</button>` : nothing;
  }

  problem(line, c) {
    if (line.errors?.[c.field]) return line.errors[c.field];
    const value = line.cells[c.field];
    const typing = this._typing?.row === line.id && this._typing.field === c.field;
    return this.editable && isNumeric(c) && value && !typing ? readDecimal(String(value), c.digits).error : undefined;
  }
  helpId(c) { return `${this.domId}-help-${c.field}`; }
  problemId(line, c) { return `${this.domId}-${line.id}-${c.field}`; }

  /** Messages get a row of their own: a number column is too narrow to read them in. */
  renderProblems(line, columns, tools) {
    const wrong = columns.filter(c => this.problem(line, c));
    return wrong.length ? html`<tr role="row" class="m-line-problems">${this.allows('canReorder') ? html`<td class="m-tool" role="cell"></td>` : nothing}
      <td role="cell" colspan=${columns.length + (tools ? 1 : 0)}>${wrong.map(c => html`<p class="m-error" id=${this.problemId(line, c)}><b>${c.label}</b> ${josa(this.problem(line, c))}</p>`)}</td></tr>` : nothing;
  }

  /** Section and note rows are one wide text; a section may carry a sum under the last column. */
  renderText(line, kind, columns, number) {
    const last = columns.at(-1);
    const sum = kind === 'section' && isNumeric(last) ? line.cells[last.field] : undefined;
    return html`<td role="cell" colspan=${columns.length - (sum ? 1 : 0)} class="m-line-text">
      ${this.renderCell(line, {field: this.p.titleField, label: KIND_NAME[kind], kind: 'text'}, number)}</td>
      ${sum ? html`<td role="cell" class="m-num" data-label=${last.label}>${shownNumber(sum, last)}</td>` : nothing}`;
  }

  renderCell(line, c, number) {
    const value = line.cells[c.field];
    const kind = c.kind ?? 'text';
    if (!this.editable || isLocked(line, c)) {
      const option = kind === 'select' && c.options?.find(o => o.value === value);
      if (option?.tone) return badge({text: option.label, tone: option.tone});
      return html`<span class="m-cell-text">${link(c.opens && value?.id && `${c.opens}/${value.id}`, this.readText(value, c))}</span>`;
    }
    const typing = this._typing?.row === line.id && this._typing.field === c.field ? this._typing : undefined;
    const error = this.problem(line, c);
    const about = [error && this.problemId(line, c), c.help && this.helpId(c)].filter(Boolean).join(' ') || nothing;
    const label = `${number}번째 줄 ${c.label}`;
    const invalid = error ? 'true' : nothing;
    let control;
    if (kind === 'check') {
      control = html`<input type="checkbox" data-cell=${c.field} aria-label=${label} .checked=${live(value === true)} aria-invalid=${invalid}
        @change=${e => this.put(line.id, c.field, e.target.checked)}>`;
    } else if (kind === 'select') {
      control = html`<select data-cell=${c.field} aria-label=${label} aria-invalid=${invalid} @change=${e => this.put(line.id, c.field, e.target.value)}>
        ${(c.options ?? []).some(o => o.value === value) ? nothing : html`<option value="" selected></option>`}
        ${(c.options ?? []).map(o => html`<option value=${o.value} .selected=${o.value === value}>${o.label}</option>`)}</select>`;
    } else if (kind === 'record' || kind === 'records') {
      control = html`<m-record-input data-cell=${c.field} .value=${value ?? (kind === 'records' ? [] : EMPTY_REF)} ?multiple=${kind === 'records'} label=${label}
        ?required=${c.required === true} ?invalid=${Boolean(error)} describedBy=${about} placeholder=${c.placeholder || nothing} .search=${this.searchFor(c, line.id)}
        @keydown=${e => this.onKey(e, line, c)} @pick=${e => this.put(line.id, c.field, e.detail)}></m-record-input>`;
    } else if (isNumeric(c)) {
      control = html`<input type="text" inputmode="decimal" autocomplete="off" class="m-num" data-cell=${c.field} aria-label=${label} aria-invalid=${invalid}
        aria-describedby=${about} placeholder=${c.placeholder || nothing} .value=${live(typing ? typing.text ?? String(value ?? '') : shownNumber(value, c))}
        @focus=${e => this.onFocus(e, line, c)} @input=${e => this.onInput(e, line, c)} @keydown=${e => this.onKey(e, line, c)} @blur=${() => this.onBlur(line, c)}>`;
    } else {
      control = html`<textarea rows="1" data-cell=${c.field} aria-label=${label} aria-invalid=${invalid} aria-describedby=${about}
        placeholder=${line.kind === 'section' ? '구역 이름' : line.kind === 'note' ? '메모' : c.placeholder || nothing} .value=${live(typing?.text ?? String(value ?? ''))}
        @focus=${e => this.onFocus(e, line, c)} @input=${e => this.onInput(e, line, c)} @keydown=${e => this.onKey(e, line, c)} @blur=${() => this.onBlur(line, c)}></textarea>`;
    }
    return control;
  }

  readText(value, c) {
    if (c.kind === 'record') return value?.label ?? '';
    if (c.kind === 'records') return (value ?? []).map(r => r.label).join(', ');
    if (c.kind === 'check') return value ? icon('check') : '';
    if (c.kind === 'select') return c.options?.find(o => o.value === value)?.label ?? '';
    return isNumeric(c) ? shownNumber(value, c) : value ?? '';
  }
}
