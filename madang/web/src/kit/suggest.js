// State of a search box with suggestions: delay, cancellation, highlighted item. Drawing is left to the owner.
const DELAY = 180;

export class Suggest {
  /** `search(query, signal)` returns hits, `changed()` asks the owner to redraw. */
  constructor({search, changed}) {
    this.search = search;
    this.changed = changed;
    this.open = false;
    this.hits = [];
    this.index = -1;
    this.state = 'idle'; // idle, loading, ready, failed
  }

  ask(query, delay = DELAY) {
    this.wish = undefined;
    this.abort?.abort();
    const abort = (this.abort = new AbortController());
    Object.assign(this, {open: true, query, state: 'loading'});
    this.changed();
    clearTimeout(this.timer);
    this.timer = setTimeout(async () => {
      try {
        const hits = await this.search(query, abort.signal);
        if (abort.signal.aborted) return;
        Object.assign(this, {hits, state: 'ready', index: hits.length ? 0 : -1});
      } catch {
        if (abort.signal.aborted) return;
        Object.assign(this, {hits: [], state: 'failed', index: -1});
      }
      const {wish} = this;
      this.wish = undefined;
      if (wish && this.active) wish(this.hits);
      else this.changed();
    }, delay);
  }

  /** Enter, which a scanner sends long before there are hits: `use(hits)` runs as soon as they are there. */
  whenReady(use) {
    if (this.state === 'ready') {
      if (this.active) use(this.hits);
      return;
    }
    if (this.state === 'loading') this.ask(this.query, 0);
    this.wish = use;
  }

  close() {
    this.abort?.abort();
    clearTimeout(this.timer);
    this.wish = undefined;
    if (!this.open) return;
    Object.assign(this, {open: false, hits: [], index: -1, state: 'idle'});
    this.changed();
  }

  get active() { return this.hits[this.index]; }

  /** Handles list keys. Returns true if the key was used. */
  key(event) {
    if (!this.open || event.isComposing) return false;
    const step = {ArrowDown: 1, ArrowUp: -1}[event.key];
    if (!step || !this.hits.length) return false;
    this.index = (this.index + step + this.hits.length) % this.hits.length;
    this.changed();
    return true;
  }
}
