// The search box that picks one or several records. RecordPicker and the record cells of LineItems share it.
import {LitElement, html, nothing} from 'lit';
import {live} from 'lit/directives/live.js';
import {icon} from './icons.js';
import {anchor} from './popup.js';
import {Suggest} from './suggest.js';

const LIMIT = 12;
export const EMPTY_REF = {id: '', label: ''};
let serial = 0;

export class RecordInput extends LitElement {
  static tagName = 'm-record-input';
  static properties = {
    value: {attribute: false}, multiple: {type: Boolean}, label: {type: String}, placeholder: {type: String}, describedBy: {type: String},
    readonly: {type: Boolean}, required: {type: Boolean}, invalid: {type: Boolean},
    search: {attribute: false}, _typed: {state: true},
  };

  constructor() {
    super();
    this.listId = `m-hits-${++serial}`;
    this.suggest = new Suggest({
      search: async (query, signal) => {
        const found = await this.search({query, limit: LIMIT + 1}, signal);
        this.hasMore = found.length > LIMIT;
        return found.slice(0, LIMIT);
      },
      changed: () => this.requestUpdate(),
    });
  }

  createRenderRoot() { return this; }
  get input() { return this.querySelector('input'); }
  get refs() { return this.multiple ? this.value ?? [] : []; }
  focus(options) { this.input?.focus(options); }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.release?.();
    this.release = undefined;
    this.suggest.close();
  }

  updated() {
    const popup = this.querySelector('[popover]');
    if (popup && !this.release) this.release = anchor(popup, this.querySelector('.m-record'), {match: true});
    if (!popup && this.release) {
      this.release();
      this.release = undefined;
    }
    this.querySelector('[aria-selected="true"]')?.scrollIntoView({block: 'nearest'});
  }

  pick(hit) {
    const ref = {id: hit.id, label: hit.label};
    this._typed = undefined;
    if (!this.multiple) {
      this.suggest.close();
      this.emit(ref);
      return;
    }
    if (!this.refs.some(r => r.id === ref.id)) this.emit([...this.refs, ref]);
    this.suggest.ask('', 0);
  }

  emit(value) {
    this.value = value;
    this.dispatchEvent(new CustomEvent('pick', {detail: value}));
  }

  onInput(event) {
    event.stopPropagation();
    this._typed = event.target.value;
    this.suggest.ask(this._typed);
  }

  onKey(event) {
    if (event.isComposing || this.readonly) return;
    const {key} = event;
    if (this.suggest.key(event)) event.preventDefault();
    else if ((key === 'ArrowDown' || (key === 'Enter' && this._typed)) && !this.suggest.open) {
      event.preventDefault();
      this.suggest.ask(this._typed ?? '', 0);
    } else if (key === 'Enter' && this.suggest.open) {
      event.preventDefault();
      event.stopPropagation();
      const isKnown = this.suggest.state === 'ready';
      this.suggest.whenReady(hits => {
        if (isKnown) this.pick(this.suggest.active);
        else {
          // Nobody has seen the hits yet, so nobody has chosen among them, unless one has the whole name.
          const named = hits.filter(h => h.label === this._typed?.trim());
          const sure = hits.length === 1 ? hits : named;
          if (sure.length === 1) this.pick(sure[0]);
          else this.requestUpdate();
        }
      });
    } else if (key === 'Escape' && this.suggest.open) {
      event.preventDefault();
      event.stopPropagation();
      this._typed = undefined;
      this.suggest.close();
    } else if (key === 'Tab' && this._typed && this.suggest.active && this.suggest.state === 'ready') {
      this.pick(this.suggest.active); // type a few letters and move on
    } else if (key === 'Backspace' && this.multiple && !this._typed && this.refs.length) {
      this.emit(this.refs.slice(0, -1));
    }
  }

  /** Leaving the box: an emptied box clears the value, half-typed text is dropped. */
  onBlur() {
    if (this._typed === '' && !this.multiple && this.value?.id) this.emit(EMPTY_REF);
    this._typed = undefined;
    this.suggest.close();
  }

  render() {
    const {suggest} = this;
    const shown = this._typed ?? (this.multiple ? '' : this.value?.label ?? '');
    const activeId = suggest.active ? `${this.listId}-${suggest.index}` : nothing;
    return html`<div class="m-record ${this.multiple ? 'm-record-many' : ''}" ?data-readonly=${this.readonly}
        @mousedown=${e => { if (this.multiple && e.target === e.currentTarget) { e.preventDefault(); this.focus(); } }}>
      ${this.refs.map(r => html`<span class="m-chip">${r.label}${this.readonly ? nothing : html`<button type="button" tabindex="-1"
        aria-label=${`${r.label} 빼기`} @mousedown=${e => e.preventDefault()} @click=${() => this.emit(this.refs.filter(x => x.id !== r.id))}>${icon('close')}</button>`}</span>`)}
      <input type="text" role="combobox" autocomplete="off" spellcheck="false" aria-autocomplete="list"
        aria-label=${this.label || nothing} aria-expanded=${suggest.open ? 'true' : 'false'} aria-controls=${suggest.open ? this.listId : nothing}
        aria-activedescendant=${activeId} aria-invalid=${this.invalid ? 'true' : nothing} aria-required=${this.required ? 'true' : nothing}
        aria-describedby=${this.describedBy || nothing} placeholder=${this.refs.length ? nothing : this.placeholder || nothing}
        ?readonly=${this.readonly} .value=${live(shown)}
        @input=${this.onInput} @change=${e => e.stopPropagation()} @keydown=${this.onKey} @blur=${this.onBlur}
        @click=${() => { if (!this.readonly && !suggest.open) suggest.ask('', 0); }} @focus=${e => e.target.select()}>
      ${this.readonly || this.multiple ? nothing : icon('down')}
    </div>
    ${suggest.open ? html`<div class="m-popup m-hits" popover="manual" id=${this.listId} role="listbox" aria-label="${this.label || ''} 후보"
        aria-multiselectable=${this.multiple ? 'true' : nothing} @mousedown=${e => e.preventDefault()}>${this.renderHits()}</div>` : nothing}`;
  }

  renderHits() {
    const {hits, state, query, index} = this.suggest;
    if (state === 'failed') {
      return html`<p class="m-hits-note" role="alert">후보를 불러오지 못했습니다.
        <button type="button" class="m-link" @click=${() => this.suggest.ask(query ?? '', 0)}>다시 찾기</button></p>`;
    }
    if (state === 'loading' && !hits.length) return html`<p class="m-hits-note" role="status">찾는 중</p>`;
    if (!hits.length) return html`<p class="m-hits-note" role="status">${query ? `“${query}”에 맞는 것이 없습니다.` : '고를 것이 없습니다.'}</p>`;
    const chosen = new Set(this.multiple ? this.refs.map(r => r.id) : [this.value?.id]);
    return html`${hits.map((h, i) => html`<div role="option" class="m-hit" id=${`${this.listId}-${i}`} data-id=${h.id}
      aria-selected=${i === index ? 'true' : 'false'} @click=${() => this.pick(h)}>
      <span>${h.label}</span>${h.detail ? html`<small>${h.detail}</small>` : nothing}${chosen.has(h.id) ? icon('check') : nothing}</div>`)}
      ${this.hasMore ? html`<p class="m-hits-more" role="status">더 있습니다. 이름을 적어 찾으십시오.</p>` : nothing}`;
  }
}
if (!customElements.get(RecordInput.tagName)) customElements.define(RecordInput.tagName, RecordInput);
