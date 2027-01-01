import { Component, DestroyRef, ElementRef, inject, signal } from '@angular/core';
import { SearchComponent } from '@carbon/angular/search';
import { ContentSwitcherComponent, ContentSwitcherItemComponent } from '@carbon/angular/content-switcher';
import { MadangComponent } from './host';
import { toggleFacet } from './list-state';

interface Facet { id: string; label: string; group?: string; count?: number }
interface Group { value: string; label: string }

@Component({
  selector: 'madang-filter',
  imports: [SearchComponent, ContentSwitcherComponent, ContentSwitcherItemComponent],
  template: `
    <section class="filters" aria-label="목록 조건">
      <div class="filter-top">
        <cds-ng-search class="m-search" size="sm" [value]="typed() ?? value('query','')"
          [placeholder]="value('placeholder','찾기')" [labelText]="value('placeholder','찾기')" closeButtonLabelText="검색어 지우기"
          (searchInput)="type($event.detail.value)" (keydown.enter)="enter($event)"/>
        <button type="button" class="madang-button" data-kind="ghost" data-clear [attr.data-idle]="idle() ? '' : null" (click)="clear()">조건 지우기</button>
        <div class="view-options">
          @if (options().length) {
            <label class="group-select"><span>묶기</span><select data-group (change)="query({groupBy: $any($event.target).value})">
              <option value="" [selected]="!value('groupBy','')">{{value('view','table') === 'board' ? '기본' : '안 함'}}</option>
              @for (option of options(); track option.value) {<option [value]="option.value" [selected]="option.value === value('groupBy','')">{{option.label}}</option>}
            </select></label>
          }
          @if (views().length > 1) {
            <cds-ng-content-switcher size="sm" [value]="value('view','table')" aria-label="보기"
              (contentSwitcherSelected)="switchView($event.detail.item.value)">
              @for (view of views(); track view) {
                <cds-ng-content-switcher-item [value]="view" [attr.data-view]="view">{{labels[view] || view}}</cds-ng-content-switcher-item>
              }
            </cds-ng-content-switcher>
          }
        </div>
      </div>
      <div class="facets" role="group" aria-label="조건">
        @for (group of groups(); track $index) {
          <div class="facet-group" [class.segmented]="group.length > 1" [attr.role]="group.length > 1 ? 'group' : null"
            [attr.aria-label]="group.length > 1 ? groupName(group[0].group) : null">
            @for (facet of group; track facet.id) {
              <button type="button" class="facet" [attr.data-facet]="facet.id" [attr.aria-pressed]="isSelected(facet.id)"
                (click)="toggle(facet.id)">{{facet.label}}{{facet.count === undefined ? '' : ' ' + facet.count}}</button>
            }
          </div>
        }
      </div>
    </section>`,
})
export class FilterBar extends MadangComponent {
  readonly labels: Record<string,string> = { table: '표', board: '보드', chart: '차트', gantt: '간트', calendar: '달력' };
  readonly typed = signal<string | undefined>(undefined);
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private timer?: ReturnType<typeof setTimeout>;

  constructor() {
    super();
    inject(DestroyRef).onDestroy(() => clearTimeout(this.timer));
  }
  facets() { return this.value<Facet[]>('facets',[]); }
  groups() { return [...Map.groupBy(this.facets(), facet => facet.group || facet).values()]; }
  groupName(group?: string) {
    const labels: Record<string,string> = {invoice: '청구 상태', delivery: '출고 상태', who: '담당자', state: '상태'};
    if (group?.startsWith('extra.')) return this.facets().find(f => f.group === group)?.label.split(': ')[0] ?? '조건 묶음';
    return group ? labels[group] ?? '조건 묶음' : '조건';
  }
  options() { return this.value<Group[]>('groupOptions',[]); }
  views() { return this.value<string[]>('views',[]); }
  isSelected(id: string) { return this.value<string[]>('selected',[]).includes(id); }

  type(text: string) {
    this.typed.set(text);
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.commit(), 350);
  }

  enter(event: Event) {
    if (!(event as KeyboardEvent).isComposing) this.commit();
  }

  commit() {
    const text = this.typed()?.trim();
    if (text !== undefined && text !== this.value('query','')) this.query({query: text});
  }

  query(changes: Record<string, unknown>) {
    clearTimeout(this.timer);
    const text = this.typed();
    if (text !== undefined) this.write('query',text.trim());
    for (const [name, value] of Object.entries(changes)) this.write(name, value);
    this.write('offset',0);
    void this.fire('onQuery');
  }

  toggle(id: string) {
    this.query({ selected: toggleFacet(this.facets().map(f => f.id), this.value<string[]>('selected',[]), id) });
  }

  idle() { return !(this.typed()?.trim() || this.value('query','') || this.value<string[]>('selected',[]).length); }

  clear() {
    this.typed.set('');
    this.query({ query: '', selected: [] });
    this.element.querySelector('cds-ng-search')?.shadowRoot?.querySelector('input')?.focus();
  }

  switchView(view: string) {
    if (this.views().includes(view) && view !== this.value('view','')) void this.fire('onView',{view});
  }
}
