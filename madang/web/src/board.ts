import { Component, DestroyRef, ElementRef, effect, inject, signal } from '@angular/core';
import { drag } from './kit/drag.js';
import { MadangComponent } from './host';
import { ToneTag, type BadgeValue } from './components';
import { ValueLink } from './read-views';

interface Card {id:string;title:string;sub?:string;amount?:string;badges?:BadgeValue[];note?:string;locked?:boolean}
interface Lane {id:string;label:string;cards:Card[];count:number;total?:string;location?:string;locked?:boolean;folded?:boolean}
interface Place {id:string;to:string;index:number}

function find(lanes:Lane[],id:string) {
  for (const lane of lanes) {
    const index=lane.cards.findIndex(card=>card.id===id);
    if(index>=0) return {lane,index,card:lane.cards[index]};
  }
  return undefined;
}

@Component({
  selector:'madang-board',
  host:{'(document:keydown)':'heldKey($event)'},
  imports:[ToneTag,ValueLink],
  templateUrl:'./board.html',
})
export class Board extends MadangComponent {
  private readonly element=inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly unfolded=signal<string[]>([]);
  private readonly placed=signal<Place|null>(null);
  readonly held=signal<Place|null>(null);
  readonly target=signal<Place|null>(null);
  readonly active=signal('');
  readonly menu=signal('');
  readonly said=signal('');
  private pointer=false;
  private dragged?:string;
  private frame?:number;

  constructor() {
    super();
    effect(()=>{
      const result=this.host.actionResult();
      const action=result?.message?.action;
      if(action?.name!=='board.move'||action.surfaceId!==this.surfaceId()||action.sourceComponentId!==this.componentId()||result?.result==='busy') return;
      const move=this.placed();
      if(!move) return;
      const now=find(this.lanes(),move.id);
      const lane = this.lanes().find(item=>item.id===move.to);
      if(result?.result!=='done'||(now ? now.lane.id!==move.to||now.index!==move.index : !lane||!this.folded(lane))) {
        this.said.set('옮기지 못해 원래 자리로 돌렸습니다.');
      }
      this.placed.set(null);
      this.focusCard(move.id);
    });
    inject(DestroyRef).onDestroy(()=>{
      if(this.frame!==undefined) cancelAnimationFrame(this.frame);
      if(this.pointer) window.dispatchEvent(new PointerEvent('pointercancel'));
    });
  }

  lanes() {return this.value<Lane[]>('columns',[]);}
  current() {return this.active()||this.view().find(lane=>!this.folded(lane)&&lane.cards.length)?.cards[0]?.id;}
  view() {
    const place=this.held()??this.placed();
    const lanes=this.lanes();
    if(!place) return lanes;
    const source=find(lanes,place.id);
    if(!source) return lanes;
    return lanes.map(lane=>{
      const cards=lane.cards.filter(card=>card.id!==place.id);
      if(lane.id===place.to) cards.splice(place.index,0,source.card);
      return {...lane,cards,count:lane.count+(lane.id===place.to?1:0)-(lane.id===source.lane.id?1:0)};
    });
  }
  folded(lane:Lane) {return !!lane.folded&&!this.unfolded().includes(lane.id);}
  unfold(lane:Lane) {
    this.unfolded.update(ids=>[...ids,lane.id]);
    if(lane.cards.length) this.focusCard(lane.cards[0].id);
  }
  moving() { return this.pending() || !!this.placed(); }
  canMove(card:Card) {
    return this.value('canMove',false)&&this.has('onMove')&&!card.locked&&!this.moving();
  }
  destinations(from:Lane) {return this.lanes().filter(lane=>lane.id!==from.id&&!lane.locked);}
  open(id:string) {if(this.has('onOpen')) void this.fire('onOpen',{id});}
  activate(id:string) {
    if(this.dragged===id) this.dragged=undefined;
    else this.open(id);
  }

  private focusCard(id:string) {
    this.active.set(id);
    if(this.frame!==undefined) cancelAnimationFrame(this.frame);
    this.frame=requestAnimationFrame(()=>{
      const card=this.element.querySelector<HTMLElement>(`.board-card[data-id="${CSS.escape(id)}"]`);
      if(card) {
        card.focus({preventScroll:true});
        card.scrollIntoView({block:'nearest',inline:'nearest'});
      } else this.element.querySelector<HTMLElement>('.board-folded')?.focus({preventScroll:true});
    });
  }
  private commit(place:Place) {
    const source=find(this.lanes(),place.id);
    const lane=this.lanes().find(item=>item.id===place.to);
    if(!source||!lane||(lane.locked&&lane.id!==source.lane.id)||!this.canMove(source.card)) return;
    if(source.lane.id===lane.id&&source.index===place.index) return;
    const others=lane.cards.filter(card=>card.id!==place.id);
    this.placed.set(place);
    this.said.set(`${source.card.title}: “${lane.label}” 칸에 놓았습니다.`);
    void this.fire('onMove',{id:place.id,from:source.lane.id,to:lane.id,after:others[place.index-1]?.id??''});
    this.focusCard(place.id);
  }

  press(event:PointerEvent,card:Card,touch=false) {
    this.dragged=undefined;
    if(this.pointer||!this.canMove(card)||this.held()||event.button!==0||(event.pointerType==='touch'&&!touch)) return;
    const slot=(event.currentTarget as HTMLElement).closest('.board-slot')!;
    const element=slot.querySelector('.board-card')!;
    const finish=(send:boolean)=>{
      const place=this.target();
      this.pointer=false;
      this.target.set(null);
      if(send&&place) this.commit(place);
    };
    const scroller=this.element.querySelector<HTMLElement>('.board-lanes')!;
    drag(event,{element,touch,scroller,
      over:(x:number,y:number)=>{
        this.pointer=true;
        this.dragged=card.id;
        const {top,bottom}=scroller.getBoundingClientRect();
        const edge=42;
        if(y>=top && y<=bottom) {
          if(y>bottom-edge) scroller.scrollTop+=8;
          else if(y<top+edge) scroller.scrollTop-=8;
        }
        this.target.set(this.targetAt(x,y,card.id));
      },
      drop:()=>finish(true),cancel:()=>finish(false)});
    this.active.set(card.id);
  }
  private targetAt(x:number,y:number,id:string):Place|null {
    const at=document.elementFromPoint(x,y)?.closest<HTMLElement>('[data-column]');
    const lane=this.lanes().find(item=>item.id===at?.dataset['column']);
    if(!at||!this.element.contains(at)||!lane||(lane.locked&&find(this.lanes(),id)?.lane.id!==lane.id)) return null;
    const cards=[...at.querySelectorAll<HTMLElement>('.board-card')].filter(card=>card.dataset['id']!==id);
    const before=cards.findIndex(card=>{const rect=card.getBoundingClientRect();return y<rect.top+rect.height/2;});
    return {id,to:lane.id,index:before<0?cards.length:before};
  }
  before(lane:Lane,card:Card,index:number) {
    const place=this.target();
    if(!place || place.id===card.id || place.to!==lane.id) return false;
    const from=lane.cards.findIndex(item=>item.id===place.id);
    return index-(from>=0&&from<index?1:0)===place.index;
  }
  atEnd(lane:Lane) {
    const place=this.target();
    return place?.to===lane.id&&place.index>=lane.cards.filter(card=>card.id!==place.id).length;
  }

  heldKey(event:KeyboardEvent) {
    if(event.defaultPrevented || document.activeElement!==document.body) return;
    const place=this.held();
    const source=place&&find(this.lanes(),place.id);
    if(source) this.key(event,source.card);
  }
  key(event:KeyboardEvent,card:Card) {
    const key=event.key;
    const position=this.held();
    if(position) {
      if(!['Escape',' ','Enter','ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(key)) return;
      this.carry(position,key);
    } else if(key==='Enter') this.open(card.id);
    else if(key===' ') {
      const source=find(this.lanes(),card.id);
      if(source&&this.canMove(card)) {
        this.held.set({id:card.id,to:source.lane.id,index:source.index});
        this.said.set(`${card.title} 집음. 화살표로 옮기고 Space로 놓습니다. Esc로 취소합니다.`);
      } else this.said.set('이 카드는 옮길 수 없습니다.');
    } else if(key.startsWith('Arrow')) this.walk(card.id,key);
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
  private walk(id:string,key:string) {
    const lanes=this.view().filter(l=>!this.folded(l)&&l.cards.length);
    const source=find(lanes,id);
    if(!source) return;
    const lane=lanes[lanes.indexOf(source.lane)+(key==='ArrowLeft'?-1:key==='ArrowRight'?1:0)];
    const row=source.index+(key==='ArrowUp'?-1:key==='ArrowDown'?1:0);
    const target=lane?.cards[Math.min(row,lane.cards.length-1)];
    if(target) this.focusCard(target.id);
  }
  private carry(place:Place,key:string) {
    if(key==='Escape') {
      this.held.set(null);
      this.said.set('옮기기를 취소했습니다.');
    } else if(key===' '||key==='Enter') {
      this.held.set(null);
      this.commit(place);
    } else {
      const source=find(this.lanes(),place.id);
      const lanes=this.lanes().filter(lane=>!this.folded(lane)&&(!lane.locked||lane.id===source?.lane.id));
      const at=lanes.findIndex(lane=>lane.id===place.to);
      const lane=lanes[at+(key==='ArrowLeft'?-1:key==='ArrowRight'?1:0)];
      if(!lane) return;
      const index=Math.max(0,Math.min(lane.cards.filter(card=>card.id!==place.id).length,
        place.index+(key==='ArrowUp'?-1:key==='ArrowDown'?1:0)));
      this.held.set({id:place.id,to:lane.id,index});
      this.said.set(`${lane.label} ${index+1}번째`);
    }
    this.focusCard(place.id);
  }

  toggleMenu(id:string,popup:HTMLElement) {
    if(popup.matches(':popover-open')) popup.hidePopover();
    else {
      this.element.querySelector<HTMLElement>('.board-move-menu:popover-open')?.hidePopover();
      popup.showPopover();
      this.menu.set(id);
      popup.querySelector('button')?.focus();
    }
  }
  moveTo(id:string,lane:Lane,popup:HTMLElement) {
    popup.hidePopover();
    this.commit({id,to:lane.id,index:0});
  }
}
