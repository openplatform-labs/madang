import { Component } from '@angular/core';
import { MadangComponent } from './host';
import { ValueLink } from './read-views';
import { ToneTag, type BadgeValue } from './components';

interface Work { id:string; title:string; sub?:string; amount?:string; due?:BadgeValue; location:string; action?:{id:string;label:string} }
@Component({
  selector: 'madang-queue', imports: [ValueLink,ToneTag],
  template: `@if (items().length) {
    <section class="work-queue" [attr.aria-labelledby]="id('-title')">
      <header><h2 [id]="id('-title')"><madang-value-link [to]="location()" [label]="value('title','')"/></h2>
        <strong>{{count()}}<small>건</small></strong></header>
      <ul>
        @for (item of items(); track item.id) {
          <li [attr.data-id]="item.id">
            <div class="work-info"><madang-value-link [to]="item.location" [label]="item.title"/>
              @if (item.sub) {<p>{{item.sub}}</p>}</div>
            <div class="work-meta">@if (item.due) {<madang-tag [badge]="item.due"/>}
              @if (item.amount) {<strong>{{item.amount}}</strong>}</div>
            @if (item.action; as action) {
              <button type="button" class="madang-button" [attr.data-action]="action.id" [attr.aria-disabled]="pending()" [attr.aria-label]="item.title + ' ' + action.label"
                (click)="act(item.id,action.id,$event)">{{action.label}}</button>
            }
          </li>
        }
      </ul>
      @if (location() && count() > items().length) {
        <madang-value-link [to]="location()" [label]="count() + '건 모두 보기'"/>
      }
    </section>
  } @else {<p class="queue-idle"><madang-value-link [to]="location()" [label]="value('emptyText','') || value('title','') + ' 없음'"/></p>}`,
})
export class WorkQueue extends MadangComponent {
  act(id: string, action: string, event: MouseEvent) {
    if (!this.pending()) void this.fire('onAction',{id,action},event.isTrusted);
  }
  items() { return this.value<Work[]>('items',[]); }
  count() { return this.value('count',0); }
  location() { return this.value<string|undefined>('location',undefined); }
}

@Component({
  selector: 'madang-stat', imports: [ValueLink],
  template: `<article class="stat-tile" [attr.data-tone]="value('tone','neutral')">
    <h3><madang-value-link [to]="location()" [label]="value('label','')"/></h3>
    <p class="stat-number">{{value('value','')}}</p>
    @if (value('note','')) {<p class="stat-note">{{value('note','')}}</p>}
    @if (points(); as plot) {
      <svg viewBox="0 0 96 28" width="96" height="28" role="img" [attr.aria-label]="value('label','') + ' 추이: ' + trend().join(', ')">
        <polyline [attr.points]="plot"/>
      </svg>
    }
  </article>`,
})
export class StatTile extends MadangComponent {
  location() { return this.value<string|undefined>('location',undefined); }
  trend() { return this.value<string[]>('trend',[]); }
  points() {
    const values = this.trend().map(Number);
    if (values.length < 2 || !values.every(Number.isFinite)) return '';
    const low = Math.min(...values), span = Math.max(...values) - low || 1;
    return values.map((value,i) => `${4+88*i/(values.length-1)},${24-20*(value-low)/span}`).join(' ');
  }
}

interface Period {value:string;label:string}
@Component({
  selector: 'madang-period',
  template: `@if (choices().length || before() || after()) {
    <div class="period" role="group" aria-label="기간">
      <button type="button" class="madang-button" data-step="left" [attr.aria-label]="before()?.label ? '앞 기간: '+before()?.label : '앞 기간'" [attr.aria-disabled]="!before()?.value" (click)="pick(before()?.value)">‹</button>
      <div class="period-choices">
        @for (option of choices(); track option.value) {
          <button type="button" class="facet" [attr.data-choice]="option.value" [attr.aria-pressed]="option.value === value('value','')" (click)="pick(option.value)">{{option.label}}</button>
        }
      </div>
      <button type="button" class="madang-button" data-step="right" [attr.aria-label]="after()?.label ? '뒤 기간: '+after()?.label : '뒤 기간'" [attr.aria-disabled]="!after()?.value" (click)="pick(after()?.value)">›</button>
    </div>
  }`,
})
export class PeriodBar extends MadangComponent {
  choices() {return this.value<Period[]>('choices',[]);}
  before() {return this.value<Period|null>('before',null);}
  after() {return this.value<Period|null>('after',null);}
  pick(set?: string) { if (set) void this.fire('onSelect',{set}); }
}

