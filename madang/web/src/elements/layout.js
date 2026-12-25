import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';

export class Section extends MElement {
  static tagName = 'm-section';

  updated(changed) {
    super.updated(changed);
    this.toggleAttribute('hidden', this.has('shownBy') && this.p.shownBy !== this.p.shownFor);
  }

  render() {
    const {title, note, columns = 2, children = [], screenOnly} = this.p;
    const id = `${this.domId}-title`;
    return html`<section aria-labelledby=${title ? id : nothing} ?data-screen-only=${screenOnly}>
      ${title ? html`<header class="m-section-head"><h2 id=${id}>${title}</h2>${note ? html`<p>${note}</p>` : nothing}</header>` : nothing}
      <div class="m-grid" data-columns=${columns}>${children.map(c => this.renderNode(c))}</div></section>`;
  }
}

export class Split extends MElement {
  static tagName = 'm-split';

  render() {
    return html`<div class="m-split-main">${this.renderNode(this.p.main)}</div><aside class="m-split-side">${this.renderNode(this.p.side)}</aside>`;
  }
}
