import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';

export class StageTrack extends MElement {
  static tagName = 'm-stage-track';

  waiting(action) { this.wanted = action.context.value; }
  answered() { this.wanted = undefined; }

  render() {
    const {stages = [], value} = this.p;
    const shown = stages.filter(s => !s.off || s.value === value);
    const current = shown.findIndex(s => s.value === value);
    const offTrack = shown[current]?.off === true;
    const canSelect = this.has('onSelect');
    return html`<ol class="m-track" aria-label="상태">${shown.map((s, i) => {
      const state = i === current ? (s.off ? 'off' : 'now') : !offTrack && i < current ? 'past' : 'next';
      const label = html`<span class="m-track-dot"></span><span>${s.label}</span>${state === 'past' ? html`<span class="m-hidden">지남</span>` : nothing}`;
      return html`<li data-state=${state} aria-current=${i === current ? 'step' : nothing}>${canSelect && i !== current
        ? html`<button type="button" data-stage=${s.value} aria-busy=${this.wanted === s.value ? 'true' : 'false'}
            @click=${() => this.fire('onSelect', {value: s.value})}>${label}</button>`
        : html`<span>${label}</span>`}</li>`;
    })}</ol>`;
  }
}
