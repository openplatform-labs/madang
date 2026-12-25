import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {badge, link} from '../kit/parts.js';
import {anchor} from '../kit/popup.js';

const INLINE = 2; // secondary actions shown beside the primary one; the rest go into the menu

export class PageHeader extends MElement {
  static tagName = 'm-page-header';
  static properties = {_more: {state: true}, _narrow: {state: true}};

  constructor() {
    super();
    this.media = matchMedia('(max-width: 640px)');
    this._narrow = this.media.matches;
    this.onMedia = () => { this._narrow = this.media.matches; };
    this.onOutside = e => { if (this._more && !e.target.closest?.('.m-more')) this._more = false; };
    this.onEscape = e => {
      if (e.key !== 'Escape' || !this._more) return;
      this._more = false;
      this.querySelector('.m-more > button').focus();
    };
  }

  connectedCallback() {
    super.connectedCallback();
    this.media.addEventListener('change', this.onMedia);
    addEventListener('pointerdown', this.onOutside);
    addEventListener('keydown', this.onEscape);
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.media.removeEventListener('change', this.onMedia);
    removeEventListener('pointerdown', this.onOutside);
    removeEventListener('keydown', this.onEscape);
    this.release?.();
  }

  updated(changed) {
    super.updated(changed);
    const popup = this.querySelector('.m-more .m-popup');
    if (popup && !this.release) {
      this.release = anchor(popup, this.querySelector('.m-more > button'), {align: 'end'});
      popup.querySelector('button')?.focus();
    } else if (!popup) {
      this.release?.();
      this.release = undefined;
    }
  }

  render() {
    const {p} = this;
    const actions = p.actions ?? [];
    const inline = this._narrow ? 0 : actions.length <= INLINE + 1 ? actions.length : INLINE;
    return html`
      ${p.crumbs?.length ? html`<nav class="m-crumbs" aria-label="상위 화면">${p.crumbs.map(c => link(c.location, html`${icon('left')}${c.label}`))}</nav>` : nothing}
      <div class="m-head">
        <div class="m-head-title">
          <h1>${p.kind ? html`<span class="m-kind">${p.kind}</span> ` : nothing}${p.title}</h1>${badge(p.badge)}
          ${p.note ? html`<p class="m-head-note">${p.note}</p>` : nothing}
        </div>
        ${p.amount ? html`<p class="m-amount"><span>${p.amountLabel}</span> <strong>${p.amount}</strong></p>` : nothing}
        ${p.primary || actions.length ? html`<div class="m-head-actions">
          ${actions.slice(0, inline).map(a => this.renderNode(a))}
          ${actions.length > inline ? html`<div class="m-more">
            <button type="button" class="m-button" aria-haspopup="true" aria-expanded=${this._more ? 'true' : 'false'}
              @click=${() => { this._more = !this._more; }}>${icon('more')}<span>더 보기</span></button>
            ${this._more ? html`<div class="m-popup m-more-menu" popover="manual" @click=${e => { if (e.target.closest('button')) this._more = false; }}>
              ${actions.slice(inline).map(a => this.renderNode(a))}</div>` : nothing}</div>` : nothing}
          ${p.primary ? this.renderNode(p.primary) : nothing}</div>` : nothing}
      </div>
      ${p.facts?.length ? html`<dl class="m-facts">${p.facts.map(f => html`<div><dt>${f.label}</dt><dd>${link(f.location, f.value)}</dd></div>`)}</dl>` : nothing}`;
  }
}
