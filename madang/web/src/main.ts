import { afterRenderEffect, ElementRef, viewChild, Component, Injector, inject } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { SurfaceComponent, createComponentImplementation, provideA2Ui, type AngularCatalog, type AngularCatalogComponent } from '@a2ui/angular';
import { Catalog, copyLoadedDefinition, STRICT_VALIDATION } from '@a2ui/web_core';
import { basicCatalog } from '@a2ui/web_core/catalogs/basic/v1';
import definition from './catalog.json';
import { Host, renderedComponents, type Outbound } from './host';
import { ActionButton, Badge, Dialog, Layout, Login, Notice, PageHeader, Shell, Text } from './components';
import { DataTable } from './table';
import { FilterBar } from './filter';
import { ActionBar, BasicButton, BasicIcon, BasicList, Card, Divider, Field, FlowStrip, LineItems, RelatedLine,
  Section, Split, StageTrack, Drafts, Followers, Timeline, Todos, Totals } from './read-views';
import { Chart } from './chart';
import { Calendar } from './calendar';
import { Gantt } from './gantt';
import { addIcons } from './icons';
import { Board } from './board';
import { PeriodBar, StatTile, WorkQueue } from './today';
import { InputField, RecordPicker } from './inputs';

const schema = Catalog.fromJson(definition);
const implementations = {
  ActionButton, AppShell: Shell, Badge, Board, Column: Layout, Row: Layout, DataTable, Dialog,
  FilterBar, LoginCard: Login, Notice, PageHeader, Text, ActionBar, Button: BasicButton,
  Calendar, Card, Chart, Divider, Field, FlowStrip, Gantt, Icon: BasicIcon, InputField, LineItems, List: BasicList,
  PeriodBar, RecordPicker, RelatedLine, Section, Split, StageTrack, StatTile, Drafts, Followers, Timeline, Todos, Totals, WorkQueue,
};
const entries = [...schema.components.values()].filter(api=>Object.hasOwn(implementations,api.name)).map(api => {
  const view = implementations[api.name as keyof typeof implementations];
  const implementation = createComponentImplementation(api, view);
  copyLoadedDefinition(api, implementation);
  return implementation;
});
// Agent functions are declarations, routed by web_core without a client execute method.
const functions = [...schema.functions.values()].map(fn => basicCatalog.functions.get(fn.name) ?? fn);
const catalog = schema.withEntries<AngularCatalogComponent>(entries, functions) as AngularCatalog;

@Component({
  selector: 'madang-app',
  imports: [SurfaceComponent],
  template: `
    <a class="skip" href="#main" (click)="$event.preventDefault(); focusContent(main)">본문으로 건너뛰기</a>
    <div class="progress" id="progress" [hidden]="!host.unanswered()"></div>
    @if (host.signedIn()) {<a2ui-surface class="shell-slot" surfaceId="shell"/>}
    <main #main id="main" tabindex="-1" [attr.data-location]="host.location()" [class.signed-in]="host.signedIn()" [class.editing]="host.editing()" [class.reporting]="host.location().startsWith('report/')" [attr.aria-busy]="host.unanswered() > 0">
      @if (host.connection(); as status) {
        @if (status.waiting) {
          <div class="connection-notice notice failure" role="alert">
            <p>서버의 응답을 확인하지 못했습니다.</p>
            <button type="button" class="madang-button" (click)="host.retry()">다시 시도</button>
            <button type="button" class="madang-button" data-kind="ghost" (click)="host.cancel()">요청 취소</button>
          </div>
        } @else if (!host.failedQuery()) {
          <p class="connection-notice notice failure" role="alert">요청을 처리하지 못했습니다.</p>
        }
      }
      @if (host.opening()) {<p>마당을 여는 중입니다.</p>}
      @else if (host.hasMain()) {
        @for (revision of host.mainView(); track revision) { <a2ui-surface surfaceId="main"/> }
      } @else {<p>화면을 열지 못했습니다. 새로 고침하십시오.</p>}
    </main>
    <dialog #leave class="confirmation" aria-labelledby="leave-heading" (cancel)="$event.preventDefault(); host.answerLeave(false)">
      <h2 id="leave-heading">저장하지 않은 변경을 버릴까요?</h2>
      <p class="dialog-note">이 화면을 떠나면 바꾼 내용이 사라집니다.</p>
      <div class="dialog-actions">
        <button type="button" class="madang-button" (click)="host.answerLeave(false)">계속 편집</button>
        <button type="button" class="madang-button" data-kind="danger" (click)="host.answerLeave(true)">버리고 이동</button>
      </div>
    </dialog>
    @for (revision of host.dialogView(); track revision) { <a2ui-surface surfaceId="dialog"/> }
  `,
})
class MadangApp {
  readonly host = inject(Host);
  readonly leave = viewChild.required<ElementRef<HTMLDialogElement>>('leave');
  constructor() {
    this.host.start();
    afterRenderEffect(() => {
      const dialog = this.leave().nativeElement;
      const open = this.host.askingToLeave();
      if (open && !dialog.open) dialog.showModal();
      else if (!open && dialog.open) dialog.close();
    });
  }
  focusContent(main: HTMLElement) {
    const heading = main.querySelector<HTMLElement>('h1');
    if (heading) heading.tabIndex = -1;
    (heading ?? main).focus();
  }
}

try {
  const theme = localStorage.getItem('madang.theme');
  if (theme && ['system','light','dark'].includes(theme)) document.documentElement.dataset['theme'] = theme;
} catch { /* browser storage can be disabled */ }

addIcons();
bootstrapApplication(MadangApp, { providers: [{provide:renderedComponents,useValue:new Set(Object.keys(implementations))},provideA2Ui(() => {
  const injector = inject(Injector);
  return {
    catalogs: [catalog],
    processorOptions: {
      version: '1.0', unifiedOutbound: true,
      validationConfig: new URLSearchParams(location.search).has('strict') ? STRICT_VALIDATION : undefined,
      reportErrorsOnly: true,
      outboundListener: message => injector.get(Host).dispatch(message as Outbound),
    },
  };
})] }).catch(error => console.error('마당을 열지 못했습니다.',error));
