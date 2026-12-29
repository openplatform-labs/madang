import { Component, DestroyRef, ElementRef, afterNextRender, computed, inject, signal } from '@angular/core';
import { bar, compact, fit, namesBelow, slice, textWidth, ticks } from './kit/scale.js';
import { MadangComponent } from './host';
import { isMinus } from './list-state';

interface Category {id:string;label:string}
interface Series {id:string;label:string;points:string[];texts:string[]}
interface Data {categories:Category[];series:Series[]}
interface Segment {from:number;to:number;series:number}
const frame={left:55,right:12,top:12,bottom:190};

function namesAtWidth(labels:string[], room:number):string[][]|undefined {
  const natural=namesBelow(labels,room) as string[][]|undefined;
  if(natural) return natural;
  const wrapped=labels.map(label=>{
    const naturalName=(namesBelow([label],room) as string[][]|undefined)?.[0];
    if(naturalName) return naturalName;
    // Korean can wrap between syllables, including inside a company name.
    let closest:string[]|undefined;
    let difference=Infinity;
    for(const match of label.matchAll(/\p{Script=Hangul}(?=\p{Script=Hangul})/gu)){
      const at=match.index+match[0].length;
      const first=label.slice(0,at), second=label.slice(at);
      const a=textWidth(first), b=textWidth(second);
      if(Math.max(a,b)<=room && Math.abs(a-b)<difference) {
        closest=[first,second];
        difference=Math.abs(a-b);
      }
    }
    return closest;
  });
  return wrapped.every(lines=>lines!==undefined)?wrapped:undefined;
}

@Component({selector:'madang-chart',templateUrl:'./chart.html'})
export class Chart extends MadangComponent {
  private readonly element=inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly width=signal(0);
  readonly at=signal(-1);
  readonly asTable=signal(false);
  readonly compact=compact;
  readonly isMinus=isMinus;
  readonly frame=frame;
  readonly data=computed(()=>this.value<Data>('data',{categories:[],series:[]}));
  readonly categories=computed(()=>this.data().categories);
  readonly kind=computed(()=>this.value('kind','bar'));
  readonly series=computed(()=>this.data().series.slice(0,this.kind()==='donut'?1:5));
  readonly amounts=computed(()=>this.series().map(s=>this.categories().map((_,i)=>Number(s.points[i])||0)));
  readonly pile=computed(()=>this.kind()==='bar'&&this.value('stacked',false));
  readonly segments=computed(()=>this.categories().map((_,i)=>{
    let up=0,down=0;
    return this.amounts().map((series,s):Segment=>{
      const value=series[i], from=!this.pile()?0:value<0?down:up;
      if(this.pile()) {if(value<0) down+=value; else up+=value;}
      return {from,to:from+value,series:s};
    });
  }));
  readonly marks=computed(()=>{
    const [low,high]=this.range();
    return ticks(low,high) as number[];
  });
  readonly range=computed(()=>{
    const values=this.segments().flat().map(p=>p.to);
    return [Math.min(0,...values),Math.max(0,...values)];
  });
  readonly plotWidth=computed(()=>Math.max(0,Math.min(this.width()-26,this.categories().length<=1?440:this.categories().length===2?640:Infinity)));
  readonly band=computed(()=>Math.max(1,(this.plotWidth()-frame.left-frame.right)/Math.max(1,this.categories().length)));
  readonly names=computed(()=>namesAtWidth(this.categories().map(c=>c.label),this.band()-8));
  readonly horizontal=computed(()=>this.kind()==='bar'&&!this.names());
  readonly total=computed(()=>this.amounts()[0]?.reduce((sum,n)=>sum+Math.max(0,n),0)??0);
  readonly slices=computed(()=>{
    let start=0;
    return (this.amounts()[0]??[]).map(value=>{
      const share=this.total()?Math.max(0,value)/this.total():0;
      const path=share?slice(start,start+share,80,52):'';
      start+=share;
      return {path,share:(share*100).toFixed(1)+'%'};
    });
  });
  readonly selection=computed(()=>this.categories()[this.at()]);
  readonly empty=computed(()=>!this.categories().length||!this.series().length||(this.kind()==='donut'&&!this.total()));

  constructor() {
    super();
    const observer=new ResizeObserver(([entry])=>this.width.set(Math.floor(entry.contentRect.width)));
    afterNextRender(()=>observer.observe(this.element));
    inject(DestroyRef).onDestroy(()=>observer.disconnect());
  }

  pattern(slot:number) {return [2,4,5].includes(slot)?`url(#${this.id('-pattern-'+slot)})`:null;}
  center(i:number) {return frame.left+this.band()*(i+.5);}
  y(value:number) {
    const marks=this.marks(), top=marks.at(-1)??1, low=marks[0]??0;
    return frame.top+(top-value)/(top-low||1)*(frame.bottom-frame.top);
  }
  x(value:number) {
    const [low,high]=this.range();
    return (value-low)/(high-low||1)*100;
  }
  line(index:number) {return this.amounts()[index].map((v,i)=>this.center(i)+','+this.y(v)).join(' ');}
  bar(p:Segment,i:number) {
    const count=this.pile()?1:this.series().length;
    const gap=3;
    const width=Math.max(1,Math.min(this.categories().length<=2?86:40,(this.band()*.78)/count-gap));
    const left=this.center(i)-(count*width+(count-1)*gap)/2+(this.pile()?0:p.series*(width+gap));
    const base=this.y(p.from), end=this.y(p.to);
    return bar(left,width,base,end);
  }
  axisNames(i:number) {return this.names()?.[i]??(i%Math.max(1,Math.ceil(72/this.band()))?[]:[fit(this.categories()[i].label,Math.max(12,this.band()-8))]);}
  summary() {
    const first=this.series()[0];
    if(!first) return '';
    const values=this.amounts()[0];
    const i=values.indexOf(Math.max(...values));
    return `${first.label} 최고 ${first.texts[i]??''} (${this.categories()[i]?.label??''})`;
  }
  select(i:number) {
    const category=this.categories()[i];
    if(category&&this.has('onSelect')) void this.fire('onSelect',{category:category.id,series:this.series().length===1?this.series()[0].id:''});
  }
  key(event:KeyboardEvent) {
    if(event.defaultPrevented||event.isComposing) return;
    const last=this.categories().length-1, at=this.at();
    switch(event.key) {
      case 'ArrowRight': case 'ArrowDown': this.at.set(Math.min(last,at+1)); break;
      case 'ArrowLeft': case 'ArrowUp': this.at.set(Math.max(0,at-1)); break;
      case 'Home': this.at.set(0); break;
      case 'End': this.at.set(last); break;
      case 'Escape': this.at.set(-1); break;
      case 'Enter':
        if(event.target instanceof HTMLButtonElement) return;
        this.select(at); break;
      default:return;
    }
    event.preventDefault();
  }
}
