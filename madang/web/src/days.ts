import { Component, DestroyRef, ElementRef, effect, inject, input, output, signal, viewChild } from '@angular/core';
import { dayName, dayNumber } from './kit/calendar.js';
import { MadangComponent } from './host';

/** Empty where there is no day. A calendar has only the last one. */
export interface Days {start:string;end:string}
export interface Moved extends Days {id:string}
export interface Dated extends Moved {label:string;locked?:boolean}

/** What a schedule and a calendar have in common: a record is moved in time at once, and the answer of the server says
 *  where it is. */
@Component({template:''})
export abstract class DaysComponent extends MadangComponent {
  protected readonly element=inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  /** In the hands of the keyboard or the pointer. */
  readonly held=signal<Moved|null>(null);
  /** Sent, and not yet answered. */
  readonly placed=signal<Moved|null>(null);
  readonly said=signal('');
  private frame?:number;

  constructor() {
    super();
    effect(()=>{
      const result=this.host.actionResult();
      const action=result?.message?.action;
      if(action?.name!=='days.move'||action.surfaceId!==this.surfaceId()||action.sourceComponentId!==this.componentId()||result?.result==='busy') return;
      const sent=this.placed();
      if(!sent) return;
      const now=this.find(sent.id);
      if(result?.result!=='done'||(now&&(now.start!==sent.start||now.end!==sent.end))) this.said.set('옮기지 못해 원래 날짜로 돌렸습니다.');
      this.placed.set(null);
      this.focusOn(sent.id);
    });
    inject(DestroyRef).onDestroy(()=>{if(this.frame!==undefined) cancelAnimationFrame(this.frame);});
  }

  abstract find(id:string):Dated|undefined;
  /** What of it has the focus. */
  abstract handle(id:string):string;

  moving() {return this.pending()||!!this.placed();}
  canMove(item:{locked?:boolean}) {return this.value('canMove',false)&&this.has('onMove')&&!item.locked&&!this.moving();}
  commit(to:Moved) {
    this.held.set(null);
    const now=this.find(to.id);
    if(!now||!this.canMove(now)||(now.start===to.start&&now.end===to.end)) return;
    this.placed.set(to);
    this.said.set(`${now.label}: ${this.daysText(to)}`);
    void this.fire('onMove',{id:to.id,fromStart:now.start,fromEnd:now.end,start:to.start,end:to.end});
    this.focusOn(to.id);
  }
  daysText(days:Days) {
    const names=[...new Set([days.start,days.end])].map(dayNumber).filter(day=>day!==undefined).map(dayName);
    return names.join(' ~ ')||'날짜 없음';
  }
  cancel() {
    const held=this.held();
    this.held.set(null);
    this.said.set('옮기기를 취소했습니다.');
    if(held) this.focusOn(held.id);
  }
  protected focusOn(id:string) {
    if(this.frame!==undefined) cancelAnimationFrame(this.frame);
    this.frame=requestAnimationFrame(()=>{
      const found=this.element.querySelector<HTMLElement>(this.handle(CSS.escape(id)));
      found?.focus({preventScroll:true});
      found?.scrollIntoView({block:'nearest',inline:'nearest'});
    });
  }
}

/** Asks for the days of one record: for a finger, for a record without a day and for a day that is far away. */
@Component({
  selector:'madang-day-choice',
  template:`<div #box popover="auto" class="day-choice" role="dialog" [attr.aria-label]="(item()?.label??'')+' 날짜'" (toggle)="toggled($event)">
    @if(item();as it){
      <strong>{{it.label}}</strong>
      @if(startLabel()){<label><span>{{startLabel()}}</span><input #first type="date" name="start" [value]="it.start"></label>}
      <label><span>{{endLabel()}}</span><input #last type="date" name="end" [value]="it.end"></label>
      <div><button type="button" class="madang-button" data-kind="ghost" (click)="close()">닫기</button>
        <button type="button" class="madang-button" data-kind="primary" (click)="take(it)">옮기기</button></div>
    }
  </div>`,
})
export class DayChoice {
  readonly startLabel=input('');
  readonly endLabel=input('날짜');
  readonly chosen=output<Moved>();
  readonly item=signal<Dated|null>(null);
  private readonly box=viewChild.required<ElementRef<HTMLElement>>('box');
  private readonly first=viewChild<ElementRef<HTMLInputElement>>('first');
  private readonly last=viewChild<ElementRef<HTMLInputElement>>('last');

  open(item:Dated,from:HTMLElement) {
    const box=this.box().nativeElement;
    if(box.matches(':popover-open')) box.hidePopover();
    this.item.set(item);
    // Its size is only known with its content.
    requestAnimationFrame(()=>{
      box.showPopover();
      const at=from.getBoundingClientRect(), own=box.getBoundingClientRect(), edge=8;
      box.style.left=Math.max(edge,Math.min(at.left,document.documentElement.clientWidth-own.width-edge))+'px';
      box.style.top=Math.max(edge,at.bottom+own.height+edge>innerHeight?at.top-own.height-4:at.bottom+4)+'px';
      box.querySelector('input')?.focus();
    });
  }
  close() {this.box().nativeElement.hidePopover();}
  toggled(event:Event) {if((event as ToggleEvent).newState==='closed') this.item.set(null);}
  take(item:Dated) {
    const end=this.last()!.nativeElement, start=this.first()?.nativeElement;
    // A day that is only half typed is none, and must not take away the one that there is.
    for(const field of [start,end]) if(field?.validity.badInput) return void field.reportValidity();
    this.close();
    this.chosen.emit({id:item.id,start:start?.value??item.start,end:end.value});
  }
}
