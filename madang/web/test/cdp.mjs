// Drives an installed Chrome over the DevTools protocol: headless, with a throwaway profile, closed at the end.
import {spawn} from 'node:child_process';
import {existsSync, mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';

const CHROME = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const FLAGS = ['--headless=new', '--remote-debugging-port=0', '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-sync',
  '--disable-background-networking', '--disable-component-update', '--use-mock-keychain', '--password-store=basic', '--hide-scrollbars', '--window-size=1280,900'];
const KEYS = {
  Enter: [13, '\r'], Escape: [27], Tab: [9], Backspace: [8], Delete: [46], ' ': [32, ' '], ArrowLeft: [37], ArrowUp: [38], ArrowRight: [39], ArrowDown: [40],
  Home: [36], End: [35], PageUp: [33], PageDown: [34],
};
const LIMIT = 8000;
const sleep = ms => new Promise(done => setTimeout(done, ms));

/** A check that fails ends this process without closing anything, so the browsers end with it. */
const browsers = new Set();
process.prependListener('exit', () => { for (const chrome of browsers) chrome.kill('SIGKILL'); });

/** In every page: what a person can read in an element, also in the parts of Carbon that keep their words to themselves.
 *  Leaves out what is not drawn, such as the labels of a table that only a telephone shows. */
const READ = `window.readable = element => {
  if (!element) return undefined;
  let words = '';
  const walk = node => {
    if (node.nodeType === Node.TEXT_NODE) words += node.data;
    if (node.nodeType !== Node.ELEMENT_NODE || node.matches('script, style, option')) return;
    const {display} = getComputedStyle(node);
    if (display === 'none') return;
    const apart = !/^(inline|contents)$/.test(display);
    if (apart) words += ' ';
    const inside = node.shadowRoot?.childNodes ?? (node.localName === 'slot' && node.assignedNodes().length ? node.assignedNodes() : node.childNodes);
    for (const child of inside) walk(child);
    if (apart) words += ' ';
  };
  walk(element);
  return words.replace(/\\s+/g, ' ').trim();
}`;

export async function launch(profile) {
  rmSync(profile, {recursive: true, force: true});
  mkdirSync(profile, {recursive: true});
  const chrome = spawn(CHROME, [...FLAGS, `--user-data-dir=${profile}`, 'about:blank'], {stdio: 'ignore'});
  browsers.add(chrome);
  chrome.on('exit', () => browsers.delete(chrome));
  const portFile = `${profile}/DevToolsActivePort`;
  for (let i = 0; i < 300 && !(existsSync(portFile) && readFileSync(portFile, 'utf8').includes('\n')); i++) await sleep(100);
  const port = readFileSync(portFile, 'utf8').split('\n')[0];
  const get = path => fetch(`http://127.0.0.1:${port}/json/${path}`).then(r => r.json());
  const {Browser: version} = await get('version');
  const socket = new WebSocket((await get('list')).find(t => t.type === 'page').webSocketDebuggerUrl);
  await new Promise(done => { socket.onopen = done; });

  let count = 0;
  const waiting = new Map();
  const listeners = new Map();
  /** Everything the page printed or threw, including blocked resources. */
  const logs = [];
  socket.onmessage = ({data}) => {
    const {id, result, error, method, params} = JSON.parse(data);
    if (id) {
      const [done, fail] = waiting.get(id) ?? [];
      waiting.delete(id);
      return error ? fail?.(new Error(error.message)) : done?.(result);
    }
    listeners.get(method)?.(params);
    if (method === 'Runtime.consoleAPICalled') logs.push(`${params.type}: ${params.args.map(a => a.value ?? a.description).join(' ')}`);
    if (method === 'Runtime.exceptionThrown') logs.push(`exception: ${params.exceptionDetails.exception?.description ?? params.exceptionDetails.text}`);
    if (method === 'Log.entryAdded') logs.push(`${params.entry.level}: ${params.entry.text} ${params.entry.url ?? ''}`);
    if (method === 'Page.javascriptDialogOpening') {
      logs.push(`dialog: ${params.type}`);
      void send('Page.handleJavaScriptDialog', {accept: true});
    }
    return undefined;
  };
  const send = (method, params = {}) => new Promise((done, fail) => {
    const id = ++count;
    const timer = setTimeout(() => {
      waiting.delete(id);
      fail(new Error(`no answer to ${method} ${params.expression ?? ''}`));
    }, LIMIT);
    const settle = finish => value => {
      clearTimeout(timer);
      finish(value);
    };
    waiting.set(id, [settle(done), settle(fail)]);
    socket.send(JSON.stringify({id, method, params}));
  });
  for (const domain of ['Runtime', 'Page', 'Log', 'DOM', 'Accessibility']) await send(`${domain}.enable`);
  await send('Emulation.setFocusEmulationEnabled', {enabled: true});
  await send('Page.addScriptToEvaluateOnNewDocument', {source: READ});

  const js = async expression => {
    const {result, exceptionDetails} = await send('Runtime.evaluate', {expression, awaitPromise: true, returnByValue: true, userGesture: true});
    if (exceptionDetails) throw new Error(`${exceptionDetails.exception?.description ?? exceptionDetails.text}\n  in ${expression}`);
    return result.value;
  };
  const wait = async (expression, limit = 4000) => {
    for (const start = Date.now(); !(await js(`!!(${expression})`)); await sleep(20)) {
      if (Date.now() - start > limit) throw new Error(`waited in vain for ${expression}`);
    }
  };
  const center = async selector => {
    const at = await js(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null;
      const b = e.getBoundingClientRect(); if (b.top < 60 || b.bottom > innerHeight - 60 || b.left < 0 || b.right > innerWidth) e.scrollIntoView({block: 'center', inline: 'center'});
      const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
    if (!at) throw new Error(`no element ${selector}`);
    return at;
  };
  const mouse = (type, [x, y], more = {}) => send('Input.dispatchMouseEvent', {type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1, ...more});
  const press = async (at, clickCount = 1, modifiers = 0) => {
    await mouse('mousePressed', at, {clickCount, modifiers});
    await mouse('mouseReleased', at, {clickCount, modifiers});
  };

  return {
    version, logs, send, js, wait, center, mouse, press, sleep,
    /** Hears an event of a domain that the caller enables. */
    on: (method, listener) => listeners.set(method, listener),
    click: async (selector, modifiers = 0) => press(await center(selector), 1, modifiers),
    async doubleClick(selector) {
      const at = await center(selector);
      await press(at, 1);
      await press(at, 2);
    },
    hover: async selector => mouse('mouseMoved', await center(selector), {button: 'none', buttons: 0}),
    type: text => send('Input.insertText', {text}),
    /** modifiers: 1 Alt, 2 Ctrl, 4 Meta, 8 Shift */
    async key(key, modifiers = 0) {
      const [code, text] = KEYS[key] ?? [key.toUpperCase().charCodeAt(0), key];
      const common = {key, code: key.length === 1 && key !== ' ' ? `Key${key.toUpperCase()}` : key === ' ' ? 'Space' : key, windowsVirtualKeyCode: code, modifiers};
      await send('Input.dispatchKeyEvent', {type: text && !(modifiers & 6) ? 'keyDown' : 'rawKeyDown', ...common, ...(text && !(modifiers & 6) && {text})});
      await send('Input.dispatchKeyEvent', {type: 'keyUp', ...common});
    },
    size: (width, height = 900) => send('Emulation.setDeviceMetricsOverride', {width, height, deviceScaleFactor: 1, mobile: false}),
    scheme: value => send('Emulation.setEmulatedMedia', {features: [{name: 'prefers-color-scheme', value}, {name: 'prefers-reduced-motion', value: 'reduce'}]}),
    async open(url) {
      await send('Page.navigate', {url});
      await wait(`location.href === ${JSON.stringify(url)} && document.readyState === 'complete'`);
    },
    async shot(file, {full = true} = {}) {
      const {cssContentSize} = await send('Page.getLayoutMetrics');
      const {data} = await send('Page.captureScreenshot', {format: 'png', captureBeyondViewport: full, ...(full && {clip: {x: 0, y: 0, width: cssContentSize.width, height: cssContentSize.height, scale: 1}})});
      writeFileSync(file, Buffer.from(data, 'base64'));
    },
    async close() {
      const ended = new Promise(done => chrome.once('exit', done));
      send('Browser.close').catch(() => {});
      await Promise.race([ended, sleep(3000)]);
      if (chrome.exitCode === null) chrome.kill();
      rmSync(profile, {recursive: true, force: true, maxRetries: 5, retryDelay: 100});
    },
  };
}
