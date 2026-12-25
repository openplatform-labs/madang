import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';

export class PeriodBar extends MElement {
  static tagName = 'm-period-bar';

  pick(set) { if (set && !this.busy) this.fire('onSelect', {set}); }

  render() {
    const {choices = [], value, before, after} = this.p;
    if (!choices.length && !before?.value && !after?.value) return nothing;
    return html`<div class="m-period" role="group" aria-label="기간">
      ${this.renderStep(before, 'left', '앞 기간')}
      <div class="m-facets">${choices.map(c => html`<button type="button" class="m-facet" data-choice=${c.value}
        aria-pressed=${c.value === value ? 'true' : 'false'} @click=${() => this.pick(c.value)}>${c.label}</button>`)}</div>
      ${this.renderStep(after, 'right', '뒤 기간')}</div>`;
  }

  renderStep(step, way, name) {
    const label = step?.label ? `${name}: ${step.label}` : name;
    // aria-disabled keeps the focus of somebody who steps to the last period.
    return html`<button type="button" class="m-icon-button" data-step=${way} aria-label=${label} title=${step?.label || nothing}
      aria-disabled=${step?.value ? nothing : 'true'} @click=${() => this.pick(step?.value)}>${icon(way)}</button>`;
  }
}
