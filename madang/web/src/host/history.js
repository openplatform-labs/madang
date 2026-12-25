// Keeps the address bar and the browser history in step with the location the shell reports.
import {remember} from './focus.js';

const PREFIX = '#/';
const page = location => location.split('?')[0];

export const toHash = location => `${PREFIX}${encodeURI(location)}`;

export function fromHash(hash) {
  if (!hash.startsWith(PREFIX)) return '';
  try {
    return decodeURI(hash.slice(PREFIX.length));
  } catch {
    return hash.slice(PREFIX.length);
  }
}

export class LocationBar {
  /** `onVisit(location)` runs when the user goes back, forward or edits the address. It resolves to false to stay. */
  constructor(root, onVisit) {
    this.root = root;
    this.onVisit = onVisit;
    this.index = history.state?.index ?? 0;
    this.shown = undefined;
    /** The screens of this visit by their index: the location, and where the user was on it. */
    this.trail = [];
    history.scrollRestoration = 'manual'; // the screen to scroll arrives long after the browser would do it
    addEventListener('popstate', () => void this.visit());
  }

  /** The location in the address when the page was opened. */
  static requested() {
    return fromHash(window.location.hash);
  }

  /** To be called while the screen still stands, before the next one replaces it. */
  keep() {
    if (!this.visiting && this.shown !== undefined) this.trail[this.index] = {location: this.shown, place: remember(this.root)};
  }

  /** Where the user was on the screen that a step back or forward leads to. */
  get place() { return this.visiting ? this.trail[this.index]?.place : undefined; }

  /** A link to the screen that one has just come from is a step back, and finds the place and the filter there again. */
  stepBack(location) {
    const before = this.trail[this.index - 1]?.location;
    if (this.visiting || !before || (before !== location && page(before) !== location)) return false;
    history.back();
    return true;
  }

  /** Called with the location of the screen that is now shown. `isStep`: a link or a row led to it, not a filter. */
  show(location, isStep = false) {
    if (location === undefined) return;
    const isOther = isStep ? location !== this.shown : page(location) !== page(this.shown ?? location);
    const isNew = this.shown !== undefined && isOther && !this.visiting;
    const unchanged = location === this.shown && fromHash(window.location.hash) === location;
    this.visiting = false;
    this.shown = location;
    if (unchanged) return;
    if (isNew) {
      this.index += 1;
      this.trail.length = this.index;
      history.pushState({index: this.index}, '', toHash(location));
    } else {
      history.replaceState({index: this.index}, '', toHash(location));
    }
  }

  async visit() {
    if (this.returning) {
      this.returning = false;
      return;
    }
    const wanted = fromHash(window.location.hash);
    if (this.shown === undefined || !wanted || wanted === this.shown) return;
    this.keep();
    const index = history.state?.index;
    const visit = this.latest = {};
    const goes = await this.onVisit(wanted);
    if (visit !== this.latest) return; // the user has pressed on in the meantime
    if (goes) {
      this.visiting = true;
      this.index = index ?? this.index + 1;
      return;
    }
    if (index === undefined) {
      history.replaceState({index: this.index}, '', toHash(this.shown)); // an address typed by hand
    } else {
      this.returning = true;
      history.go(this.index - index);
    }
  }
}
