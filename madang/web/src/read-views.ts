import { ApplicationRef, Component, DestroyRef, ElementRef, afterNextRender, effect, inject, input, signal } from '@angular/core';
import { ComponentHostComponent, type ComponentKey } from '@a2ui/angular';
import { NgTemplateOutlet } from '@angular/common';
import { EMPTY, RecordControl, type Ref } from './inputs';
import { LiveValue } from './live-value';
import { codeIn, isStrayCode, watchScans } from './kit/scan.js';
import { letterOf, SAVE_KEYS } from './kit/keys.js';
import { groupDigits, readDecimal } from './kit/decimal.js';
import { josa } from './kit/josa.js';
import { Host, MadangComponent, href } from './host';
import { type BadgeValue, ToneTag } from './components';
import { isMinus } from './list-state';
import { CarbonIcon } from './icons';

interface Link { label: string; location?: string }
interface Stage extends Link { value: string; off?: boolean }
interface Step { id: string; label: string; status: 'done'|'active'|'todo'; hint?: string; docs: FlowDoc[] }
interface FlowDoc { id: string; title: string; state: BadgeValue; amount?: string; date?: string; location?: string; current?: boolean }

@Component({
  selector: 'madang-caption', imports: [ComponentHostComponent],
  template: `<div class="content-card"><a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child()"/></div>`,
})
export class Card extends MadangComponent { child() { return this.value<ComponentKey>('child',''); } }

@Component({
  selector: 'madang-list', imports: [ComponentHostComponent],
  template: `<ul class="content-list" [class.horizontal]="value('direction','vertical') === 'horizontal'">
    @for (child of children(); track $index) {<li><a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/></li>}
  </ul>`,
})
export class BasicList extends MadangComponent { children() { return this.value<ComponentKey[]>('children',[]); } }

@Component({ selector: 'madang-divider', template: `<hr class="content-divider" [class.vertical]="value('axis','horizontal') === 'vertical'">` })
export class Divider extends MadangComponent {}

@Component({
  selector: 'madang-basic-icon', imports: [CarbonIcon],
  template: `<madang-icon [name]="icon()"/>`,
})
export class BasicIcon extends MadangComponent {
  icon() {
    const key = this.value<string>('name','');
    return ({ check: 'check', close: 'close', add: 'add', warning: 'warning', info: 'information',
      arrowForward: 'next', arrowBack: 'back', menu: 'menu', edit: 'edit', upload: 'upload', download: 'download',
      delete: 'close', search: 'search', visibility: 'view', favorite: 'favorite', settings: 'settings',
      calendarToday: 'today', accountCircle: 'user', mail: 'mail' } as Record<string,string>)[key] ?? 'information';
  }
}

@Component({
  selector: 'madang-basic-button', imports: [ComponentHostComponent],
  template: `<button type="button" [attr.data-kind]="value('variant','')" class="madang-button" (click)="fire('action',{},$event.isTrusted)">
    <a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child()"/>
  </button>`,
})
export class BasicButton extends MadangComponent { child() { return this.value<ComponentKey>('child',''); } }

@Component({
  selector: 'madang-section', imports: [ComponentHostComponent],
  template: `@if (!has('shownBy') || value('shownBy','') === value('shownFor','')) {
    <section class="doc-section" [attr.data-screen-only]="value('screenOnly',false) ? '' : null"
      [attr.aria-labelledby]="value('title','') ? id('-title') : null">
      @if (value('title','') || value('note','')) {
        <header class="doc-section-head">
          @if (value('title','')) {<h2 [id]="id('-title')">{{value('title','')}}</h2>}
          @if (value('note','')) {<p>{{value('note','')}}</p>}
        </header>
      }
      <div class="section-grid" [attr.data-columns]="value('columns',2)">
        @for (child of children(); track $index) {<a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/>}
      </div>
    </section>
  }`,
})
export class Section extends MadangComponent { children() { return this.value<ComponentKey[]>('children',[]); } }

@Component({
  selector: 'madang-split', imports: [ComponentHostComponent],
  template: `<div class="split-main"><a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="main()"/></div>
    <aside class="split-side"><a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="side()"/></aside>`,
})
export class Split extends MadangComponent {
  main() { return this.value<ComponentKey>('main',''); }
  side() { return this.value<ComponentKey>('side',''); }
}

@Component({
  selector: 'madang-value-link',
  template: `@if (to(); as location) {<a [href]="href(location)" (click)="host.follow($event,location)">{{label()}}</a>} @else {<span>{{label()}}</span>}`,
})
export class ValueLink {
  readonly host = inject(Host);
  readonly to = input<string | undefined>();
  readonly label = input<string | undefined>();
  readonly href = href;
}

@Component({
  selector: 'madang-field', imports: [ToneTag, ValueLink],
  template: `<dl class="read-field" [attr.data-wide]="value('wide',false) || value('kind','') === 'multiline' ? '' : null"
    [class.long-field]="long()"
    [attr.data-screen-only]="value('screenOnly',false) ? '' : null">
    <dt>{{value('label','')}} @if (value('help','')) {<small>{{value('help','')}}</small>}</dt>
    <dd [class.multiline]="value('kind','') === 'multiline'">
      @if (tags(); as items) {
        @for (tag of items; track $index) {<madang-tag [badge]="tag"/>} @empty {—}
      } @else if (records(); as items) {
        @for (item of items; track $index) {<madang-value-link [to]="item.location" [label]="item.label"/>{{ $last ? '' : ', ' }}} @empty {—}
      } @else {<madang-value-link [to]="location()" [label]="value('value','') || '—'"/>}
    </dd>
  </dl>`,
})
export class Field extends MadangComponent {
  tags() { return this.value<BadgeValue[] | null>('tags',null); }
  records() { return this.value<Link[] | null>('records',null); }
  location() { return this.value<string | undefined>('location',undefined); }
  long() {
    return (this.records()?.map(item=>item.label).join(', ') ?? this.value('value','')).length > 32;
  }
}

@Component({
  selector: 'madang-stage',
  template: `@if (stages().length) {<ol aria-label="상태" class="stage-track">
    @for (stage of stages(); track stage.value; let i = $index) {
      <li [attr.data-stage-state]="state(i)" [attr.aria-current]="i === current() ? 'step' : null">
        @if (has('onSelect') && i !== current()) {
          <button type="button" class="madang-button" [attr.aria-disabled]="pending()" (click)="select(stage.value,$event)"><span class="stage-label"><span aria-hidden="true">{{mark(i)}}</span> <span>{{stage.label}}</span><span class="sr-only"> {{stateLabel(i)}}</span></span></button>
        } @else {<span class="stage-label"><span aria-hidden="true">{{mark(i)}}</span> <span>{{stage.label}}</span><span class="sr-only"> {{stateLabel(i)}}</span></span>}
      </li>
    }
  </ol>}`,
})
export class StageTrack extends MadangComponent {
  stages() { return this.value<Stage[]>('stages',[]).filter(stage => !stage.off || stage.value === this.value('value','')); }
  current() { return this.stages().findIndex(stage => stage.value === this.value('value','')); }
  select(value: string, event: MouseEvent) {
    if (!this.pending()) void this.fire('onSelect',{value},event.isTrusted);
  }
  state(index: number) {
    const current = this.current();
    if (index === current) return this.stages()[current]?.off ? 'off' : 'now';
    return index < current && !this.stages()[current]?.off ? 'past' : 'next';
  }
  stateLabel(index: number) {
    return {past:'지남', now:'', next:'시작 전', off:''}[this.state(index)];
  }
  mark(index: number) {
    return {past:'✓', now:'◉', next:'○', off:'×'}[this.state(index)];
  }
}

interface RelatedItem { id: string; label: string; count: number }

@Component({
  selector: 'madang-related',
  template: `@if (items().length) {<nav aria-label="관련 문서"><ul class="related-line">
    @for (item of items(); track item.id) {
      <li><button type="button" class="madang-button" data-kind="ghost" [attr.data-related]="item.id" [attr.aria-disabled]="pending()"
        (click)="open(item.id,$event)"><span>{{item.label}}</span> <strong>{{item.count.toLocaleString('ko-KR')}}</strong><span class="sr-only">건 보기</span></button></li>
    }
  </ul></nav>}`,
})
export class RelatedLine extends MadangComponent {
  items() { return this.value<RelatedItem[]>('items',[]); }
  open(id: string, event: MouseEvent) {
    if (!this.pending()) void this.fire('onOpen',{id},event.isTrusted);
  }
}

@Component({
  selector: 'madang-flow', imports: [ValueLink, ToneTag],
  template: `<section class="flow-panel" [attr.aria-labelledby]="id('-title')">
    <h2 [id]="id('-title')">문서 흐름</h2>
    <ol>
      @for (step of steps(); track step.id) {
        <li [attr.data-state]="step.status" [attr.aria-current]="step.status === 'active' ? 'step' : null">
          <div class="step-head">
            <span class="step-mark" aria-hidden="true">{{marks[step.status]}}</span>
            <h3>{{step.label}}</h3><small>{{states[step.status]}}</small>
          </div>
          @for (doc of step.docs; track doc.id) {
            <div class="flow-document" [attr.aria-current]="doc.current ? 'true' : null">
              <madang-value-link [to]="doc.current ? undefined : doc.location" [label]="doc.title"/>
              @if (doc.amount) {<span [attr.data-minus]="isMinus(doc.amount) ? '' : null">{{doc.amount}}</span>}
              @if (!doc.current) {<div class="flow-meta"><madang-tag [badge]="doc.state"/><span>{{doc.date}}</span></div>}
            </div>
          } @empty {<p>{{step.hint || '아직 없음'}}</p>}
        </li>
      }
    </ol>
  </section>`,
})
export class FlowStrip extends MadangComponent {
  readonly isMinus = isMinus;
  readonly states = {done:'끝남',active:'진행 중',todo:'시작 전'};
  readonly marks = {done:'✓',active:'◉',todo:'○'};
  steps() { return this.value<Step[]>('steps',[]); }
}

type ItemValue = string | boolean | Ref | Ref[];
interface ItemColumn {
  field:string; label:string; kind?:string; digits?:number; width?:string; screenOnly?:boolean; opens?:string;
  options?:{value:string;label:string;tone?:string}[];
  required?:boolean; readonly?:boolean; help?:string; placeholder?:string; source?:string;
}
interface ItemRow {
  id:string; kind?:'section'|'note'|'item'; cells:Record<string,ItemValue>; readonly?:string[];
  errors?:Record<string,string>; of?:string; fixed?:boolean; codes?:string[]; single?:boolean;
}
const rowLabels = {item:'줄',section:'구역',note:'메모'};
let rowSerial = 0;

@Component({
  selector: 'madang-lines', imports: [ValueLink, ToneTag, RecordControl, LiveValue, NgTemplateOutlet],
  templateUrl: './line-items.html',
})
export class LineItems extends MadangComponent {
  private readonly app = inject(ApplicationRef);
  readonly isMinus = isMinus;
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly dialogWidth = signal(0);
  readonly words = josa;
  readonly announcement = signal('');
  readonly missed = signal('');
  readonly dragging = signal<{id:string;to:number} | null>(null);
  readonly typing = signal<{row:string;field:string;raw:string;before:ItemValue} | null>(null);
  private press?: {pointer:number;id:string;x:number;y:number};
  private readonly searches = new Map<string,(query:string,signal:AbortSignal)=>Promise<Ref[]>>();
  constructor() {
    super();
    const observer = new ResizeObserver(([entry]) => this.dialogWidth.set(entry.contentRect.width));
    afterNextRender(() => {
      const table = this.element.querySelector('.line-scroll');
      if (this.inDialog() && table) observer.observe(table);
    });
    inject(DestroyRef).onDestroy(() => observer.disconnect());
    inject(DestroyRef).onDestroy(watchScans((code: string) => {
      if (!this.codes().length || !this.element.getClientRects().length ||
          (document.querySelector('dialog[open]') && !this.element.closest('dialog[open]'))) return false;
      this.goTo(code);
      return true;
    }));
  }
  editable() { return !this.value('readonly',false); }
  allows(name: string) { return this.editable() && this.value(name,true); }
  locked(row: ItemRow, col: ItemColumn) {return col.readonly || row.readonly?.includes(col.field);}
  label(i: number, col: ItemColumn) {return `${i+1}번째 줄 ${col.label}`;}
  cellId(row: ItemRow, col: ItemColumn) {return this.id(`-${row.id}-${col.field}`);}
  tableError() {return this.value('error','') || this.value<string[]>('validationErrors',[])[0] || '';}
  freshId() {return `new_${Date.now().toString(36)}_${++rowSerial}`;}
  recordValue(row: ItemRow,col: ItemColumn) {return (row.cells[col.field] as Ref|Ref[]|undefined) ?? (col.kind === 'records' ? [] : EMPTY);}
  noteColumn(row: ItemRow): ItemColumn {
    const label = row.kind === 'section' ? '구역 이름' : '메모';
    return {field:this.titleField(),kind:'text',label,placeholder:label};
  }
  searchFor(row: string, col: ItemColumn) {
    const key = JSON.stringify([row,col.field,col.source]);
    if (!this.searches.has(key)) this.searches.set(key,(query,signal) =>
      this.ask<Ref>('recordSearch',{source:col.source ?? '',row,query,limit:13},signal));
    return this.searches.get(key)!;
  }
  problem(row: ItemRow, col: ItemColumn) {
    if (row.errors?.[col.field]) return row.errors[col.field];
    const current = row.cells[col.field];
    return this.editable() && this.numeric(col) && current &&
      !(this.typing()?.row === row.id && this.typing()?.field === col.field)
      ? readDecimal(String(current),col.digits).error ?? '' : '';
  }
  about(row: ItemRow,col: ItemColumn) {
    return [this.problem(row,col) && this.cellId(row,col)+'-error', col.help && this.id('-help-'+col.field)].filter(Boolean).join(' ') || null;
  }
  private change(rows: ItemRow[], row: string, op: string, field = '') {
    if (this.surfaceId() === 'main' && this.host.saving()) return;
    this.write('lines',rows);
    void this.fire('onChange',{row,field,op});
  }
  private withCell(row: string, field: string, value: ItemValue) {
    return this.currentRows().map(line => line.id === row ? {...line,cells:{...line.cells,[field]:value}} : line);
  }
  put(row: string, field: string, value: ItemValue) {this.change(this.withCell(row,field,value),row,'set',field);}
  add(kind: NonNullable<ItemRow['kind']>) {
    const row = {id:this.freshId(),kind,cells: kind === 'item'
      ? structuredClone(this.value<Record<string,ItemValue>>('newLine',{})) : {[this.titleField()]:''}};
    const rows = [...this.currentRows(),row];
    this.change(rows,row.id,'add');
    this.announcement.set(`${rowLabels[kind]} 추가: ${rows.length}번째`);
    this.focusCell(row.id);
  }
  split(original: ItemRow) {
    const blank = (kind?:string): ItemValue => kind === 'record' ? EMPTY : kind === 'records' ? [] : kind === 'check' ? false : '';
    const cells = Object.fromEntries(this.columns().map(col => [col.field,this.locked(original,col) ? original.cells[col.field] : blank(col.kind)]));
    const {readonly,codes} = original;
    const row: ItemRow = {id:this.freshId(),of:original.of || original.id,cells, ...(readonly && {readonly}), ...(codes && {codes})};
    const at = this.currentRows().findIndex(item => item.id === original.id)+1;
    this.change(this.currentRows().toSpliced(at,0,row),row.id,'split');
    this.announcement.set(`${at}번째 줄을 나누었습니다.`);
    this.focusCell(row.id);
  }
  remove(id: string) {
    const at = this.currentRows().findIndex(row => row.id === id);
    const next = this.currentRows()[at+1] ?? this.currentRows()[at-1];
    this.change(this.currentRows().filter(row => row.id !== id),id,'remove');
    this.announcement.set(`${at+1}번째 줄을 지웠습니다.`);
    requestAnimationFrame(() => (this.rowElement(next?.id)?.querySelector<HTMLElement>('[data-remove]') ??
      this.element.querySelector<HTMLElement>('[data-add]'))?.focus());
  }
  private move(id: string,to: number) {
    const rows = this.currentRows();
    const from = rows.findIndex(row => row.id === id);
    const at = Math.max(0,Math.min(to,rows.length-1));
    if (from < 0 || at === from) return;
    const rest = rows.filter(row => row.id !== id);
    rest.splice(at,0,rows[from]);
    this.change(rest,id,'move');
    this.announcement.set(`${at+1}번째로 옮겼습니다.`);
  }
  private rowElement(id?: string) {return id ? this.element.querySelector<HTMLElement>(`[data-row="${CSS.escape(id)}"]`) : null;}
  private focusCell(id: string,field?: string) {
    const focus = () => {
      const cells = [...(this.rowElement(id)?.querySelectorAll<HTMLElement>('[data-cell]') ?? [])];
      const cell = cells.find(item => item.dataset['cell'] === field) ?? cells[0];
      cell?.focus();
      return !!cell;
    };
    if (focus()) return;
    // A new line is drawn at once: what is typed next, or scanned, must not end up in the line before.
    this.app.tick();
    if (!focus()) requestAnimationFrame(focus);
  }
  handleKey(event: KeyboardEvent,id: string) {
    const dir = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0;
    if (!dir) return;
    event.preventDefault();
    this.move(id,this.currentRows().findIndex(row => row.id === id)+dir);
    requestAnimationFrame(() => this.rowElement(id)?.querySelector<HTMLElement>('.line-handle')?.focus());
  }
  startDrag(event: PointerEvent,id: string) {
    if (event.button !== 0) return;
    this.press = {pointer:event.pointerId,id,x:event.clientX,y:event.clientY};
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }
  drag(event: PointerEvent) {
    const start = this.press;
    if (!start || event.pointerId !== start.pointer ||
        (!this.dragging() && Math.hypot(event.clientX-start.x,event.clientY-start.y) < 6)) return;
    const rows = this.currentRows().filter(row => row.id !== start.id);
    const at = rows.findIndex(row => {
      const box = this.rowElement(row.id)?.getBoundingClientRect();
      return box && event.clientY < box.top+box.height/2;
    });
    this.dragging.set({id:start.id,to:at < 0 ? rows.length : at});
    const top = document.querySelector('.top')?.getBoundingClientRect().bottom ?? 0;
    const bottom = document.querySelector('.editing .doc-actions')?.getBoundingClientRect().top ?? innerHeight;
    if (event.clientY < top + 36) window.scrollBy(0,-12);
    else if (event.clientY > bottom - 36) window.scrollBy(0,12);
  }
  offsetOf(id: string) {
    const moving = this.dragging()?.id;
    return id === moving ? -1 : this.currentRows().filter(row => row.id !== moving).findIndex(row => row.id === id);
  }
  endDrag(event: PointerEvent,commit: boolean) {
    if (this.press?.pointer !== event.pointerId) return;
    const move = this.dragging();
    this.press = undefined;
    this.dragging.set(null);
    if (commit && move) this.move(move.id,move.to);
  }

  begin(event: FocusEvent,row: ItemRow,col: ItemColumn) {
    const before = this.currentRows().find(item => item.id === row.id)?.cells[col.field] ?? '';
    const control = event.target as HTMLInputElement;
    const raw = this.numeric(col) ? String(before) : control.value;
    this.typing.set({row:row.id,field:col.field,raw,before});
    if (this.numeric(col)) { control.value = raw; control.select(); }
  }
  type(event: Event,row: ItemRow,col: ItemColumn) {
    const raw = (event.target as HTMLInputElement).value;
    const previous = this.typing();
    const before = previous?.row === row.id && previous.field === col.field ? previous.before : row.cells[col.field] ?? '';
    this.typing.set({row:row.id,field:col.field,raw,before});
    this.missed.set('');
    const value = this.numeric(col) ? readDecimal(raw,col.digits).value : raw;
    this.write('lines',this.withCell(row.id,col.field,value));
  }
  shown(row: ItemRow,col: ItemColumn) {
    const editing = this.typing();
    return editing?.row === row.id && editing.field === col.field ? editing.raw : this.text(row,col);
  }
  blur(event: FocusEvent) {
    const target = event.target as HTMLInputElement | HTMLTextAreaElement;
    const row = target.closest<HTMLElement>('[data-row]')?.dataset['row'];
    const field = target.dataset['cell'];
    if (row && field) this.finish(row,field);
  }
  finish(row: string,field: string,clear = true) {
    const editing = this.typing();
    if (editing?.row !== row || editing.field !== field) return;
    const col = this.columns().find(item => item.field === field);
    const value = col && this.numeric(col) ? readDecimal(editing.raw,col.digits).value : editing.raw;
    if (clear) this.typing.set(null);
    else this.typing.set({...editing,before:value});
    if (editing.before !== value) void this.fire('onChange',{row,field,op:'set'});
  }
  key(event: KeyboardEvent) {
    if (event.isComposing || event.defaultPrevented || event.repeat) return;
    if (event.key === 'Escape' && this.press) {
      this.press = undefined;
      this.dragging.set(null);
      event.preventDefault();
      return;
    }
    const input = event.target as HTMLInputElement;
    const field = input.dataset['cell'];
    const row = this.currentRows().find(item => item.id === input.closest<HTMLElement>('[data-row]')?.dataset['row']);
    if (!row || !field) return;
    const col = this.columns().find(item => item.field === field) ?? this.noteColumn(row);
    const at = this.currentRows().indexOf(row);
    const direction = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0;
    if (direction && event.altKey && this.allows('canReorder')) {
      input.blur();
      this.move(row.id,at+direction);
      requestAnimationFrame(() => this.focusCell(row.id,field));
    } else if (direction && this.numeric(col)) {
      const next = this.currentRows()[at+direction];
      if (next) this.focusCell(next.id,field);
    } else if (event.key === 'Enter' && !event.shiftKey && !event.metaKey && !event.ctrlKey && !event.altKey) {
      if (this.takeCode(input,row,col)) {event.preventDefault(); return;}
      this.finish(row.id,field,false);
      const missing = (!row.kind || row.kind === 'item') && this.columns().slice(this.columns().indexOf(col)+1)
        .find(item => this.numeric(item) && !this.locked(row,item) && !this.text(row,item));
      const next = this.currentRows().slice(at+1).find(item => !this.locked(item,col)) ?? this.currentRows()[at+1];
      if (missing) this.focusCell(row.id,missing.field);
      else if (next) this.focusCell(next.id,col.field);
      else if (this.allows('canAdd')) this.add('item');
      else return;
    } else return;
    event.preventDefault();
  }
  codes() {return this.editable() ? this.currentRows().flatMap(row => row.codes ?? []) : [];}
  private takeCode(input: HTMLInputElement,row: ItemRow,col: ItemColumn) {
    if (!this.codes().length || ['record','records','check','select'].includes(col.kind ?? '')) return false;
    const typed = input.value;
    const found = codeIn(typed,this.codes(),this.numeric(col));
    if (!found && !(this.numeric(col) && isStrayCode(input.value))) return false;
    const before = this.typing()?.before ?? row.cells[col.field] ?? '';
    const value = found?.before ? readDecimal(found.before,col.digits).value : before;
    this.typing.set({row:row.id,field:col.field,raw:String(value),before:value});
    input.value = String(value);
    if (value !== before) this.put(row.id,col.field,value);
    else this.write('lines',this.withCell(row.id,col.field,value));
    this.goTo(found?.code ?? typed.trim());
    return true;
  }
  private goTo(code: string) {
    const matches = this.currentRows().filter(row => row.codes?.some(key => key.toLowerCase() === code.toLowerCase()));
    this.missed.set(matches.length ? '' : code);
    if (!matches.length) { (document.activeElement as HTMLInputElement)?.select?.(); return; }
    const open = (row: ItemRow) => this.columns().filter(col => !this.locked(row,col));
    const missing = (row: ItemRow) => open(row).find(col => !this.numeric(col) && !this.text(row,col));
    const row = matches.find(missing) ?? matches[0];
    const col = missing(row) ?? open(row).findLast(item => this.numeric(item)) ?? open(row)[0];
    if (!col) return;
    if (row.single && this.numeric(col) && !Number(row.cells[col.field])) this.put(row.id,col.field,'1');
    this.focusCell(row.id,col.field);
  }

  columns() { return this.value<ItemColumn[]>('columns',[]); }
  private inDialog() { return this.surfaceId() === 'dialog'; }
  private dialogColumnWidth(col: ItemColumn) {
    if (this.productColumn(col) || col === this.columns()[0]) return 264;
    if (col.width === 'wide') return 180;
    if (col.kind === 'date') return 144;
    if (col.kind === 'record' || col.kind === 'records' || col.kind === 'select') return 132;
    if (col.kind === 'money') return 112;
    if (col.kind === 'check') return 56;
    return this.numeric(col) || col.width === 'narrow' ? 88 : 124;
  }
  dialogFit() {
    if (!this.inDialog() || !this.editable()) return null;
    const tools = this.allows('canReorder') ? 56 : 28;
    const needed = this.columns().reduce((total,col) => total + this.dialogColumnWidth(col),tools);
    return this.dialogWidth() >= needed ? 'table' : 'stacked';
  }
  share(col: ItemColumn) {
    if (this.productColumn(col)) return 38;
    if (col.label === '단위') return 7;
    if (col.label === '할인(%)') return 11;
    if (col.label === '단가') return 13;
    if (col.kind === 'money') return col.readonly ? 15 : 12;
    if (this.numeric(col)) return 8;
    if (col.kind === 'records') return col.field === 'tax_ids' ? 21 : 8;
    if (col.kind === 'check' || col.width === 'narrow') return 8;
    return col.width === 'wide' ? 14 : 10;
  }
  productColumn(col: ItemColumn) {
    return col.field === 'product_id' ||
      (col.field === this.titleField() && !this.columns().some(item => item.field === 'product_id'));
  }
  columnWidth(col: ItemColumn) {
    if (this.inDialog()) return String(this.dialogColumnWidth(col));
    const shares = this.columns().reduce((sum,column) => sum + this.share(column),0) || 1;
    const available = this.allows('canReorder') ? 93 : 96.5;
    return (available * this.share(col) / shares).toFixed(2) + '%';
  }
  rows() { return this.value<ItemRow[]>('lines',[]); }
  private currentRows() { return this.draftValue<ItemRow[]>('lines',[]); }
  titleField() { return this.value('titleField','name'); }
  leadAmount(row: ItemRow) {
    const last = this.columns().at(-1);
    const sides = this.columns().filter(col => col.kind === 'money' && ['debit','credit'].includes(col.field));
    if (sides.length === 2) return sides.find(col => this.text(row,col))?.field ?? '';
    return last?.kind === 'money' && this.text(row,last) ? last.field : '';
  }
  numeric(col: ItemColumn) { return col.kind === 'number' || col.kind === 'money'; }
  option(row: ItemRow, col: ItemColumn) { return col.options?.find(it => it.value === row.cells[col.field]); }
  tag(row: ItemRow, col: ItemColumn): BadgeValue | undefined {
    const it = this.option(row,col);
    return it?.tone ? {text:it.label,tone:it.tone} : undefined;
  }
  link(row: ItemRow, col: ItemColumn) {
    const ref = row.cells[col.field] as Ref | undefined;
    return col.opens && ref?.id ? `${col.opens}/${ref.id}` : undefined;
  }
  text(row: ItemRow,col: ItemColumn) {
    const raw = row.cells[col.field];
    if (col.kind === 'check') return raw ? '예' : '';
    if (col.kind === 'select') return this.option(row,col)?.label ?? '';
    if (col.kind === 'record') return (raw as Ref)?.label ?? '';
    if (Array.isArray(raw)) return raw.map(ref => ref.label).join(', ');
    return this.numeric(col) ? groupDigits(String(raw ?? ''),col.kind === 'money' ? col.digits : 0) : String(raw ?? '');
  }
  sectionSum(row: ItemRow) {
    const col = this.columns().at(-1);
    return row.kind === 'section' && col && this.numeric(col) ? this.text(row,col) : '';
  }
}

@Component({
  selector: 'madang-totals',
  template: `<dl class="doc-totals">@for (row of rows(); track $index) {
    <div [attr.data-kind]="row.kind || 'plain'"><dt>{{row.label}}</dt><dd [attr.data-minus]="isMinus(row.value) ? '' : null">{{row.value}}</dd></div>
  }</dl>
  @if (value('note','')) {<p class="totals-note">{{value('note','')}}</p>}`,
})
export class Totals extends MadangComponent { readonly isMinus = isMinus; rows() { return this.value<{label:string;value:string;kind?:string}[]>('rows',[]); } }

@Component({
  selector: 'madang-followers',
  template: `<section class="followers" aria-label="따르는 사람">
    <p>{{value('names','') ? '따르는 사람: ' + value('names','') : '따르는 사람이 없습니다.'}}</p>
    @if (has('onToggle')) {<button type="button" class="madang-button" [attr.aria-pressed]="value('following',false)" [attr.aria-disabled]="pending()" (click)="toggle($event.isTrusted)">{{value('following',false) ? '그만 따르기' : '따르기'}}</button>}
  </section>`,
})
export class Followers extends MadangComponent {
  toggle(trusted: boolean) { if (!this.pending()) void this.fire('onToggle',{on: !this.value('following',false)},trusted); }
}

interface Todo {id:string; text:string; who:string; due?:BadgeValue; over?:string; mayFinish?:boolean; mayDrop?:boolean}

@Component({
  selector: 'madang-todos', imports: [ToneTag],
  template: `<section class="todos" [attr.aria-labelledby]="id('-title')">
    <header><h2 [id]="id('-title')">할 일</h2>
      @if (has('onNew')) {<button type="button" class="madang-button" data-new [attr.aria-disabled]="pending()" (click)="add($event.isTrusted)">할 일 맡기기</button>}</header>
    @if (entries().length) {<ul>
      @for (entry of entries(); track entry.id) {
        <li [attr.data-id]="entry.id" [attr.data-over]="entry.over ? '' : null">
          <p>{{entry.text}}</p>
          <div class="todo-who"><span>{{entry.who}}</span>@if (entry.due) {<madang-tag [badge]="entry.due"/>}</div>
          @if (entry.over) {<p class="todo-over">{{entry.over}}</p>}
          @if (has('onClose') && (entry.mayFinish || entry.mayDrop)) {<div class="todo-act">
            @if (entry.mayFinish) {<button type="button" class="madang-button" data-action="done" [attr.aria-label]="entry.text + ' 끝냄'" [attr.aria-disabled]="pending()" (click)="close(entry.id,'done',$event.isTrusted)">끝냄</button>}
            @if (entry.mayDrop) {<button type="button" class="madang-button" data-action="dropped" [attr.aria-label]="entry.text + ' 그만두기'" [attr.aria-disabled]="pending()" (click)="close(entry.id,'dropped',$event.isTrusted)">그만두기</button>}
          </div>}
        </li>
      }
    </ul>}
  </section>`,
})
export class Todos extends MadangComponent {
  entries() { return this.value<Todo[]>('entries',[]); }
  add(trusted: boolean) { if (!this.pending()) void this.fire('onNew',{},trusted); }
  close(id: string, action: string, trusted: boolean) {
    if (!this.pending()) void this.fire('onClose',{id,action},trusted);
  }
}

interface Draft {id:string; ask:string; at:string; text?:string; basis?:string; state?:BadgeValue; reason?:string}

// The text comes from a machine that anybody outside may have talked to, so it is only ever text.
@Component({
  selector: 'madang-drafts', imports: [ToneTag],
  template: `<section class="drafts" [attr.aria-labelledby]="id('-title')">
    <h2 [id]="id('-title')">AI가 쓴 초안</h2>
    @if (has('onAsk')) {<div class="draft-ask">
      <textarea rows="2" aria-label="AI에 부탁할 말" [attr.aria-describedby]="id('-goes')" [value]="words()" [readOnly]="pending()" placeholder="예: 마지막 메일을 세 줄로 줄여 줘" (input)="words.set($any($event.target).value)"></textarea>
      <p class="draft-note" [id]="id('-goes')">부탁하면 이 말과 함께 AI에 나가는 것: {{value('goes','')}}</p>
      @if (failed()) {<p role="alert">부탁하지 못했습니다. 다시 눌러 보십시오.</p>}
      <button type="button" class="madang-button" data-ask [attr.aria-disabled]="!words().trim() || pending()" (click)="order($event.isTrusted)">초안 부탁하기</button>
    </div>}
    @if (entries().length) {<ul>
      @for (entry of entries(); track entry.id) {<li [attr.data-id]="entry.id">
        <div class="entry-head"><strong>{{entry.ask}}</strong><span>{{entry.at}}</span></div>
        @if (entry.state) {<madang-tag [badge]="entry.state"/>}
        @if (entry.reason) {<p class="draft-note">{{entry.reason}}</p>}
        @if (entry.text) {<p class="draft-text">{{entry.text}}</p>
          <p class="draft-note">AI가 쓴 초안입니다. 틀릴 수 있으니 확인하고 쓰십시오.@if (entry.basis) { 보고 쓴 것: {{entry.basis}}}</p>}
        @if (has('onDrop')) {<button type="button" class="madang-button" data-drop [attr.aria-label]="entry.ask + ' 초안 지우기'" [attr.aria-disabled]="pending()" (click)="drop(entry.id,$event.isTrusted)">지우기</button>}
      </li>}
    </ul>}
  </section>`,
})
export class Drafts extends MadangComponent {
  readonly words = signal('');
  readonly failed = signal(false);
  constructor() {
    super();
    effect(() => {
      const state = this.host.actionResult();
      if (state?.message?.action?.name !== 'draft.ask' || state.message.action.sourceComponentId !== this.componentId()) return;
      if (state.result === 'done') this.words.set('');
      this.failed.set(state.result === 'failed');
    });
  }
  entries() { return this.value<Draft[]>('entries',[]); }
  order(trusted: boolean) {
    const text = this.words().trim();
    if (text && !this.pending()) void this.fire('onAsk',{text},trusted);
  }
  drop(id: string, trusted: boolean) { if (!this.pending()) void this.fire('onDrop',{id},trusted); }
}

interface Entry {
  id:string; kind:string; at:string; author?:string; text?:string; changes?:{label:string;from:string;to:string}[];
  other?:string; subject?:string; state?:{text:string;tone:string}; reason?:string; undecided?:boolean; held?:boolean;
}

@Component({
  selector: 'madang-timeline', imports: [ToneTag],
  template: `<section class="timeline" [attr.aria-labelledby]="id('-title')">
    <h2 [id]="id('-title')">{{value('title','이력')}}</h2>
    @if (has('onPost')) {
      <div class="timeline-post">
        <textarea rows="2" aria-label="메모" [value]="memo()" [readOnly]="pending()" placeholder="메모를 남기십시오. 안에서만 보입니다."
          (input)="memo.set($any($event.target).value)" (keydown)="postKey($event)"></textarea>
        @if (failed()) {<p role="alert">메모를 남기지 못했습니다. 다시 눌러 보십시오.</p>}
        <button type="button" class="madang-button" [attr.aria-disabled]="!memo().trim() || pending()" (click)="post($event.isTrusted)">메모 남기기</button>
      </div>
    }
    <ol>
      @for (entry of entries(); track entry.id) {
        <li [attr.data-kind]="entry.kind" [attr.data-held]="entry.held ? '' : null">
          <div class="entry-head"><strong>{{entry.author}}</strong><span>{{entry.at}}</span></div>
          @if (entry.kind === 'received' || entry.kind === 'sent') {
            <div class="entry-way"><span>{{entry.kind === 'sent' ? '바깥으로 보냄' : '바깥에서 받음'}}</span><span class="entry-other">{{entry.other}}</span>
              @if (entry.state; as state) {<madang-tag [badge]="state"/>}</div>
            @if (entry.subject) {<h3>{{entry.subject}}</h3>}
            @if (entry.text) {<p>{{entry.text}}</p>}
            @if (entry.reason) {<p class="entry-reason">{{entry.reason}}</p>}
            @if (entry.undecided && has('onSettle')) {
              <p class="entry-reason">이미 갔을 수 있으면 상대에게 먼저 확인하십시오. 다시 보내면 두 번 갈 수 있습니다.</p>
              <div class="entry-settle" role="group" [attr.aria-label]="'보낸 말 정하기: ' + (entry.subject || entry.other)">
                <button type="button" class="madang-button" [attr.aria-disabled]="pending()" (click)="settle(entry.id,'sent',$event.isTrusted)">간 것으로 두기</button>
                <button type="button" class="madang-button" [attr.aria-disabled]="pending()" (click)="settle(entry.id,'again',$event.isTrusted)">다시 보내기</button>
              </div>
            }
            @if (entry.held && has('onSettle')) {
              <p class="entry-reason">상대에게 다른 길로 확인하기 전에는 이 글을 믿지 마십시오.</p>
              <div class="entry-settle" role="group" [attr.aria-label]="'온 답장 정하기: ' + (entry.subject || entry.other)">
                <button type="button" class="madang-button" [attr.aria-disabled]="pending()" (click)="settle(entry.id,'keep',$event.isTrusted)">대화에 붙이기</button>
                <button type="button" class="madang-button" [attr.aria-disabled]="pending()" (click)="settle(entry.id,'drop',$event.isTrusted)">버리기</button>
              </div>
            }
          } @else if (entry.text) {<p>{{words(entry.text)}}</p>}
          @if (entry.changes?.length) {<dl>
            @for (change of entry.changes; track $index) {
              <div><dt>{{change.label}}</dt><dd><del>{{change.from || '없음'}}</del><span class="sr-only">에서 </span><span aria-hidden="true"> → </span><ins>{{change.to || '없음'}}</ins></dd></div>
            }
          </dl>}
        </li>
      }
    </ol>
  </section>`,
})
export class Timeline extends MadangComponent {
  readonly memo = signal('');
  readonly failed = signal(false);
  readonly words = josa;
  constructor() {
    super();
    effect(() => {
      const state = this.host.actionResult();
      if (state?.message?.action?.name !== 'log.post' || state.message.action.sourceComponentId !== this.componentId()) return;
      if (state.result === 'done') this.memo.set('');
      this.failed.set(state.result === 'failed');
    });
  }
  entries() { return this.value<Entry[]>('entries',[]); }
  post(trusted: boolean) {
    const text = this.memo().trim();
    if (text && !this.pending()) void this.fire('onPost',{text},trusted);
  }
  settle(id: string, how: string, trusted: boolean) {
    if (!this.pending()) void this.fire('onSettle',{id,how},trusted);
  }
  postKey(event: KeyboardEvent) {
    if (!event.isComposing && event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault(); this.post(event.isTrusted);
    }
  }
}

@Component({
  selector: 'madang-action-bar', imports: [ComponentHostComponent],
  host: {'(window:keydown)':'key($event)'},
  template: `@if (value('visible',true)) {<div class="doc-actions" role="group" aria-label="문서 행동">
    @if (value('text','')) {<p>{{value('text','')}}</p>}
    <div class="edit-buttons"><span role="status">{{host.saving() && !host.connection()?.waiting ? '저장하는 중입니다.' : ''}}</span><kbd aria-hidden="true">{{shortcut}}</kbd>
      @for (child of children(); track $index) {<a2ui-component-host [surfaceId]="surfaceId()" [componentKey]="child"/>}
    </div>
  </div>}`,
})
export class ActionBar extends MadangComponent {
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private frame?: number;
  readonly shortcut = SAVE_KEYS;
  constructor() {
    super();
    inject(DestroyRef).onDestroy(() => { if (this.frame !== undefined) cancelAnimationFrame(this.frame); });
  }
  children() { return this.value<ComponentKey[]>('children',[]); }
  key(event: KeyboardEvent) {
    if (this.surfaceId() !== 'main' || !this.host.editing() || document.querySelector('dialog[open]')) return;
    const button = () => this.element.querySelector<HTMLButtonElement>('button[data-primary]');
    const target = event.target as HTMLElement;
    if ((event.metaKey || event.ctrlKey) && !event.altKey && letterOf(event) === 's') {
      event.preventDefault();
      if (event.repeat || this.frame !== undefined) return;
      const save = () => {
        if (!this.element.isConnected) return;
        const field = document.activeElement;
        if (field instanceof HTMLElement && field.matches('#main :is(input,select,textarea)')) {
          field.blur();
          field.focus({preventScroll:true});
        }
        this.frame = requestAnimationFrame(() => {
          this.frame = undefined;
          button()?.click();
        });
      };
      if (event.isComposing) target.addEventListener('compositionend',() => queueMicrotask(save),{once:true});
      else save();
      return;
    }
    if (event.key !== 'Enter' || event.defaultPrevented || event.isComposing || event.shiftKey || event.ctrlKey ||
        event.metaKey || event.altKey || !target.matches('#main :is(madang-input,madang-record) :is(input,select)')) return;
    event.preventDefault();
    if (event.repeat) return;
    const controls = [...document.querySelectorAll<HTMLElement>(
      '#main :is(madang-input,madang-record) :is(input,select,textarea), #main [data-add="item"]')];
    const next = controls.find(control => (target.compareDocumentPosition(control) & Node.DOCUMENT_POSITION_FOLLOWING) &&
      control.getClientRects().length && !control.matches(':disabled,[readonly]'));
    (next ?? button())?.focus();
  }
}
