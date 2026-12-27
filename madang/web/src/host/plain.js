// The text component of the basic catalog asks for a renderer of Markdown. Text is only text here: what somebody else has
// written must not become a link or a picture.
import {Context} from '@a2ui/lit';

const LETTERS = {'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'};
const plain = async text => text.replace(/[&<>"']/g, letter => LETTERS[letter]);

/** Answers every component below `root` that asks. */
export function showTextAsItIs(root) {
  root.addEventListener('context-request', event => {
    if (event.context !== Context.markdown) return;
    event.stopPropagation();
    event.callback(plain);
  });
}
