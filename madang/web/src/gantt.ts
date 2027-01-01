import { Component, DestroyRef, ElementRef, afterNextRender, computed, inject, signal, viewChild } from '@angular/core';
import { SCALES, dayNumber, frame, headings, linkPath, movedDays, scaleFor, weekends } from './kit/calendar.js';
import { textWidth } from './kit/scale.js';
import { DayChoice, DaysComponent, type Dated, type Moved } from './days';

type Scale = keyof typeof SCALES;
interface Item {id:string;label:string;group?:string;depth?:number;start?:string;end?:string;percent?:string;text?:string;
  tone?:string;badge?:string;sum?:boolean;fixed?:boolean;after?:string[];note?:string;locked?:boolean}
interface Data {from:string;until:string;today:string;rows:Item[];startLabel?:string;endLabel?:string}
type Part='all'|'start'|'end';
interface Heading {day:number;text:string;days:number}
interface Bar {x:number;width:number;done:number}
/** A line of the picture: the title of a group, or a row of the data. */
interface Line {y:number;title?:string;item?:Item;index:number;bar?:Bar;note:string}
interface Link {from:string;to:string;path:string;x:number;y:number}
const ROW=34, HEAD=46, BAR=16;
/** The lines without a day, beside the picture, and so many of them at first. */
const ASIDE=252, BESIDE=20;

@Component({selector:'madang-gantt',templateUrl:'./gantt.html',imports:[DayChoice]})
export class Gantt extends DaysComponent {
  private readonly scroller=viewChild<ElementRef<HTMLElement>>('scroller');
  readonly choice=viewChild.required(DayChoice);
  private readonly room=signal(0);
  readonly most=BESIDE;
  readonly whole=signal(false);
  /** Lines without a day, if they don't stand among the others. */
  readonly undated=computed(()=>this.value('aside',false)?this.rows().filter(item=>!item.start&&!item.end):[]);
  readonly beside=computed(()=>this.room()>=900&&this.undated().length>0&&!this.asTable());
  readonly width=computed(()=>this.room()&&this.room()-(this.beside()?ASIDE:0));
  private readonly chosen=signal<Scale|undefined>(undefined);
  readonly row=ROW; readonly head=HEAD; readonly bar=BAR;
  readonly scales:[Scale,string][]=[['day','일'],['week','주'],['month','월']];
  readonly asTable=signal(false);
  /** The row that the keyboard is on. */
  readonly at=signal(0);
  /** The row whose links stand out. */
  readonly lit=signal('');
  readonly data=computed(()=>this.value<Data>('data',{from:'',until:'',today:'',rows:[]}));
  readonly rows=computed(()=>{
    const rows=this.data().rows??[], place=this.held()??this.placed();
    return place?rows.map(row=>row.id===place.id?{...row,start:place.start,end:place.end}:row):rows;
  });
  readonly nameWidth=computed(()=>this.width()<640?138:Math.min(280,Math.max(180,Math.round(this.width()*.24))));
  private readonly period=computed(()=>{
    const today=dayNumber(this.data().today)??0;
    const from=dayNumber(this.data().from)??today;
    const until=Math.max(from,dayNumber(this.data().until)??from);
    // The keyboard leads a bar out of the picture, which then grows. Below a pointer nothing moves but the bar.
    const held=this.pointer?null:this.held();
    const days=[held?.start,held?.end].map(day=>dayNumber(day)).filter(day=>day!==undefined);
    return {from:Math.min(from,...days),until:Math.max(until,...days)};
  });
  readonly scale=computed(()=>this.chosen()??scaleFor(this.period().until-this.period().from+1) as Scale);
  readonly days=computed(()=>frame(this.period().from,this.period().until,this.scale()) as {first:number;last:number});
  /** A short period fills the room that there is. */
  readonly perDay=computed(()=>{
    const least=SCALES[this.scale()], days=this.days().last-this.days().first+1;
    return Math.min(least*2.5,Math.max(least,(this.width()-this.nameWidth()-4)/days));
  });
  readonly plotWidth=computed(()=>Math.ceil((this.days().last-this.days().first+1)*this.perDay()));
  readonly headings=computed(()=>headings(this.days().first,this.days().last,this.scale()) as {upper:Heading[];lower:Heading[]});
  readonly weekends=computed(()=>this.scale()==='month'?[]:weekends(this.days().first,this.days().last) as number[]);
  readonly today=computed(()=>{
    const day=dayNumber(this.data().today);
    return day!==undefined&&day>=this.days().first&&day<=this.days().last?this.x(day)+this.perDay()/2:undefined;
  });
  readonly lines=computed(()=>{
    const found:Line[]=[];
    let group:string|undefined;
    const aside=this.asTable()?new Set<Item>():new Set(this.undated());
    this.rows().filter(item=>!aside.has(item)).forEach((item,index)=>{
      if(item.group&&item.group!==group) found.push({y:found.length*ROW,title:item.group,index:-1,note:''});
      group=item.group;
      found.push({y:found.length*ROW,item,index,bar:this.place(item),note:this.note(item)});
    });
    return found;
  });
  readonly height=computed(()=>this.lines().length*ROW);
  readonly links=computed(()=>{
    const lines=new Map(this.lines().filter(line=>line.item).map(line=>[line.item!.id,line]));
    const found:Link[]=[];
    for(const line of lines.values()) for(const id of line.item!.after??[]) {
      const before=lines.get(id);
      if(!before?.bar||!line.bar) continue;
      const y=line.y+ROW/2;
      found.push({from:id,to:line.item!.id,x:line.bar.x,y,path:linkPath(before.bar.x+before.bar.width,before.y+ROW/2,line.bar.x,y,ROW)});
    }
    return found;
  });
  /** The row under the pointer or the keyboard, and those that it is linked with. */
  private readonly together=computed(()=>{
    const lit=this.lit();
    return new Set(lit?[lit,...this.links().filter(link=>link.from===lit||link.to===lit).flatMap(link=>[link.from,link.to])]:[]);
  });
  private readonly names=computed(()=>new Map(this.rows().map(item=>[item.id,item.label])));
  readonly hasFixed=computed(()=>this.rows().some(item=>item.fixed&&this.place(item)));
  readonly hasLinks=computed(()=>this.links().length>0);

  private pointer=false;
  private release?:()=>void;

  constructor() {
    super();
    const observer=new ResizeObserver(([entry])=>{
      const isFirst=!this.room();
      this.room.set(Math.floor(entry.contentRect.width));
      if(isFirst) this.toToday();
    });
    afterNextRender(()=>observer.observe(this.element));
    inject(DestroyRef).onDestroy(()=>{observer.disconnect(); this.release?.();});
  }

  x(day:number) {return (day-this.days().first)*this.perDay();}
  private place(item:Item):Bar|undefined {
    // With one of both, it is that day.
    const start=dayNumber(item.start)??dayNumber(item.end), end=dayNumber(item.end)??start;
    if(start===undefined||end===undefined||end<start) return undefined;
    const width=Math.max(3,(end-start+1)*this.perDay());
    return {x:this.x(start),width,done:width*Math.min(100,Math.max(0,Number(item.percent)||0))/100};
  }
  private note(item:Item) {
    const held=this.held();
    if(held?.id===item.id) return this.daysText(held);
    return [item.badge,item.percent!==undefined?Number(item.percent)+'%':'',item.note].filter(Boolean).join(' · ');
  }
  /** Behind the bar, or before it where the picture ends. */
  noteAt(line:Line) {
    const bar=line.bar!, after=bar.x+bar.width+8;
    return after+textWidth(line.note)>this.plotWidth()?{x:bar.x-10,anchor:'end'}:{x:after,anchor:'start'};
  }
  heading(name:Heading) {
    // Without its year, a month says less but nothing wrong.
    const room=name.days*this.perDay()-6, short=name.text.split(' ').at(-1)!;
    return [name.text,short].find(text=>textWidth(text)<=room)??'';
  }
  tick(name:Heading) {return this.scale()==='day'||name.days*this.perDay()>=16?name.text:'';}
  sumPath(bar:Bar,y:number) {
    const top=y+ROW/2-6, tip=Math.min(6,bar.width/2), right=bar.x+bar.width;
    return `M${bar.x} ${top}H${right}V${top+12}L${right-tip} ${top+6}H${bar.x+tip}L${bar.x} ${top+12}Z`;
  }
  isLit(id:string) {return this.together().has(id);}
  isOn(link:Link) {return !!this.lit()&&(link.from===this.lit()||link.to===this.lit());}
  before(item:Item) {return (item.after??[]).map(id=>this.names().get(id)).filter(Boolean).join(', ');}
  words(item:Item) {
    const before=this.before(item);
    return [item.text,item.badge,item.note,item.fixed?'시작일 고정':'',before?'먼저 끝나야 하는 일: '+before:''].filter(Boolean).join(', ');
  }

  choose(scale:Scale) {
    this.chosen.set(scale);
    this.toToday();
  }
  private toToday() {
    setTimeout(()=>{
      const box=this.scroller()?.nativeElement, today=this.today();
      if(box&&today!==undefined) box.scrollLeft=Math.max(0,today-(box.clientWidth-this.nameWidth())*.3);
    });
  }
  open(item:Item) {if(this.has('onOpen')&&!this.held()) void this.fire('onOpen',{id:item.id});}
  enter(line:Line) {
    this.at.set(line.index);
    this.lit.set(line.item!.id);
  }
  key(event:KeyboardEvent) {
    if(event.defaultPrevented||event.isComposing||event.altKey||event.ctrlKey||event.metaKey) return;
    if(this.carry(event)) return;
    const last=this.lines().filter(line=>line.item).length-1;
    const to={ArrowDown:Math.min(last,this.at()+1),ArrowUp:Math.max(0,this.at()-1),Home:0,End:last}[event.key];
    if(to===undefined) return;
    event.preventDefault();
    this.at.set(to);
    this.element.querySelector<HTMLElement>(`[data-row="${to}"]`)?.focus();
  }

  find(id:string):Dated|undefined {
    const row=(this.data().rows??[]).find(row=>row.id===id);
    return row&&{id,label:row.label,locked:row.locked,start:row.start??'',end:row.end??''};
  }
  handle(id:string) {return `:is(.gantt-name,.days-open)[data-name="${id}"]`;}
  shownAside() {return this.whole()?this.undated():this.undated().slice(0,BESIDE);}
  askDays(item:Item,event:Event) {this.choice().open(this.find(item.id)!,event.currentTarget as HTMLElement);}
  hasBoth(item:Item) {return !!item.start&&!!item.end;}

  /** Whether the key belongs to a bar that is moved with the keyboard. */
  private carry(event:KeyboardEvent) {
    const held=this.held(), key=event.key;
    if(!held) {
      const item=this.lines().find(line=>line.index===this.at()&&line.item)?.item;
      if(key!==' '||!item||(event.target as HTMLElement).dataset['name']!==item.id) return false;
      const own=this.find(item.id)!;
      if(this.canMove(own)&&(own.start||own.end)) {
        this.held.set({id:own.id,start:own.start,end:own.end});
        this.said.set(`${own.label} 집음. 좌우 화살표로 옮기고, Shift와 함께 누르면 끝만 바뀝니다. Space로 놓고 Esc로 취소합니다.`);
      } else this.said.set(own.start||own.end?'이 줄은 옮길 수 없습니다.':'날짜가 없습니다. 옆의 버튼으로 정하십시오.');
    } else if(key==='Escape') this.cancel();
    else if(key===' '||key==='Enter') this.commit(held);
    else if(key==='ArrowLeft'||key==='ArrowRight') {
      const to:Moved={id:held.id,...movedDays(held,key==='ArrowLeft'?-1:1,event.shiftKey&&held.start&&held.end?'end':'all')};
      this.held.set(to);
      this.said.set(this.daysText(to));
    }
    // Nothing else happens while it is held, also not by a key that it has no use for.
    else if(key==='Tab') return this.cancel(),true;
    event.preventDefault();
    event.stopPropagation();
    return true;
  }

  grab(event:PointerEvent,item:Item,part:Part) {
    if(event.button!==0||event.pointerType==='touch'||this.held()||!this.canMove(item)) return;
    event.preventDefault();
    const own=this.find(item.id)!, box=this.scroller()!.nativeElement, left=event.clientX+box.scrollLeft;
    this.pointer=true;
    const listeners:[string,(event:Event)=>void][]=[
      ['pointermove',at=>{
        const x=(at as PointerEvent).clientX, {left:low,right:high}=box.getBoundingClientRect();
        if(x>high-24) box.scrollLeft+=12;
        else if(x<low+this.nameWidth()+24) box.scrollLeft-=12;
        this.held.set({id:own.id,...movedDays(own,Math.round((x+box.scrollLeft-left)/this.perDay()),part)});
      }],
      ['pointerup',()=>end(true)],['pointercancel',()=>end(false)],
      ['keydown',at=>{if((at as KeyboardEvent).key==='Escape') {at.stopPropagation(); end(false);}}],
    ];
    const end=(send:boolean)=>{
      for(const [type,listener] of listeners) window.removeEventListener(type,listener,true);
      const to=this.held();
      this.pointer=false;
      this.release=undefined;
      if(send&&to) this.commit(to);
      this.held.set(null);
    };
    this.release=()=>end(false);
    for(const [type,listener] of listeners) window.addEventListener(type,listener,true);
  }
}
