// The second press of a double click must not decide anything, even when the first one already replaced the screen
// and another button now sits under the pointer. Held-down Enter counts as the same press.
const DECISIONS = new Set([
  'form.save', 'form.new', 'form.discard', 'form.edit', 'record.action', 'dialog.submit', 'log.post', 'message.settle', 'todo.new', 'todo.close', 'follow.set', 'news.seen', 'draft.ask', 'draft.drop', 'auth.login', 'auth.logout',
]);
let last = {repeat: false, at: 0};

export function watchClicks() {
  addEventListener('click', e => { last = {repeat: e.detail > 1, at: performance.now()}; }, true);
  addEventListener('keydown', e => {
    if (e.repeat && (e.key === 'Enter' || e.key === ' ') && e.target.closest?.('button, a')) e.preventDefault();
    last = {repeat: e.repeat, at: performance.now()};
  }, true);
}

export const isRepeatPress = name => DECISIONS.has(name) && last.repeat && performance.now() - last.at < 200;
