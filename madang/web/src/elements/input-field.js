import {html, nothing} from 'lit';
import {live} from 'lit/directives/live.js';
import {groupDigits, isDecimal, readDecimal} from '../kit/decimal.js';
import {download, MOST} from '../kit/download.js';
import {MElement} from '../kit/element.js';
import {notes, requiredMark} from '../kit/parts.js';

const NATIVE = {date: 'date', datetime: 'datetime-local', email: 'email', tel: 'tel', password: 'password', currentPassword: 'password'};
const AUTOCOMPLETE = {password: 'new-password', currentPassword: 'current-password'};

export class InputField extends MElement {
  static tagName = 'm-input-field';
  static properties = {_text: {state: true}, _focused: {state: true}, _problem: {state: true}, _bare: {state: true}, _step: {state: true}};

  accessibilityTarget() { return this.querySelector('input, select, textarea, button'); }
  get kind() { return this.p.kind ?? 'text'; }
  get numeric() { return this.kind === 'number' || this.kind === 'money'; }

  onFocus(event) {
    this._focused = true;
    this.before = this.p.value;
    if (this.numeric) void this.updateComplete.then(() => event.target.select?.());
  }

  onInput(event) {
    this._text = event.target.value;
    if (this.numeric) {
      const {value, error} = readDecimal(this._text, this.p.digits);
      this.edit('value', value);
      if (!error) this._problem = undefined;
    } else this.edit('value', this._text);
  }

  onKey(event) {
    if (event.key === 'Enter' && !event.isComposing && this.kind !== 'multiline') this.commit();
  }

  onBlur() {
    this._focused = false;
    this.commit();
    this._text = undefined;
  }

  /** Reports the finished value once, however it was finished. */
  commit() {
    const {value} = this.p;
    this._problem = this.numeric && value ? readDecimal(String(value), this.p.digits).error : undefined;
    if (value === this.before) return;
    this.before = value;
    this.fire('onChange');
  }

  /** Hands over the text of a file exactly as it is, so that its sum stays the same. */
  async take(file) {
    this._problem = undefined;
    if (!file) return this.choose('');
    try {
      if (file.size > MOST) throw new RangeError();
      const text = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true}).decode(await file.arrayBuffer());
      this.choose(text);
    } catch (error) {
      this.choose('');
      this._problem = error instanceof RangeError ? '파일은 512 KiB까지 올릴 수 있습니다.' : '글로 된 파일이 아닙니다.';
    }
  }

  updated(changed) {
    super.updated(changed);
    if (this.kind === 'download' && this.p.source !== this.fetched) void this.download();
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.leaving?.abort();
  }

  /** Starts by itself: the button that opened the dialog has asked for it. */
  async download() {
    this.leaving?.abort();
    const {signal} = this.leaving = new AbortController();
    this.fetched = this.p.source;
    this._problem = undefined;
    this._step = 'busy';
    try {
      const text = await download(this.fetched, signal);
      if (signal.aborted) return;
      this.choose(text);
      this._step = 'done';
      this.dispatchEvent(new CustomEvent('m-ready', {bubbles: true}));
    } catch (error) {
      if (signal.aborted) return;
      this.choose('');
      this._step = 'failed';
      this._problem = error.message;
    }
  }

  renderDownload(id, problem) {
    const {p} = this;
    const says = {busy: '받는 중입니다.', done: '받았습니다. 마당이 검사합니다.', failed: '받지 못했습니다.'};
    return html`<p class="m-download" role="status">${p.help ? html`<strong>${p.help}</strong> ` : nothing}${says[this._step] ?? ''}</p>
      ${notes(id, problem)}
      ${this._step === 'busy' ? nothing : html`<button type="button" class="m-button" @click=${this.download}>다시 받기</button>`}`;
  }

  choose(value) {
    this.before = this.p.value;
    this.edit('value', value);
    this.commit();
  }

  render() {
    const {p, kind} = this;
    const id = `${this.domId}-input`;
    const problem = p.error || this._problem || p.validationErrors?.[0];
    const attributes = {id, describedBy: [problem && `${id}-error`, p.help && `${id}-help`].filter(Boolean).join(' ') || nothing, invalid: problem ? 'true' : nothing};
    if (kind === 'download') return this.renderDownload(id, problem);
    if (kind === 'check') {
      return html`<div class="m-check-field"><label><input type="checkbox" id=${id} .checked=${live(p.value === true)} ?disabled=${p.readonly}
        aria-invalid=${attributes.invalid} aria-describedby=${attributes.describedBy} @change=${e => this.choose(e.target.checked)}>
        <span>${p.label}</span></label></div>${notes(id, problem, p.help)}`;
    }
    return html`<label class="m-label" for=${id}>${p.label}${requiredMark(p.required)}</label>
      <div class="m-control" data-kind=${kind} ?data-readonly=${p.readonly}>${this.renderControl(attributes)}${kind === 'password' ? this.renderReveal(id) : nothing}${p.suffix ? html`<span class="m-suffix">${p.suffix}</span>` : nothing}</div>
      ${notes(id, problem, p.help)}`;
  }

  /** A new password is typed only once, so it can be read again. */
  renderReveal(id) {
    return html`<button type="button" class="m-button m-button-quiet" aria-controls=${id}
      @click=${() => { this._bare = !this._bare; }}>${this._bare ? '가리기' : '보기'}</button>`;
  }

  renderControl({id, describedBy, invalid}) {
    const {p, kind} = this;
    const value = String(p.value ?? '');
    if (kind === 'file') {
      return html`<input class="m-input" type="file" id=${id} ?disabled=${p.readonly} aria-required=${p.required ? 'true' : nothing} aria-invalid=${invalid}
        aria-describedby=${describedBy} @change=${e => void this.take(e.target.files?.[0])}>`;
    }
    if (kind === 'select') {
      const options = p.options ?? [];
      const known = options.some(o => o.value === value);
      return html`<select class="m-input" id=${id} ?disabled=${p.readonly} aria-required=${p.required ? 'true' : nothing} aria-invalid=${invalid} aria-describedby=${describedBy}
        @change=${e => this.choose(e.target.value)}>
        ${known && p.required ? nothing : html`<option value="" .selected=${!known}>${p.placeholder || '고르지 않음'}</option>`}
        ${options.map(o => html`<option value=${o.value} .selected=${o.value === value}>${o.label}</option>`)}</select>`;
    }
    const shown = this._text ?? (this.numeric && !this._focused && isDecimal(value) ? groupDigits(value) : value);
    if (kind === 'multiline') {
      return html`<textarea class="m-input" id=${id} rows="3" ?readonly=${p.readonly} placeholder=${p.placeholder || nothing} aria-required=${p.required ? 'true' : nothing}
        aria-invalid=${invalid} aria-describedby=${describedBy} .value=${live(shown)} @focus=${this.onFocus} @input=${this.onInput} @blur=${this.onBlur}></textarea>`;
    }
    return html`<input class="m-input ${this.numeric ? 'm-num' : ''}" id=${id} type=${this._bare ? 'text' : NATIVE[kind] ?? 'text'} inputmode=${this.numeric ? 'decimal' : nothing}
      autocomplete=${AUTOCOMPLETE[kind] ?? 'off'} ?readonly=${p.readonly} placeholder=${p.placeholder || nothing} aria-required=${p.required ? 'true' : nothing}
      aria-invalid=${invalid} aria-describedby=${describedBy} .value=${live(shown)}
      @focus=${this.onFocus} @input=${this.onInput} @keydown=${this.onKey} @blur=${this.onBlur}>`;
  }
}
