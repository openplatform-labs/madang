import {html, nothing, svg} from 'lit';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {bar, compact, fit, namesBelow, slice, textWidth, ticks} from '../kit/scale.js';

const HEIGHT = 220;
const PAD = {top: 14, right: 12, bottom: 26, left: 52};
const MAX_SERIES = 5;
const MAX_BAR = 24;
/** A longer name below the plot is cut before others are left out for it. */
const MAX_NAME = 72;
const GAP = 8;
const LINE = 14;
/** The server sends more bars than this only for periods, and between two of those a name may be left out. */
const MAX_ROWS = 20;
const ROW = {beside: 560, name: 0.35};

export class Chart extends MElement {
  static tagName = 'm-chart';
  static properties = {_width: {state: true}, _at: {state: true}, _table: {state: true}};

  constructor() {
    super();
    this._width = 0;
    this.sizes = new ResizeObserver(([entry]) => { this._width = Math.round(entry.contentRect.width); });
  }
  connectedCallback() {
    super.connectedCallback();
    this.sizes.observe(this);
  }
  disconnectedCallback() {
    super.disconnectedCallback();
    this.sizes.disconnect();
  }

  get categories() { return this.p.data?.categories ?? []; }
  get series() { return (this.p.data?.series ?? []).slice(0, this.p.kind === 'donut' ? 1 : MAX_SERIES); }

  /** What was pressed is a category, so with several series it means all of them. */
  select(category) {
    const [first, ...others] = this.series;
    if (category && this.has('onSelect')) this.fire('onSelect', {category: category.id, series: others.length ? '' : first.id});
  }

  onKey(event) {
    const last = this.categories.length - 1;
    const at = this._at ?? -1;
    const to = {ArrowRight: Math.min(last, at + 1), ArrowLeft: Math.max(0, at - 1), Home: 0, End: last}[event.key];
    if (to !== undefined) this._at = to;
    else if (event.key === 'Enter' && this.categories[at]) this.select(this.categories[at]);
    else if (event.key === 'Escape') this._at = undefined;
    else return;
    event.preventDefault();
  }

  render() {
    const {title, note, emptyText, kind} = this.p;
    const {categories, series} = this;
    const empty = !categories.length || !series.length;
    const id = `${this.domId}-title`;
    return html`<figure class="m-chart" aria-labelledby=${id} aria-busy=${this.busy ? 'true' : 'false'}>
      <figcaption><h3 id=${id}>${title}</h3>${note ? html`<p>${note}</p>` : nothing}
        ${empty ? nothing : html`<button type="button" class="m-link" data-as-table aria-pressed=${this._table ? 'true' : 'false'}
          @click=${() => { this._table = !this._table; }}>${this._table ? '그림으로 보기' : '표로 보기'}</button>`}</figcaption>
      ${empty ? html`<p class="m-empty">${emptyText || '보여 줄 자료가 없습니다.'}</p>` : this._table ? this.renderTable()
        : html`${this.renderLegend()}${this._width ? (kind === 'donut' ? this.renderDonut() : this.renderPlot()) : nothing}`}</figure>`;
  }

  renderLegend() {
    if (this.p.kind === 'donut' || this.series.length < 2) return nothing;
    return html`<ul class="m-legend">${this.series.map((s, i) => html`<li><span class="m-key" data-series=${i + 1}></span>${s.label}</li>`)}</ul>`;
  }

  renderTable() {
    const {categories, series} = this;
    return html`<div class="m-table-wrap"><table class="m-table m-chart-table"><thead><tr><th>항목</th>${series.map(s => html`<th class="m-num">${s.label}</th>`)}</tr></thead>
      <tbody>${categories.map((c, i) => html`<tr><th scope="row">${c.label}</th>${series.map(s => html`<td class="m-num">${s.texts[i]}</td>`)}</tr>`)}</tbody></table></div>`;
  }

  /** What is under the pointer or the keyboard, spelled out. It is also what a screen reader hears. */
  renderReading() {
    const c = this.categories[this._at];
    return html`<p class="m-reading" role="status">${c ? html`<strong>${c.label}</strong>${this.series.map((s, i) => html`<span>${this.series.length > 1
      ? html`<span class="m-key" data-series=${i + 1}></span>${s.label} ` : nothing}${s.texts[this._at]}</span>`)}` : html`<span class="m-reading-idle">${this.summary()}</span>`}</p>`;
  }

  summary() {
    const [first] = this.series;
    const values = first.points.map(Number);
    const top = values.indexOf(Math.max(...values));
    return `${first.label} 최고 ${first.texts[top]} (${this.categories[top].label})`;
  }

  renderPlot() {
    const {categories, series} = this;
    const {kind, stacked} = this.p;
    const values = series.map(s => s.points.map(Number));
    const pile = kind === 'bar' && stacked;
    const sum = (i, positive) => values.reduce((t, v) => t + (positive === v[i] > 0 ? v[i] : 0), 0);
    const all = pile ? categories.flatMap((_, i) => [sum(i, true), sum(i, false)]) : values.flat();
    const width = this._width;
    const band = (width - PAD.left - PAD.right) / categories.length;
    const center = i => PAD.left + band * (i + 0.5);
    const names = namesBelow(categories.map(c => c.label), band - GAP);
    if (!names && kind === 'bar' && categories.length <= MAX_ROWS) return this.renderRows(values, pile, Math.min(0, ...all), Math.max(0, ...all));
    const marks = ticks(Math.min(...all), Math.max(...all));
    const [low, high] = [marks[0], marks.at(-1)];
    const y = v => PAD.top + ((high - v) / (high - low)) * (HEIGHT - PAD.top - PAD.bottom);
    const longest = Math.max(...categories.map(c => textWidth(c.label)));
    const every = names ? 1 : Math.ceil((Math.min(longest, MAX_NAME) + GAP) / band); // leave out names that would touch
    const lines = (c, i) => names?.[i] ?? [fit(c.label, Math.min(band * every - GAP, 2 * (width - center(i))))];
    const height = HEIGHT + (names?.some(name => name.length > 1) ? LINE : 0);
    const draw = kind === 'line' ? this.drawLines(values, center, y) : this.drawBars(values, center, y, band, pile);
    return html`${this.renderReading()}
      <svg class="m-plot" width=${width} height=${height} viewBox="0 0 ${width} ${height}" role="application" tabindex="0"
        aria-label="${this.p.title}. 좌우 화살표로 항목을 읽습니다." ?data-selectable=${this.has('onSelect')}
        @keydown=${this.onKey} @blur=${() => { this._at = undefined; }} @pointerleave=${() => { this._at = undefined; }}>
        ${marks.map(m => svg`<line class=${m === 0 ? 'm-axis' : 'm-gridline'} x1=${PAD.left} x2=${width - PAD.right} y1=${y(m)} y2=${y(m)}/>
          <text class="m-tick" x=${PAD.left - 8} y=${y(m)} text-anchor="end" dominant-baseline="central">${compact(m)}</text>`)}
        ${draw}
        ${categories.map((c, i) => svg`${i % every ? nothing : lines(c, i).map((line, n) => svg`<text class="m-tick" x=${center(i)} y=${HEIGHT - 8 + n * LINE} text-anchor="middle">${line}</text>`)}
          <rect class="m-band" data-category=${c.id} ?data-on=${this._at === i} x=${PAD.left + band * i} y=${PAD.top} width=${band} height=${HEIGHT - PAD.top - PAD.bottom}
            @pointerenter=${() => { this._at = i; }} @click=${() => this.select(c)}/>`)}
      </svg>`;
  }

  /** Bars that lie below or beside their names, with every value written out. For names that have no room side by side. */
  renderRows(values, pile, low, high) {
    const {categories, series} = this;
    const x = v => ((v - low) / (high - low || 1)) * 100;
    const strip = parts => html`<svg class="m-strip" width="100%" height="12" aria-hidden="true">${parts}<line class="m-axis" x1=${`${x(0)}%`} x2=${`${x(0)}%`} y1="0" y2="12"/></svg>`;
    const part = (from, to, s) => svg`<rect class=${pile ? 'm-mark m-slice' : 'm-mark'} data-series=${s + 1} x=${`${x(Math.min(from, to))}%`} width=${`${Math.abs(x(to) - x(from))}%`} height="12" rx="2"/>`;
    const piled = i => {
      const reach = {up: 0, down: 0};
      return values.map((v, s) => {
        const side = v[i] < 0 ? 'down' : 'up';
        const from = reach[side];
        reach[side] += v[i];
        return v[i] ? part(from, reach[side], s) : nothing;
      });
    };
    const text = (i, s) => html`${series.length > 1 ? html`<span class="m-key" data-series=${s + 1}></span><span class="m-hidden">${series[s].label} </span>` : nothing}${series[s].texts[i]}`;
    const bars = i => (pile ? html`${strip(piled(i))}<p class="m-row-parts">${values.map((v, s) => (v[i] || (!s && !values.some(one => one[i])) ? html`<span>${text(i, s)}</span>` : nothing))}</p>`
      : values.map((v, s) => html`${strip(v[i] ? part(0, v[i], s) : nothing)}<span class="m-num">${text(i, s)}</span>`));
    const beside = this._width >= ROW.beside || Math.max(...categories.map(c => textWidth(c.label))) <= this._width * ROW.name;
    return html`<ul class="m-rows" ?data-beside=${beside} ?data-pile=${pile} ?data-selectable=${this.has('onSelect')}>${categories.map((c, i) => html`<li @click=${() => this.select(c)}>
      <span class="m-row-name">${this.has('onSelect') ? html`<button type="button" class="m-link">${c.label}</button>` : c.label}</span>
      <div class="m-row-bars">${bars(i)}</div></li>`)}</ul>`;
  }

  drawBars(values, center, y, band, pile) {
    const lanes = pile ? 1 : values.length;
    const thick = Math.min(MAX_BAR, (band * 0.7) / lanes - (lanes > 1 ? 2 : 0));
    const left = i => center(i) - (lanes * thick + (lanes - 1) * 2) / 2;
    return this.categories.map((_, i) => {
      const reach = {up: 0, down: 0};
      return values.map((v, s) => {
        const from = pile ? (v[i] >= 0 ? reach.up : reach.down) : 0;
        if (pile) reach[v[i] >= 0 ? 'up' : 'down'] += v[i];
        const gap = pile && from !== 0 ? 2 : 0; // surface shows between stacked parts
        const base = y(from) - (v[i] >= 0 ? gap : -gap);
        return v[i] ? svg`<path class="m-mark" data-series=${s + 1} ?data-dim=${this._at !== undefined && this._at !== i}
          d=${bar(left(i) + (pile ? 0 : s * (thick + 2)), thick, base, v[i] >= 0 ? Math.min(base, y(from + v[i])) : Math.max(base, y(from + v[i])))}/>` : nothing;
      });
    });
  }

  drawLines(values, center, y) {
    return values.map((v, s) => svg`<polyline class="m-line" data-series=${s + 1} points=${v.map((n, i) => `${center(i)},${y(n)}`).join(' ')}/>
      ${v.map((n, i) => (i === this._at || i === v.length - 1 ? svg`<circle class="m-mark m-dot" data-series=${s + 1} cx=${center(i)} cy=${y(n)} r="4.5"/>` : nothing))}`);
  }

  renderDonut() {
    const {categories, series: [first]} = this;
    const values = first.points.map(v => Math.max(0, Number(v)));
    const whole = values.reduce((a, b) => a + b, 0);
    if (!whole) return html`<p class="m-empty">${this.p.emptyText || '보여 줄 자료가 없습니다.'}</p>`;
    let turn = 0;
    const share = v => `${((v / whole) * 100).toLocaleString('ko-KR', {minimumFractionDigits: 1, maximumFractionDigits: 1})}%`;
    const slot = i => Math.min(i, MAX_SERIES) + 1; // slices beyond the palette share the neutral slot
    return html`<div class="m-donut">
      <svg width="168" height="168" viewBox="-84 -84 168 168" aria-hidden="true">${values.map((v, i) => {
        const from = turn;
        turn += v / whole;
        return v ? svg`<path class="m-mark m-slice" data-series=${slot(i)} ?data-dim=${this._at !== undefined && this._at !== i} d=${slice(from, turn, 80, 52)}
          @pointerenter=${() => { this._at = i; }} @pointerleave=${() => { this._at = undefined; }} @click=${() => this.select(categories[i])}/>` : nothing;
      })}</svg>
      <ul>${categories.map((c, i) => html`<li ?data-on=${this._at === i} @pointerenter=${() => { this._at = i; }} @pointerleave=${() => { this._at = undefined; }}>
        <span class="m-key" data-series=${slot(i)}></span>${this.has('onSelect') ? html`<button type="button" class="m-link" @click=${() => this.select(c)}>${c.label}</button>` : html`<span>${c.label}</span>`}
        <span class="m-num">${first.texts[i]}</span><span class="m-num m-share">${share(values[i])}</span></li>`)}</ul></div>`;
  }
}
