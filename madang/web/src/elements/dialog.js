import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';

/** The surface is the dialog: it opens when the surface appears and closes when the server deletes it. */
export class Dialog extends MElement {
  static tagName = 'm-dialog';

  connectedCallback() {
    super.connectedCallback();
    this.before = document.activeElement;
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    if (this.before?.isConnected) this.before.focus({preventScroll: true});
  }

  updated(changed) {
    super.updated(changed);
    const dialog = this.querySelector('dialog');
    if (!dialog || dialog.open || this.closed) return;
    dialog.showModal();
    setTimeout(() => {
      const target = dialog.querySelector('.m-dialog-body :is(input, select, textarea):not([type="hidden"])') ?? dialog.querySelector('.m-button-primary') ?? dialog;
      if (!dialog.contains(document.activeElement) || document.activeElement.matches('[data-close]') || document.activeElement === dialog) target.focus();
    });
  }

  /** Closes at once, so that a lost connection cannot trap the user in it. */
  close(event) {
    event?.preventDefault();
    this.closed = true;
    this.querySelector('dialog').close();
    if (this.before?.isConnected) this.before.focus({preventScroll: true});
    this.fire('onClose');
  }

  /** Enter in a one-line input presses the primary button, as in a form. Behind the last line of a table it only goes there:
   *  that is a lot to send at once. */
  onKey(event) {
    if (event.key !== 'Enter' || event.isComposing || event.defaultPrevented || !event.target.matches('input:not([type="checkbox"])')) return;
    if (event.target.closest('m-record-input, form')) return;
    event.preventDefault();
    const button = this.querySelector('footer .m-button-primary');
    if (event.target.closest('m-line-items')) {
      button?.focus();
      return;
    }
    event.target.blur(); // tells the value
    event.target.focus({preventScroll: true}); // to correct it, if it is refused
    button?.click();
  }

  /** A download is complete. Whoever closed the dialog meanwhile wants nothing sent. */
  onReady() {
    if (!this.closed) this.querySelector('footer .m-button-primary')?.click();
  }

  render() {
    const {title, note, size = 'medium', child, actions = []} = this.p;
    const id = `${this.domId}-title`;
    return html`<dialog class="m-dialog m-dialog-${size}" aria-labelledby=${id} @cancel=${this.close} @keydown=${this.onKey} @m-ready=${this.onReady}>
      <header><h2 id=${id}>${title}</h2><button type="button" class="m-icon-button" data-close aria-label="닫기" @click=${this.close}>${icon('close')}</button></header>
      ${note ? html`<p class="m-dialog-note">${note}</p>` : nothing}
      ${child ? html`<div class="m-dialog-body">${this.renderNode(child)}</div>` : nothing}
      ${actions.length ? html`<footer>${actions.map(a => this.renderNode(a))}</footer>` : nothing}</dialog>`;
  }
}
