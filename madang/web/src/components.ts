import { effect, Component, ElementRef, DestroyRef, inject, input, signal, afterNextRender } from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { ComponentHostComponent, type ComponentKey } from '@a2ui/angular';
import { ButtonComponent } from '@carbon/angular/button';
import { HeaderComponent } from '@carbon/angular/ui-shell';
import { ShapeIndicatorComponent } from '@carbon/angular/shape-indicator';
import { typedBy } from './kit/keys.js';
import { LEAST, watchScans } from './kit/scan.js';
import { Suggest } from './kit/suggest.js';
import { josa } from './kit/josa.js';
import { CarbonIcon } from './icons';
import { SearchComponent } from '@carbon/angular/search';
import { MadangComponent, admin, href } from './host';

export interface BadgeValue { text: string; tone?: string }
interface RailItem { id: string; label: string; icon?: string; location?: string; count?: number; children?: RailItem[] }

@Component({
  selector: 'madang-mark',
  template: `<svg viewBox="0 0 74 34" role="img" aria-label="마당"><path class="yard" d="M3 7h17v17H3z"/>
    <path d="M27 2.5v29M27 15h6M56 5.5H41V17h15.5M63 2.5v17M63 10.5h6"/><circle cx="55" cy="26" r="5.5"/></svg>`,
})
export class Wordmark {}

const SHAPES = { neutral: 'draft', info: 'informative', good: 'stable', warn: 'cautious', bad: 'failed' } as const;
type Tone = keyof typeof SHAPES;

@Component({
  selector: 'madang-tag', imports: [ShapeIndicatorComponent],
  template: `@if (badge().text) {
    @if (onBoard()) {
      <span class="board-badge" [attr.data-tone]="tone()">
        @if (tone() !== 'neutral') {
          <cds-ng-shape-indicator aria-hidden="true" [attr.kind]="kind()" [attr.data-tone]="tone()"/>
        }
        <span>{{badge().text}}</span>
      </span>
    } @else {
      <cds-ng-shape-indicator [attr.data-tone]="tone()" [kind]="kind()" [attr.kind]="kind()" [label]="badge().text"/>
    }
  }`,
})
export class ToneTag {
  readonly badge = input.required<BadgeValue>();
  readonly onBoard = input(false);
  tone(): Tone {
    const tone = this.badge().tone;
    return tone && Object.hasOwn(SHAPES,tone) ? tone as Tone : 'neutral';
  }
  kind() { return SHAPES[this.tone()]; }
}

@Component({
  selector: 'madang-badge', imports: [ToneTag],
  template: `<madang-tag [badge]="{text: value('text', ''), tone: value('tone', 'neutral')}"/>`,
})
export class Badge extends MadangComponent {}

@Component({
  selector: 'madang-layout', imports: [ComponentHostComponent, NgTemplateOutlet],
  template: `
    @if (home()) {
      <div class="today-layout" [class.stats-only]="!homeNodes('work').length">
        <div class="today-head"><ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: homeNodes('head')}"/></div>
        @if (homeNodes('work'); as work) {
          @if (work.length) {
            <div class="today-work"><ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: work}"/></div>
          }
        }
        <div class="today-stats"><ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: homeNodes('stats')}"/></div>
      </div>
    } @else if (editLayout()) {
      <div class="edit-layout">
        <div class="edit-body"><ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: editNodes(false)}"/></div>
        <ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: editNodes(true)}"/>
      </div>
    } @else if (documentLayout()) {
      <ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: documentNodes(false)}"/>
      <div class="document-grid">
        <ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: documentNodes(true)}"/>
      </div>
    } @else if (row()) {
      <div class="content-row" [attr.data-align]="value('align','')" [attr.data-justify]="value('justify','')">
        <ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: children()}"/>
      </div>
    } @else {
      <ng-container [ngTemplateOutlet]="nodes" [ngTemplateOutletContext]="{$implicit: children()}"/>
    }
    <ng-template #nodes let-children>
      @for (child of children; track $index) {
        <a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/>
      }
    </ng-template>`,
})
export class Layout extends MadangComponent {
  children() { return this.value<ComponentKey[]>('children',[]); }
  home() { return this.surfaceId() === 'main' && this.componentId() === 'root' && this.host.location() === 'home'; }
  editLayout() {
    return this.surfaceId() === 'main' && this.componentId() === 'root' && this.host.editing();
  }
  editNodes(bar: boolean) {
    return this.children().filter(child => (this.model(child)?.type === 'ActionBar') === bar);
  }
  documentLayout() {
    if (this.surfaceId() !== 'main' || this.componentId() !== 'root') return false;
    const types = this.children().map(child => this.model(child)?.type);
    return types.includes('FlowStrip') && types.includes('Split');
  }
  documentNodes(body: boolean) {
    return this.children().filter(child => ['FlowStrip','Split'].includes(this.model(child)?.type ?? '') === body);
  }
  row() { return this.model(this.componentId())?.type === 'Row'; }
  model(child: ComponentKey) {
    return this.host.surface(this.surfaceId())?.componentsModel.get(typeof child === 'string' ? child : child.id);
  }
  homeNodes(group: 'head'|'work'|'stats') {
    return this.children().filter(child => {
      const model = this.model(child);
      if (model?.type === 'PageHeader' || model?.type === 'PeriodBar') return group === 'head';
      const children = model?.properties['children'];
      const stat = model?.type === 'StatTile' || model?.type === 'Chart' || (Array.isArray(children) &&
        children.length > 0 && children.every(id => typeof id === 'string' && this.model(id)?.type === 'StatTile'));
      return group === (stat ? 'stats' : 'work');
    });
  }
}

@Component({ selector: 'madang-text', template: `<p class="content-text" [class.caption]="value('variant','') === 'caption'">{{value('text','')}}</p>` })
export class Text extends MadangComponent {}

@Component({
  selector: 'madang-notice', imports: [ComponentHostComponent, CarbonIcon],
  template: `@if (value('text','') || value('title','')) {
    <section class="notice document-notice" [attr.data-tone]="value('tone','info')"
      [attr.role]="value('tone','') === 'warn' || value('tone','') === 'bad' ? 'alert' : 'status'">
      <madang-icon class="notice-icon" [name]="indicator().icon"/>
      <p><span class="sr-only">{{indicator().label}}. </span>@if (value('title','')) {<strong>{{value('title','')}}</strong> }
          {{words(value('text',''))}}</p>
      @if (actions().length) {
        <div class="notice-actions">
          @for (action of actions(); track $index) {
            <a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="action"/>
          }
        </div>
      }
    </section>
  }`,
})
export class Notice extends MadangComponent {
  readonly words = josa;
  actions() { return this.value<ComponentKey[]>('actions',[]); }
  indicator() {
    switch (this.value<string>('tone','info')) {
      case 'warn': return {icon:'warning',label:'경고'};
      case 'bad': return {icon:'error',label:'오류'};
      case 'good': return {icon:'check',label:'완료'};
      default: return {icon:'information',label:'정보'};
    }
  }
}

@Component({
  selector: 'madang-action',
  template: `<button type="button" class="madang-button" [class.blocked-action]="blocked()"
      [attr.data-kind]="kind()" [attr.data-primary]="kind() === 'primary' ? '' : null"
      [attr.role]="inMenu() ? 'menuitem' : null" [attr.tabindex]="inMenu() ? -1 : null"
      [attr.aria-disabled]="blocked() || pending()" [attr.aria-describedby]="reason() ? id('-reason') : null"
      (click)="press(confirm,$event)">{{value('label','실행')}}</button>
    @if (reason()) {<span class="action-reason" [id]="id('-reason')">{{reason()}}</span>}
    <dialog #confirm class="confirmation" [attr.aria-labelledby]="id('-confirm')" (close)="finishConfirmation(confirm)">
      <header><h2 [id]="id('-confirm')">행동 확인</h2></header>
      <p>{{value('confirm','')}}</p><div class="dialog-actions">
        <button type="button" class="madang-button" (click)="confirm.close()">돌아가기</button>
        <button type="button" class="madang-button" [attr.data-kind]="actionKind() === 'danger' ? 'danger' : 'primary'"
          [attr.aria-disabled]="blocked() || pending()" (click)="accept(confirm,$event)">{{confirmLabel()}}</button>
      </div>
    </dialog>`,
})
export class ActionButton extends MadangComponent {
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private moved?: HTMLDialogElement;
  private opener?: HTMLElement;
  constructor() {
    super();
    inject(DestroyRef).onDestroy(() => this.moved?.remove());
  }
  inMenu() { return !!this.element.closest('[role="menu"]'); }
  actionKind() {
    const kind = this.value<string>('variant','');
    return kind === 'primary' || kind === 'danger' ? kind : kind === 'quiet' ? 'ghost' : 'tertiary';
  }
  kind() {
    const slot = this.element.closest<HTMLElement>('[data-header-action]')?.dataset['headerAction'];
    if (slot === 'primary') return 'primary';
    const kind = this.actionKind();
    return slot && kind === 'primary' ? 'tertiary' : kind;
  }
  blocked() {
    return this.value('disabled', false) || !this.value('isValid', true) ||
      (this.surfaceId() === 'dialog' && this.actionName('action') === 'dialog.submit' && this.host.waitingForDownload());
  }
  confirmLabel() {
    const label = this.value('label','실행');
    return label === '취소' ? '취소하기' : label;
  }
  reason() { return this.blocked() ? this.value('reason','') : ''; }
  press(confirm: HTMLDialogElement, event: Event) {
    if (this.blocked() || this.pending() || confirm.open) return;
    this.element.dispatchEvent(new Event('madang-action-invoke', {bubbles:true}));
    if (this.value('confirm','')) {
      this.opener = document.activeElement as HTMLElement;
      if (this.inMenu()) {
        // A menu action closes the menu before the independent modal opens.
        document.body.append(confirm);
        this.moved = confirm;
      }
      confirm.showModal();
    } else void this.fire('action',{},event.isTrusted);
  }
  accept(confirm: HTMLDialogElement, event: Event) {
    if (this.blocked() || this.pending()) return;
    confirm.close();
    void this.fire('action',{},event.isTrusted);
  }
  finishConfirmation(confirm: HTMLDialogElement) {
    if (this.moved === confirm) {
      this.element.append(confirm);
      this.moved = undefined;
    }
    if (this.opener?.isConnected) this.opener.focus({preventScroll:true});
    this.opener = undefined;
  }
}

@Component({
  selector: 'madang-dialog', imports: [ComponentHostComponent, CarbonIcon],
  template: `<dialog class="confirmation server-dialog" [attr.data-size]="value('size','medium')" [attr.aria-labelledby]="id('-title')"
    (cancel)="close($any($event))" (keydown)="enter($event)" (madang-download-ready)="acceptDownload()">
    <header><h2 [id]="id('-title')">{{value('title','알림')}}</h2>
      <button class="dialog-close" type="button" aria-label="닫기" (click)="close()"><madang-icon name="close"/></button>
    </header>
    <div class="dialog-body">
      @if (value('note','')) {<p class="dialog-note">{{value('note','')}}</p>}
      @if (child(); as child) {<a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/>}
    </div>
    <footer class="dialog-actions">
      @for (item of actions(); track $index) {
        <a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="item"/>
      }
    </footer>
  </dialog>`,
})
export class Dialog extends MadangComponent {
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly opener = this.host.dialogOpener();
  private frame?: number;
  private focusFrame?: number;
  child() { return this.value<ComponentKey | null>('child',null); }
  actions() { return this.value<ComponentKey[]>('actions',[]); }
  constructor() {
    super();
    afterNextRender(() => {
      const dialog = this.dialog();
      if (!dialog?.isConnected || dialog.open) return;
      dialog.showModal();
      this.focusFrame = requestAnimationFrame(() => {
        if (!dialog.open) return;
        const field = dialog.querySelector<HTMLElement>('.dialog-body :is(input, select, textarea):not(:disabled)');
        const active = document.activeElement;
        if (!dialog.contains(active) || active === dialog || active?.matches('header button')) {
          (field ?? this.primary() ?? dialog.querySelector<HTMLElement>('header button'))?.focus();
        }
      });
    });
    inject(DestroyRef).onDestroy(() => {
      if (this.frame !== undefined) cancelAnimationFrame(this.frame);
      if (this.focusFrame !== undefined) cancelAnimationFrame(this.focusFrame);
      this.dialog()?.close();
      this.restore();
      requestAnimationFrame(() => {
        if (!document.querySelector('dialog[open]') &&
            (document.activeElement === document.body || document.activeElement?.matches('main'))) this.restore();
      });
    });
  }
  dialog() { return this.element.querySelector('dialog'); }
  primary() { return this.element.querySelector<HTMLButtonElement>('footer button[data-primary]'); }
  close(event?: Event) {
    event?.preventDefault();
    this.host.cancelDownload();
    this.dialog()?.dispatchEvent(new Event('madang-dialog-close'));
    if (this.frame !== undefined) cancelAnimationFrame(this.frame);
    this.dialog()?.close();
    this.restore();
    void this.fire('onClose');
  }
  restore() {
    const opener = this.opener();
    if (opener) opener.focus({preventScroll:true});
    else if (document.activeElement === document.body) document.getElementById('main')?.focus({preventScroll:true});
  }
  enter(event: KeyboardEvent) {
    if (event.key !== 'Enter' || event.isComposing || event.defaultPrevented ||
        !(event.target instanceof HTMLInputElement) || ['checkbox','file'].includes(event.target.type) ||
        event.target.closest('madang-record, form')) return;
    const button = this.primary();
    if (button) {
      event.preventDefault();
      if (event.target.closest('madang-lines')) { button.focus(); return; }
      event.target.blur();
      event.target.focus({preventScroll:true});
      button.click();
    }
  }
  acceptDownload() {
    if (this.frame !== undefined) cancelAnimationFrame(this.frame);
    this.frame = requestAnimationFrame(() => {
      if (this.dialog()?.open && this.host.mayDownload() && !this.host.waitingForDownload()) this.primary()?.click();
    });
  }
}

@Component({
  selector: 'madang-login', imports: [Wordmark, CarbonIcon],
  template: `<form class="login" novalidate (submit)="submit($event, login, password)">
    <header class="login-head">
      <div class="login-brand"><madang-mark/> <span>{{admin ? '관리 창구' : '업무 창구'}}</span></div>
      <h1>로그인</h1>
      @if (value('company','')) {<p>{{value('company','')}}</p>}
    </header>
    <div class="login-fields">
      <div class="login-field">
        <label for="login">계정</label><input #login class="cds--text-input" id="login" name="login"
          autocomplete="username" autocapitalize="none" spellcheck="false" aria-describedby="login-error">
      </div>
      <div class="login-field">
        <label for="password">비밀번호</label><input #password class="cds--text-input" id="password" name="password"
          type="password" autocomplete="current-password" aria-describedby="login-error">
      </div>
      <p role="alert" id="login-error">{{missing() || value('error','')}}</p>
    </div>
    <button class="login-submit madang-button" data-kind="primary" type="submit" [attr.aria-disabled]="pending()">
      <span>{{pending() ? '확인하는 중' : '로그인'}}</span><madang-icon name="next"/>
    </button>
  </form>`,
})
export class Login extends MadangComponent {
  readonly admin = admin;
  readonly missing = signal('');
  constructor() {
    super();
    const el = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    afterNextRender(() => el.querySelector('input')?.focus());
  }
  submit(event: Event, login: HTMLInputElement, password: HTMLInputElement) {
    event.preventDefault();
    if (this.pending()) return;
    this.missing.set('');
    if (!login.value.trim()) { this.missing.set('계정을 입력하십시오.'); login.focus(); return; }
    if (!password.value) { this.missing.set('비밀번호를 입력하십시오.'); password.focus(); return; }
    const context = { login: login.value.trim(), password: password.value };
    password.value = '';
    password.focus();
    void this.fire('onLogin', context);
  }
}

@Component({
  selector: 'madang-page-header', imports: [ComponentHostComponent, ToneTag, CarbonIcon],
  template: `@if (crumbs().length) {
    <nav class="doc-crumbs" aria-label="상위 화면">
      @for (crumb of crumbs(); track crumb.location) {
        <a [href]="href(crumb.location)" (click)="host.follow($event,crumb.location,true)"><madang-icon name="back"/>{{crumb.label}}</a>
      }
    </nav>
  }
  <header class="page-head" [class.document-head]="value('kind','') || value('amount','') || facts().length">
    <div>
      <div class="title-line"><h1>@if (value('kind','')) {<span>{{value('kind','')}} </span>}{{value('title','')}}</h1>
        @if (badge(); as badge) {<madang-tag [badge]="badge"/>}</div>
      @if (value('note','')) {<p class="page-note">{{value('note','')}}</p>}
    </div>
    @if (actions().length || primary()) {
      <div class="page-actions">
        @for (child of inline(); track child) {
          <div data-header-action="secondary"><a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/></div>
        }
        @if (overflow().length) {
          <div class="more-actions" (focusout)="leaveMenu($event)" (document:pointerdown)="outsideMenu($event)">
            <button #trigger type="button" class="madang-button" aria-haspopup="menu" [attr.aria-expanded]="menuOpen()"
              [attr.aria-controls]="id('-more-menu')" (click)="toggleMenu(trigger)" (keydown)="triggerKey($event,trigger)">
              더 보기 <madang-icon name="down"/>
            </button>
            <div class="more-menu" role="menu" aria-label="더 보기" [id]="id('-more-menu')" [hidden]="!menuOpen()"
              (keydown)="menuKey($event,trigger)" (madang-action-invoke)="closeMenu(trigger)">
              @for (child of overflow(); track child; let first = $first) {
                @if (danger(child) && (first || !danger(overflow()[$index-1]))) {
                  <div role="separator"></div>
                }
                <div role="presentation" data-header-action="menu">
                  <a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/>
                </div>
              }
            </div>
          </div>
        }
        @if (primary(); as child) {
          <div data-header-action="primary"><a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/></div>
        }
      </div>
    }
    @if (value('amount','') || facts().length) {
      <dl class="doc-facts">
        @if (value('amount','')) {<div class="doc-amount"><dt>{{value('amountLabel','합계')}}</dt><dd>{{value('amount','')}}</dd></div>}
        @for (fact of facts(); track $index) {
          <div><dt>{{fact.label}}</dt><dd>
            @if (fact.location; as to) {<a [href]="href(to)" (click)="host.follow($event,to)">{{fact.value}}</a>}
            @else { {{fact.value}} }
          </dd></div>
        }
      </dl>
    }
  </header>`,
})
export class PageHeader extends MadangComponent {
  readonly href = href;
  readonly menuOpen = signal(false);
  private readonly narrow = signal(false);
  private focusFrame?: number;

  constructor() {
    super();
    const media = matchMedia('(max-width: 590px)');
    this.narrow.set(media.matches);
    const resize = (event: MediaQueryListEvent) => {
      this.menuOpen.set(false);
      this.narrow.set(event.matches);
    };
    media.addEventListener('change', resize);
    inject(DestroyRef).onDestroy(() => {
      media.removeEventListener('change', resize);
      if (this.focusFrame !== undefined) cancelAnimationFrame(this.focusFrame);
    });
  }
  actions() { return this.value<ComponentKey[]>('actions',[]); }
  private childId(child: ComponentKey) { return typeof child === 'string' ? child : child.id; }
  danger(child: ComponentKey) {
    return this.host.surface(this.surfaceId())?.componentsModel.get(this.childId(child))?.properties['variant'] === 'danger';
  }
  private secondary() {
    const primary = this.primary();
    return this.actions().filter(child => !primary || this.childId(child) !== this.childId(primary));
  }
  inline() {
    const actions = this.secondary();
    return this.narrow() ? [] : actions.length <= 3 ? actions : actions.slice(0,2);
  }
  overflow() {
    const remaining = this.secondary().slice(this.inline().length);
    return [...remaining.filter(child => !this.danger(child)), ...remaining.filter(child => this.danger(child))];
  }
  primary() { return this.value<ComponentKey | null>('primary',null); }

  private menuItems(trigger: HTMLButtonElement) {
    return [...(trigger.parentElement?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
  }
  openMenu(trigger: HTMLButtonElement, last = false) {
    this.menuOpen.set(true);
    if (this.focusFrame !== undefined) cancelAnimationFrame(this.focusFrame);
    this.focusFrame = requestAnimationFrame(() => {
      if (this.menuOpen()) this.menuItems(trigger).at(last ? -1 : 0)?.focus();
    });
  }
  closeMenu(trigger?: HTMLButtonElement) {
    this.menuOpen.set(false);
    trigger?.focus({preventScroll:true});
  }
  toggleMenu(trigger: HTMLButtonElement) {
    if (this.menuOpen()) this.closeMenu(trigger);
    else this.openMenu(trigger);
  }
  triggerKey(event: KeyboardEvent, trigger: HTMLButtonElement) {
    if (event.key === 'Escape' && this.menuOpen()) {
      event.preventDefault();
      this.closeMenu(trigger);
      return;
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    this.openMenu(trigger,event.key === 'ArrowUp');
  }
  menuKey(event: KeyboardEvent, trigger: HTMLButtonElement) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      this.closeMenu(trigger);
      return;
    }
    if (!['ArrowUp','ArrowDown','Home','End'].includes(event.key)) return;
    event.preventDefault();
    const items = this.menuItems(trigger);
    if (!items.length) return;
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? items.length-1 :
      (at + items.length + (event.key === 'ArrowDown' ? 1 : -1)) % items.length;
    items[next].focus();
  }
  leaveMenu(event: FocusEvent) {
    if (!(event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) this.closeMenu();
  }
  outsideMenu(event: PointerEvent) {
    if (this.menuOpen() && !(event.target as Element | null)?.closest('.more-actions')) this.closeMenu();
  }
  crumbs() { return this.value<{location:string;label:string}[]>('crumbs', []); }
  badge() { return this.value<BadgeValue | null>('badge',null); }
  facts() { return this.value<{label:string;value:string;location?:string}[]>('facts',[]); }
}

type Hit = { id: string; label: string; detail?: string; kind?: string };

@Component({
  selector: 'madang-shell', imports: [HeaderComponent, SearchComponent, ButtonComponent, Wordmark, CarbonIcon, NgTemplateOutlet],
  template: `<div class="shell-header"><cds-ng-header class="top" aria-label="마당">
    <div class="top-inner">
      <button class="menu-toggle" type="button" aria-label="창구 메뉴" (click)="menu.showModal()"><madang-icon name="menu"/></button>
      <a class="brand" href="#/home" (click)="host.follow($event,'home')">
        <madang-mark/><span>{{admin ? '관리 창구' : '업무 창구'}}</span>
      </a>
      <div class="command" (focusout)="leaveCommand($event)">
        <cds-ng-search size="sm" labelText="찾기, 이동, 새 문서" placeholder="찾기, 이동, 새 문서"
          closeButtonLabelText="지우기" [value]="query()" (searchInput)="startSearch($event.detail.value)"
          (focusin)="openCommand()" (keydown)="commandKey($event)"/>
        @if (!query()) {<kbd aria-hidden="true">/</kbd>}
        @if (commandOpen()) {
          <div class="command-hits" (mousedown)="$event.preventDefault()">
            <div id="command-results" role="listbox" aria-label="찾은 항목">
              @for (hit of hits(); track hit.id; let i = $index) {
                <div role="option" [id]="'command-option-' + i" [attr.aria-selected]="activeHit() === i"
                  (click)="run(hit.id)"><span><strong>{{hit.label}}</strong>
                  @if (hit.detail) {<small>{{hit.detail}}</small>}</span><small>{{kindLabels[hit.kind || '']}}</small></div>
              }
            </div>
            @if (searchError()) {<p role="status">{{searchError()}}</p>}
          </div>
        }
      </div>
      <details #account class="account" (keydown.escape)="closeAccount(account,$event)">
        <summary><madang-icon name="user"/><strong>{{value('user','사용자')}}</strong>
          <span class="account-company">{{value('company','')}}</span><madang-icon class="account-chevron" name="down"/></summary>
        <div>
          @if (value('account',''); as own) {
            <a class="account-link" [href]="href(own)" (click)="host.follow($event,own); account.open = false">내 계정과 비밀번호</a>
          }
          <label>화면 <select [value]="theme()" (change)="changeTheme($any($event.target).value)">
            <option value="system">시스템 설정</option><option value="light">밝게</option><option value="dark">어둡게</option>
          </select></label>
          <cds-ng-button size="sm" kind="ghost" data-logout (click)="account.open = false; fire('onLogout')">로그아웃</cds-ng-button>
        </div>
      </details>
    </div>
  </cds-ng-header>
    @if (notice(); as notice) {
      <div class="shell-notice notice" [attr.data-tone]="notice.tone" [attr.data-compact]="notice.text.length <= 30 ? '' : null" (pointerenter)="holdNotice()" (pointerleave)="releaseNotice(notice)">
        <p role="status">{{notice.text}}</p>
        <button type="button" class="madang-button" data-kind="ghost" aria-label="알림 닫기" (click)="host.dismissNotice()">
          <madang-icon name="close"/>
        </button>
      </div>
    }
  </div>
  <nav class="rail" [attr.aria-label]="admin ? '관리 창구 메뉴' : '업무 창구 메뉴'">
    <ng-container [ngTemplateOutlet]="links"/>
  </nav>
  <dialog #menu class="mobile-menu" aria-label="창구 메뉴">
    <button type="button" class="madang-button" data-kind="ghost" (click)="menu.close()">메뉴 닫기</button>
    <nav aria-label="창구 메뉴" (click)="chooseInDrawer($event,menu)"><ng-container [ngTemplateOutlet]="links"/></nav>
  </dialog>
  <ng-template #links>
    <ul>
      @for (item of rail(); track item.id) {
        <li class="rail-stage" [class.flow-stage]="isFlow(item.icon)" [class.rail-reference]="item.icon === 'base'">
          <ng-container [ngTemplateOutlet]="railEntry" [ngTemplateOutletContext]="{$implicit:item,root:true}"/>
        </li>
      }
    </ul>
  </ng-template>
  <ng-template #railEntry let-item let-root="root">
    @if (item.location; as to) {
      <a [href]="href(to)" (click)="host.follow($event,to)" [attr.aria-current]="active(item) ? 'page' : null">
        @if (item.icon) {<madang-icon [name]="item.icon"/>}<span>{{item.label}}</span>
        @if (item.count) {<small>{{item.count}}</small>}
      </a>
    } @else if (item.children?.length) {
      <button class="rail-group" type="button" [attr.aria-expanded]="groupOpen(item)" (click)="toggleGroup(item)">
        <span>{{item.label}}</span>@if (item.count) {<small>{{item.count}}</small>}<madang-icon name="down"/>
      </button>
    } @else {<span>{{item.label}}</span>}
    @if (item.children?.length && (root && item.location ? branch(item) : groupOpen(item))) {
      <ul>
        @for (child of item.children; track child.id) {
          <li><ng-container [ngTemplateOutlet]="railEntry" [ngTemplateOutletContext]="{$implicit:child,root:false}"/></li>
        }
      </ul>
    }
  </ng-template>
  <div class="print-letterhead" aria-hidden="true"><strong>{{value('company','')}}</strong><p>{{value('letterhead','')}}</p></div>
`,
})
export class Shell extends MadangComponent {
  private noticeTimer?: ReturnType<typeof setTimeout>;
  readonly admin = admin;
  readonly href = href;
  readonly query = signal('');
  readonly hits = signal<Hit[]>([]);
  readonly searchError = signal('');
  readonly activeHit = signal(-1);
  readonly commandOpen = signal(false);
  readonly kindLabels: Record<string,string> = {record:'열기',go:'이동',new:'만들기'};
  private scanKeys = '';
  private scanChanged = false;
  private scanLast = 0;
  private scanTimer?: ReturnType<typeof setTimeout>;
  private readonly groups = signal<{active: string; values: Record<string,boolean>}>({active:'',values:{}});
  readonly theme = signal(document.documentElement.dataset['theme'] || 'system');
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly suggest = new Suggest({
    search: (query: string, signal: AbortSignal) => this.ask<Hit>('commandSearch',{query,limit:12},signal),
    changed: () => {
      const suggest = this.suggest;
      this.hits.set([...suggest.hits] as Hit[]);
      this.activeHit.set(suggest.index);
      this.commandOpen.set(suggest.open);
      this.searchError.set(suggest.state === 'failed' ? '찾지 못했습니다. 다시 시도하십시오.' :
        suggest.state === 'loading' && !suggest.hits.length ? '찾는 중입니다.' :
        suggest.state === 'ready' && !suggest.hits.length ? (this.query() ? '“'+this.query()+'”에 일치하는 항목이 없습니다.' : '이름이나 번호를 입력하십시오.') : '');
      this.syncCommandAria();
    },
  });
  constructor() {
    super();
    effect(() => {
      this.host.location();
      const account = this.element.querySelector<HTMLDetailsElement>('.account');
      if (account) account.open = false;
      this.element.querySelector<HTMLDialogElement>('.mobile-menu[open]')?.close();
      this.suggest.close();
    });
    effect(() => this.groups.set({active:this.value('active',''),values:{}}));
    effect(() => {
      this.holdNotice();
      const notice = this.notice();
      if (notice) this.releaseNotice(notice);
    });
    const shortcut = (event: KeyboardEvent) => {
      if (event.isComposing || document.querySelector('dialog[open]')) return;
      const target = event.composedPath()[0];
      const typing = target instanceof HTMLElement && !!target.closest('input, textarea, select, [contenteditable="true"]');
      if ((event.key === '/' && !typing && !event.ctrlKey && !event.metaKey && !event.altKey) ||
          (event.key.toLowerCase() === 'k' && (event.ctrlKey || event.metaKey))) {
        const input = this.commandInput();
        if (input) { event.preventDefault(); input.focus(); }
      }
    };
    window.addEventListener('keydown',shortcut);
    const stopScanning = watchScans((code: string) => {
      const input = this.commandInput();
      if (!input || document.querySelector('dialog[open], .editable-lines[data-has-codes]') ||
          input === (input.getRootNode() as ShadowRoot).activeElement) return false;
      input.focus();
      this.startSearch(code);
      this.suggest.whenReady(() => this.run((this.suggest.active as Hit).id));
      return true;
    });
    inject(DestroyRef).onDestroy(() => {
      stopScanning();
      clearTimeout(this.scanTimer);
      this.holdNotice();
      window.removeEventListener('keydown',shortcut);
      this.suggest.close();
    });
  }
  holdNotice() { clearTimeout(this.noticeTimer); }
  releaseNotice(notice: BadgeValue) {
    this.holdNotice();
    if (notice.tone !== 'bad' && notice.text.length <= 44) this.noticeTimer = setTimeout(() => this.host.dismissNotice(),6000);
  }
  notice() {
    const notice = this.value<(BadgeValue & {id?: string}) | null>('notice',null);
    return notice?.text && (!notice.id || this.host.dismissedNotice() !== notice.id) ? notice : null;
  }
  rail() { return this.value<RailItem[]>('rail',[]); }
  isFlow(icon?: string) { return !!icon && ['lead','sale','purchase','stock','ledger'].includes(icon); }
  active(item: RailItem) { return this.value('active','') === item.id; }
  branch(item: RailItem): boolean { return this.active(item) || !!item.children?.some(child => this.branch(child)); }
  groupOpen(item: RailItem) {
    const state = this.groups();
    return (state.active === this.value('active','') ? state.values[item.id] : undefined) ?? this.branch(item);
  }
  toggleGroup(item: RailItem) {
    const active = this.value('active','');
    const state = this.groups();
    this.groups.set({active,values:{...(state.active === active ? state.values : {}),[item.id]:!this.groupOpen(item)}});
  }
  chooseInDrawer(event: MouseEvent, menu: HTMLDialogElement) {
    if (event.defaultPrevented && (event.target as Element).closest('a')) menu.close();
  }
  closeAccount(account: HTMLDetailsElement, event: Event) {
    if (!account.open) return;
    event.stopPropagation();
    account.open = false;
    account.querySelector('summary')?.focus();
  }
  changeTheme(theme: string) {
    this.theme.set(theme);
    document.documentElement.dataset['theme'] = theme;
    try { localStorage.setItem('madang.theme', theme); } catch { /* not persisted */ }
  }
  commandInput() { return this.element.querySelector('.command cds-ng-search')?.shadowRoot?.querySelector('input'); }
  private syncCommandAria() {
    const input = this.commandInput();
    if (!input) return;
    input.setAttribute('role','combobox');
    input.setAttribute('aria-autocomplete','list');
    input.setAttribute('aria-expanded',String(this.commandOpen()));
    if (this.commandOpen()) input.setAttribute('aria-controls','command-results');
    else input.removeAttribute('aria-controls');
    if (this.commandOpen() && this.activeHit() >= 0) input.setAttribute('aria-activedescendant',`command-option-${this.activeHit()}`);
    else input.removeAttribute('aria-activedescendant');
  }
  openCommand() { if (!this.suggest.open) this.suggest.ask(this.query(),0); }
  leaveCommand(event: FocusEvent) {
    if (!(event.relatedTarget instanceof Node) || !this.element.querySelector('.command')?.contains(event.relatedTarget)) {
      this.suggest.close();
    }
  }
  /** Window-level scan recovery cannot see the input inside Carbon's shadow root. */
  private recoverCommandScan(event: KeyboardEvent) {
    if (event.code.startsWith('Shift')) return false;
    if (event.timeStamp - this.scanLast > 50) {
      this.scanKeys = '';
      this.scanChanged = false;
    }
    this.scanLast = event.timeStamp;
    if ([event.key,event.code].some(key => key === 'Enter' || key === 'NumpadEnter')) {
      const code = this.scanKeys;
      const recovered = this.scanChanged;
      this.scanKeys = '';
      this.scanChanged = false;
      if (this.scanTimer !== undefined || (recovered && code.length >= LEAST && /[\d-]/.test(code))) {
        event.preventDefault();
        if (this.scanTimer === undefined) this.scanTimer = setTimeout(() => {
          this.scanTimer = undefined;
          if (this.commandInput() !== (this.commandInput()?.getRootNode() as ShadowRoot | undefined)?.activeElement) return;
          this.startSearch(code);
          this.suggest.whenReady(() => this.run((this.suggest.active as Hit).id));
        },60);
        return true;
      }
      return false;
    }
    const key = event.metaKey || event.ctrlKey || event.altKey ? undefined : typedBy(event);
    if (key) {
      this.scanKeys += key;
      this.scanChanged ||= event.key !== key;
    } else {
      this.scanKeys = '';
      this.scanChanged = false;
    }
    return false;
  }
  commandKey(event: Event) {
    const key = event as KeyboardEvent;
    if (this.recoverCommandScan(key) || key.isComposing) return;
    if (this.suggest.key(key)) key.preventDefault();
    else if (key.key === 'Enter' && this.suggest.open) {
      key.preventDefault();
      this.suggest.whenReady(() => this.run((this.suggest.active as Hit).id));
    } else if (key.key === 'Escape') {
      key.preventDefault(); key.stopPropagation();
      if (this.query()) this.startSearch('');
      else { this.suggest.close(); this.commandInput()?.blur(); }
    }
  }
  run(id: string) {
    this.query.set('');
    this.suggest.close();
    this.commandInput()?.blur();
    void this.fire('onCommand',{id});
  }
  startSearch(query: string) { this.query.set(query); this.suggest.ask(query,query ? undefined : 0); }
}
