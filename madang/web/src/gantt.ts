import { Component, DestroyRef, ElementRef, afterNextRender, computed, inject, signal, viewChild } from '@angular/core';
import { SCALES, dayNumber, frame, headings, linkPath, scaleFor, weekends } from './kit/calendar.js';
import { textWidth } from './kit/scale.js';
import { MadangComponent } from './host';

type Scale = keyof typeof SCALES;
interface Item {id:string;label:string;group?:string;depth?:number;start?:string;end?:string;percent?:string;text?:string;
  tone?:string;badge?:string;sum?:boolean;fixed?:boolean;after?:string[]}
interface Data {from:string;until:string;today:string;rows:Item[]}
interface Heading {day:number;text:string;days:number}
interface Bar {x:number;width:number;done:number}
/** A line of the picture: the title of a group, or a row of the data. */
interface Line {y:number;title?:string;item?:Item;index:number;bar?:Bar;note:string}
interface Link {from:string;to:string;path:string;x:number;y:number}
const ROW=34, HEAD=46, BAR=16;

@Component({selector:'madang-gantt',templateUrl:'./gantt.html'})
export class Gantt extends MadangComponent {
  private readonly element=inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly scroller=viewChild<ElementRef<HTMLElement>>('scroller');
  readonly width=signal(0);
  private readonly chosen=signal<Scale|undefined>(undefined);
  readonly row=ROW; readonly head=HEAD; readonly bar=BAR;
  readonly scales:[Scale,string][]=[['day','일'],['week','주'],['month','월']];
  readonly asTable=signal(false);
  /** The row that the keyboard is on. */
  readonly at=signal(0);
  /** The row whose links stand out. */
  readonly lit=signal('');
  readonly data=computed(()=>this.value<Data>('data',{from:'',until:'',today:'',rows:[]}));
  readonly rows=computed(()=>this.data().rows??[]);
  readonly nameWidth=computed(()=>this.width()<640?138:Math.min(280,Math.max(180,Math.round(this.width()*.24))));
  private readonly period=computed(()=>{
    const today=dayNumber(this.data().today)??0;
    const from=dayNumber(this.data().from)??today;
    return {from,until:Math.max(from,dayNumber(this.data().until)??from)};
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
    this.rows().forEach((item,index)=>{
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

  constructor() {
    super();
    const observer=new ResizeObserver(([entry])=>{
      const isFirst=!this.width();
      this.width.set(Math.floor(entry.contentRect.width));
      if(isFirst) this.toToday();
    });
    afterNextRender(()=>observer.observe(this.element));
    inject(DestroyRef).onDestroy(()=>observer.disconnect());
  }

  x(day:number) {return (day-this.days().first)*this.perDay();}
  private place(item:Item):Bar|undefined {
    const start=dayNumber(item.start), end=dayNumber(item.end);
    if(start===undefined||end===undefined||end<start) return undefined;
    const width=Math.max(3,(end-start+1)*this.perDay());
    return {x:this.x(start),width,done:width*Math.min(100,Math.max(0,Number(item.percent)||0))/100};
  }
  private note(item:Item) {
    return [item.badge,item.percent!==undefined?Number(item.percent)+'%':''].filter(Boolean).join(' · ');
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
    return [item.text,item.badge,item.fixed?'시작일 고정':'',before?'먼저 끝나야 하는 일: '+before:''].filter(Boolean).join(', ');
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
  open(item:Item) {if(this.has('onOpen')) void this.fire('onOpen',{id:item.id});}
  enter(line:Line) {
    this.at.set(line.index);
    this.lit.set(line.item!.id);
  }
  key(event:KeyboardEvent) {
    if(event.defaultPrevented||event.isComposing||event.altKey||event.ctrlKey||event.metaKey) return;
    const last=this.rows().length-1;
    const to={ArrowDown:Math.min(last,this.at()+1),ArrowUp:Math.max(0,this.at()-1),Home:0,End:last}[event.key];
    if(to===undefined) return;
    event.preventDefault();
    this.at.set(to);
    this.element.querySelector<HTMLElement>(`[data-row="${to}"]`)?.focus();
  }
}
