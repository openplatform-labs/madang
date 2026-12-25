import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {josa} from '../kit/josa.js';
import {badge, toneOf} from '../kit/parts.js';

export class Badge extends MElement {
  static tagName = 'm-badge-node';
  render() { return badge(this.p); }
}

export class Notice extends MElement {
  static tagName = 'm-notice';
  render() {
    const {title, text, actions = []} = this.p;
    const tone = toneOf(this.p.tone);
    if (!text) return nothing;
    const urgent = tone === 'bad' || tone === 'warn';
    return html`<div class="m-notice-box" data-tone=${tone} role=${urgent ? 'alert' : 'status'}>${icon(urgent ? 'warn' : tone === 'good' ? 'check' : 'info')}
      <div>${title ? html`<p class="m-notice-title">${josa(title)}</p>` : nothing}<p>${josa(text)}</p></div>
      ${actions.length ? html`<div class="m-notice-actions">${actions.map(a => this.renderNode(a))}</div>` : nothing}</div>`;
  }
}
