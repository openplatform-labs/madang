import {html, nothing} from 'lit';
import {live} from 'lit/directives/live.js';
import {currentTheme, setTheme} from '../host/theme.js';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {josa} from '../kit/josa.js';
import {letterOf} from '../kit/keys.js';
import {link, toneOf} from '../kit/parts.js';
import {anchor} from '../kit/popup.js';
import {watchScans} from '../kit/scan.js';
import {Suggest} from '../kit/suggest.js';
import {wordmark} from '../kit/wordmark.js';
import {toHash} from '../host/history.js';

const KIND = {record: '열기', go: '이동', new: '새로 만들기'};
const FLOW = ['lead', 'sale', 'purchase', 'stock', 'ledger'];
const THEMES = [['system', '시스템 설정'], ['light', '밝게'], ['dark', '어둡게']];
const NOTICE_TIME = 6000;
const BAR = 52; // the height of the top bar as long as nothing in it needs more

export class AppShell extends MElement {
  static tagName = 'm-app-shell';
  static properties = {_query: {state: true}, _rail: {state: true}, _groups: {state: true}, _user: {state: true}, _notice: {state: true}};

  constructor() {
    super();
    this._query = '';
    this._groups = {};
    this.suggest = new Suggest({
      search: (query, signal) => this.ask('commandSearch', {query, limit: 12}, signal),
      changed: () => this.requestUpdate(),
    });
    this.onShortcut = this.onShortcut.bind(this);
    this.onOutside = this.onOutside.bind(this);
  }

  connectedCallback() {
    super.connectedCallback();
    addEventListener('keydown', this.onShortcut);
    addEventListener('pointerdown', this.onOutside);
    this.unwatch = watchScans(code => this.scan(code));
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    removeEventListener('keydown', this.onShortcut);
    removeEventListener('pointerdown', this.onOutside);
    this.unwatch();
    clearTimeout(this.noticeTimer);
  }

  willUpdate(changed) {
    super.willUpdate(changed);
    const {notice, active, location} = this.p;
    if (active !== this.lastActive) this._groups = {}; // only the group of the new screen stays open
    this.lastActive = active;
    if (notice?.id && notice.id !== this.noticeId) {
      this.noticeId = notice.id;
      this._notice = notice;
    }
    if (location !== this.lastLocation) this._user = this._rail = false;
    this.lastLocation = location;
  }

  updated(changed) {
    super.updated(changed);
    this.place('hits', '.m-command .m-popup', '.m-command-box', {match: true});
    this.place('menu', '.m-user .m-popup', '.m-user-button', {align: 'end'});
    if (changed.has('_rail') && this._rail) this.querySelector('.m-rail a')?.focus();
    if (changed.has('_notice')) this.releaseNotice();
  }

  place(key, popup, target, options) {
    const element = this.querySelector(popup);
    this.anchored ??= {};
    if (element && !this.anchored[key]) this.anchored[key] = anchor(element, this.querySelector(target), options);
    if (!element) {
      this.anchored[key]?.();
      delete this.anchored[key];
    }
  }

  // ---- notice: it stands in the top bar, where it covers nothing of the page

  dropNotice() { this._notice = undefined; }
  keepNotice() { clearTimeout(this.noticeTimer); }
  /** A failure stays until it is read. So does a text that has made the bar higher: the page must not jump by itself. */
  releaseNotice() {
    this.keepNotice();
    if (!this._notice || toneOf(this._notice.tone) === 'bad' || this.querySelector('.m-top').offsetHeight > BAR) return;
    this.noticeTimer = setTimeout(() => this.dropNotice(), NOTICE_TIME);
  }

  /** The menu goes away once the page has read where the link leads. */
  onMenu(event) {
    if (event.target.closest('a')) setTimeout(() => { this._user = false; });
  }

  // ---- command line

  onShortcut(event) {
    const typing = event.target.closest?.('input, textarea, select, [contenteditable]');
    const wanted = (letterOf(event) === 'k' && (event.metaKey || event.ctrlKey)) || (event.key === '/' && !typing);
    if (event.key === 'Escape') {
      if (this._rail) this.closeRail();
      this._user = false;
    }
    if (!wanted || document.querySelector('dialog[open]')) return;
    event.preventDefault();
    this.querySelector('.m-command input').focus();
  }

  onCommandKey(event) {
    if (event.isComposing) return;
    if (this.suggest.key(event)) event.preventDefault();
    else if (event.key === 'Enter' && this._query) {
      event.preventDefault();
      event.target.select();
      this.suggest.whenReady(() => this.run(this.suggest.active));
    } else if (event.key === 'Enter' && this.suggest.active) {
      event.preventDefault();
      this.run(this.suggest.active);
    } else if (event.key === 'Escape') {
      event.stopPropagation();
      if (this._query) this.search('');
      else {
        this.suggest.close();
        event.target.blur();
      }
    }
  }

  search(query) {
    this._query = query;
    this.suggest.ask(query, query ? undefined : 0);
  }

  /** A code from a scanner while the cursor is nowhere. */
  scan(code) {
    if (document.querySelector('dialog[open]')) return false;
    const input = this.querySelector('.m-command input');
    input.focus();
    this.search(code);
    void this.updateComplete.then(() => input.select()); // if it leads nowhere, the next one takes its place
    this.suggest.whenReady(() => this.run(this.suggest.active));
    return true;
  }

  run(hit) {
    this._query = '';
    this.suggest.close();
    this.querySelector('.m-command input').blur();
    this.fire('onCommand', {id: hit.id});
  }

  // ---- menus

  onOutside(event) {
    if (this._user && !event.target.closest?.('.m-user')) this._user = false;
    if (this._rail && !event.target.closest?.('.m-rail, .m-rail-button')) this.closeRail();
  }
  closeRail() {
    this._rail = false;
    this.querySelector('.m-rail-button')?.focus();
  }

  render() {
    const {p} = this;
    const home = p.rail?.[0]?.location;
    return html`
      <nav class="m-rail" aria-label="업무" ?data-open=${this._rail} @click=${e => { if (e.target.closest('a')) this._rail = false; }}>
        <a class="m-brand" href=${home ? toHash(home) : '#/'}>${wordmark}</a>
        <ul>${(p.rail ?? []).map(item => this.renderStage(item))}</ul>
      </nav>
      <header class="m-top">
        <button type="button" class="m-button m-button-quiet m-rail-button" aria-expanded=${this._rail ? 'true' : 'false'}
          @click=${() => { this._rail = !this._rail; }}>${icon('menu')}<span class="m-hidden">업무 메뉴</span></button>
        ${this.renderCommand()}
        <div class="m-toasts" role="status" aria-live="polite">${this._notice ? this.renderNotice(this._notice) : nothing}</div>
        ${this.renderUser()}
      </header>
      <header class="m-letterhead" aria-hidden="true"><strong>${p.company}</strong>${p.letterhead ? html`<p>${p.letterhead}</p>` : nothing}</header>`;
  }

  renderStage(item) {
    const {active} = this.p;
    const has = entry => entry.id === active || entry.children?.some(has);
    const open = has(item);
    const count = target => (target.count ? html`<span class="m-count">${target.count}<span class="m-hidden">건</span></span>` : nothing);
    const link = (target, current, className) => html`<a class=${className} href=${toHash(target.location)} aria-current=${current ? 'page' : nothing}>
      ${target.icon ? html`<span class="m-stage-icon">${icon(target.icon)}</span>` : nothing}<span class="m-stage-label">${target.label}</span>
      ${count(target)}</a>`;
    const leaf = target => html`<li>${link(target, target.id === active, 'm-leaf')}</li>`;
    const group = (entry, isOpen = this._groups[entry.id] ?? has(entry)) => html`<li ?data-open=${isOpen}>
      <button type="button" class="m-leaf m-rail-group" aria-expanded=${isOpen ? 'true' : 'false'}
        @click=${() => { this._groups = {...this._groups, [entry.id]: !isOpen}; }}><span class="m-stage-label">${entry.label}</span>${count(entry)}${icon('down')}</button>
      ${isOpen ? html`<ul>${entry.children.map(leaf)}</ul>` : nothing}</li>`;
    return html`<li data-flow=${FLOW.includes(item.icon) ? FLOW.indexOf(item.icon) + 1 : nothing} ?data-open=${open}>
      ${link(item, item.id === active, 'm-stage')}
      ${open && item.children?.length ? html`<ul>${item.children.map(c => (c.children ? group(c) : leaf(c)))}</ul>` : nothing}</li>`;
  }

  renderCommand() {
    const {suggest} = this;
    return html`<div class="m-command" role="search">
      <label class="m-command-box">${icon('search')}
        <input type="text" role="combobox" autocomplete="off" spellcheck="false" aria-label="찾기, 이동, 새 문서" placeholder="찾기, 이동, 새 문서"
          aria-expanded=${suggest.open ? 'true' : 'false'} aria-controls=${suggest.open ? 'm-command-hits' : nothing} aria-autocomplete="list"
          aria-activedescendant=${suggest.active ? `m-command-${suggest.index}` : nothing} .value=${live(this._query)}
          @focus=${() => this.suggest.ask(this._query, 0)} @blur=${() => this.suggest.close()}
          @input=${e => this.search(e.target.value)} @keydown=${this.onCommandKey}>
        <kbd aria-hidden="true">/</kbd></label>
      ${suggest.open ? html`<div class="m-popup m-hits" popover="manual" id="m-command-hits" role="listbox" aria-label="찾은 것"
        @mousedown=${e => e.preventDefault()}>${this.renderHits()}</div>` : nothing}</div>`;
  }

  renderHits() {
    const {hits, state, index, query} = this.suggest;
    if (state === 'failed') return html`<p class="m-hits-note" role="alert">찾지 못했습니다. 연결을 확인하십시오.</p>`;
    if (state === 'loading' && !hits.length) return html`<p class="m-hits-note" role="status">찾는 중</p>`;
    if (!hits.length) return html`<p class="m-hits-note" role="status">${query ? `“${query}”에 맞는 것이 없습니다.` : '이름이나 번호를 입력하십시오.'}</p>`;
    return hits.map((h, i) => html`<div role="option" class="m-hit" id=${`m-command-${i}`} data-id=${h.id} aria-selected=${i === index ? 'true' : 'false'}
      @click=${() => this.run(h)}><span>${h.label}</span>${h.detail ? html`<small>${h.detail}</small>` : nothing}<em>${KIND[h.kind]}</em></div>`);
  }

  renderUser() {
    const {p} = this;
    return html`<div class="m-user">
      <button type="button" class="m-user-button" aria-haspopup="true" aria-expanded=${this._user ? 'true' : 'false'}
        aria-label=${`${p.user}, ${p.company}`} @click=${() => { this._user = !this._user; }}>
        ${icon('person')}<span class="m-user-name">${p.user}</span><span class="m-user-company">${p.company}</span>${icon('down')}</button>
      ${this._user ? html`<div class="m-popup m-user-menu" popover="manual" @click=${this.onMenu}>
        ${p.account ? link(p.account, '내 계정과 비밀번호', 'm-button m-button-quiet') : nothing}
        ${p.elsewhere ? html`<a class="m-button m-button-quiet" data-elsewhere href=${p.elsewhere} target="_blank" rel="noopener">${p.elsewhereLabel}</a>` : nothing}
        <fieldset><legend>화면</legend>${THEMES.map(([value, label]) => html`<label><input type="radio" name="m-theme"
          .checked=${currentTheme() === value} @change=${() => { setTheme(value); this.requestUpdate(); }}>${label}</label>`)}</fieldset>
        <button type="button" class="m-button m-button-quiet" data-logout @click=${() => { this._user = false; this.fire('onLogout'); }}>로그아웃</button>
      </div>` : nothing}</div>`;
  }

  renderNotice(notice) {
    return html`<div class="m-toast" data-tone=${toneOf(notice.tone)} @pointerenter=${this.keepNotice} @pointerleave=${this.releaseNotice}>
      ${icon(notice.tone === 'good' ? 'check' : notice.tone === 'bad' || notice.tone === 'warn' ? 'warn' : 'info')}<p>${josa(notice.text)}</p>
      <button type="button" class="m-icon-button" aria-label="알림 닫기" @click=${this.dropNotice}>${icon('close')}</button></div>`;
  }
}
