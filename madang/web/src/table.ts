import { computed, Component, effect, ElementRef, inject, signal, viewChild } from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { ComponentHostComponent, type ComponentKey } from '@a2ui/angular';
import { MadangComponent } from './host';
import { CarbonIcon } from './icons';
import { listPresentation } from './presentation';
import { href } from './host';
import { ToneTag, type BadgeValue } from './components';
import { padding } from './kit/decimal.js';
import { isMinus, moveRow, nextPage, nextSort, selectRows, toggleRows } from './list-state';

interface Column { field: string; label: string; type?: string; sortable?: boolean; hideNarrow?: boolean; unitOf?: string }
type Cell = string | boolean | BadgeValue | BadgeValue[];
interface Row { id: string; cells: Record<string, Cell>; tone?: string }
interface Group { key: string; label: string; count: number; rows?: Row[]; totals?: Record<string, string> }

@Component({
  selector: 'madang-table',
  imports: [ComponentHostComponent, NgTemplateOutlet, ToneTag, CarbonIcon],
  templateUrl: './table.html',
})
export class DataTable extends MadangComponent {
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly scroll = viewChild<ElementRef<HTMLElement>>('scroll');
  private readonly table = viewChild<ElementRef<HTMLTableElement>>('table');
  readonly figuresOverflow = signal(false);
  readonly active = signal('');
  private anchor?: string;

  constructor() {
    super();
    effect(onCleanup => {
      const scroll = this.scroll()?.nativeElement, table = this.table()?.nativeElement;
      if (!this.figures() || !scroll || !table) return;
      const measure = () => this.figuresOverflow.set(scroll.scrollWidth > scroll.clientWidth + 1);
      const observer = new ResizeObserver(measure);
      observer.observe(scroll);
      observer.observe(table);
      measure();
      onCleanup(() => observer.disconnect());
    });
  }

  readonly href = href;
  readonly storeFields = [{field:'maker',label:'제작자'},{field:'version',label:'버전'},{field:'store_id',label:'스토어'}];
  cards() { return listPresentation(this.host.location()) === 'cards'; }
  cardText(row: Row, field: string) { const cell = row.cells[field]; return typeof cell === 'string' ? cell : ''; }
  cardStatus(row: Row) {
    const cell = row.cells['state'];
    return this.badges(cell).at(0) ?? {text: this.cardText(row,'state')};
  }
  columns() { return this.value<Column[]>('columns', []); }
  groups() { return this.value<Group[] | null>('groups', null); }
  rows() { return this.value<Row[]>('rows', []); }
  openGroups() { return this.value<string[]>('openGroups', []); }
  totals() { return this.value<Record<string, string>>('totals', {}); }
  selection() { return this.value<string[]>('selection', []); }
  bulkActions() { return this.value<ComponentKey[]>('bulkActions', []); }
  emptyAction() { return this.value<ComponentKey | null>('emptyAction',null); }
  selectable() { return this.value('selectable',false); }
  ids() {
    return (this.groups()?.filter(group => this.openGroups().includes(group.key)).flatMap(group => group.rows ?? []) ?? this.rows()).map(row => row.id);
  }
  focusable(id: string) {
    const ids = this.ids();
    return (ids.includes(this.active()) ? this.active() : ids[0]) === id ? 0 : -1;
  }
  selectedHere() { return this.ids().filter(id => this.selection().includes(id)).length; }
  empty() { return !(this.groups() ?? this.rows()).length; }
  sumStart(sums: Record<string,string>) {
    const columns = this.columns();
    const first = columns.findIndex((col, i) => i > 0 && Object.hasOwn(sums,col.field));
    return first < 0 ? columns.length : first;
  }
  narrowLeading(sums: Record<string,string>) {
    if(this.figures()) return [];
    return this.columns().slice(1,this.sumStart(sums)).filter(col => col.hideNarrow);
  }
  hasTotals() { return Object.keys(this.totals()).length > 0; }
  badges(value: Cell) {
    return Array.isArray(value) ? value : typeof value === 'object' && value ? [value] : [];
  }
  figures() { return this.host.location().startsWith('report/'); }
  figureText(col: Column) {
    // Report descriptors use plain text for these reference numbers and units.
    return !this.numeric(col) && col.type !== 'date' && !col.unitOf &&
      !['단위','전표','입출고'].includes(col.label);
  }
  figureIndent(cell: Cell) { return typeof cell === 'string' && cell.startsWith('\u2003'); }
  figureName(cell: Cell) { return this.figureIndent(cell) ? (cell as string).trimStart() : cell; }
  readonly pads = computed(()=>new Map(this.columns().filter(col=>this.numeric(col)).map(col=>[
    col.field,padding([...this.rows().flatMap(row=>this.parts(row.cells[col.field])),
      ...(this.groups() ?? []).flatMap(group=>[...(group.rows ?? []).flatMap(row=>this.parts(row.cells[col.field])),
        ...this.parts(group.totals?.[col.field])]),...this.parts(this.totals()[col.field])]) as (value:string)=>string,
  ])));
  parts(value: unknown) { return typeof value==='string' ? value.split(' · ') : []; }
  pad(col:Column,value:string) { return this.pads().get(col.field)?.(value) ?? ''; }
  cellPad(col:Column,cell:Cell) { return typeof cell === 'string' ? this.pad(col,cell) : ''; }
  figureRow(row:Row) {return this.figures() && this.has('onOpen') && /^\d+-[a-f0-9]{16}$/.test(row.id);}
  readonly isMinus = isMinus;
  isIdentifier(cell: Cell) {
    return typeof cell === 'string' && cell.length <= 20 && /^[A-Z0-9]+(?:[-/][A-Z0-9]+)+$/i.test(cell);
  }
  canSort() { return this.columns().some(col => col.sortable); }
  sortValue() { return this.value('sort',''); }
  narrowTitle(row: Row) {
    const [first, ...rest] = this.columns();
    return row.cells[first?.field] ? first?.field : rest.find(col =>
      !col.hideNarrow && !col.unitOf && !this.numeric(col) && row.cells[col.field])?.field ?? first?.field;
  }
  leadMoney(row: Row) {
    return this.columns().find(col => col.type === 'money' && !col.hideNarrow && !col.unitOf && row.cells[col.field])?.field;
  }
  unit(row: Row, col: Column) {
    const unit = this.columns().find(item => item.unitOf === col.field);
    return unit && row.cells[col.field] ? row.cells[unit.field] : '';
  }
  numeric(col: Column) { return col.type === 'number' || col.type === 'money'; }
  sortOrder(col: Column) {
    if (!col.sortable) return null;
    const [field,direction] = this.value('sort','').split(' ');
    return field === col.field ? direction === 'desc' ? 'descending' : 'ascending' : 'none';
  }
  sortIcon(col: Column) {
    const order = this.sortOrder(col);
    return order === 'ascending' || order === 'descending' ? order : 'sort';
  }
  query(changes: Record<string, unknown>) {
    for (const [property, value] of Object.entries(changes)) this.write(property,value);
    void this.fire('onQuery');
  }
  sort(field: string) { this.query({sort: nextSort(this.value('sort',''),field), offset: 0}); }
  toggleGroup(key: string) {
    const open = this.openGroups();
    this.query({openGroups: open.includes(key) ? open.filter(value => value !== key) : [...open,key]});
  }
  pickPage(on: boolean) { this.write('selection',selectRows(this.draftValue<string[]>('selection',[]),this.ids(),on)); }
  toggle(id: string, shift = false) {
    this.write('selection',toggleRows(this.draftValue<string[]>('selection',[]),this.ids(),id,shift ? this.anchor : undefined));
    this.anchor = id;
  }
  pick(event: MouseEvent, id: string) {
    event.preventDefault();
    event.stopPropagation();
    this.toggle(id,event.shiftKey);
    // The default checkbox click is cancelled, so synchronize even when its DOM state was toggled by the browser.
    const input = event.target as HTMLInputElement;
    queueMicrotask(() => { input.checked = this.selection().includes(id); });
  }
  page(step: number) {
    const offset = nextPage(this.value('offset',0),this.value('limit',0),this.value('total',0),step);
    if (offset !== undefined) {
      this.active.set('');
      this.query({offset});
    }
  }
  open(id: string, field = '') { void this.fire('onOpen',{id,field}); }
  click(event: MouseEvent,id: string) {
    const at = event.target as HTMLElement;
    if (this.figures() && !/^\d+-[a-f0-9]{16}$/.test(id)) return;
    if (at.closest('input, button, label, a') || String(getSelection()).trim()) return;
    this.active.set(id);
    this.open(id,at.closest('td')?.dataset['field']);
  }
  key(event: KeyboardEvent, id: string) {
    if (event.isComposing) return;
    if (this.figures() && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
      const targets=[...((event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('.figure-link'))];
      const at=targets.indexOf(event.target as HTMLElement);
      const next=targets[at+(event.key==='ArrowRight'?1:-1)] ?? (at<0?targets.at(-1):undefined);
      if(next) {event.preventDefault();next.focus();}
      return;
    }
    if (event.target !== event.currentTarget) return;
    const ids = this.ids();
    const to = moveRow(event.key,ids,id);
    if (to) {
      if (event.shiftKey && this.selectable()) this.write('selection',selectRows(this.draftValue<string[]>('selection',[]),[id,to],true));
      this.active.set(to);
      this.element.querySelector<HTMLElement>(`tr[data-id="${CSS.escape(to)}"]`)?.focus();
    } else if (event.key === 'Enter') this.open(id);
    else if (event.key === ' ' && this.selectable()) this.toggle(id,event.shiftKey);
    else if (event.key.toLowerCase() === 'a' && (event.ctrlKey || event.metaKey) && this.selectable()) this.pickPage(true);
    else if (event.key === 'PageDown') this.page(1);
    else if (event.key === 'PageUp') this.page(-1);
    else return;
    event.preventDefault();
  }
}
