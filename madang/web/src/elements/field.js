import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {badge, link} from '../kit/parts.js';

/** Names stand in a line as in a sentence. A comma stays with the name before it. */
const name = ({label, location}, i, all) => html`${i ? ' ' : nothing}<span class="m-name">${link(location, label)}${i < all.length - 1 ? ',' : nothing}</span>`;

export class Field extends MElement {
  static tagName = 'm-field';

  render() {
    const {label, value, kind = 'text', tags, records, location, help, screenOnly} = this.p;
    const several = tags ?? records;
    const isEmpty = Array.isArray(several) ? several.length === 0 : !value;
    const content = isEmpty ? '-' : tags ? tags.map(badge) : records ? records.map(name) : link(location, value);
    return html`<dl class="m-read" ?data-screen-only=${screenOnly}><dt>${label}${help ? html`<small>${help}</small>` : nothing}</dt><dd data-kind=${kind} ?data-empty=${isEmpty}>${content}</dd></dl>`;
  }
}
