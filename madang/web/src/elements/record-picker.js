import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {notes, requiredMark} from '../kit/parts.js';
import '../kit/record-input.js';

export class RecordPicker extends MElement {
  static tagName = 'm-record-picker';

  accessibilityTarget() { return this.querySelector('input'); }

  constructor() {
    super();
    this.search = (args, signal) => this.ask('recordSearch', {source: this.p.source, ...args}, signal);
  }

  render() {
    const {p} = this;
    const id = `${this.domId}-input`;
    const problem = p.error || p.validationErrors?.[0];
    return html`<span class="m-label" @click=${() => this.querySelector('input').focus()}>${p.label}${requiredMark(p.required)}</span>
      <m-record-input .value=${p.value} ?multiple=${p.multiple === true} label=${p.label} placeholder=${p.placeholder || nothing} describedBy=${`${id}-error ${id}-help`}
        ?readonly=${p.readonly === true} ?required=${p.required === true} ?invalid=${Boolean(problem)} .search=${this.search}
        @pick=${e => { this.edit('value', e.detail); this.fire('onChange'); }}></m-record-input>
      ${notes(id, problem, p.help)}`;
  }
}
