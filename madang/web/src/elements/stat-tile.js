import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {link, toneOf} from '../kit/parts.js';

const [WIDTH, HEIGHT] = [96, 28];
/** An amount or a count of nothing, with any currency or unit beside it. */
const NOTHING = /^[^\d]*0(\.0+)?[^\d]*$/;

export class StatTile extends MElement {
  static tagName = 'm-stat-tile';

  render() {
    const {label, value, note, tone, trend = [], location} = this.p;
    return html`<div class="m-stat">
      <p class="m-stat-label">${link(location, label, 'm-stat-link')}</p>
      <p class="m-stat-value" ?data-zero=${NOTHING.test(value)}>${value}</p>
      ${note ? html`<p class="m-stat-note" data-tone=${toneOf(tone)}>${note}</p>` : nothing}
      ${trend.length > 1 ? this.renderTrend(trend.map(Number)) : nothing}</div>`;
  }

  renderTrend(values) {
    const low = Math.min(...values);
    const span = Math.max(...values) - low || 1;
    const points = values.map((v, i) => [(4 + (i / (values.length - 1)) * (WIDTH - 8)).toFixed(1), (HEIGHT - 4 - ((v - low) / span) * (HEIGHT - 8)).toFixed(1)]);
    const [x, y] = points.at(-1);
    return html`<svg class="m-trend" width=${WIDTH} height=${HEIGHT} viewBox="0 0 ${WIDTH} ${HEIGHT}" aria-hidden="true">
      <polyline points=${points.map(p => p.join(',')).join(' ')}/><circle cx=${x} cy=${y} r="3"/></svg>`;
  }
}
