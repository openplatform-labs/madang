import { Component, DestroyRef, ElementRef, afterNextRender, afterRenderEffect, effect, inject, signal, input, output, viewChild } from '@angular/core';
import { groupDigits, isDecimal, readDecimal } from './kit/decimal.js';
import { download, MOST, ORIGIN } from './kit/download.js';
import { CarbonIcon } from './icons';
import { LiveValue } from './live-value';
import { josa } from './kit/josa.js';
import { Suggest } from './kit/suggest.js';
import { MadangComponent, admin } from './host';

interface Choice { value:string; label:string }
export interface Ref { id:string; label:string; detail?:string }
export const EMPTY = {id:'',label:''};

@Component({
  selector: 'madang-input', imports: [LiveValue],
  template: `<div class="dialog-field" [attr.data-kind]="kind()" [attr.data-wide]="value('wide',false) ? '' : null">
    @if (kind() === 'download') {
      <strong>{{value('label','')}}</strong>
      @if (value('help','')) {<p>{{value('help','')}}</p>}
      <p class="download-status" role="status">{{status()}}</p>
      <div>
        <button type="button" class="madang-button" [attr.aria-disabled]="!canDownload() || phase() === 'busy'"
          (click)="fetchFile($event)">다시 받기</button>
      </div>
    } @else if (kind() === 'check') {
      <label class="check-field"><input type="checkbox" [checked]="value('value',false)" [disabled]="readonly()"
        [attr.aria-describedby]="describedBy()" [attr.aria-invalid]="!!problem()" (change)="change($any($event.target).checked)">
        {{value('label','')}}</label>
    } @else {
      <label [for]="id('-input')">{{value('label','')}} @if (value('required',false)) {<span aria-hidden="true">*</span>}</label>
      @switch (kind()) {
        @case ('multiline') {
          <textarea rows="3" [id]="id('-input')" [madangValue]="shown()" [readOnly]="readonly()"
            [placeholder]="value('placeholder','')" [attr.aria-required]="value('required',false)"
            [attr.aria-invalid]="!!problem()" [attr.aria-describedby]="describedBy()"
            (focus)="begin()" (input)="type($any($event.target).value,$event)" (compositionend)="scheduleReport()" (blur)="finish()"></textarea>
        }
        @case ('select') {
          <select [id]="id('-input')" [disabled]="readonly()" [attr.aria-required]="value('required',false)"
            [attr.aria-invalid]="!!problem()" [attr.aria-describedby]="describedBy()" (change)="change($any($event.target).value)">
            @if (!known() || !value('required',false)) {<option value="" [selected]="!known()">{{value('placeholder','고르지 않음')}}</option>}
            @for (choice of choices(); track choice.value) {
              <option [value]="choice.value" [selected]="shown() === choice.value">{{choice.label}}</option>
            }
          </select>
        }
        @case ('file') {
          <input type="file" [id]="id('-input')" [disabled]="readonly()" [attr.aria-required]="value('required',false)"
            [attr.aria-invalid]="!!problem()" [attr.aria-describedby]="describedBy()" (change)="take($any($event.target).files?.[0])">
        }
        @default {
          <div class="dialog-field-control">
            <input [type]="native()" [id]="id('-input')" [madangValue]="shown()" [readOnly]="readonly()"
              [attr.inputmode]="numeric() ? 'decimal' : null" [attr.autocomplete]="autocomplete()"
              [placeholder]="value('placeholder','')" [attr.aria-required]="value('required',false)"
              [attr.aria-invalid]="!!problem()" [attr.aria-describedby]="describedBy()"
              (focus)="begin($event)" (input)="type($any($event.target).value,$event)" (compositionend)="scheduleReport()"
              (change)="nativeChange()" (keydown.enter)="enter($event)" (blur)="finish()">
            @if (kind() === 'password') {
              <button type="button" class="madang-button" [attr.aria-controls]="id('-input')" (click)="showPassword.set(!showPassword())">{{showPassword() ? '가리기' : '보기'}}</button>
            }
            @if (value('suffix','')) {<span class="input-suffix">{{value('suffix','')}}</span>}
          </div>
        }
      }
    }
    @if (problem()) {<p class="field-error" [id]="id('-error')" role="alert"><span aria-hidden="true">⚠ </span>{{words(problem())}}</p>}
    @if (kind() !== 'download' && value('help','')) {<p class="field-help" [id]="id('-help')">{{value('help','')}}</p>}
  </div>`,
})
export class InputField extends MadangComponent {
  private readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  readonly words = josa;
  readonly typed = signal<string | undefined>(undefined);
  readonly problemText = signal('');
  readonly phase = signal<'idle'|'busy'|'done'|'failed'>('idle');
  readonly showPassword = signal(false);
  readonly status = () => ({idle:'',busy:'받는 중입니다.',done:'받았습니다. 마당이 검사합니다.',failed:'받지 못했습니다.'})[this.phase()];
  private request?: AbortController;
  private source?: string;
  private before: string|boolean = '';
  private fileRevision = 0;

  constructor() {
    super();
    inject(DestroyRef).onDestroy(()=>clearTimeout(this.reportTimer));
    const lifetime = new AbortController();
    inject(DestroyRef).onDestroy(() => { this.request?.abort(); lifetime.abort(); this.fileRevision++; });
    afterNextRender(() => this.element.closest('dialog')?.addEventListener('madang-dialog-close',() => {
      this.request?.abort();
      this.typed.set(undefined);
      this.before = '';
      this.showPassword.set(false);
    },{signal:lifetime.signal}));
    effect(() => {
      const source = this.value('source','');
      if (this.kind() !== 'download' || source === this.source) return;
      this.source = source;
      void this.fetchFile();
    });
  }
  kind() { return this.value<string>('kind','text'); }
  native() {
    if (this.showPassword()) return 'text';
    const types: Record<string,string> = {date:'date',datetime:'datetime-local',email:'email',tel:'tel',password:'password',currentPassword:'password'};
    return types[this.kind()] ?? 'text';
  }
  autocomplete() { return this.kind() === 'password' ? 'new-password' : this.kind() === 'currentPassword' ? 'current-password' : 'off'; }
  numeric() { return ['number','money'].includes(this.kind()); }
  digits() { return this.value<number | undefined>('digits',undefined); }
  readonly() { return this.value('readonly',false); }
  choices() { return this.value<Choice[]>('options',[]); }
  known() { return this.choices().some(option => option.value === this.value('value','')); }
  shown() {
    const value = this.value('value','');
    return this.typed() ?? (this.numeric() && isDecimal(value) ? groupDigits(value) : value);
  }
  problem() { return this.value('error','') || this.problemText() || this.value<string[]>('validationErrors',[])[0] || ''; }
  describedBy() {
    return [this.problem() && this.id('-error'), this.value('help','') && this.id('-help')].filter(Boolean).join(' ') || null;
  }
  private reportTimer?: ReturnType<typeof setTimeout>;
  private reportField() {return this.actionName('onChange')==='list.query' && this.host.location().startsWith('report/');}
  scheduleReport(event?: Event) {
    if(!this.reportField() || this.native()==='date' || this.native()==='datetime-local') return;
    clearTimeout(this.reportTimer);
    if(!(event as InputEvent|undefined)?.isComposing) this.reportTimer=setTimeout(()=>this.commit(),300);
  }
  nativeChange() {
    if(this.reportField() && ['date','datetime-local'].includes(this.native())) this.commit();
  }
  begin(event?: FocusEvent) {
    this.before = this.draftValue('value','');
    this.typed.set(String(this.before));
    if (this.numeric() && event?.target instanceof HTMLInputElement) {
      const input = event.target;
      queueMicrotask(() => input.select());
    }
  }
  type(text: string,event?: Event) {
    if (this.readonly()) return;
    this.typed.set(text);
    if (this.numeric()) {
      const result = readDecimal(text,this.digits());
      this.write('value',result.value);
      if (!result.error) this.problemText.set('');
    } else this.write('value',text);
    this.scheduleReport(event);
  }
  enter(event: Event) { if (!(event as KeyboardEvent).isComposing) this.commit(); }
  finish() { this.commit(); this.typed.set(undefined); }
  commit() {
    clearTimeout(this.reportTimer);
    const value = this.draftValue<string|boolean>('value','');
    if (this.readonly()) return;
    if (this.numeric()) this.problemText.set(readDecimal(String(value),this.digits()).error ?? '');
    if (value !== this.before) {
      this.before = value;
      void this.fire('onChange');
    }
  }
  change(value: string|boolean) {
    this.before = this.draftValue<string|boolean>('value','');
    this.write('value',value);
    this.commit();
  }
  async take(file?: File) {
    const revision = ++this.fileRevision;
    this.problemText.set('');
    if (!file) { this.change(''); return; }
    try {
      if (file.size > MOST) throw new RangeError();
      const text = new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(await file.arrayBuffer());
      if (revision === this.fileRevision) this.change(text);
    } catch (error) {
      if (revision !== this.fileRevision) return;
      this.change('');
      this.problemText.set(error instanceof RangeError ? '파일은 512 KiB까지 올릴 수 있습니다.' : '글로 된 파일이 아닙니다.');
    }
  }
  private downloadRestriction() {
    if (!admin || this.surfaceId() !== 'dialog' || !this.host.mayDownload()) {
      return '관리 창구에서 받기 동작을 눌러 이 창을 여십시오.';
    }
    return this.value('source','').startsWith(ORIGIN) ? '' : '받을 수 없는 주소입니다.';
  }
  canDownload() { return !this.downloadRestriction(); }

  async fetchFile(event?: Event) {
    if (event && (!event.isTrusted || this.phase() === 'busy')) return;
    this.request?.abort();
    const restriction = this.downloadRestriction();
    if (this.surfaceId() === 'dialog') this.host.markDownload(this.componentId(), false);
    if (restriction) {
      this.phase.set('failed');
      this.problemText.set(restriction);
      return;
    }
    const signal = (this.request = new AbortController()).signal;
    this.phase.set('busy');
    this.problemText.set('');
    this.write('value','');
    try {
      const text = await download(this.value('source',''),signal);
      if (signal.aborted || !this.host.mayDownload()) return;
      if (!text.trim()) throw new Error('받은 파일에 내용이 없습니다.');
      this.change(text);
      this.host.markDownload(this.componentId(), true);
      this.phase.set('done');
      this.element.dispatchEvent(new CustomEvent('madang-download-ready',{bubbles:true}));
    } catch (error) {
      if (signal.aborted || !this.host.mayDownload()) return;
      this.change('');
      this.phase.set('failed');
      this.problemText.set(error instanceof Error ? error.message : '받지 못했습니다.');
    }
  }
}

@Component({
  selector:'madang-record-control', imports:[LiveValue, CarbonIcon],
  template:`<div class="dialog-field record-field" [attr.data-wide]="wide() ? '' : null">
    @if (!cell()) {<label [for]="id('-input')">{{label()}} @if (required()) {<span aria-hidden="true">*</span>}</label>}
    <div class="record-entry" [class.record-many]="multiple()" [class.record-single]="!multiple()"
      [class.record-editable]="!readonly()">
    @if (multiple() && chosen().length) {
      <ul class="chosen-records">@for (item of chosen(); track item.id) {
        <li><span>{{item.label}}</span>@if (!readonly()) {
          <button class="record-clear" type="button" [attr.aria-label]="item.label + ' 지우기'" (click)="remove(item.id)"><madang-icon name="close"/></button>
        }</li>
      }</ul>
    }
      @if (cell() && !multiple() && chosen()[0]; as selected) {
        <span class="record-value" aria-hidden="true">{{selected.label}}</span>
      }
      <input #field type="text" [id]="id('-input')" role="combobox" [class.record-many-input]="multiple() && !cell()"
        [attr.aria-label]="cell() ? label() : null" [attr.data-cell]="cell()" aria-autocomplete="list" autocomplete="off"
        [attr.aria-required]="required()" [attr.aria-invalid]="!!error()"
        [attr.aria-describedby]="error() ? id('-error') : help() ? id('-help') : null"
        [attr.aria-expanded]="open()" [attr.aria-controls]="open() ? id('-hits') : null"
        [attr.aria-activedescendant]="active() >= 0 && open() ? id('-option-' + active()) : null"
        [readOnly]="readonly()" [madangValue]="query() ?? (multiple() ? '' : chosen()[0]?.label || '')"
        [placeholder]="multiple() && readonly() ? (chosen().length ? '' : '—') : placeholder()"
        (input)="type($any($event.target).value)" (keydown)="key($event)" (click)="openPicker()" (focus)="$any($event.target).select()" (blur)="blur()">
      @if (!multiple() && chosen().length && !readonly()) {
        <button type="button" class="record-clear" aria-label="고른 기록 지우기" (click)="set(EMPTY)"><madang-icon name="close"/></button>
      }
    </div>
    @if (open()) {
      <ul #popup popover="manual" class="record-hits" [id]="id('-hits')" role="listbox">
        @for (hit of hits(); track hit.id; let i = $index) {
          <li role="option" [id]="id('-option-' + i)" [attr.aria-selected]="i === active()"
            (mousedown)="$event.preventDefault()" (click)="pick(hit)">{{hit.label}} @if(hit.detail){<small>{{hit.detail}}</small>}</li>
        }
      </ul>
      @if (more() && state() === 'ready') {<p class="field-help">결과가 더 있습니다. 이름을 적어 좁히십시오.</p>}
      @if (state() === 'failed') {<p role="alert">찾지 못했습니다. 다시 시도하십시오.</p>}
      @else if (!hits().length) {<p role="status">{{state() === 'loading' ? '찾는 중입니다.' : '일치하는 기록이 없습니다.'}}</p>}
    }
    @if (error()) {<p class="field-error" [id]="id('-error')" role="alert"><span aria-hidden="true">⚠ </span>{{words(error())}}</p>}
    @if (help()) {<p class="field-help" [id]="id('-help')">{{help()}}</p>}
  </div>`,
})
export class RecordControl {
  readonly controlId = input.required<string>();
  readonly label = input('');
  readonly cell = input<string|null>(null);
  readonly record = input<Ref|Ref[]>(EMPTY);
  readonly multiple = input(false);
  readonly readonly = input(false);
  readonly wide = input(false);
  readonly required = input(false);
  readonly error = input('');
  readonly help = input('');
  readonly placeholder = input('');
  readonly searchRecords = input.required<(query: string, signal: AbortSignal) => Promise<Ref[]>>();
  readonly selected = output<Ref|Ref[]>();
  readonly more = signal(false);
  id(suffix: string) {return this.controlId()+suffix;}
  readonly words = josa;
  readonly EMPTY = EMPTY;
  readonly query = signal<string | undefined>(undefined);
  readonly hits = signal<Ref[]>([]);
  readonly active = signal(-1);
  readonly open = signal(false);
  readonly state = signal('idle');
  private readonly suggest = new Suggest({
    search: async (query: string, signal: AbortSignal) => {
      const hits = await this.searchRecords()(query,signal);
      if (!signal.aborted) this.more.set(hits.length > 12);
      return hits.slice(0,12).filter(hit => !this.multiple() || !this.chosen().some(item => item.id === hit.id));
    },
    changed: () => {
      this.hits.set([...this.suggest.hits] as Ref[]);
      this.active.set(this.suggest.index);
      this.open.set(this.suggest.open);
      this.state.set(this.suggest.state);
    },
  });
  private readonly popup = viewChild<ElementRef<HTMLElement>>('popup');
  private readonly field = viewChild<ElementRef<HTMLInputElement>>('field');
  constructor() {
    inject(DestroyRef).onDestroy(() => this.suggest.close());
    afterRenderEffect(() => {
      const popup = this.popup()?.nativeElement;
      if (!popup) return;
      if (!popup.matches(':popover-open')) popup.showPopover();
      const index = this.active();
      popup.querySelectorAll<HTMLElement>('[role=option]')[index]?.scrollIntoView({block:'nearest'});
    });
  }
  chosen(): Ref[] {
    const value = this.record();
    return Array.isArray(value) ? value : value.id ? [value] : [];
  }
  type(query: string) { if (!this.readonly()) { this.query.set(query); this.suggest.ask(query); } }
  close(record = this.record()) {
    this.query.set(undefined);
    this.suggest.close();
    const field = this.field()?.nativeElement;
    const shown = this.multiple() ? '' : Array.isArray(record) ? record[0]?.label ?? '' : record.label;
    if (field && field.value !== shown) field.value = shown;
  }
  openPicker() { if (!this.readonly() && !this.suggest.open) this.suggest.ask('',0); }
  blur() {
    if (!this.multiple() && this.query() === '' && this.chosen().length) this.set(EMPTY);
    else this.close();
  }
  key(event: KeyboardEvent) {
    if (event.isComposing || event.altKey || this.readonly()) return;
    const key = event.key;
    if (this.suggest.key(event)) event.preventDefault();
    else if ((key === 'ArrowDown' || (key === 'Enter' && this.query())) && !this.open()) {
      event.preventDefault();
      this.suggest.ask(this.query() ?? '',0);
    } else if (key === 'Enter' && this.open()) {
      event.preventDefault(); event.stopPropagation();
      const ready = this.suggest.state === 'ready';
      this.suggest.whenReady((hits: Ref[]) => {
        if (ready) this.pick(this.suggest.active as Ref);
        else {
          const sure = hits.length === 1 ? hits : hits.filter(hit => hit.label === this.query()?.trim());
          if (sure.length === 1) this.pick(sure[0]);
          else { this.hits.set([...hits]); this.active.set(this.suggest.index); this.state.set('ready'); }
        }
      });
    } else if (key === 'Escape' && this.open()) { event.stopPropagation(); event.preventDefault(); this.close(); }
    else if (key === 'Tab' && this.query() && this.suggest.active && this.suggest.state === 'ready') {
      this.pick(this.suggest.active as Ref);
    } else if (key === 'Backspace' && this.multiple() && !this.query()) {
      const last = this.chosen().at(-1);
      if (last) this.remove(last.id);
    }
  }
  pick(hit: Ref) {
    const ref = {id:hit.id,label:hit.label};
    this.set(this.multiple() ? [...this.chosen(),ref] : ref);
  }
  remove(id: string) { this.set(this.chosen().filter(item => item.id !== id)); }
  set(value: Ref|Ref[]) {
    if (this.readonly()) return;
    this.selected.emit(value);
    this.close(value);
  }
}


@Component({
  selector: 'madang-record', imports: [RecordControl],
  template: `<madang-record-control [controlId]="id()" [record]="value('value',EMPTY)" [label]="value('label','')"
    [multiple]="value('multiple',false)" [readonly]="value('readonly',false)" [wide]="value('wide',false)"
    [required]="value('required',false)" [placeholder]="value('placeholder','찾기')" [help]="value('help','')"
    [error]="value('error','') || value('validationErrors', noErrors)[0] || ''"
    [searchRecords]="search" (selected)="pick($event)"/>`,
})
export class RecordPicker extends MadangComponent {
  readonly EMPTY: Ref|Ref[] = EMPTY;
  readonly noErrors: string[] = [];
  readonly search = (query: string, signal: AbortSignal) =>
    this.ask<Ref>('recordSearch',{source:this.value('source',''),query,limit:13},signal);
  pick(value: Ref|Ref[]) { this.write('value',value); void this.fire('onChange'); }
}
