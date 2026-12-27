// Connects the official A2UI message processor to the page: surfaces, transport, location, unsaved changes.
import {MessageProcessor, STRICT_VALIDATION} from '@a2ui/web_core';
import {injectBasicCatalogStyles} from '@a2ui/web_core/catalogs/basic/v1';
import '@a2ui/lit';
import {createCatalog} from '../catalog.js';
import {ask, withdraw} from './ask.js';
import {isRepeatPress, watchClicks} from './clicks.js';
import './connection-bar.js';
import {find, focusFirstError, focusScreen, focusStart, remember, restore} from './focus.js';
import {LocationBar, fromHash} from './history.js';
import {merge, writes} from './merge.js';
import {report} from './pending.js';
import {showTextAsItIs} from './plain.js';
import {watchScannedText} from './scans.js';
import {Transport} from './transport.js';
import {programName} from '../kit/wordmark.js';

const LEAVES_SCREEN = new Set(['nav.open', 'list.open', 'list.view', 'command.run', 'form.new', 'auth.logout']);
/** These lead to a screen of its own in the history, even if only the part behind the "?" is another. */
const STEPS = new Set(['nav.open', 'list.open', 'command.run']);
const CHECKS_FORM = new Set(['form.save', 'record.action', 'dialog.submit']);
const slot = name => document.querySelector(`[data-slot="${name}"]`);
const main = slot('main');

showTextAsItIs(document);

const processor = new MessageProcessor([createCatalog()], undefined, {
  version: '1.0',
  unifiedOutbound: true,
  outboundListener: message => void request(message),
  validationConfig: new URLSearchParams(window.location.search).has('strict') ? STRICT_VALIDATION : undefined,
  reportErrorsOnly: true,
});
const surface = id => processor.model.getSurface(id);

const transport = new Transport({
  url: '/a2ui',
  metadata() {
    const model = processor.getRendererDataModel('1.0');
    return {
      a2uiRendererCapabilities: processor.getRendererCapabilities({versions: ['1.0']}),
      ...(model && {a2uiRendererDataModel: model}),
    };
  },
  snapshot: () => Object.fromEntries(forms().map(s => [s.id, structuredClone(s.dataModel.get('/'))])),
  applyReply,
  onItem: itemChanged,
  onStatus: status => { bar.status = status; },
});

const bar = document.createElement('m-connection-bar');
bar.addEventListener('retry', () => void transport.retry());
bar.addEventListener('cancel', () => transport.cancel());

const address = new LocationBar(main, async location => {
  if (!(await mayLeave('nav.open'))) return false;
  return transport.send(navigation(location, 'shell', 'root'));
});
/** Where the user wanted to go before the shell existed: a deep link, possibly followed by a login. */
let wanted = LocationBar.requested();
let started = false;

// ---- messages to the server

async function request(message) {
  if (message.error) {
    console.error('A2UI message rejected', JSON.stringify(message.error));
    transport.send(message);
    return;
  }
  const {action} = message;
  if (action && isRepeatPress(action.name)) return;
  if (action?.name === 'nav.open' && action.surfaceId === 'main' && address.stepBack(action.context.location)) return;
  if (action && !(await mayLeave(action.name))) return;
  const id = (action ?? message.callAgentFunction)?.surfaceId;
  const origin = surface(id);
  transport.send(message, () => surface(id) === origin);
}

const navigation = (location, surfaceId, sourceComponentId) => ({
  version: '1.0',
  action: {name: 'nav.open', surfaceId, sourceComponentId, timestamp: new Date().toISOString(), context: {location}},
});

let working = 0;
function itemChanged(message, state) {
  report(message, state);
  const {functionCallId} = message?.callAgentFunction ?? {};
  if (functionCallId && state === 'failed') {
    processor.processMessages([{version: '1.0', agentFunctionResponse: {functionCallId, error: {code: 'UNAVAILABLE', message: 'no answer'}}}]);
  }
  working += state === 'busy' ? 1 : -1;
  document.getElementById('progress').hidden = working === 0;
  main.setAttribute('aria-busy', String(working > 0));
}

// ---- messages from the server

/** Where the focus was before the dialog that is open now. */
let opener = {};

async function applyReply(messages, sent, message) {
  if (!surface('dialog')) opener = remember(main);
  address.keep();
  const before = {main: surface('main'), location: shellLocation(), notice: shell()?.p.notice?.id};
  const typed = forms().map(s => [s, structuredClone(s.dataModel.get('/'))]);
  for (const m of messages) processor.processMessages([m]); // one by one: a bad message must not take the others with it
  for (const [form, mine] of typed) {
    const base = sent[form.id];
    if (!base || surface(form.id) !== form) continue;
    const theirs = form.dataModel.get('/');
    for (const [path, value] of writes(theirs, merge(base, mine, theirs))) form.dataModel.set(path, value);
  }
  const isNew = surface('main') !== before.main;
  if (isNew) withdraw();
  await new Promise(done => setTimeout(done)); // Lit renders in microtasks
  // The user went on, and what the last step said is no answer to this page. What came with the page stays.
  if (isNew && shell()?.p.notice?.id === before.notice) shell()?.dropNotice();
  if (!surface('main')) showBrokenScreen();
  placeFocus(before, message);
  followLocation(message);
}

function placeFocus(before, message) {
  if (surface('main') !== before.main) {
    const dialog = slot('dialog').querySelector('m-dialog');
    if (dialog && !main.contains(dialog.before)) dialog.before = find(main, opener) ?? dialog.before;
    if (!before.main || document.querySelector('dialog[open]')) return;
    const isSame = shellLocation() === before.location || message?.action?.name === 'list.query';
    const place = address.place ?? (isSame && message?.action?.name !== 'form.edit' ? opener : undefined);
    if (place) return restore(main, place);
    window.scrollTo(0, 0);
    return focusStart(main);
  }
  if (CHECKS_FORM.has(message?.action?.name)) focusFirstError(slot('dialog').firstElementChild ?? main);
}

const shell = () => slot('shell').querySelector('m-app-shell');
const shellLocation = () => shell()?.p.location;

function followLocation(message) {
  const location = shellLocation();
  document.title = shell()?.p.title ? `${shell().p.title} - ${programName}` : programName;
  if (location === undefined) return;
  if (!started) {
    started = true;
    if (wanted && wanted !== location) {
      transport.send(navigation(wanted, 'shell', 'root'));
      wanted = '';
      return;
    }
  }
  address.show(location, STEPS.has(message?.action?.name));
}

function showBrokenScreen() {
  const note = document.createElement('div');
  note.className = 'm-broken';
  note.setAttribute('role', 'alert');
  const text = document.createElement('p');
  text.textContent = '화면을 그리지 못했습니다. 메뉴에서 다른 화면을 열거나 새로 고치십시오.';
  note.append(text);
  main.replaceChildren(note);
}

processor.onSurfaceCreated(created => {
  const place = slot(created.id);
  if (!place) return console.error('unknown surface', created.id);
  const element = document.createElement('a2ui-surface');
  element.dataset.surfaceId = created.id;
  element.surface = created;
  place.replaceChildren(element);
  document.documentElement.classList.toggle('m-signed-in', Boolean(surface('shell')));
});
processor.onSurfaceDeleted(id => {
  document.querySelector(`a2ui-surface[data-surface-id="${CSS.escape(id)}"]`)?.remove();
  document.documentElement.classList.toggle('m-signed-in', Boolean(surface('shell')));
  if (id === 'shell') started = false; // the next user starts with the location the server gives
});

// ---- unsaved changes

const forms = () => [...processor.model.surfacesMap.values()].filter(s => s.sendDataModel);
const isDirty = () => surface('main')?.sendDataModel === true && surface('main').dataModel.get('/ui/dirty') === true;

function edited(event) {
  const id = event.target.closest('a2ui-surface')?.dataset.surfaceId;
  const form = surface(id);
  if (form?.sendDataModel && form.dataModel.get('/ui/dirty') === false) form.dataModel.set('/ui/dirty', true);
}

async function mayLeave(name) {
  if (!LEAVES_SCREEN.has(name) || !isDirty()) return true;
  return ask({
    title: '저장하지 않은 변경을 버릴까요?', text: '이 화면을 떠나면 바꾼 내용이 사라집니다.',
    accept: '버리고 이동', stay: '계속 편집', danger: true,
  });
}

/** The work of the day goes on while the page is out of sight, and the home screen has nothing that could be lost. */
function returned() {
  if (document.visibilityState !== 'visible' || shellLocation() !== 'home' || document.querySelector('dialog[open]')) return;
  void transport.send(navigation('home', 'shell', 'root'));
}

// ---- links

function followLink(event) {
  const link = event.target.closest?.('a[href^="#/"]');
  if (!link || event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  if (event.detail > 1) return;
  const component = link.closest('[data-a2ui-id]');
  void request(navigation(fromHash(link.getAttribute('href')), link.closest('a2ui-surface').dataset.surfaceId, component.dataset.a2uiId));
}

export function start() {
  injectBasicCatalogStyles();
  watchClicks();
  watchScannedText();
  document.getElementById('connection').append(bar);
  document.getElementById('skip').addEventListener('click', () => focusScreen(main));
  document.addEventListener('click', followLink);
  document.addEventListener('m-edit', edited);
  for (const type of ['input', 'change']) {
    document.addEventListener(type, e => { if (e.target.closest?.('[data-a2ui-id]')?.localName.startsWith('a2ui-basic-')) edited(e); });
  }
  addEventListener('beforeunload', e => { if (isDirty()) e.preventDefault(); });
  addEventListener('online', () => void transport.retry());
  document.addEventListener('visibilitychange', returned);
  transport.send(undefined);
}
