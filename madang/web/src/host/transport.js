// Sends messages to the server one at a time and decides what happens to repeats and failures.
// Knows nothing about the page: `applyReply`, `snapshot` and `fetch` are passed in, so it runs under node in tests.
const RETRY_DELAYS = [1000, 2000, 4000, 8000];
const TIMEOUT = 30000;

export function newRequestId() {
  // crypto.randomUUID is missing on plain http hosts other than localhost.
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, '0')).join('');
}

/** How a waiting message meets a newer one: `latest` is replaced by it, `once` wins over it. */
export function classify(message) {
  if (message.callAgentFunction) {
    const {surfaceId, callFunction} = message.callAgentFunction;
    return {mode: 'latest', key: `fn ${surfaceId} ${callFunction['@call']} ${callFunction.args?.source ?? ''}`};
  }
  if (message.action) {
    const {name, surfaceId, sourceComponentId, context} = message.action;
    const source = `${name} ${surfaceId} ${sourceComponentId}`;
    if (name === 'form.change' || name === 'list.query') return {mode: 'latest', key: source};
    return {mode: 'once', key: `${source} ${JSON.stringify(context)}`};
  }
  return {mode: 'always', key: ''};
}

export class Transport {
  /**
   * @param options.url endpoint
   * @param options.metadata () => request metadata, read when a request leaves
   * @param options.snapshot () => anything; handed back to applyReply
   * @param options.applyReply (messages, snapshot, message) => Promise
   * @param options.onStatus (status) => void, see `status`
   * @param options.onItem (message, 'busy'|'done'|'failed'|'dropped') => void
   */
  constructor(options) {
    Object.assign(this, {fetch: globalThis.fetch?.bind(globalThis), delays: RETRY_DELAYS, timeout: TIMEOUT}, options);
    this.waiting = [];
    this.current = undefined;
    /** undefined, or {kind: 'offline'|'server'|'rejected'|'signedOut', waiting: boolean} */
    this.status = undefined;
  }

  /** `alive` tells later whether the screen that asked still exists. Returns false if the message was not taken. */
  send(message, alive = () => true) {
    const {mode, key} = message ? classify(message) : {mode: 'once', key: 'start'};
    const item = {message, mode, key, alive, rid: newRequestId(), attempt: 0};
    if (mode === 'once') {
      if (this.current?.key === key || this.waiting.some(w => w.key === key)) return false;
      if (this.status?.waiting) return false; // do not pile up decisions behind a broken connection
    }
    if (mode === 'latest') {
      const i = this.waiting.findIndex(w => w.key === key);
      if (i >= 0) this.finish(this.waiting.splice(i, 1)[0], 'dropped');
    }
    this.waiting.push(item);
    this.onItem?.(message, 'busy');
    if (!this.current) void this.drain();
    return true;
  }

  async drain() {
    while (!this.current && this.waiting.length) {
      const item = this.waiting.shift();
      if (!item.alive()) {
        this.finish(item, 'dropped');
        continue;
      }
      this.current = item;
      await this.attempt(item);
    }
  }

  async attempt(item) {
    let outcome;
    const snapshot = this.snapshot?.();
    this.posting = true;
    try {
      outcome = await this.post(item);
    } catch {
      outcome = {failure: 'offline'};
    }
    this.posting = false;
    if (outcome.messages) await this.applyReply(outcome.messages, snapshot, item.message);
    if (outcome.failure === 'offline' || outcome.failure === 'server') return this.hold(item, outcome.failure);
    this.setStatus(outcome.failure ? {kind: outcome.failure, waiting: false} : undefined);
    this.current = undefined;
    this.finish(item, outcome.failure ? 'failed' : 'done');
  }

  async post(item) {
    const body = JSON.stringify({messages: item.message ? [item.message] : [], metadata: {rid: item.rid, ...this.metadata()}});
    const response = await this.fetch(this.url, {
      method: 'POST', headers: {'content-type': 'application/json', 'x-madang': '1'}, body,
      credentials: 'same-origin', signal: AbortSignal.timeout(this.timeout),
    });
    const messages = await response.json().then(b => (Array.isArray(b?.messages) ? b.messages : undefined), () => undefined);
    if (response.ok) return messages ? {messages} : {failure: 'server'};
    if (response.status >= 500) return {failure: 'server'};
    if (messages) return {messages};
    return {failure: response.status === 401 ? 'signedOut' : 'rejected'};
  }

  /** The answer is unknown. A search just fails; anything else waits with its request id so that a retry is safe. */
  hold(item, kind) {
    if (item.message?.callAgentFunction) {
      this.current = undefined;
      this.finish(item, 'failed');
      return;
    }
    const delay = kind === 'offline' ? this.delays[item.attempt] : undefined;
    item.attempt += 1;
    this.setStatus({kind, waiting: true, retrying: delay !== undefined});
    this.failAll(w => w.message?.callAgentFunction);
    if (delay !== undefined) this.timer = setTimeout(() => this.retry(), delay);
  }

  async retry() {
    clearTimeout(this.timer);
    if (!this.status?.waiting || !this.current || this.posting) return;
    this.setStatus({...this.status, retrying: true});
    await this.attempt(this.current);
    if (!this.current) await this.drain();
  }

  /** Gives up on the held request. What the user typed stays on the page. */
  cancel() {
    clearTimeout(this.timer);
    const item = this.current;
    if (!this.status?.waiting || this.posting) return this.setStatus(undefined);
    this.current = undefined;
    this.setStatus(undefined);
    this.finish(item, 'failed');
    this.failAll(() => true);
  }

  failAll(test) {
    const failed = this.waiting.filter(test);
    this.waiting = this.waiting.filter(w => !failed.includes(w));
    for (const item of failed) this.finish(item, 'failed');
  }

  finish(item, state) {
    this.onItem?.(item.message, state);
  }

  setStatus(status) {
    this.status = status;
    this.onStatus?.(status);
  }
}
