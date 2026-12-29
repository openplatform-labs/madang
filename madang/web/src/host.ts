import { Injectable, Directive, InjectionToken, inject, signal } from '@angular/core';
import { A2uiRendererService, CatalogComponent, type BoundProperty } from '@a2ui/angular';
import { DataContext, type ComponentApi, type ProcessableMessage } from '@a2ui/web_core';
import { merge, same, writes } from './host/merge.js';
import { isRepeatPress, watchClicks } from './host/clicks.js';
import { watchScannedText } from './host/scans.js';
import { Transport } from './host/transport.js';

type Action = { name: string; surfaceId: string; sourceComponentId: string; timestamp?: string; context: Record<string, unknown> };
export type Outbound = {
  version: '1.0';
  action?: Action;
  callAgentFunction?: { functionCallId: string; surfaceId: string };
  error?: unknown;
};
type Connection = { kind: string; waiting: boolean; retrying?: boolean };
const LEAVES = new Set(['nav.open','list.open','list.view','command.run','form.new','auth.logout']);
const CHECKS = new Set(['form.save','record.action','dialog.submit']);
type Snapshot = Record<string, unknown>;
type Place = {location: string; top: number; left: number; innerTop: number; row?: string};
type Result = 'busy' | 'done' | 'failed' | 'dropped';
export const renderedComponents = new InjectionToken<ReadonlySet<string>>('rendered A2UI components');

export const admin = document.documentElement.dataset['channel'] === 'admin';
export const href = (location?: string): string => location ? '#/' + encodeURI(location) : '#';
function requested() {
  try { return window.location.hash.startsWith('#/') ? decodeURI(window.location.hash.slice(2)) : ''; }
  catch { return ''; }
}

@Injectable({ providedIn: 'root' })
export class Host {
  readonly processor = inject(A2uiRendererService).processor;
  private readonly rendered = inject(renderedComponents);
  readonly location = signal('');
  readonly hasMain = signal(false);
  readonly mainView = signal<number[]>([]);
  readonly dismissedNotice = signal<string | undefined>(undefined);
  readonly signedIn = signal(false);
  readonly dialog = signal(false);
  readonly dialogView = signal<number[]>([]);
  readonly editing = signal(false);
  readonly saving = signal(false);
  readonly actionResult = signal<{message?: Outbound; result: Result} | undefined>(undefined);
  private dialogRevision = 0;
  private dialogReturnFocus: () => HTMLElement | null = () => null;
  dialogOpener() { return this.dialogReturnFocus; }
  private readonly userDownloads = new Set<string>();
  private readonly downloadRequests = new WeakSet<Outbound>();
  private downloadSurface?: object;
  private readonly downloadFields = signal<string[]>([]);
  private readonly downloaded = signal<ReadonlySet<string>>(new Set());
  readonly connection = signal<Connection | undefined>(undefined);
  readonly failedQuery = signal<Outbound | undefined>(undefined);
  readonly busy = signal<Record<string, number>>({});
  /** Messages that have no answer yet, searches too. */
  readonly unanswered = signal(0);
  readonly opening = signal(true);
  readonly askingToLeave = signal(false);
  private leaveDecision?: Promise<boolean>;
  private popSequence = 0;
  private leaveAnswer?: (yes: boolean) => void;
  private addressIndex = 0;
  private restoringAddress = false;
  private readonly places: Place[] = [];
  private visiting?: string;
  private initial = requested();
  private mainRevision = 0;
  private receivedLocation = false;

  private readonly transport = new Transport({
    url: '/a2ui',
    metadata: () => {
      const data = this.processor.getRendererDataModel('1.0');
      return { a2uiRendererCapabilities: this.processor.getRendererCapabilities({ versions: ['1.0'] }),
        ...(data ? { a2uiRendererDataModel: data } : {}) };
    },
    snapshot: () => this.snapshot(),
    applyReply: async (messages: ProcessableMessage[], sent: Snapshot, message?: Outbound) => this.apply(messages, sent, message),
    onStatus: (status?: Connection) => this.connection.set(status),
    onItem: (message: Outbound | undefined, result: Result) => {
      this.actionResult.set({message,result});
      this.unanswered.update(count => count + (result === 'busy' ? 1 : -1));
      const action = message?.action;
      if (action) {
        const key = this.key(action.surfaceId, action.sourceComponentId);
        this.busy.update(counts => ({ ...counts, [key]: Math.max(0, (counts[key] ?? 0) + (result === 'busy' ? 1 : -1)) }));
        if (action.surfaceId === 'main' && action.name === 'form.save') this.saving.set(result === 'busy');
        if (action.name === 'list.query' && result !== 'dropped') this.failedQuery.set(result === 'failed' ? message : undefined);
      }
      const fn = message?.callAgentFunction;
      if (fn && result === 'failed') this.processor.processMessages([{
        version: '1.0', agentFunctionResponse: { functionCallId: fn.functionCallId, error: { code: 'UNAVAILABLE', message: 'no answer' } },
      }]);
    },
  });

  key(surface: string, component: string) { return `${surface}/${component}`; }
  surface(id: string) { return this.processor.model.getSurface(id); }

  allowDownload(id: string) { this.userDownloads.add(id); }
  disarmDownload(id: string) { this.userDownloads.delete(id); }
  mayDownload() { return admin && !!this.downloadSurface && this.downloadSurface === this.surface('dialog'); }
  waitingForDownload() {
    return this.downloadFields().some(id => !this.downloaded().has(id));
  }
  markDownload(id: string, ready: boolean) {
    this.downloaded.update(previous => {
      const next = new Set(previous);
      if (ready) next.add(id); else next.delete(id);
      return next;
    });
  }
  cancelDownload() {
    this.downloadSurface = undefined;
    this.downloaded.set(new Set());
  }

  start() {
    watchClicks();
    watchScannedText();
    history.scrollRestoration = 'manual';
    history.replaceState({madangIndex:this.addressIndex}, '');
    window.addEventListener('beforeunload', event => {
      if (this.isDirty()) { event.preventDefault(); event.returnValue = ''; }
    });
    window.addEventListener('popstate', event => void this.backOrForward(event));
    this.transport.send(undefined);
    window.addEventListener('beforeinput', event => {
      if (this.saving() && (event.target as Element)?.closest('main.editing')) event.preventDefault();
    },true);
    window.addEventListener('online', () => void this.transport.retry());
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible' && this.location() === 'home' && !this.dialog()) this.navigate('home');
    });
  }

  markDirty(id: string) {
    if (id !== 'main' || !this.editing()) return;
    const main = this.surface(id);
    if (main?.sendDataModel) main.dataModel.set('/ui/dirty', true);
  }
  private isDirty() { return this.surface('main')?.dataModel.get('/ui/dirty') === true; }
  private mayLeave() {
    if (!this.isDirty()) return Promise.resolve(true);
    if (this.leaveAnswer) return Promise.resolve(false);
    this.askingToLeave.set(true);
    return this.leaveDecision = new Promise<boolean>(resolve => { this.leaveAnswer = resolve; });
  }
  answerLeave(yes: boolean) {
    const answer = this.leaveAnswer;
    this.leaveAnswer = undefined;
    this.leaveDecision = undefined;
    this.askingToLeave.set(false);
    answer?.(yes);
  }
  private remember(row?: string) {
    if (!this.location() || this.visiting) return;
    const table=document.querySelector('.table-scroll');
    this.places[this.addressIndex] = {
      location:this.location(), top:window.scrollY, left:table?.scrollLeft ?? 0, innerTop:table?.scrollTop ?? 0,
      row:row ?? document.activeElement?.closest<HTMLElement>('tr[data-id]')?.dataset['id'],
    };
  }
  private async backOrForward(event: PopStateEvent) {
    if (this.restoringAddress) { this.restoringAddress = false; return; }
    const to = requested();
    const index = event.state?.madangIndex;
    if (to === this.location()) return;
    const turn = ++this.popSequence;
    const leave = await (this.leaveDecision ?? this.mayLeave());
    if (turn !== this.popSequence) return;
    if (!leave) {
      if (Number.isInteger(index) && index !== this.addressIndex) {
        this.restoringAddress = true;
        history.go(this.addressIndex - index);
      } else history.replaceState({madangIndex:this.addressIndex},'',href(this.location()));
      return;
    }
    if (to !== this.location()) {
      this.remember();
      this.addressIndex = Number.isInteger(index) ? index : this.addressIndex + 1;
      this.visiting = to || 'home';
      this.navigate(this.visiting,true);
    }
  }

  private forms() {
    return [...this.processor.model.surfacesMap.values()].filter(surface => surface.sendDataModel);
  }
  private snapshot(): Snapshot {
    return Object.fromEntries(this.forms().map(surface => [surface.id,structuredClone(surface.dataModel.get('/'))]));
  }

  async dispatch(message: Outbound, left = false) {
    if (message.error) console.error('A2UI validation', message.error);
    const action = message.action;
    if (action) {
      action.timestamp ??= new Date().toISOString();
      const clicked = this.userDownloads.delete(this.key(action.surfaceId, action.sourceComponentId));
      if (isRepeatPress(action.name)) return;
      const origin = this.surface(action.surfaceId);
      if (!left && LEAVES.has(action.name) && this.isDirty() &&
          (!(await this.mayLeave()) || this.surface(action.surfaceId) !== origin)) return;
      const submit = action.surfaceId === 'dialog' && action.name === 'dialog.submit';
      if (action.name === 'dialog.close' || (LEAVES.has(action.name) && this.dialog())) {
        this.clearDialogSecrets(this.surface('dialog'));
        document.querySelector('.server-dialog[open]')?.dispatchEvent(new Event('madang-dialog-close'));
      }
      if (submit && this.waitingForDownload()) return;
      if (admin && (clicked || (submit && this.mayDownload()))) {
        this.downloadRequests.add(message);
      }
    }
    const source = message.action ?? message.callAgentFunction;
    const before = source ? this.surface(source.surfaceId) : undefined;
    const query = message.action?.name === 'list.query';
    const list = this.location().split('?')[0];
    const accepted = this.transport.send(message, () => !source || this.surface(source.surfaceId) === before ||
      (query && this.location().split('?')[0] === list));
    if (!accepted && left) {
      this.visiting = undefined;
      history.replaceState({madangIndex:this.addressIndex},'',href(this.location()));
    }
  }

  navigate(location: string, left = false) {
    if (!this.surface('shell')) return;
    this.dispatch({ version: '1.0', action: {
      name: 'nav.open', surfaceId: 'shell', sourceComponentId: 'root', context: { location },
    } },left);
  }

  follow(event: MouseEvent, location: string, back = false) {
    if (event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    const previous = this.places[this.addressIndex-1]?.location;
    if (back && (previous === location || previous?.split('?')[0] === location)) history.back();
    else this.navigate(location);
  }

  retry() { void this.transport.retry(); }
  cancel() { this.transport.cancel(); }
  retryQuery() {
    const message = this.failedQuery();
    if (message) this.dispatch(message);
  }

  dismissNotice() {
    const notice = this.surface('shell')?.dataModel.get('/notice') as {id?: string} | undefined;
    this.dismissedNotice.set(notice?.id);
  }

  private renderable(message: ProcessableMessage): ProcessableMessage {
    const key = 'createSurface' in message ? 'createSurface' : 'updateComponents' in message ? 'updateComponents' : null;
    if (!key) return message;
    const surface = key === 'createSurface' && 'createSurface' in message ? message.createSurface :
      'updateComponents' in message ? message.updateComponents : undefined;
    if (!surface || !('components' in surface) || !surface.components) return message;
    const components = surface.components.map((component,index) => {
      if (typeof component?.component !== 'string' || this.rendered.has(component.component)) return component;
      this.transport.send({version:'1.0',error:{code:'UNSUPPORTED_COMPONENT',surfaceId:surface.surfaceId,
        path:`/components/${index}/component`,message:`Unsupported component: ${component.component}`}});
      return {id:component.id,component:'Text',variant:'caption',text:`표시할 수 없는 부품 · ${component.component}`};
    });
    return {...message,[key]:{...surface,components}};
  }

  private clearDialogSecrets(dialog: ReturnType<Host['surface']>) {
    if (!dialog) return;
    for (const component of dialog.componentsModel.values) {
      if (component.type !== 'InputField') continue;
      const {kind,value} = component.properties;
      const binding = value as {path?:string; '@path'?:string} | undefined;
      const path = binding?.['@path'] ?? binding?.path;
      if (path && (kind === 'password' || kind === 'currentPassword' || path === '/answers/token')) {
        dialog.dataModel.set(path,'');
      }
    }
  }

  private apply(messages: ProcessableMessage[], sent: Snapshot, message?: Outbound) {
    const previousNotice = (this.surface('shell')?.dataModel.get('/notice') as {id?: string} | undefined)?.id;
    const filter = document.querySelector<HTMLElement>('madang-filter cds-ng-search');
    const input = filter?.shadowRoot?.querySelector('input');
    const editing = !!input && input === filter?.shadowRoot?.activeElement;
    const focused = document.activeElement;
    const before = this.surface('main');
    const previousDialog = this.surface('dialog');
    const typed = editing ? input.value : '';
    const from = focused?.closest<HTMLElement>('[data-a2ui-id]')?.dataset['a2uiId'];
    const reportInput = this.location().startsWith('report/') && focused instanceof HTMLInputElement && focused.type === 'text' &&
      focused.closest('madang-input') ? {value:focused.value,start:focused.selectionStart,end:focused.selectionEnd} : undefined;
    const attributes = ['data-sort','data-page','data-facet','data-group','data-id','data-clear','data-step','data-choice','id'];
    const marker = attributes.find(name => focused?.hasAttribute(name));
    const key = marker ? (focused?.getAttribute(marker) ?? null) : null;
    const oldTable = document.querySelector('.table-scroll');
    const scroll = oldTable?.scrollLeft ?? 0;
    const innerScroll = oldTable?.scrollTop ?? 0;
    const liveForms = this.forms().map(form => ({form,mine:structuredClone(form.dataModel.get('/'))}));
    for (const item of messages) this.processor.processMessages([this.renderable(item)]);
    for (const {form,mine} of liveForms) {
      if (!(form.id in sent) || this.surface(form.id) !== form) continue;
      const theirs = form.dataModel.get('/');
      for (const [path,value] of writes(theirs,merge(sent[form.id],mine,theirs))) form.dataModel.set(path,value);
    }

    const shell = this.surface('shell');
    const location = shell?.dataModel.get('/location');
    const next = typeof location === 'string' ? location : '';
    const previous = this.location();
    if (previousDialog && next !== previous && previousDialog === this.surface('dialog')) {
      this.processor.processMessages([{version:'1.0',deleteSurface:{surfaceId:'dialog'}}]);
    }
    const chartDrill = message?.action?.name === 'list.query' && message.action.context['pick'] === true;
    const updatingQuery = message?.action?.name === 'list.query' && !chartDrill;
    if (next !== previous && !updatingQuery) {
      const row=message?.action?.name==='list.open' ? message.action.context['id'] : null;
      this.remember(typeof row==='string'?row:undefined);
    }
    this.location.set(next);
    const main = this.surface('main');
    this.hasMain.set(!!main);
    if (main !== before) {
      const notice = shell?.dataModel.get('/notice') as {id?: string} | undefined;
      if (notice?.id && notice.id === previousNotice) this.dismissNotice();
      this.mainView.set(main ? [++this.mainRevision] : []);
    }
    this.signedIn.set(!!shell);
    const dialog = this.surface('dialog');
    if (dialog !== previousDialog) {
      if (dialog && !previousDialog) {
        const button = focused instanceof HTMLElement && focused.matches('button') && from;
        this.dialogReturnFocus = () => {
          if (this.location() !== previous) return null;
          if (focused instanceof HTMLElement && focused.isConnected && focused !== document.body) return focused;
          return button ? document.querySelector<HTMLElement>(`main [data-a2ui-id="${CSS.escape(button)}"] button`) : null;
        };
      }
      this.clearDialogSecrets(previousDialog);
      this.downloaded.set(new Set());
      this.downloadSurface = dialog && message && this.downloadRequests.has(message) ? dialog : undefined;
      this.dialogView.set(dialog ? [++this.dialogRevision] : []);
    }
    this.downloadFields.set([...(dialog?.componentsModel.values ?? [])]
      .filter(component => component.type === 'InputField' && component.properties['kind'] === 'download')
      .map(component => component.id));
    this.dialog.set(!!dialog);
    if (main !== before) {
      const types = [...(main?.componentsModel.values ?? [])].map(component => component.type);
      this.editing.set(next.startsWith('form/') && (message?.action?.name === 'form.edit' ||
        message?.action?.name === 'form.new' || next.endsWith('/new') ||
        (types.includes('ActionBar') && types.some(type => ['InputField','RecordPicker','LineItems'].includes(type)))));
    }
    this.opening.set(false);

    const title = shell?.dataModel.get('/title');
    document.title = [title, admin ? '마당 관리' : '마당'].filter(Boolean).join(' · ');
    if (!shell) {
      this.receivedLocation = false;
      if (message?.action?.name === 'auth.logout') history.replaceState({madangIndex:this.addressIndex},'',
        window.location.pathname + window.location.search);
      return;
    }

    if (!this.receivedLocation) {
      this.receivedLocation = true;
      const wanted = this.initial;
      this.initial = '';
      if (wanted && wanted !== next) { this.navigate(wanted); return; }
    }
    const restoring = message?.action?.name === 'nav.open' && this.visiting === message.action.context['location'];
    const place = restoring ? this.places[this.addressIndex] : undefined;
    if (restoring) this.visiting = undefined;
    if (next && (requested() !== next || (restoring && history.state?.madangIndex !== this.addressIndex))) {
      const replace = restoring || updatingQuery || !requested();
      if (!replace) {
        this.addressIndex++;
        this.places.length = this.addressIndex;
      }
      history[replace ? 'replaceState' : 'pushState']({madangIndex:this.addressIndex}, '', href(next));
    }
    if (previous.split('?')[0] !== next.split('?')[0]) this.failedQuery.set(undefined);
    if (CHECKS.has(message?.action?.name ?? '') && main === before) {
      requestAnimationFrame(() => {
        const scope = document.querySelector('.server-dialog[open]') ?? document.getElementById('main');
        const wrong = [...(scope?.querySelectorAll<HTMLElement>('[aria-invalid="true"], [data-table-error]') ?? [])]
          .find(field => field.getClientRects().length);
        const target = wrong?.matches('[data-table-error]')
          ? wrong.querySelector<HTMLElement>('[data-cell], [data-add]') : wrong;
        if (target && document.activeElement !== target) {
          target.focus({preventScroll:true});
          target.scrollIntoView({block:'nearest'});
        }
      });
    }
    if (before !== main && !this.dialog()) {
      const inList = previous.split('?')[0] === next.split('?')[0] && !chartDrill && !(next.startsWith('report/') && message?.action?.name === 'list.open');
      requestAnimationFrame(() => {
        if (this.surface('main') !== main) return;
        if (this.editing()) {
          if (document.activeElement?.closest('#main .edit-body')) return;
          const first = [...document.querySelectorAll<HTMLElement>(
            '#main :is(madang-input,madang-record) :is(input,textarea,select):not(:disabled,[readonly])')]
            .find(field => field.getClientRects().length);
          (first ?? document.getElementById('main'))?.focus({preventScroll:true});
        } else if (message?.action?.name === 'form.save') {
          const heading = document.querySelector<HTMLElement>('#main h1');
          if (heading) { heading.tabIndex = -1; heading.focus(); }
        } else if (editing && inList) {
          const search = document.querySelector<HTMLElement>('madang-filter cds-ng-search')?.shadowRoot?.querySelector('input');
          if (search) {
            if (search.value !== typed) {
              search.value = typed;
              search.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
            }
            search.focus({ preventScroll: true });
          }
        } else if (focused && !focused.isConnected && document.activeElement === document.body) {
          const main = document.getElementById('main');
          const component = inList && from ? main?.querySelector(`[data-a2ui-id="${CSS.escape(from)}"]`) : undefined;
          const control = marker && key !== null
            ? component?.querySelector<HTMLElement>(`[${marker}="${CSS.escape(key)}"]:not(:disabled)`)
            : undefined;
          const heading = !inList && !place ? main?.querySelector<HTMLElement>('h1') : null;
          if (heading) {
            heading.tabIndex=-1;
            heading.setAttribute('data-nav-focus','');
            heading.addEventListener('blur',()=>heading.removeAttribute('data-nav-focus'),{once:true});
          }
          (control ?? heading ?? main)?.focus({ preventScroll: true });
          if (reportInput && control instanceof HTMLInputElement) {
            if (control.value !== reportInput.value) {
              control.value=reportInput.value;
              control.dispatchEvent(new Event('input',{bubbles:true}));
            }
            control.setSelectionRange(reportInput.start,reportInput.end);
          }
        }
        const table = document.querySelector('.table-scroll');
        if (table && (inList || place)) {
          table.scrollLeft = place?.left ?? scroll;
          table.scrollTop = place?.innerTop ?? innerScroll;
        }
        if (place?.row) table?.querySelector<HTMLElement>(`tr[data-id="${CSS.escape(place.row)}"]`)?.focus({preventScroll:true});
        if (place || !inList) window.scrollTo({top:place?.top ?? 0,behavior:'instant'});

      });
    }
  }
}

@Directive()
export abstract class MadangComponent extends CatalogComponent<ComponentApi> {
  readonly host = inject(Host);
  private binding(name: string): BoundProperty | undefined {
    return (this.props() as Record<string, BoundProperty>)[name];
  }
  value(name: string, fallback: string): string;
  value<T>(name: string, fallback: T): T;
  value<T>(name: string, fallback: T): T {
    const value = this.binding(name)?.value();
    return value === undefined || value === null ? fallback : value as T;
  }
  /** Read a draft from the data model for mutations made before bindings refresh. */
  draftValue<T>(name: string, fallback: T): T {
    const raw = this.binding(name)?.raw as {path?: string; '@path'?: string} | undefined;
    const path = raw?.path ?? raw?.['@path'];
    const surface = this.host.surface(this.surfaceId());
    if (surface && typeof path === 'string') {
      const absolute = new DataContext(surface,this.dataContextPath()).resolvePath(path);
      return (surface.dataModel.get(absolute) ?? fallback) as T;
    }
    return this.value<T>(name,fallback);
  }
  write(name: string, value: unknown) {
    const binding = this.binding(name);
    if (!binding || (this.surfaceId() === 'main' && this.host.saving()) || same(this.draftValue(name,undefined),value)) return;
    binding.onUpdate(value);
    this.host.markDirty(this.surfaceId());
  }
  has(name: string) { return this.binding(name)?.raw !== undefined; }
  pending() { return !!this.host.busy()[this.host.key(this.surfaceId(), this.componentId())]; }

  id(suffix = '') { return `${this.surfaceId()}-${this.componentId()}${suffix}`; }

  async ask<T>(name: string, args: Record<string, unknown>, signal: AbortSignal): Promise<T[]> {
    const surface = this.host.surface(this.surfaceId());
    if (!surface?.defaultCatalog) return [];
    const answer = await surface.callAgentFunction({'@call': name, catalogId: surface.defaultCatalog.id,args}, {abortSignal: signal,bypassCache:true});
    return Array.isArray(answer) ? answer as T[] : [];
  }

  private raw(name: string) {
    return this.host.surface(this.surfaceId())?.componentsModel.get(this.componentId())?.properties[name];
  }
  actionName(name: string) {
    return (this.raw(name) as {event?: {name?: string}} | undefined)?.event?.name;
  }

  async fire(name: string, adds: Record<string, unknown> = {}, trusted = false) {
    const surface = this.host.surface(this.surfaceId());
    const id = this.componentId();
    const raw = this.raw(name);
    if (!surface || !raw || typeof raw !== 'object') return;
    const resolved = await new DataContext(surface, this.dataContextPath()).resolveAction(raw as Record<string, unknown>, { userActivation: true });
    if (!resolved || surface !== this.host.surface(this.surfaceId())) return;
    const event = (resolved as { event?: { name: string; context?: Record<string, unknown> } }).event;
    if (event) {
      const context = {...event.context,...adds};
      const key = this.host.key(this.surfaceId(),id);
      const download = trusted && admin;
      if (download) this.host.allowDownload(key);
      try { await surface.dispatchAction({event:{...event,context}},id); }
      finally { if (download) this.host.disarmDownload(key); }
    }
  }
}
