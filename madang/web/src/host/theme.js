// Light, dark or whatever the system uses. The choice belongs to this browser, not to the server.
const KEY = 'madang.theme';
const THEMES = ['system', 'light', 'dark'];

function read() {
  try {
    const saved = localStorage.getItem(KEY);
    return THEMES.includes(saved) ? saved : 'system';
  } catch {
    return 'system'; // storage can be blocked
  }
}

export const currentTheme = () => document.documentElement.dataset.theme ?? 'system';

export function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  try {
    localStorage.setItem(KEY, theme);
  } catch { /* the choice lasts for this page only */ }
}

export const loadTheme = () => { document.documentElement.dataset.theme = read(); };
