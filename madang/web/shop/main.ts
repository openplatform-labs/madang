// The shop drawn by A2UI: the front says which parts there are and what is in them. Here are only the parts and the mail.
import {Component, Directive, Injectable, Injector, inject, signal} from '@angular/core';
import {bootstrapApplication} from '@angular/platform-browser';
import {A2uiRendererService, CatalogComponent, ComponentHostComponent, SurfaceComponent, createComponentImplementation, provideA2Ui, type AngularCatalog, type AngularCatalogComponent, type BoundProperty, type ComponentKey} from '@a2ui/angular';
import {Catalog, DataContext, copyLoadedDefinition, type ComponentApi, type ProcessableMessage} from '@a2ui/web_core';
import definition from './catalog.json';
import {Transport} from '../src/host/transport.js';
import * as parts from './parts';

/** What outlives the page, in this tab only: the basket, the cart that it is in at the server, and whose it is. */
const KEPT = 'madang.shop';
const kept = (): unknown => JSON.parse(sessionStorage.getItem(KEPT) ?? '{}');

type Outbound = {version: '1.0'; action?: {name: string; surfaceId: string; sourceComponentId: string; context: Record<string, unknown>}; error?: unknown};

@Injectable({providedIn: 'root'})
class Host {
  readonly processor = inject(A2uiRendererService).processor;
  readonly view = signal<number[]>([]);
  readonly waiting = signal(0);
  readonly broken = signal(false);
  private revision = 0;
  private readonly transport = new Transport({
    url: '/a2ui',
    metadata: () => {
      const data = this.processor.getRendererDataModel('1.0');
      return data ? {a2uiRendererDataModel: data} : {kept: kept()};
    },
    applyReply: async (messages: ProcessableMessage[], _: unknown, message?: Outbound) => this.apply(messages, message),
    onStatus: (status?: {waiting: boolean}) => this.broken.set(!!status),
    onItem: (_: unknown, state: string) => this.waiting.update(count => count + (state === 'busy' ? 1 : -1)),
  });
  main() { return this.processor.model.getSurface('main'); }
  private wanted() { return window.location.hash.slice(2) || 'goods'; }
  start() {
    window.addEventListener('hashchange', () => {
      if (this.wanted() !== this.main()?.dataModel.get('/location')) this.open(this.wanted());
    });
    this.open(this.wanted());
  }
  private open(location: string) {
    this.dispatch({version: '1.0', action: {name: 'nav.open', surfaceId: 'main', sourceComponentId: 'root', context: {location}}});
  }
  dispatch(message: Outbound) {
    if (message.error) { console.error('A2UI', message.error); return; }
    this.transport.send(message);
  }
  retry() { void this.transport.retry(); }
  private apply(messages: ProcessableMessage[], message?: Outbound) {
    const before = this.main();
    for (const it of messages) if (!('deleteSurface' in it) || this.main()) this.processor.processMessages([it]);
    const main = this.main();
    if (main === before) return;
    this.view.set(main ? [++this.revision] : []);
    this.keep();
    if (message?.action) setTimeout(() => { window.scrollTo(0, 0); document.querySelector('main')?.focus({preventScroll: true}); });
    const at = main?.dataModel.get('/location');
    if (typeof at !== 'string') return;
    // Whoever had to log in first goes on to where they wanted to be.
    const wanted = this.wanted(), name = message?.action?.name;
    if (name === 'auth.login' && wanted !== at && wanted !== 'login') this.open(wanted);
    else if (wanted !== at) history[name && /^(order|approval|quote)\./.test(name) ? 'pushState' : 'replaceState'](null, '', `#/${at}`);
  }
  keep() {
    const data = this.main()?.dataModel;
    if (data) sessionStorage.setItem(KEPT, JSON.stringify({basket: data.get('/basket'), cart: data.get('/cart'), owner: data.get('/owner')}));
  }
}

@Directive()
abstract class Part extends CatalogComponent<ComponentApi> {
  readonly host = inject(Host);
  private bound(name: string): BoundProperty | undefined { return (this.props() as Record<string, BoundProperty>)[name]; }
  value<T>(name: string, fallback: T): T { const value = this.bound(name)?.value(); return value === undefined || value === null ? fallback : value as T; }
  write(name: string, value: unknown) { this.bound(name)?.onUpdate(value); this.host.keep(); }
  async fire(name: string, adds: Record<string, unknown> = {}) {
    const surface = this.host.main(), id = this.componentId();
    const raw = surface?.componentsModel.get(id)?.properties[name];
    if (!surface || !raw || typeof raw !== 'object') return;
    const resolved = await new DataContext(surface, this.dataContextPath()).resolveAction(raw as Record<string, unknown>, {userActivation: true});
    const event = (resolved as {event?: {name: string; context?: Record<string, unknown>}} | undefined)?.event;
    if (event && surface === this.host.main()) await surface.dispatchAction({event: {...event, context: {...event.context, ...adds}}}, id);
  }
}
const nodes = `@for (child of value('children', none); track $index) {<a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/>}`;
@Component({selector: 'a-column', imports: [ComponentHostComponent], template: `<div class="column">${nodes}</div>`}) class Column extends Part { none: ComponentKey[] = []; }
@Component({selector: 'a-row', imports: [ComponentHostComponent], template: `<div class="row">${nodes}</div>`}) class Row extends Part { none: ComponentKey[] = []; }
@Component({selector: 'a-title', template: `<h1>{{value('text', '')}}</h1>`}) class Title extends Part {}
@Component({selector: 'a-top', imports: [parts.Top], template: `<shop-top [title]="value('title', '')" [me]="value('me', undefined)" [count]="value('basket', none).length" [location]="value('location', '')" (leave)="fire('onLeave')"/>`})
class Top extends Part { none: parts.Line[] = []; }
@Component({selector: 'a-login', imports: [parts.Login], template: `<shop-login [error]="value('error', '')" [busy]="host.waiting() > 0" (login)="fire('onLogin', $event)"/>`}) class Login extends Part {}
@Component({selector: 'a-notice', imports: [parts.Notice], template: `<shop-notice [title]="value('title', '')" [text]="value('text', '')" [tone]="value('tone', 'info')"/>`}) class Notice extends Part {}
@Component({selector: 'a-search', imports: [parts.Search], template: `<shop-search [text]="value('text', '')" (find)="fire('onFind', {text: $event, skip: 0})"/>`}) class Search extends Part {}
@Component({selector: 'a-join', imports: [parts.Join], template: `<shop-join [error]="value('error', '')" [busy]="host.waiting() > 0" (join)="fire('onJoin', $event)"/>`}) class Join extends Part {}
@Component({selector: 'a-account', imports: [parts.Account], template: `<shop-account [me]="value('me', undefined)" [error]="value('error', '')" [busy]="host.waiting() > 0" (password)="fire('onPassword', $event)"/>`}) class Account extends Part {}
@Component({selector: 'a-shelf', imports: [parts.Shelf], template: `<shop-shelf [goods]="value('goods', undefined)" [basket]="value('basket', none)" [shape]="value('shape', 'rows')" [codes]="value('codes', true)" (pick)="change($event)" (page)="fire('onPage', {skip: $event})"/>`})
class Shelf extends Part {
  none: parts.Line[] = [];
  change(line: parts.Line) {
    this.write('basket', parts.changed(this.value('basket', this.none), line));
    void this.fire('onChange');
  }
}
@Component({selector: 'a-basket', imports: [parts.Basket], template: `<shop-basket [lines]="value('lines', none)" [sum]="value('sum', null)" [places]="value('places', nowhere)" [wish]="value('wish', undefined)" [brief]="value('brief', false)" [me]="value('me', undefined)" [busy]="host.waiting() > 0" (send)="fire('onSend', {...$event})" (ask)="fire('onAsk', {...$event})" (quote)="fire('onQuote', {...$event})" (drop)="drop($event)"/>`})
class Basket extends Part {
  none: parts.Line[] = []; nowhere: parts.Place[] = [];
  drop({line, wish}: {line: parts.Line; wish: parts.Wish}) {
    this.write('lines', this.value('lines', this.none).filter(it => it.mark !== line.mark));
    void this.fire('onDrop', {...wish});
  }
}
@Component({selector: 'a-orders', imports: [parts.Orders], template: `<shop-orders [list]="value('list', undefined)"/>`}) class Orders extends Part {}
@Component({selector: 'a-shipments', imports: [parts.Shipments], template: `<shop-shipments [list]="value('list', undefined)" [me]="value('me', undefined)" [busy]="host.waiting() > 0" (receive)="fire('onReceive', {mark: $event})"/>`}) class Shipments extends Part {}
@Component({selector: 'a-invoices', imports: [parts.Invoices], template: `<shop-invoices [list]="value('list', undefined)"/>`}) class Invoices extends Part {}
@Component({selector: 'a-order', imports: [parts.OrderView], template: `<shop-order [it]="value('it', undefined)" [me]="value('me', undefined)" [busy]="host.waiting() > 0" (again)="fire('onAgain', {mark: $event})"/>`}) class Order extends Part {}
@Component({selector: 'a-proofs', imports: [parts.Proofs], template: `<shop-proofs [list]="value('list', undefined)" [order]="value('order', undefined)"/>`}) class Proofs extends Part {}
@Component({selector: 'a-evidence', imports: [parts.Evidence], template: `<shop-evidence [it]="value('it', undefined)" [busy]="host.waiting() > 0" (sign)="fire('onSign', {...$event})"/>`}) class Evidence extends Part {}
@Component({selector: 'a-keys', imports: [parts.Keys], template: `<shop-keys [me]="value('me', undefined)" [list]="value('list', undefined)" [busy]="host.waiting() > 0" (add)="fire('onAdd', {...$event})" (end)="fire('onEnd', {mark: $event})"/>`}) class Keys extends Part {}
@Component({selector: 'a-approvals', imports: [parts.Approvals], template: `<shop-approvals [list]="value('list', undefined)"/>`}) class Approvals extends Part {}
@Component({selector: 'a-approval', imports: [parts.Approval], template: `<shop-approval [it]="value('it', undefined)" [busy]="host.waiting() > 0" (accept)="fire('onAccept', {...$event})" (back)="fire('onReturn', {...$event})" (take)="fire('onTakeBack', {...$event})"/>`}) class Approval extends Part {}
@Component({selector: 'a-quotes', imports: [parts.Quotes], template: `<shop-quotes [list]="value('list', undefined)"/>`}) class Quotes extends Part {}
@Component({selector: 'a-quote', imports: [parts.QuoteView], template: `<shop-quote [it]="value('it', undefined)" [busy]="host.waiting() > 0" (accept)="fire('onAccept', {...$event})" (ask)="fire('onAsk', {...$event})" (say)="fire('onSay', {...$event})" (decline)="fire('onDecline', {...$event})"/>`}) class Quote extends Part {}
@Component({selector: 'a-people', imports: [parts.PeopleView], template: `<shop-people [it]="value('it', undefined)" [invited]="value('invited', null)" [busy]="host.waiting() > 0" (save)="fire('onSave', {...$event})" (invite)="fire('onInvite', {mark: $event})" (rule)="fire('onRule', {own_approval: $event})"/>`}) class People extends Part {}

const views = {Column, Row, Title, Top, Login, Join, Account, Notice, Search, Shelf, Basket, Orders, Order, Shipments, Invoices, Proofs, Evidence, Keys, Approvals, Approval, Quotes, Quote, People};
const schema = Catalog.fromJson(definition as never);
const entries = [...schema.components.values()].map(api => {
  const made = createComponentImplementation(api, views[api.name as keyof typeof views]);
  copyLoadedDefinition(api, made);
  return made;
});
const catalog = schema.withEntries<AngularCatalogComponent>(entries, []) as AngularCatalog;

@Component({selector: 'shop-app', imports: [SurfaceComponent], template: `
  @if (host.broken()) {<p class="note" data-tone="warn" role="alert">응답을 받지 못했습니다. 다시 시도해도 두 번 처리되지 않습니다. <button type="button" (click)="host.retry()">다시 시도</button></p>}
  <main tabindex="-1" [attr.aria-busy]="host.waiting() > 0">@for (revision of host.view(); track revision) {<a2ui-surface surfaceId="main"/>}</main>`})
class Shop { readonly host = inject(Host); constructor() { this.host.start(); } }

bootstrapApplication(Shop, {providers: [provideA2Ui(() => {
  const injector = inject(Injector);
  return {catalogs: [catalog], processorOptions: {version: '1.0', unifiedOutbound: true, reportErrorsOnly: true, outboundListener: message => injector.get(Host).dispatch(message as Outbound)}};
})]}).catch(error => console.error(error));
