// Small templates that several elements share.
import {html, nothing} from 'lit';
import {toHash} from '../host/history.js';
import {josa} from './josa.js';

const TONES = new Set(['neutral', 'info', 'good', 'warn', 'bad']);
export const toneOf = tone => (TONES.has(tone) ? tone : 'neutral');

export const badge = value => (value?.text
  ? html`<span class="m-badge" data-tone=${toneOf(value.tone)}>${value.text}</span>` : nothing);

/** A real link when there is somewhere to go, plain content otherwise. The page turns the click into nav.open. */
export const link = (location, content, className = 'm-link') => (location
  ? html`<a class=${className} href=${toHash(location)}>${content}</a>` : content);

export const requiredMark = required => (required
  ? html`<span class="m-required" aria-hidden="true">*</span>` : nothing);

export const errorText = (id, text) => (text ? html`<p class="m-error" id=${id}>${josa(text)}</p>` : nothing);

/** What stands below an input: what is wrong with it, and its help. */
export const notes = (id, problem, help) => (problem || help ? html`<div class="m-notes">
  ${errorText(`${id}-error`, problem)}${help ? html`<p class="m-help" id="${id}-help">${help}</p>` : nothing}</div>` : nothing);
