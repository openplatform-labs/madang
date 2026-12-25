import {html, nothing} from 'lit';
import {ask} from '../host/ask.js';
import {advance} from '../kit/advance.js';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {SAVE_KEYS, letterOf} from '../kit/keys.js';

/** On the button of a question this word alone would read as "don't". */
const CANCEL = '취소';

export class ActionButton extends MElement {
  static tagName = 'm-action-button';

  accessibilityTarget() { return this.querySelector('button'); }

  async press() {
    const {p} = this;
    if (this.blocked || this.busy) return;
    if (p.confirm && !(await ask({title: p.confirm, accept: p.label === CANCEL ? `${CANCEL}하기` : p.label, danger: p.variant === 'danger'}))) return;
    this.fire('action');
  }

  get blocked() { return this.p.disabled === true || this.p.isValid === false; }

  render() {
    const {label, icon: name, variant = 'default', reason} = this.p;
    const id = `${this.domId}-reason`;
    // aria-disabled keeps the button reachable, so the reason can be read.
    return html`<button type="button" class="m-button m-button-${variant}" aria-disabled=${this.blocked ? 'true' : nothing} aria-busy=${this.busy ? 'true' : 'false'}
        aria-describedby=${this.blocked && reason ? id : nothing} @click=${this.press}>${name ? icon(name) : nothing}<span>${label}</span></button>
      ${this.blocked && reason ? html`<span class="m-reason" role="tooltip" id=${id}>${reason}</span>` : nothing}`;
  }
}

export class ActionBar extends MElement {
  static tagName = 'm-action-bar';

  constructor() {
    super();
    this.onKey = e => {
      advance(e, this.querySelector('.m-button-primary'));
      if (letterOf(e) !== 's' || !(e.metaKey || e.ctrlKey) || e.altKey) return;
      e.preventDefault(); // never the browser's own "save page" on a form
      if (e.repeat || this.p.visible === false || document.querySelector('dialog[open]')) return;
      const field = document.activeElement;
      field?.blur(); // lets the field being typed in finish its value
      field?.focus({preventScroll: true}); // whoever saves goes on from here
      this.querySelector('.m-button-primary')?.click();
    };
  }
  connectedCallback() {
    super.connectedCallback();
    addEventListener('keydown', this.onKey);
  }
  disconnectedCallback() {
    super.disconnectedCallback();
    removeEventListener('keydown', this.onKey);
  }

  render() {
    const {children = [], text, visible} = this.p;
    if (visible === false) return nothing;
    return html`<div class="m-actions" role="group" aria-label="편집"><p>${text}</p><kbd aria-hidden="true">${SAVE_KEYS}</kbd>${children.map(c => this.renderNode(c))}</div>`;
  }
}
