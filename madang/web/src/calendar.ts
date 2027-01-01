import { NgTemplateOutlet } from '@angular/common';
import { Component, DestroyRef, afterNextRender, computed, inject, signal, viewChild } from '@angular/core';
import { WEEKDAYS, dayName, dayNumber, dayText, monthLater, monthName, monthOf, weeksOf } from './kit/calendar.js';
import { drag } from './kit/drag.js';
import { ToneTag, type BadgeValue } from './components';
import { DayChoice, DaysComponent, type Dated } from './days';

interface Item {id:string;label:string;day?:string;note?:string;badges?:BadgeValue[];tone?:string;locked?:boolean}
interface Data {today:string;label:string;rows:Item[]}
/** More on one day, or beside the month, wait behind a button. */
const PER_DAY=3, BESIDE=20;

@Component({selector:'madang-calendar',templateUrl:'./calendar.html',imports:[NgTemplateOutlet,ToneTag,DayChoice],
  host:{'(document:keydown)':'heldKey($event)'}})
export class Calendar extends DaysComponent {
  readonly weekdays=WEEKDAYS; readonly beside=BESIDE;
  readonly width=signal(0);
  readonly choice=viewChild.required(DayChoice);
  private readonly turned=signal<number|undefined>(undefined);
  /** Days that show everything. `beside` stands for what has no day. */
  private readonly whole=signal<string[]>([]);
  readonly active=signal('');
  readonly target=signal<string|null>(null);
  private dragged?:string;

  readonly data=computed(()=>this.value<Data>('data',{today:'',label:'날짜',rows:[]}));
  readonly today=computed(()=>dayNumber(this.data().today)??0);
  /** With what is being moved on its new day, first, so that it is in sight. */
  readonly rows=computed(()=>{
    const rows=this.data().rows??[], place=this.held()??this.placed();
    const moved=place&&rows.find(row=>row.id===place.id);
    return moved?[{...moved,day:place.end},...rows.filter(row=>row!==moved)]:rows;
  });
  private readonly days=computed(()=>Map.groupBy(this.rows(),row=>dayNumber(row.day)));
  readonly undated=computed(()=>this.days().get(undefined)??[]);
  /** This month, or the nearest one with something in it. */
  readonly month=computed(()=>{
    const turned=this.turned();
    if(turned!==undefined) return turned;
    const now=monthOf(this.today());
    const months=(this.data().rows??[]).map(row=>dayNumber(row.day)).filter(day=>day!==undefined).map(monthOf);
    return months.reduce((best:number|undefined,month)=>best===undefined||Math.abs(month-now)<Math.abs(best-now)?month:best,undefined)??now;
  });
  readonly name=computed(()=>monthName(this.month()));
  readonly weeks=computed(()=>weeksOf(this.month()) as number[][]);
  readonly narrow=computed(()=>this.width()>0&&this.width()<640);
  /** The days of the month with something on them, one below the other for a telephone. */
  readonly busy=computed(()=>[...this.days().keys()].filter((day):day is number=>day!==undefined&&this.isIn(day)).sort((a,b)=>a-b));
  readonly count=computed(()=>this.busy().reduce((sum,day)=>sum+this.days().get(day)!.length,0));

  constructor() {
    super();
    const observer=new ResizeObserver(([entry])=>this.width.set(Math.floor(entry.contentRect.width)));
    afterNextRender(()=>observer.observe(this.element));
    inject(DestroyRef).onDestroy(()=>{
      observer.disconnect();
      if(this.dragged) window.dispatchEvent(new PointerEvent('pointercancel'));
    });
  }

  find(id:string):Dated|undefined {
    const row=(this.data().rows??[]).find(row=>row.id===id);
    return row&&{id,label:row.label,locked:row.locked,start:'',end:row.day??''};
  }
  handle(id:string) {return `.calendar-item[data-id="${id}"]`;}

  isIn(day:number) {return monthOf(day)===this.month();}
  dayName(day:number) {return dayName(day);}
  dayText(day:number) {return dayText(day);}
  date(day:number) {return Number(dayText(day).slice(8));}
  on(day:number) {return this.days().get(day)??[];}
  isWhole(key:string) {return this.whole().includes(key);}
  shown(items:Item[],key:string,most=PER_DAY) {return this.isWhole(key)||items.length<=most?items:items.slice(0,most);}
  toggleWhole(key:string) {this.whole.update(keys=>keys.includes(key)?keys.filter(known=>known!==key):[...keys,key]);}
  turn(by:number) {this.turned.set(this.month()+by);}
  toToday() {this.turned.set(monthOf(this.today()));}
  /** The one that Tab reaches. */
  current() {
    const ids=this.order();
    return ids.includes(this.active())?this.active():ids[0];
  }
  private readonly order=computed(()=>{
    const days=this.narrow()?this.busy():this.weeks().flat();
    return [...days.flatMap(day=>this.shown(this.on(day),dayText(day),this.narrow()?Infinity:PER_DAY)),...this.shown(this.undated(),'beside',BESIDE)].map(row=>row.id);
  });

  open(id:string) {
    if(this.dragged===id) this.dragged=undefined;
    else if(this.has('onOpen')&&!this.held()) void this.fire('onOpen',{id});
  }
  askDays(item:Item,event:Event) {this.choice().open(this.find(item.id)!,event.currentTarget as HTMLElement);}
  /** What is given another month is followed there. */
  take(to:{id:string;start:string;end:string}) {
    this.follow(to.end);
    this.commit(to);
  }
  private follow(text:string) {
    const day=dayNumber(text);
    if(day!==undefined) this.turned.set(monthOf(day));
  }

  press(event:PointerEvent,item:Item) {
    this.dragged=undefined;
    this.active.set(item.id);
    if(!this.canMove(item)||this.held()||event.button!==0||event.pointerType==='touch') return;
    const finish=(send:boolean)=>{
      const to=this.target();
      this.target.set(null);
      if(send&&to!==null) this.take({id:item.id,start:'',end:to});
    };
    drag(event,{element:event.currentTarget as HTMLElement,scroller:this.element.querySelector('.days-split')!,
      over:(x:number,y:number)=>{
        this.dragged=item.id;
        const at=document.elementFromPoint(x,y)?.closest<HTMLElement>('[data-day]');
        this.target.set(at&&this.element.contains(at)?at.dataset['day']!:null);
      },
      drop:()=>finish(true),cancel:()=>finish(false)});
  }

  /** The item may have lost the focus with its old day. */
  heldKey(event:KeyboardEvent) {
    const held=this.held();
    if(held&&!event.defaultPrevented&&document.activeElement===document.body) this.key(event,this.find(held.id)!);
  }
  key(event:KeyboardEvent,item:{id:string;label:string;locked?:boolean}) {
    if(event.defaultPrevented||event.isComposing||event.altKey||event.ctrlKey||event.metaKey) return;
    const held=this.held(), key=event.key;
    if(held) {
      if(key==='Escape') this.cancel();
      else if(key===' '||key==='Enter') this.commit(held);
      else {
        const day=dayNumber(held.end);
        const from=day??(this.isIn(this.today())?this.today():this.weeks()[1][0]);
        const step={ArrowLeft:-1,ArrowRight:1,ArrowUp:-7,ArrowDown:7}[key], months={PageUp:-1,PageDown:1}[key];
        if(step===undefined&&months===undefined) return;
        const end=dayText(day===undefined?from:months===undefined?day+step!:monthLater(day,months));
        this.held.set({...held,end});
        this.follow(end);
        this.said.set(dayName(dayNumber(end)!));
        this.focusOn(held.id);
      }
    } else if(key===' ') {
      const own=this.find(item.id);
      if(own&&this.canMove(own)) {
        this.held.set({id:own.id,start:'',end:own.end});
        this.said.set(`${own.label} 집음. 화살표로 날짜를, Page Up과 Page Down으로 달을 바꾸고 Space로 놓습니다. Esc로 취소합니다.`);
      } else this.said.set('이 항목은 옮길 수 없습니다.');
    } else if(key==='PageUp'||key==='PageDown') this.turn(key==='PageUp'?-1:1);
    else if(key.startsWith('Arrow')) {
      const ids=this.order(), to=ids[ids.indexOf(item.id)+(key==='ArrowLeft'||key==='ArrowUp'?-1:1)];
      if(to) {
        this.active.set(to);
        this.focusOn(to);
      }
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }
}
