// The word mark 마당, drawn as strokes. ㅁ is the courtyard: the one solid shape, everything else gathers around it.
import {html, nothing} from 'lit';

// The server gives the administration a page of its own, `admin.html`, which says so.
export const isAdmin = globalThis.document?.documentElement.dataset.channel === 'admin';
export const programName = isAdmin ? '마당 관리' : '마당';


export const wordmark = html`<svg class="m-wordmark" viewBox="0 0 74 34" role="img" aria-label="마당">
  <path class="m-yard" d="M3 7h17v17H3z"/>
  <path d="M27 2.5v29M27 15h6M56 5.5H41V17h15.5M63 2.5v17M63 10.5h6"/>
  <circle cx="55" cy="26" r="5.5"/>
</svg>${isAdmin ? html`<span class="m-channel">관리</span>` : nothing}`;
