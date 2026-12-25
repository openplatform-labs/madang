// Base class of all our elements: rendering in the light DOM, user edits, actions, waiting state.
import {A2uiLitElement} from '@a2ui/lit';
import {isBusy, subscribe} from '../host/pending.js';

const setter = name => `set${name[0].toUpperCase()}${name.slice(1)}`;

export class MElement extends A2uiLitElement {
  /** Resolved properties of the component. */
  get p() { return this.controller?.props ?? {}; }
  get componentId() { return this.context.componentModel.id; }
  get surface() { return this.context.dataContext.surface; }
  /** True while an action of this component waits for its answer. */
  get busy() { return isBusy(this.surface.id, this.componentId); }

  connectedCallback() {
    super.connectedCallback();
    if (this.context) this.watchPending();
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.stopWatching?.();
    this.stopWatching = undefined;
  }

  willUpdate(changed) {
    super.willUpdate(changed);
    if (!this.stopWatching && this.isConnected) this.watchPending();
  }

  updated(changed) {
    super.updated(changed);
    this.toggleAttribute('data-wide', this.p.wide === true);
  }

  watchPending() {
    this.stopWatching ??= subscribe(this.surface.id, this.componentId, (state, action) => {
      if (state === 'busy') this.waiting?.(action);
      else this.answered?.(state, action);
      this.requestUpdate();
    });
  }

  /** Writes a two-way property. Use `edit` when the user changed the document, `write` for view state. */
  write(name, value) { this.p[setter(name)]?.(value); }

  edit(name, value) {
    this.write(name, value);
    this.dispatchEvent(new CustomEvent('m-edit', {bubbles: true}));
  }

  /** Runs the Action property `name`, adding the one-time values the catalog documents to its context. */
  fire(name, adds = {}) {
    const action = this.context.componentModel.properties[name];
    if (!action) return;
    if (!action.event) {
      void this.p[name]?.();
      return;
    }
    const resolved = this.context.dataContext.resolveAction(action, {userActivation: true});
    const send = r => r && this.context.dispatchAction({event: {...r.event, context: {...r.event.context, ...adds}}});
    if (typeof resolved?.then === 'function') void resolved.then(send);
    else void send(resolved);
  }

  has(name) { return this.context.componentModel.properties[name] !== undefined; }

  /** Asks the server through a catalog function. An aborted or failed call rejects. */
  async ask(name, args, signal) {
    const answer = await this.surface.callAgentFunction(
      {'@call': name, catalogId: this.surface.defaultCatalog.id, args}, {abortSignal: signal, bypassCache: true});
    if (signal?.aborted) throw new DOMException('aborted', 'AbortError');
    return Array.isArray(answer) ? answer : [];
  }
}

export const define = classes => {
  for (const c of classes) if (!customElements.get(c.tagName)) customElements.define(c.tagName, c);
};
