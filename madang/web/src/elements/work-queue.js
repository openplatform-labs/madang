import {html, nothing} from 'lit';
import {repeat} from 'lit/directives/repeat.js';
import {MElement} from '../kit/element.js';
import {badge, link} from '../kit/parts.js';

export class WorkQueue extends MElement {
  static tagName = 'm-work-queue';

  constructor() {
    super();
    this.acting = new Set();
  }
  waiting(action) { this.acting.add(action.context.id); }
  answered(_state, action) { this.acting.delete(action.context.id); }

  render() {
    const {title, count = 0, items = [], location, emptyText} = this.p;
    const id = `${this.domId}-title`;
    if (!items.length) return html`<p class="m-queue-idle">${link(location, emptyText || `${title} 없음`, 'm-queue-link')}</p>`;
    return html`<section class="m-queue" aria-labelledby=${id}>
      <header><h2 id=${id}>${link(location, title, 'm-queue-link')}</h2><p class="m-queue-count">${count.toLocaleString('ko-KR')}<span>건</span></p></header>
      <ul>${repeat(items, i => i.id, i => this.renderItem(i))}</ul>
      ${location && count > items.length ? html`<p class="m-queue-more">${link(location, `${count.toLocaleString('ko-KR')}건 모두 보기`)}</p>` : nothing}</section>`;
  }

  renderItem(item) {
    const acting = this.acting.has(item.id);
    return html`<li data-id=${item.id}>
      <p class="m-queue-title">${link(item.location, item.title)}${item.sub ? html`<span>${item.sub.replaceAll(' · ', '\u00a0· ')}</span>` : nothing}</p>
      <p class="m-queue-due">${badge(item.due)}</p>
      <p class="m-queue-amount">${item.amount}</p>
      ${item.action ? html`<button type="button" class="m-button" data-action=${item.action.id} aria-busy=${acting ? 'true' : 'false'}
        aria-label=${`${item.title} ${item.action.label}`} @click=${() => { if (!acting) this.fire('onAction', {id: item.id, action: item.action.id}); }}>${item.action.label}</button>` : nothing}</li>`;
  }
}
