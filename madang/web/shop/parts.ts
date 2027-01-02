// The parts of the shop. None of them knows where its data comes from.
import {Component, ElementRef, effect, input, output, viewChild} from '@angular/core';

export interface Me { name: string; company: string; seller: string; buys: boolean; sees_prices: boolean }
export interface Good { mark: string; name: string; code: string; unit: string; text: string; price: string; stock: string }
export interface Goods { text: string; skip: number; rows: Good[]; more: boolean; currency: string; offline: boolean; priced: boolean; buys: boolean }
export interface Line { mark: string; name: string; unit: string; quantity: string; gone?: boolean }
export interface Sum { untaxed: string; tax: string; total: string; currency: string; version: number }
export interface Place { mark: string; name: string; address: string }
export interface Wish { reference: string; address: string }
export interface List<Row> { rows: Row[]; more: boolean; skip: number }
export interface Order { mark: string; name: string; date: string; state: string; reference: string; total?: string; currency?: string }
export interface OrderLine { name: string; quantity: string; unit: string; delivered: string; price?: string; discount?: string; untaxed?: string }
export interface OneOrder { order: Order; address: string; lines: OrderLine[] }
export interface Shipment { mark: string; name: string; date: string; order: string }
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
        <a href="#/orders" [attr.aria-current]="here('orders') || here('order')">주문</a>
        <a href="#/shipments" [attr.aria-current]="here('shipments')">출고</a>
        @if (me.sees_prices) {<a href="#/invoices" [attr.aria-current]="here('invoices')">청구</a>}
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
      <button type="button" class="send" [disabled]="busy()" (click)="send.emit(typed())">{{money(sum.total, sum.currency)}} 주문하기</button>
    }
  </section>`})
export class Basket {
  readonly lines = input<Line[]>([]);
  readonly sum = input<Sum | null | undefined>();
  readonly places = input<Place[]>([]);
  readonly wish = input<Wish | undefined>();
  readonly busy = input(false);
  readonly brief = input(false);
  readonly send = output<Wish>();
  readonly drop = output<{line: Line; wish: Wish}>();
  readonly place = viewChild<ElementRef<HTMLSelectElement>>('place');
  readonly reference = viewChild<ElementRef<HTMLInputElement>>('reference');
  readonly amount = amount;
  readonly money = money;
  typed(): Wish { return {reference: this.reference()?.nativeElement.value ?? '', address: this.place()?.nativeElement.value ?? ''}; }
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
        <table><thead><tr><th>번호</th><th>나간 날</th><th>주문</th></tr></thead><tbody>
          @for (it of list.rows; track it.mark) {<tr><td>{{it.name}}</td><td>{{it.date}}</td><td>{{it.order}}</td></tr>}
        </tbody></table>
      } @else {<p class="quiet">나간 물건이 없습니다.</p>}
      <shop-turn [list]="list" at="shipments"/>
    }
  </section>`})
export class Shipments { readonly list = input<List<Shipment> | undefined>(); }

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
      </tbody></table>@if (it.order.total) {<p class="total">합계 {{money(it.order.total, it.order.currency)}}</p>}</section>
  }`})
export class OrderView {
  readonly it = input<OneOrder | undefined>();
  readonly amount = amount;
  readonly money = money;
  has(discount?: string) { return Number(discount ?? 0) > 0; }
}
