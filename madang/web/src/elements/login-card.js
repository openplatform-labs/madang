import {html, nothing} from 'lit';
import {MElement} from '../kit/element.js';
import {icon} from '../kit/icons.js';
import {wordmark} from '../kit/wordmark.js';

/** The password stays in the input and in the one action that carries it. It is never written to the data model. */
export class LoginCard extends MElement {
  static tagName = 'm-login-card';
  static properties = {_missing: {state: true}, _capsLock: {state: true}};

  firstUpdated() { this.querySelector('[name="login"]').focus(); }

  answered(state) {
    const password = this.querySelector('[name="password"]');
    if (!password) return;
    password.value = '';
    if (state === 'done') password.focus();
  }

  submit(event) {
    event.preventDefault();
    if (this.busy) return;
    const {login, password} = event.target.elements;
    this._missing = !login.value.trim() ? 'login' : !password.value ? 'password' : undefined;
    if (this._missing) {
      event.target.elements[this._missing].focus();
      return;
    }
    this.fire('onLogin', {login: login.value.trim(), password: password.value});
  }

  render() {
    const {company, error} = this.p;
    const message = this._missing ? (this._missing === 'login' ? '계정을 입력하십시오.' : '비밀번호를 입력하십시오.') : error;
    const invalid = name => (this._missing === name || (error && !this._missing) ? 'true' : nothing);
    return html`<form class="m-login" novalidate @submit=${this.submit}
        @keyup=${e => { this._capsLock = e.getModifierState?.('CapsLock') ?? false; }}>
      <h1>${wordmark}</h1>
      ${company ? html`<p class="m-login-company">${company}</p>` : nothing}
      <label for="m-login">계정</label>
      <input id="m-login" name="login" class="m-input" autocomplete="username" autocapitalize="none" spellcheck="false"
        aria-invalid=${invalid('login')} aria-describedby="m-login-error">
      <label for="m-password">비밀번호</label>
      <input id="m-password" name="password" class="m-input" type="password" autocomplete="current-password"
        aria-invalid=${invalid('password')} aria-describedby="m-login-error">
      <p class="m-error" id="m-login-error" role="alert">${message || (this._capsLock ? 'Caps Lock이 켜져 있습니다.' : nothing)}</p>
      <button type="submit" class="m-button m-button-primary" aria-busy=${this.busy ? 'true' : 'false'}>${icon('right')}<span>${this.busy ? '확인하는 중' : '로그인'}</span></button>
    </form>`;
  }
}
