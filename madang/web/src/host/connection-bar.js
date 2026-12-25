// The bar that explains a failed request. It never covers or clears what the user typed.
import {LitElement, html, nothing} from 'lit';
import {icon} from '../kit/icons.js';

const TEXT = {
  offline: ['서버에 연결할 수 없습니다.', '입력한 내용은 화면에 그대로 있습니다.'],
  server: ['서버가 요청을 처리하지 못했습니다.', '입력한 내용은 화면에 그대로 있습니다.'],
  rejected: ['요청이 받아들여지지 않았습니다.', '화면을 새로 고친 뒤 다시 해 보십시오.'],
  signedOut: ['로그인이 끝났습니다.', '새 탭에서 로그인한 뒤 돌아와 다시 하십시오. 입력한 내용은 남아 있습니다.'],
};

class ConnectionBar extends LitElement {
  static properties = {status: {attribute: false}};
  createRenderRoot() { return this; }
  emit(name) { this.dispatchEvent(new CustomEvent(name)); }

  render() {
    const {kind, waiting, retrying} = this.status ?? {};
    if (!kind) return nothing;
    const [title, text] = TEXT[kind];
    return html`<div class="m-connection" role="alert">
      ${icon('warn')}
      <p><strong>${title}</strong> ${text}</p>
      ${kind === 'signedOut' ? html`<a class="m-button" href=${window.location.pathname} target="_blank" rel="noopener">로그인 열기</a>` : nothing}
      ${waiting ? html`<button type="button" class="m-button" data-retry aria-busy=${retrying ? 'true' : 'false'}
        @click=${() => this.emit('retry')}>${retrying ? '다시 연결 중' : '다시 시도'}</button>` : nothing}
      <button type="button" class="m-button m-button-quiet" data-cancel @click=${() => this.emit('cancel')}>${waiting ? '보내지 않기' : '닫기'}</button>
    </div>`;
  }
}
customElements.define('m-connection-bar', ConnectionBar);
