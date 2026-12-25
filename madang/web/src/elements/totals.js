import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';

export class Totals extends MElement {
  static tagName = 'm-totals';

  render() {
    const {rows = [], note} = this.p;
    return html`<dl class="m-sums">${rows.map(r => html`<div data-kind=${r.kind ?? 'plain'}><dt>${r.label}</dt><dd>${r.value}</dd></div>`)}</dl>
      ${note ? html`<p class="m-help">${note}</p>` : nothing}`;
  }
}
