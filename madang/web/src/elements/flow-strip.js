import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {badge, link} from '../kit/parts.js';

const DEPTHS = 7;
const STATUS = {done: '끝남', active: '진행 중', todo: '시작 전'};

/**
 * Each step is one more dip in the indigo vat: the band over the steps gets deeper as the work advances.
 * A step under way is dyed part of the way, a step ahead is still bare cloth.
 */
export class FlowStrip extends MElement {
  static tagName = 'm-flow-strip';

  render() {
    const {steps = []} = this.p;
    const depth = i => Math.round(1 + (i * (DEPTHS - 1)) / Math.max(1, steps.length - 1));
    return html`<ol class="m-flow">${steps.map((s, i) => html`<li data-status=${s.status} data-dip=${depth(i)}>
      <div class="m-dye" aria-hidden="true"></div>
      <h3>${s.label}<span class="m-hidden">, ${STATUS[s.status]}</span></h3>
      ${s.docs.length ? s.docs.map(d => this.renderDoc(d)) : html`<p class="m-flow-hint">${s.hint || '아직 없음'}</p>`}</li>`)}</ol>`;
  }

  /** The header above says how the document on the page stands. */
  renderDoc(doc) {
    return html`<div class="m-flow-doc" aria-current=${doc.current ? 'true' : nothing}>
      <p class="m-flow-title">${link(doc.current ? '' : doc.location, doc.title)}</p>
      ${doc.amount ? html`<p class="m-flow-amount">${doc.amount}</p>` : nothing}
      ${doc.current ? nothing : html`<p class="m-flow-meta">${badge(doc.state)}${doc.date ? html`<span>${doc.date}</span>` : nothing}</p>`}</div>`;
  }
}
