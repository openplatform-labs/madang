import {html, nothing} from 'lit';
import {repeat} from 'lit/directives/repeat.js';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {josa} from '../kit/josa.js';

export class Timeline extends MElement {
  static tagName = 'm-timeline';
  static properties = {_text: {state: true}, _failed: {state: true}};

  constructor() {
    super();
    this._text = '';
  }

  waiting() { this._failed = false; }
  /** The note is cleared only once the server has it. */
  answered(state) {
    if (state === 'done') this._text = '';
    this._failed = state === 'failed';
  }

  post() {
    const text = this._text.trim();
    if (text && !this.busy) this.fire('onPost', {text});
  }

  render() {
    const {title, entries = []} = this.p;
    const id = `${this.domId}-title`;
    return html`<section class="m-timeline" aria-labelledby=${id}><h2 id=${id}>${title || '이력'}</h2>
      ${this.has('onPost') ? html`<div class="m-post"><textarea class="m-input" rows="2" aria-label="메모" placeholder="메모를 남기십시오." .value=${this._text} ?readonly=${this.busy}
          @input=${e => { this._text = e.target.value; }} @keydown=${e => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) this.post(); }}></textarea>
        ${this._failed ? html`<p class="m-error" role="alert">메모를 남기지 못했습니다. 다시 눌러 보십시오.</p>` : nothing}
        <button type="button" class="m-button" ?disabled=${!this._text.trim()} aria-busy=${this.busy ? 'true' : 'false'} @click=${this.post}>메모 남기기</button></div>` : nothing}
      ${entries.length ? html`<ol>${repeat(entries, e => e.id, e => html`<li data-kind=${e.kind}>
        <p class="m-entry-head">${e.author ? html`<strong>${e.author}</strong>` : nothing}<time>${e.at}</time></p>
        ${e.text ? html`<p class="m-entry-text">${e.kind === 'note' ? e.text : josa(e.text)}</p>` : nothing}
        ${e.changes?.length ? html`<dl>${e.changes.map(c => html`<div><dt>${c.label}</dt><dd><del>${c.from || '없음'}</del>${icon('right')}<span class="m-hidden">에서 </span><ins>${c.to || '없음'}</ins></dd></div>`)}</dl>` : nothing}</li>`)}</ol>`
        : html`<p class="m-empty">아직 이력이 없습니다.</p>`}</section>`;
  }
}
