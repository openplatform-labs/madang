// The two questions the page itself asks: leaving unsaved changes, and `confirm` of an ActionButton.
import {html, render} from 'lit';

let decline = () => {};
/** Takes the open question away as if the user had declined it: the screen it was about is going. */
export const withdraw = () => decline();

/** Resolves to true when the user accepts. `accept` names what will happen. */
export function ask({title, text = '', accept, danger = false, stay = '돌아가기'}) {
  withdraw();
  return new Promise(resolve => {
    const before = document.activeElement;
    const dialog = document.createElement('dialog');
    dialog.className = 'm-dialog m-dialog-small';
    dialog.setAttribute('aria-labelledby', 'm-ask-title');
    const close = answer => {
      decline = () => {};
      dialog.remove();
      if (before?.isConnected) before.focus({preventScroll: true});
      resolve(answer);
    };
    decline = () => close(false);
    dialog.addEventListener('cancel', e => { e.preventDefault(); close(false); });
    render(html`
      <h2 id="m-ask-title">${title}</h2>
      ${text ? html`<p class="m-dialog-note">${text}</p>` : ''}
      <footer>
        <button type="button" class="m-button" data-ask="no" @click=${() => close(false)}>${stay}</button>
        <button type="button" class="m-button ${danger ? 'm-button-danger-solid' : 'm-button-primary'}" data-ask="yes"
          @click=${() => close(true)}>${accept}</button>
      </footer>`, dialog);
    document.body.append(dialog);
    dialog.showModal();
    dialog.querySelector(danger ? '[data-ask="no"]' : '[data-ask="yes"]').focus();
  });
}
