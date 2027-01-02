// The parts of the shop. None of them knows where its data comes from.
import {Component, ElementRef, computed, effect, input, output, signal, viewChild} from '@angular/core';

export interface Me { name: string; company: string; seller: string; buys: boolean; sees_prices: boolean; signs?: boolean; approves?: boolean; manages?: boolean; quotes?: boolean; asks?: boolean; waiting?: number }
export interface Good { mark: string; name: string; code: string; unit: string; text: string; price: string; stock: string }
export interface Goods { text: string; skip: number; rows: Good[]; more: boolean; currency: string; offline: boolean; priced: boolean; buys: boolean }
export interface Line { mark: string; name: string; unit: string; quantity: string; gone?: boolean }
export interface Sum { untaxed: string; tax: string; total: string; currency: string; version: number; alone?: boolean }
export interface Place { mark: string; name: string; address: string }
export interface Wish { reference: string; address: string }
export interface Note extends Wish { words: string }
export interface List<Row> { rows: Row[]; more: boolean; skip: number }
export interface Order { mark: string; name: string; date: string; state: string; reference: string; total?: string; currency?: string }
export interface OrderLine { name: string; quantity: string; unit: string; delivered: string; price?: string; discount?: string; untaxed?: string }
export interface OneOrder { order: Order; address: string; lines: OrderLine[] }
export interface Shipment { mark: string; name: string; date: string; order: string; evidence?: string | null }
export interface Invoice { mark: string; name: string; date: string; is_refund: boolean; total: string; open: string; currency: string }

const PAGE = 50;
const QUANTITY = /^\d{1,9}(\.\d{1,3})?$/;
const NAME = '고객 매장';

/** Only the look of a decimal: the digits are those that the server has sent. */
export function amount(text?: string | null): string {
  if (!text) return '';
  const [whole, part = ''] = text.split('.');
  const rest = part.replace(/0+$/, '');
  return whole.replace(/\B(?=(\d{3})+$)/g, ',') + (rest && `.${rest}`);
}
export function money(text?: string | null, currency?: string | null): string {
  if (!text) return '';
  return !currency || currency === 'KRW' ? `${amount(text)}원` : `${amount(text)} ${currency}`;
}

@Component({selector: 'shop-top', template: `
  <header class="top">
    <a class="brand" href="#/goods"><img src="/face/logo.svg" alt=""><span>{{title() || me()?.seller || '${NAME}'}}</span></a>
    @if (me(); as me) {
      <nav aria-label="메뉴">
        <a href="#/goods" [attr.aria-current]="here('goods')">상품</a>
        @if (me.buys) {<a href="#/basket" [attr.aria-current]="here('basket')">장바구니@if (count()) {<b class="count">{{count()}}</b>}</a>}
        @if (me.quotes) {<a href="#/quotes" [attr.aria-current]="here('quotes') || here('quote')">견적</a>}
        @if (me.approves || me.asks) {<a href="#/approvals" [attr.aria-current]="here('approvals') || here('approval')">승인@if (me.waiting) {<b class="count">{{me.waiting}}</b>}</a>}
        <a href="#/orders" [attr.aria-current]="here('orders') || here('order')">주문</a>
        <a href="#/shipments" [attr.aria-current]="here('shipments')">출고</a>
        @if (me.sees_prices) {<a href="#/invoices" [attr.aria-current]="here('invoices')">청구</a>}
        @if (me.manages) {<a href="#/people" [attr.aria-current]="here('people')">사람</a>}
      </nav>
      <div class="who"><a href="#/account" [attr.aria-current]="here('account')">{{me.company}} · {{me.name}}</a><button type="button" class="plain" (click)="leave.emit()">로그아웃</button></div>
    }
  </header>`})
export class Top {
  readonly title = input('');
  readonly me = input<Me | undefined>();
  readonly count = input(0);
  readonly location = input('');
  readonly leave = output();
  constructor() { effect(() => { document.title = this.title() || this.me()?.seller || NAME; }); }
  here(at: string) { return this.location().split('/')[0] === at ? 'page' : null; }
}

/** What is typed into a password goes out once and is gone. */
function taken(box: ElementRef<HTMLInputElement>): string {
  const {value} = box.nativeElement;
  box.nativeElement.value = '';
  return value;
}

@Component({selector: 'shop-login', template: `
  <form class="login" (submit)="$event.preventDefault(); send()">
    <h1>로그인</h1>
    <label>이메일<input #email type="email" name="email" autocomplete="username" required></label>
    <label>비밀번호<input #password type="password" name="password" autocomplete="current-password" required></label>
    @if (error()) {<p class="wrong" role="alert">{{error()}}</p>}
    <button type="submit" [disabled]="busy()">로그인</button>
    <p class="quiet">계정은 담당자의 초대로 만듭니다. <a href="#/join">초대 코드를 받았습니다</a></p>
  </form>`})
export class Login {
  readonly error = input('');
  readonly busy = input(false);
  readonly login = output<{email: string; password: string}>();
  readonly email = viewChild.required<ElementRef<HTMLInputElement>>('email');
  readonly password = viewChild.required<ElementRef<HTMLInputElement>>('password');
  send() { this.login.emit({email: this.email().nativeElement.value, password: taken(this.password())}); }
}

/** A new password twice, as nobody sees what they type. */
function agree(one: HTMLInputElement, two: HTMLInputElement) {
  two.setCustomValidity(one.value === two.value ? '' : '두 비밀번호가 다릅니다.');
}

@Component({selector: 'shop-join', template: `
  <form class="login" (submit)="$event.preventDefault(); send()">
    <h1>비밀번호 정하기</h1>
    <label>초대 코드<input #code name="code" autocomplete="off" spellcheck="false" required></label>
    <label>새 비밀번호<input #one type="password" name="new" autocomplete="new-password" required (input)="agree(one, two)"></label>
    <label>한 번 더<input #two type="password" name="again" autocomplete="new-password" required (input)="agree(one, two)"></label>
    @if (error()) {<p class="wrong" role="alert">{{error()}}</p>}
    <button type="submit" [disabled]="busy()">시작하기</button>
    <p class="quiet">코드는 담당자가 드립니다. 한 번만 쓸 수 있습니다. <a href="#/login">비밀번호가 있습니다</a></p>
  </form>`})
export class Join {
  readonly error = input('');
  readonly busy = input(false);
  readonly join = output<{code: string; password: string}>();
  readonly code = viewChild.required<ElementRef<HTMLInputElement>>('code');
  readonly one = viewChild.required<ElementRef<HTMLInputElement>>('one');
  readonly two = viewChild.required<ElementRef<HTMLInputElement>>('two');
  readonly agree = agree;
  send() {
    taken(this.two());
    this.join.emit({code: this.code().nativeElement.value, password: taken(this.one())});
  }
}

@Component({selector: 'shop-account', template: `
  <form class="login" (submit)="$event.preventDefault(); send()">
    <h1>내 계정</h1>
    @if (me(); as me) {<p>{{me.company}} · {{me.name}}<br><span class="quiet">{{me.buys ? '주문할 수 있습니다.' : '보기만 할 수 있습니다.'}}</span></p>}
    <h2>비밀번호 바꾸기</h2>
    <label>지금 비밀번호<input #old type="password" name="old" autocomplete="current-password" required></label>
    <label>새 비밀번호<input #one type="password" name="new" autocomplete="new-password" required (input)="agree(one, two)"></label>
    <label>한 번 더<input #two type="password" name="again" autocomplete="new-password" required (input)="agree(one, two)"></label>
    @if (error()) {<p class="wrong" role="alert">{{error()}}</p>}
    <button type="submit" [disabled]="busy()">바꾸기</button>
  </form>`})
export class Account {
  readonly me = input<Me | undefined>();
  readonly error = input('');
  readonly busy = input(false);
  readonly password = output<{old: string; new: string}>();
  readonly old = viewChild.required<ElementRef<HTMLInputElement>>('old');
  readonly one = viewChild.required<ElementRef<HTMLInputElement>>('one');
  readonly two = viewChild.required<ElementRef<HTMLInputElement>>('two');
  readonly agree = agree;
  send() {
    taken(this.two());
    this.password.emit({old: taken(this.old()), new: taken(this.one())});
  }
}

@Component({selector: 'shop-notice', template: `@if (text()) {
  <section class="note" [attr.data-tone]="tone()" [attr.role]="tone() === 'warn' ? 'alert' : 'status'">@if (title()) {<h2>{{title()}}</h2>}<p>{{text()}}</p></section>}`})
export class Notice {
  readonly title = input('');
  readonly text = input('');
  readonly tone = input('info');
}

@Component({selector: 'shop-search', template: `
  <form class="search" role="search" (submit)="$event.preventDefault(); now(box.value)">
    <input #box type="search" aria-label="상품 찾기" placeholder="이름이나 코드" [value]="text()" (input)="later(box.value)"><button type="submit">찾기</button>
  </form>`})
export class Search {
  readonly text = input('');
  readonly find = output<string>();
  private timer?: ReturnType<typeof setTimeout>;
  now(text: string) { clearTimeout(this.timer); this.find.emit(text); }
  later(text: string) { clearTimeout(this.timer); this.timer = setTimeout(() => this.find.emit(text), 250); }
}

@Component({selector: 'shop-shelf', template: `
  @if (goods(); as goods) {
    @if (goods.offline) {<p class="note" data-tone="warn" role="status">지금은 가격을 확인하거나 주문할 수 없습니다. 전에 보신 상품만 보입니다.</p>}
    <ul class="shelf" [attr.data-shape]="shape()">
      @for (good of goods.rows; track good.mark) {
        <li [attr.data-mark]="good.mark">
          <div class="what"><h3>{{good.name}}</h3>@if (codes() && good.code) {<span class="code">{{good.code}}</span>}<p class="quiet">{{good.text}}</p></div>
          @if (goods.priced) {
            <div class="price">@if (good.price) {<b>{{money(good.price, goods.currency)}}</b><span class="quiet"> / {{good.unit}}</span>} @else if (!goods.offline) {<b>가격 문의</b>}
              @if (good.stock) {<span class="stock" [attr.data-stock]="good.stock">{{good.stock}}</span>}</div>
          } @else {<div class="price"><span class="quiet">{{good.unit}}</span></div>}
          @if (goods.buys) {
            <div class="amount">
              <button type="button" [attr.aria-label]="good.name + ' 하나 빼기'" [disabled]="!many(good.mark)" (click)="step(good, -1)">−</button>
              <input inputmode="decimal" [attr.aria-label]="good.name + ' 수량'" [value]="many(good.mark)" (change)="put(good, $any($event.target))">
              <button type="button" [attr.aria-label]="good.name + ' 하나 더하기'" (click)="step(good, 1)">+</button>
            </div>
          }
        </li>
      } @empty {@if (!goods.offline) {<li class="quiet">찾는 상품이 없습니다.</li>}}
    </ul>
    @if (goods.skip || goods.more) {
      <nav class="pages" aria-label="쪽">
        <button type="button" class="plain" [disabled]="!goods.skip" (click)="page.emit(goods.skip - ${PAGE})">앞의 ${PAGE}개</button>
        <button type="button" class="plain" [disabled]="!goods.more" (click)="page.emit(goods.skip + ${PAGE})">다음 ${PAGE}개</button>
      </nav>
    }
  }`})
export class Shelf {
  readonly goods = input<Goods | undefined>();
  readonly basket = input<Line[]>([]);
  readonly shape = input('rows');
  readonly codes = input(true);
  readonly pick = output<Line>();
  readonly page = output<number>();
  readonly money = money;
  many(mark: string) { return this.basket().find(it => it.mark === mark)?.quantity ?? ''; }
  step(good: Good, by: number) {
    // In thousandths, since the quantity may have three places and 0.1 + 0.2 is not 0.3 here.
    const now = Math.round(Number(this.many(good.mark) || 0) * 1000) + by * 1000;
    this.emit(good, now > 0 ? String(now / 1000) : '');
  }
  put(good: Good, box: HTMLInputElement) {
    const text = box.value.trim().replaceAll(',', '');
    if (text && !(QUANTITY.test(text) && Number(text) > 0)) { box.value = this.many(good.mark); return; }
    this.emit(good, text);
  }
  private emit({mark, name, unit}: Good, quantity: string) { this.pick.emit({mark, name, unit, quantity}); }
}

/** The basket after a change. A line without a quantity goes. */
export function changed(basket: Line[], line: Line): Line[] {
  if (!line.quantity) return basket.filter(it => it.mark !== line.mark);
  return basket.some(it => it.mark === line.mark) ? basket.map(it => it.mark === line.mark ? line : it) : [...basket, line];
}

@Component({selector: 'shop-basket', template: `
  <section class="basket" aria-labelledby="basket-title">
    <h1 id="basket-title">장바구니</h1>
    @for (line of lines(); track line.mark) {
      <p class="line" [attr.data-gone]="line.gone || null"><span>{{line.name}}@if (line.gone) { <b class="wrong">더 살 수 없음</b>}</span><b>{{amount(line.quantity)}} {{line.unit}}</b>
        @if (!brief()) {<button type="button" class="plain" [attr.aria-label]="line.name + ' 빼기'" (click)="drop.emit({line, wish: typed()})">빼기</button>}</p>
    } @empty {<p class="quiet">담은 상품이 없습니다.</p>}
    @if (brief()) {
      @if (lines().length) {<a class="button" href="#/basket">주문하러 가기</a>}
    } @else if (sum(); as sum) {
      <dl class="sum"><dt>공급가액</dt><dd>{{money(sum.untaxed, sum.currency)}}</dd><dt>세금</dt><dd>{{money(sum.tax, sum.currency)}}</dd><dt>합계</dt><dd class="total">{{money(sum.total, sum.currency)}}</dd></dl>
      @if (places().length) {
        <label>받는 곳<select #place name="address">@for (it of places(); track it.mark) {<option [value]="it.mark" [selected]="it.mark === wish()?.address">{{it.name}} {{it.address}}</option>}</select></label>
      }
      <label>우리 쪽 주문번호<input #reference name="reference" maxlength="100" [value]="wish()?.reference ?? ''"></label>
      @if (sum.alone === false || me()?.quotes) {<label>전할 말<textarea #words name="words" rows="2" maxlength="1000"></textarea></label>}
      @if (sum.alone === false) {
        <p>이 금액은 회사의 승인을 받아야 주문이 됩니다.</p>
        <button type="button" class="send" [disabled]="busy()" (click)="ask.emit(noted())">{{money(sum.total, sum.currency)}} 승인 올리기</button>
      } @else {<button type="button" class="send" [disabled]="busy()" (click)="send.emit(typed())">{{money(sum.total, sum.currency)}} 주문하기</button>}
      @if (me()?.quotes) {<button type="button" class="plain quote" [disabled]="busy()" (click)="quote.emit(noted())">주문하지 않고 견적 요청</button>}
    }
  </section>`})
export class Basket {
  readonly lines = input<Line[]>([]);
  readonly sum = input<Sum | null | undefined>();
  readonly places = input<Place[]>([]);
  readonly wish = input<Wish | undefined>();
  readonly busy = input(false);
  readonly brief = input(false);
  readonly me = input<Me | undefined>();
  readonly send = output<Wish>();
  readonly ask = output<Note>();
  readonly quote = output<Note>();
  readonly words = viewChild<ElementRef<HTMLTextAreaElement>>('words');
  readonly drop = output<{line: Line; wish: Wish}>();
  readonly place = viewChild<ElementRef<HTMLSelectElement>>('place');
  readonly reference = viewChild<ElementRef<HTMLInputElement>>('reference');
  readonly amount = amount;
  readonly money = money;
  typed(): Wish { return {reference: this.reference()?.nativeElement.value ?? '', address: this.place()?.nativeElement.value ?? ''}; }
  noted(): Note { return {...this.typed(), words: this.words()?.nativeElement.value ?? ''}; }
}

@Component({selector: 'shop-turn', template: `
  @if (list(); as list) {@if (list.skip || list.more) {
    <nav class="pages" aria-label="쪽">
      @if (list.skip) {<a [href]="'#/' + at() + '/' + (list.skip - ${PAGE})">앞의 ${PAGE}건</a>} @else {<span></span>}
      @if (list.more) {<a [href]="'#/' + at() + '/' + (list.skip + ${PAGE})">다음 ${PAGE}건</a>}
    </nav>}}`})
export class Turn {
  readonly list = input<List<unknown> | undefined>();
  readonly at = input('');
}

@Component({selector: 'shop-orders', imports: [Turn], template: `
  <section class="papers"><h1>주문</h1>
    @if (list(); as list) {
      @if (list.rows.length) {
        <table><thead><tr><th>번호</th><th>날짜</th><th class="wide">우리 쪽 주문번호</th><th>상태</th><th class="n">합계</th></tr></thead><tbody>
          @for (it of list.rows; track it.mark) {<tr><td><a [href]="'#/order/' + it.mark">{{it.name}}</a></td><td>{{it.date}}</td><td class="wide">{{it.reference}}</td><td>{{it.state}}</td><td class="n">{{money(it.total, it.currency)}}</td></tr>}
        </tbody></table>
      } @else {<p class="quiet">보낸 주문이 없습니다.</p>}
      <shop-turn [list]="list" at="orders"/>
    }
  </section>`})
export class Orders { readonly list = input<List<Order> | undefined>(); readonly money = money; }

@Component({selector: 'shop-shipments', imports: [Turn], template: `
  <section class="papers"><h1>출고</h1>
    @if (list(); as list) {
      @if (list.rows.length) {
        <table><thead><tr><th>번호</th><th>나간 날</th><th>주문</th>@if (me()?.sees_prices) {<th>받음 확인</th>}</tr></thead><tbody>
          @for (it of list.rows; track it.mark) {<tr><td>{{it.name}}</td><td>{{it.date}}</td><td>{{it.order}}</td>
            @if (me()?.sees_prices) {<td>@if (it.evidence) {<a [href]="'#/evidence/' + it.evidence">확인함</a>} @else if (me()?.signs) {<button type="button" class="plain" [attr.aria-label]="it.name + ' 받았습니다'" [disabled]="busy()" (click)="receive.emit(it.mark)">받았습니다</button>}</td>}</tr>}
        </tbody></table>
      } @else {<p class="quiet">나간 물건이 없습니다.</p>}
      <shop-turn [list]="list" at="shipments"/>
    }
  </section>`})
export class Shipments {
  readonly list = input<List<Shipment> | undefined>();
  readonly me = input<Me | undefined>();
  readonly busy = input(false);
  readonly receive = output<string>();
}

@Component({selector: 'shop-invoices', imports: [Turn], template: `
  <section class="papers"><h1>청구</h1>
    @if (list(); as list) {
      @if (list.rows.length) {
        <table><thead><tr><th>번호</th><th>날짜</th><th class="wide">종류</th><th class="n">금액</th><th class="n">남은 금액</th></tr></thead><tbody>
          @for (it of list.rows; track it.mark) {<tr><td>{{it.name}}</td><td>{{it.date}}</td><td class="wide">{{it.is_refund ? '환불' : '청구'}}</td><td class="n">{{money(it.total, it.currency)}}</td><td class="n">{{money(it.open, it.currency)}}</td></tr>}
        </tbody></table>
      } @else {<p class="quiet">청구한 것이 없습니다.</p>}
      <shop-turn [list]="list" at="invoices"/>
    }
  </section>`})
export class Invoices { readonly list = input<List<Invoice> | undefined>(); readonly money = money; }

@Component({selector: 'shop-order', template: `
  @if (it(); as it) {
    <section class="papers"><h1>{{it.order.name}}</h1><p class="state">{{it.order.state}}</p>
      <dl class="facts"><dt>날짜</dt><dd>{{it.order.date}}</dd>@if (it.order.reference) {<dt>우리 쪽 주문번호</dt><dd>{{it.order.reference}}</dd>}@if (it.address) {<dt>받는 곳</dt><dd>{{it.address}}</dd>}</dl>
      <table><thead><tr><th>상품</th><th class="n">수량</th><th class="n">나간 수량</th>@if (it.order.total) {<th class="n wide">단가</th><th class="n">공급가액</th>}</tr></thead><tbody>
        @for (line of it.lines; track $index) {<tr><td>{{line.name}}</td><td class="n">{{amount(line.quantity)}} {{line.unit}}</td><td class="n">{{amount(line.delivered)}}</td>
          @if (it.order.total) {<td class="n wide">{{money(line.price, it.order.currency)}}@if (has(line.discount)) {<br><span class="quiet">{{amount(line.discount)}}% 할인</span>}</td><td class="n">{{money(line.untaxed, it.order.currency)}}</td>}</tr>}
      </tbody></table>@if (it.order.total) {<p class="total">합계 {{money(it.order.total, it.order.currency)}}</p>}
      @if (me()?.buys) {<p><button type="button" class="again" [disabled]="busy()" (click)="again.emit(it.order.mark)">같은 것을 장바구니에 담기</button></p>}</section>
  }`})
export class OrderView {
  readonly it = input<OneOrder | undefined>();
  readonly me = input<Me | undefined>();
  readonly busy = input(false);
  readonly again = output<string>();
  readonly amount = amount;
  readonly money = money;
  has(discount?: string) { return Number(discount ?? 0) > 0; }
}

export interface Proof { mark: string; kind: string; number: string; edition: number; is_latest: boolean; reason: string; made: string; agreement: string; state: string; may_sign: boolean }
export interface OneProof { evidence: Proof; order: string | null; text: string; hash: string; keys: {credential: string; place: string}[] }
export interface Key { mark: string; person: string; print: string; place: string; made: string; is_own: boolean; is_used: boolean }
export interface Signed { mark: string; hash: string; credential?: string; device?: string; client?: string; signature?: string }
export interface NewKey { password: string; algorithm: string; public: string; credential: string; place: string }
interface Named { name?: string; address?: string; business_number?: string }
interface Item { product?: Named | null; text?: string; quantity?: string; unit?: Named | null; price?: string; discount?: string; untaxed?: string }
interface Said {
  made: string; seller?: Named | null; buyer?: Named | null;
  document: {number: string; state?: string; date?: string; confirmed?: string; due?: string; order?: string; reference?: string; note?: string; deliver_to?: Named | null; terms?: Named | null; currency?: Named | null; lines?: Item[]; untaxed?: string; tax?: string; total?: string};
}

@Component({selector: 'shop-proofs', template: `
  @if (list()?.rows?.length) {
    <section class="papers"><h2>거래 증거</h2>
      <p class="quiet">서로 확인한 내용의 사본입니다. 내려받아 두면 나중에 내용이 바뀌었는지 우리 도움 없이 확인할 수 있습니다.</p>
      <table><thead><tr><th>문서</th><th class="wide">적은 때</th><th>확인</th></tr></thead><tbody>
        @for (it of list()!.rows; track it.mark) {<tr><td><a [href]="'#/evidence/' + it.mark">{{it.kind}} {{it.number}}</a>@if (it.edition > 1) { {{it.edition}}판}@if (!it.is_latest) {<br><span class="quiet">지난 판</span>}</td><td class="wide">{{it.made}}</td><td>{{it.state}}</td></tr>}
      </tbody></table>
      <p><a class="button" [href]="'/evidence/' + order()!.order.mark" download>증거 파일 내려받기</a></p>
    </section>
  }`})
export class Proofs {
  readonly list = input<{rows: Proof[]} | undefined>();
  readonly order = input<OneOrder | undefined>();
}

const text64 = (bytes: ArrayBuffer) => btoa(String.fromCharCode(...new Uint8Array(bytes))).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
const bytes64 = (text: string) => Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), it => it.charCodeAt(0));
/** A device signs for a name, and never for a bare address. */
const hasDevice = () => typeof PublicKeyCredential === 'function' && !/^[\d.]+$|:/.test(location.hostname);
const whyNot = (error: unknown) => error instanceof DOMException && error.name === 'NotAllowedError' ? '기기에서 취소했거나 시간이 지났습니다.'
  : error instanceof DOMException && error.name === 'InvalidStateError' ? '이 기기의 열쇠가 이미 있습니다.' : '이 기기에서는 하지 못했습니다.';

@Component({selector: 'shop-evidence', template: `
  @if (it(); as it) {
    <section class="papers"><h1>{{it.evidence.kind}} {{it.evidence.number}}</h1>
      <p class="state">고객 확인: {{it.evidence.state}}</p>
      @if (!it.evidence.is_latest) {<p class="note" data-tone="warn">지난 판입니다. 그 뒤에 내용이 바뀌었습니다.</p>}
      @if (it.evidence.reason) {<p>{{it.evidence.reason}}</p>}
      @if (said(); as said) {
        <dl class="facts"><dt>판</dt><dd>{{it.evidence.edition}} · {{it.evidence.made}}</dd>
          @if (said.seller?.name) {<dt>파는 쪽</dt><dd>{{who(said.seller)}}</dd>}@if (said.buyer?.name) {<dt>사는 쪽</dt><dd>{{who(said.buyer)}}</dd>}
          @if (said.document.state === 'gone' || said.document.state === 'cancelled') {<dt>상태</dt><dd>없어진 문서</dd>}
          @if (said.document.date ?? said.document.confirmed; as day) {<dt>날짜</dt><dd>{{day}}</dd>}@if (said.document.due) {<dt>낼 날</dt><dd>{{said.document.due}}</dd>}
          @if (said.document.order) {<dt>주문</dt><dd>{{said.document.order}}</dd>}@if (said.document.reference) {<dt>우리 쪽 주문번호</dt><dd>{{said.document.reference}}</dd>}
          @if (said.document.deliver_to?.name) {<dt>받는 곳</dt><dd>{{said.document.deliver_to!.name}} {{said.document.deliver_to!.address}}</dd>}@if (said.document.terms?.name) {<dt>결제 조건</dt><dd>{{said.document.terms!.name}}</dd>}@if (said.document.note) {<dt>적은 말</dt><dd>{{said.document.note}}</dd>}</dl>
        @if (said.document.lines; as lines) {
          <table><thead><tr><th>상품</th><th class="n">수량</th>@if (said.document.total) {<th class="n wide">단가</th><th class="n">공급가액</th>}</tr></thead><tbody>
            @for (line of lines; track $index) {<tr><td>{{line.text || line.product?.name}}</td><td class="n">{{amount(line.quantity)}} {{line.unit?.name}}</td>
              @if (said.document.total) {<td class="n wide">{{money(line.price, said.document.currency?.name)}}@if (has(line.discount)) {<br><span class="quiet">{{amount(line.discount)}}% 할인</span>}</td><td class="n">{{money(line.untaxed, said.document.currency?.name)}}</td>}</tr>}
          </tbody></table>
          @if (said.document.total) {<p class="total">합계 {{money(said.document.total, said.document.currency?.name)}} <span class="quiet">세금 {{money(said.document.tax, said.document.currency?.name)}} 포함</span></p>}
        }
      }
      <details><summary>원문과 해시</summary><pre>{{it.text}}</pre><p class="quiet">이 브라우저가 원문에서 셈한 SHA-256</p><p class="hash">{{hash() ?? '이 주소에서는 셈할 수 없습니다.'}}</p></details>
      @if (hash() && hash() !== it.hash) {<p class="note" data-tone="warn" role="alert">원문과 해시가 맞지 않습니다. 확인하지 말고 담당자에게 알리십시오.</p>}
      @if (it.evidence.may_sign && hash() === it.hash) {
        <div class="sign">
          <p>위 내용을 읽고 맞으면 확인하십시오.</p>
          @if (wrong()) {<p class="wrong" role="alert">{{wrong()}}</p>}
          <p>@if (mine().length) {<button type="button" class="with-key" [disabled]="busy() || waits()" (click)="withKey()">열쇠로 서명</button>}
            @if (it.evidence.agreement === 'none' || it.evidence.agreement === 'again') {<button type="button" class="by-word" [class.plain]="mine().length" [disabled]="busy() || waits()" (click)="sign.emit({mark: it.evidence.mark, hash: it.hash})">서명 없이 확인</button>}</p>
          @if (!mine().length) {<p class="quiet">서명하려면 먼저 <a href="#/account">내 계정</a>에서 이 기기의 열쇠를 만드십시오.</p>}
        </div>
      }
      <p>@if (it.order) {<a [href]="'#/order/' + it.order">주문으로</a>}</p>
    </section>
  }`})
export class Evidence {
  readonly it = input<OneProof | undefined>();
  readonly busy = input(false);
  readonly sign = output<Signed>();
  readonly hash = signal<string | null | undefined>(undefined);
  readonly wrong = signal('');
  readonly waits = signal(false);
  readonly amount = amount;
  readonly money = money;
  /** What is shown comes out of the very text that is signed. */
  readonly said = computed(() => { try { return JSON.parse(this.it()?.text ?? '') as Said; } catch { return undefined; } });
  readonly mine = computed(() => hasDevice() ? (this.it()?.keys ?? []).filter(it => it.place === location.hostname) : []);
  constructor() {
    effect(() => {
      const text = this.it()?.text;
      if (text === undefined) return;
      if (!globalThis.crypto?.subtle) { this.hash.set(null); return; }
      void crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))
        .then(made => { if (text === this.it()?.text) this.hash.set([...new Uint8Array(made)].map(it => it.toString(16).padStart(2, '0')).join('')); });
    });
  }
  who(it?: Named | null) { return [it?.name, it?.business_number, it?.address].filter(Boolean).join(' · '); }
  has(discount?: string) { return Number(discount ?? 0) > 0; }
  async withKey() {
    const mark = this.it()!.evidence.mark, hash = this.hash()!;
    this.wrong.set(''); this.waits.set(true);
    try {
      const made = await navigator.credentials.get({publicKey: {
        challenge: Uint8Array.from(hash.match(/../g)!, it => parseInt(it, 16)), rpId: location.hostname, userVerification: 'required',
        allowCredentials: this.mine().map(it => ({type: 'public-key' as const, id: bytes64(it.credential)})),
      }}) as PublicKeyCredential;
      const told = made.response as AuthenticatorAssertionResponse;
      this.sign.emit({mark, hash, credential: text64(made.rawId), device: text64(told.authenticatorData), client: text64(told.clientDataJSON), signature: text64(told.signature)});
    } catch (error) { this.wrong.set(whyNot(error)); } finally { this.waits.set(false); }
  }
}

const ALGORITHMS: Record<number, string> = {[-7]: 'ES256', [-8]: 'EdDSA', [-257]: 'RS256'};

@Component({selector: 'shop-keys', template: `
  @if (me()?.signs && list(); as list) {
    <section class="papers keys"><h2>서명할 열쇠</h2>
      <p class="quiet">서명하는 열쇠는 이 기기나 기기가 쓰는 암호 보관함에 있고, 우리는 짝이 되는 공개 열쇠만 받습니다. 지문은 거래 증거를 확인할 때 씁니다. 모르는 열쇠가 있으면 담당자에게 알리십시오.</p>
      @for (it of list.rows; track it.mark) {
        <div class="key" [attr.data-used]="it.is_used"><p>{{it.person}} · {{it.made}} · {{it.place}}@if (!it.is_used) { · <b>더 쓰지 않음</b>}</p><p class="hash">{{it.print}}</p>
          @if (it.is_own && it.is_used) {<button type="button" class="plain" [disabled]="busy()" (click)="end.emit(it.mark)">없애기</button>}</div>
      } @empty {<p>등록한 열쇠가 없습니다.</p>}
      @if (able) {
        <form class="login" (submit)="$event.preventDefault(); make()">
          <label>지금 비밀번호<input #password type="password" name="key-password" autocomplete="current-password" required></label>
          @if (wrong()) {<p class="wrong" role="alert">{{wrong()}}</p>}
          <button type="submit" [disabled]="busy() || waits()">이 기기의 열쇠 만들기</button>
        </form>
      } @else {<p>이 브라우저나 이 주소에서는 열쇠를 만들 수 없습니다.</p>}
    </section>
  }`})
export class Keys {
  readonly me = input<Me | undefined>();
  readonly list = input<{on: boolean; rows: Key[]} | null | undefined>();
  readonly busy = input(false);
  readonly add = output<NewKey>();
  readonly end = output<string>();
  readonly wrong = signal('');
  readonly waits = signal(false);
  readonly able = hasDevice();
  readonly password = viewChild<ElementRef<HTMLInputElement>>('password');
  async make() {
    const password = taken(this.password()!), me = this.me()!;
    this.wrong.set(''); this.waits.set(true);
    try {
      // The challenge proves nothing here: Madang takes the key because of the password.
      const made = await navigator.credentials.create({publicKey: {
        challenge: crypto.getRandomValues(new Uint8Array(32)), rp: {id: location.hostname, name: me.seller},
        user: {id: crypto.getRandomValues(new Uint8Array(32)), name: me.name, displayName: `${me.company} ${me.name}`},
        pubKeyCredParams: Object.keys(ALGORITHMS).map(alg => ({type: 'public-key' as const, alg: Number(alg)})),
        authenticatorSelection: {userVerification: 'required', residentKey: 'discouraged'}, attestation: 'none',
      }}) as PublicKeyCredential;
      const told = made.response as AuthenticatorAttestationResponse, key = told.getPublicKey();
      const algorithm = ALGORITHMS[told.getPublicKeyAlgorithm()];
      if (!key || !algorithm) { this.wrong.set('이 기기의 열쇠는 쓸 수 없는 종류입니다.'); return; }
      this.add.emit({password, algorithm, public: text64(key), credential: text64(made.rawId), place: location.hostname});
    } catch (error) { this.wrong.set(whyNot(error)); } finally { this.waits.set(false); }
  }
}

export interface Asked { cart: string; person: string; asked: string; total: string; state: string; reference: string; words: string; answer: string; decider: string; quote: string; is_own: boolean; may_decide: boolean; may_take_back: boolean }
export interface Priced { lines: {name: string; quantity: string; unit: string; price?: string; discount?: string; untaxed?: string}[]; untaxed?: string; tax?: string; total?: string; currency?: string }
export interface OneAsked extends Priced { request: Asked; version: number; order?: string; quote?: string; seal?: string; address?: string; problem?: string }
export interface Quote { mark: string; name: string; date: string; state: string; person: string; reference: string; is_order: boolean; until?: string | null; total?: string; currency?: string }
export interface OneQuote extends Priced { quote: Quote; address: string; seal?: string; note?: string; terms?: string; problem?: string; words: {who: string; at: string; text: string; total: string | null}[]; open: boolean; waits: boolean; alone: boolean }
export interface Person { mark: string; name: string; email: string; role: string; role_name: string; alone: string; limit: string; sees_prices: boolean; active: boolean; joined: boolean; is_me: boolean; keys: {place: string; made: string; print: string}[] }
export interface People { rows: Person[]; own_approval: boolean; currency: string }
export interface Rights { mark?: string; name?: string; email?: string; role: string; alone: string; limit: string; sees_prices: boolean; active: boolean }

@Component({selector: 'shop-lines', template: `
  @if (it(); as it) {
    <table><thead><tr><th>상품</th><th class="n">수량</th>@if (it.total) {<th class="n wide">단가</th><th class="n">공급가액</th>}</tr></thead><tbody>
      @for (line of it.lines; track $index) {<tr><td>{{line.name}}</td><td class="n">{{amount(line.quantity)}} {{line.unit}}</td>
        @if (it.total) {<td class="n wide">{{money(line.price, it.currency)}}@if (has(line.discount)) {<br><span class="quiet">{{amount(line.discount)}}% 할인</span>}</td><td class="n">{{money(line.untaxed, it.currency)}}</td>}</tr>}
    </tbody></table>
    @if (it.total) {<p class="total">합계 {{money(it.total, it.currency)}} <span class="quiet">세금 {{money(it.tax, it.currency)}} 포함</span></p>}
  }`})
export class Lines {
  readonly it = input<Priced | undefined>();
  readonly amount = amount;
  readonly money = money;
  has(discount?: string) { return Number(discount ?? 0) > 0; }
}

@Component({selector: 'shop-approvals', imports: [Turn], template: `
  <section class="papers"><h1>승인</h1>
    @if (list(); as list) {
      @if (list.rows.length) {
        <table><thead><tr><th>올린 사람</th><th class="wide">올린 때</th><th>상태</th><th class="n">합계</th></tr></thead><tbody>
          @for (it of list.rows; track it.cart) {<tr><td><a [href]="'#/approval/' + it.cart">{{it.person}}@if (it.quote) { · 견적 {{it.quote}}}</a></td><td class="wide">{{it.asked}}</td><td>@if (it.may_decide) {<b>승인할 것</b>} @else {{{it.state}}}</td><td class="n">{{money(it.total)}}</td></tr>}
        </tbody></table>
      } @else {<p class="quiet">승인을 기다리는 것이 없습니다.</p>}
      <shop-turn [list]="list" at="approvals"/>
    }
  </section>`})
export class Approvals { readonly list = input<List<Asked> | undefined>(); readonly money = money; }

@Component({selector: 'shop-approval', imports: [Lines], template: `
  @if (it(); as it) {
    <section class="papers"><h1>{{it.request.person}}의 {{it.request.quote ? '견적 ' + it.request.quote : '주문'}}</h1><p class="state">{{it.request.state}}</p>
      <dl class="facts"><dt>올린 때</dt><dd>{{it.request.asked}}</dd>@if (it.request.words) {<dt>올린 말</dt><dd class="said">{{it.request.words}}</dd>}
        @if (it.request.reference) {<dt>우리 쪽 주문번호</dt><dd>{{it.request.reference}}</dd>}@if (it.address) {<dt>받는 곳</dt><dd>{{it.address}}</dd>}
        @if (it.request.decider) {<dt>정한 사람</dt><dd>{{it.request.decider}}</dd>}@if (it.request.answer) {<dt>돌려보낸 말</dt><dd class="said">{{it.request.answer}}</dd>}</dl>
      @if (it.order) {<p><a class="button" [href]="'#/order/' + it.order">주문 보기</a></p>} @else {
        @if (it.problem) {<p class="note" data-tone="warn">{{it.problem}}</p>}
        <shop-lines [it]="it"/>
        @if (it.total && !same(it)) {<p class="note" data-tone="warn">올릴 때의 합계는 {{money(it.request.total, it.currency)}}이었습니다.</p>}
        @if (it.request.may_decide) {
          <label>돌려보낼 때 할 말<textarea #words name="words" rows="2" maxlength="1000"></textarea></label>
          <p class="choices">@if (it.total && !it.problem) {<button type="button" class="yes" [disabled]="busy()" (click)="accept.emit({cart: it.request.cart, version: it.version, total: it.total, seal: it.seal ?? null})">{{money(it.total, it.currency)}} 승인하고 주문</button>}
            <button type="button" class="plain no" [disabled]="busy()" (click)="back.emit({cart: it.request.cart, words: words.value})">돌려보내기</button></p>
        }
        @if (it.request.may_take_back) {<p><button type="button" class="plain mine" [disabled]="busy()" (click)="take.emit({cart: it.request.cart, quote: it.quote ?? ''})">{{it.quote ? '승인 요청 거두기' : '거두어 장바구니에 담기'}}</button></p>}
      }
    </section>
  }`})
export class Approval {
  readonly it = input<OneAsked | undefined>();
  readonly busy = input(false);
  readonly accept = output<{cart: string; version: number; total: string; seal: string | null}>();
  readonly back = output<{cart: string; words: string}>();
  readonly take = output<{cart: string; quote: string}>();
  readonly money = money;
  same(it: OneAsked) { return amount(it.total) === amount(it.request.total); }
}

@Component({selector: 'shop-quotes', imports: [Turn], template: `
  <section class="papers"><h1>견적</h1>
    @if (list(); as list) {
      @if (list.rows.length) {
        <table><thead><tr><th>번호</th><th>날짜</th><th class="wide">물은 사람</th><th>상태</th><th class="n">합계</th></tr></thead><tbody>
          @for (it of list.rows; track it.mark) {<tr><td><a [href]="'#/quote/' + it.mark">{{it.name}}</a></td><td>{{it.date}}</td><td class="wide">{{it.person}}</td><td>{{it.state}}</td><td class="n">{{money(it.total, it.currency)}}</td></tr>}
        </tbody></table>
      } @else {<p class="quiet">물은 견적이 없습니다. 장바구니에서 요청할 수 있습니다.</p>}
      <shop-turn [list]="list" at="quotes"/>
    }
  </section>`})
export class Quotes { readonly list = input<List<Quote> | undefined>(); readonly money = money; }

@Component({selector: 'shop-quote', imports: [Lines], template: `
  @if (it(); as it) {
    <section class="papers"><h1>견적 {{it.quote.name}}</h1><p class="state">{{it.quote.state}}</p>
      <dl class="facts"><dt>물은 사람</dt><dd>{{it.quote.person}}</dd>@if (it.quote.until) {<dt>유효 기한</dt><dd>{{it.quote.until}}</dd>}@if (it.quote.reference) {<dt>우리 쪽 주문번호</dt><dd>{{it.quote.reference}}</dd>}
        @if (it.address) {<dt>받는 곳</dt><dd>{{it.address}}</dd>}@if (it.terms) {<dt>결제 조건</dt><dd>{{it.terms}}</dd>}@if (it.note) {<dt>적은 말</dt><dd class="said">{{it.note}}</dd>}</dl>
      <shop-lines [it]="it"/>
      @if (it.words.length) {<h2>오간 말</h2><ol class="talk">@for (word of it.words; track $index) {<li><p class="quiet">{{word.who}} · {{word.at}}@if (word.total) { · 합계 {{money(word.total, it.currency)}}}</p>@if (word.text) {<p class="said">{{word.text}}</p>}</li>}</ol>}
      @if (it.quote.is_order) {<p><a class="button" [href]="'#/order/' + it.quote.mark">주문 보기</a></p>} @else if (!ended(it)) {
        @if (it.waits) {<p class="note">회사의 승인을 기다립니다.</p>}
        <label>할 말<textarea #words name="words" rows="2" maxlength="1000"></textarea></label>
        <p class="choices">@if (it.open && it.seal && it.alone) {<button type="button" class="yes" [disabled]="busy()" (click)="accept.emit({mark: it.quote.mark, seal: it.seal})">{{money(it.total, it.currency)}} 수락하고 주문</button>}
          @if (it.open && it.seal && !it.alone && !it.waits) {<button type="button" class="ask" [disabled]="busy()" (click)="ask.emit({mark: it.quote.mark, seal: it.seal, words: words.value})">수락할 승인 올리기</button>}
          <button type="button" class="plain say" [disabled]="busy()" (click)="say.emit({mark: it.quote.mark, words: words.value})">다시 묻기</button>
          <button type="button" class="plain no" [disabled]="busy()" (click)="decline.emit({mark: it.quote.mark, words: words.value})">거절</button></p>
      }
    </section>
  }`})
export class QuoteView {
  readonly it = input<OneQuote | undefined>();
  readonly busy = input(false);
  readonly accept = output<{mark: string; seal: string}>();
  readonly ask = output<{mark: string; seal: string; words: string}>();
  readonly say = output<{mark: string; words: string}>();
  readonly decline = output<{mark: string; words: string}>();
  readonly money = money;
  ended(it: OneQuote) { return ['거절함', '취소'].includes(it.quote.state); }
}

const ROLES = [['viewer', '조회', '보기만 합니다.'], ['buyer', '구매자', '주문하고 견적을 묻습니다.'], ['approver', '승인자', '다른 사람이 올린 것도 승인합니다.'], ['admin', '관리자', '사람과 권한도 정합니다.']];
const WAYS = [['any', '금액 제한 없이'], ['limit', '정한 금액까지'], ['never', '언제나 승인을 받음']];

@Component({selector: 'shop-rights', template: `
  <form class="login" (submit)="$event.preventDefault(); send()">
    @if (!of()) {<label>이름<input #name name="name" maxlength="100" required></label><label>이메일<input #email type="email" name="email" required></label>}
    <label>하는 일<select #role name="role" (change)="chosen.set(role.value)">@for (it of roles; track it[0]) {<option [value]="it[0]" [selected]="it[0] === now()">{{it[1]}} · {{it[2]}}</option>}</select></label>
    @if (now() !== 'viewer') {
      <label>혼자 주문<select #way name="alone" (change)="way_.set(way.value)">@for (it of ways; track it[0]) {<option [value]="it[0]" [selected]="it[0] === alone()">{{it[1]}}</option>}</select></label>
      @if (alone() === 'limit') {<label>혼자 주문할 금액 (세금 포함, {{currency()}})<input #limit name="limit" inputmode="decimal" required [value]="of()?.alone === 'limit' ? plain(of()!.limit) : ''"></label>}
    } @else {<label class="check"><input #sees type="checkbox" name="sees" [checked]="of()?.sees_prices ?? true"> 단가와 청구를 봄</label>}
    @if (of()) {<label class="check"><input #active type="checkbox" name="active" [checked]="of()!.active"> 이 계정을 씀</label>}
    <button type="submit" [disabled]="busy()">{{of() ? '저장' : '더하기'}}</button>
  </form>`})
export class RightsForm {
  readonly of = input<Person | undefined>();
  readonly currency = input('');
  readonly busy = input(false);
  readonly save = output<Rights>();
  readonly chosen = signal<string | undefined>(undefined);
  readonly way_ = signal<string | undefined>(undefined);
  readonly now = computed(() => this.chosen() ?? this.of()?.role ?? 'buyer');
  readonly alone = computed(() => this.way_() ?? this.of()?.alone ?? 'any');
  readonly name = viewChild<ElementRef<HTMLInputElement>>('name');
  readonly email = viewChild<ElementRef<HTMLInputElement>>('email');
  readonly limit = viewChild<ElementRef<HTMLInputElement>>('limit');
  readonly sees = viewChild<ElementRef<HTMLInputElement>>('sees');
  readonly active = viewChild<ElementRef<HTMLInputElement>>('active');
  readonly roles = ROLES;
  readonly ways = WAYS;
  plain(text: string) { return amount(text).replaceAll(',', ''); }
  send() {
    const of = this.of();
    this.save.emit({
      ...(of ? {mark: of.mark} : {name: this.name()!.nativeElement.value, email: this.email()!.nativeElement.value}),
      role: this.now(), alone: this.now() === 'viewer' ? 'any' : this.alone(), limit: (this.limit()?.nativeElement.value ?? '0').trim().replaceAll(',', ''),
      sees_prices: this.sees()?.nativeElement.checked ?? true, active: this.active()?.nativeElement.checked ?? true,
    });
  }
}

@Component({selector: 'shop-people', imports: [RightsForm], template: `
  @if (it(); as it) {
    <section class="papers people"><h1>사람</h1>
      @if (invited(); as invited) {<div class="note invited" role="status"><p>{{invited.name}}의 초대 코드입니다. 이 화면을 떠나면 다시 볼 수 없으니 지금 본인에게 전하십시오. 전에 쓰던 비밀번호는 더 쓸 수 없습니다.</p><p class="hash">{{invited.code}}</p></div>}
      @for (one of it.rows; track one.mark) {
        <details class="person" [attr.data-used]="one.active"><summary><b>{{one.name}}</b> {{one.role_name}}@if (one.role !== 'viewer') { · {{way(one, it.currency)}}} · <span class="quiet">{{one.email}}@if (!one.active) { · 쓰지 않음} @else if (!one.joined) { · 아직 들어오지 않음}</span></summary>
          @for (key of one.keys; track key.print) {<p class="quiet">서명할 열쇠 · {{key.made}} · {{key.place}}</p><p class="hash">{{key.print}}</p>}
          @if (one.is_me) {<p>자기 계정은 다른 관리자나 담당자가 바꿉니다.</p>} @else {
            <shop-rights [of]="one" [currency]="it.currency" [busy]="busy()" (save)="save.emit($event)"/>
            @if (one.active) {<p><button type="button" class="plain invite" [disabled]="busy()" (click)="invite.emit(one.mark)">{{one.joined ? '비밀번호를 잊었을 때: 초대 코드 다시 만들기' : '초대 코드 만들기'}}</button></p>}
          }
        </details>
      }
      <h2>사람 더하기</h2>
      <shop-rights [currency]="it.currency" [busy]="busy()" (save)="save.emit($event)"/>
      <h2>승인 규칙</h2>
      <label class="check"><input type="checkbox" name="own" [checked]="it.own_approval" [disabled]="busy()" (change)="rule.emit($any($event.target).checked)"> 승인자가 자기가 올린 것도 승인할 수 있음</label>
    </section>
  }`})
export class PeopleView {
  readonly it = input<People | undefined>();
  readonly invited = input<{name: string; code: string} | null | undefined>();
  readonly busy = input(false);
  readonly save = output<Rights>();
  readonly invite = output<string>();
  readonly rule = output<boolean>();
  way(one: Person, currency: string) { return one.alone === 'limit' ? `${money(one.limit, currency)}까지 혼자` : WAYS.find(it => it[0] === one.alone)?.[1]; }
}
