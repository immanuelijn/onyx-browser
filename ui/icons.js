// Onyx's icon set: 16x16 line icons, drawn with the current text color. Used by every Onyx page.
const ONYX_ICONS = {
  plus: '<path d="M8 3.5v9M3.5 8h9"/>',
  mask: '<path fill="currentColor" stroke="none" d="M1 6.5c2-1.5 4.5-1.6 7-.3 2.5-1.3 5-1.2 7 .3-.3 3-2 4.3-4 4.3-1.4 0-2.3-.8-3-1.8-.7 1-1.6 1.8-3 1.8-2 0-3.7-1.3-4-4.3z"/>',
  reopen: '<path d="M3 8a5 5 0 1 0 1.5-3.6M3 2.5v3h3"/><path d="M8 5.5V8l1.8 1.2"/>',
  history: '<circle cx="8" cy="8" r="6"/><path d="M8 4.5V8l2.5 1.5"/>',
  star: '<path d="M8 2.2l1.8 3.7 4 .6-2.9 2.8.7 4L8 11.4l-3.6 1.9.7-4L2.2 6.5l4-.6z"/>',
  download: '<path d="M8 2.5v8M4.5 7L8 10.5 11.5 7M3 13.5h10"/>',
  search: '<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5L14 14"/>',
  zoom: '<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5L14 14M5 7h4M7 5v4"/>',
  print: '<path d="M4.5 6V2.5h7V6M4.5 11.5h-2v-5h11v5h-2"/><rect x="4.5" y="9.5" width="7" height="4"/>',
  source: '<path d="M4.5 2.5h5l3 3v8h-8z"/><path d="M9.5 2.5v3h3M6.5 9.5l-1 1 1 1M9.5 9.5l1 1-1 1"/>',
  code: '<path d="M5.5 4.5L2 8l3.5 3.5M10.5 4.5L14 8l-3.5 3.5"/>',
  sidebar: '<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M6 3v10"/>',
  'bookmarks-bar': '<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 6.5h12M5 9h2M9 9h2"/>',
  settings: '<circle cx="8" cy="8" r="2.2"/><path d="M8 1.5v1.8M8 12.7v1.8M1.5 8h1.8M12.7 8h1.8M3.4 3.4l1.3 1.3M11.3 11.3l1.3 1.3M3.4 12.6l1.3-1.3M11.3 4.7l1.3-1.3"/>',
  reload: '<path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3"/>',
  duplicate: '<rect x="5.5" y="5.5" width="8" height="8" rx="1.5"/><path d="M10.5 3.5v-.5a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h.5"/>',
  pin: '<path d="M6 2.5h4M7 2.5v4L4.5 9h7L9 6.5v-4M8 9v4.5"/>',
  sound: '<path d="M2.5 6v4h2.5L8.5 13V3L5 6z"/><path d="M11 5.5a3.5 3.5 0 0 1 0 5M12.8 3.8a6 6 0 0 1 0 8.4"/>',
  muted: '<path d="M2.5 6v4h2.5L8.5 13V3L5 6z"/><path d="M11 6l3 3M14 6l-3 3"/>',
  close: '<path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/>',
  'close-others': '<rect x="2.5" y="3.5" width="11" height="9" rx="1.5"/><path d="M6.5 6.5l3 3M9.5 6.5l-3 3"/>',
  'close-right': '<path d="M2.5 8h7M7 5l3 3-3 3M13 3.5v9"/>',
  shield: '<path d="M8 1.8l5 2v4c0 3.2-2.2 5.3-5 6.4-2.8-1.1-5-3.2-5-6.4v-4z"/><path d="M5.8 8l1.6 1.6L10.4 6.6"/>',
  blocked: '<circle cx="8" cy="8" r="5.5"/><path d="M4.2 11.8l7.6-7.6"/>',
  open: '<path d="M9 2.5h4.5V7M13.5 2.5L7.5 8.5M11.5 9.5v3a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1h3"/>',
  trash: '<path d="M2.5 4.5h11M6 4.5V3a.5.5 0 0 1 .5-.5h3a.5.5 0 0 1 .5.5v1.5M4 4.5l.7 8.2a1 1 0 0 0 1 .8h4.6a1 1 0 0 0 1-.8l.7-8.2"/>',
  panel: '<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M10 3v10"/>',
  back: '<path d="M10 3L5 8l5 5"/>',
  forward: '<path d="M6 3l5 5-5 5"/>',
  undo: '<path d="M5.5 3.5L2.5 6.5l3 3"/><path d="M2.5 6.5h7a4 4 0 0 1 0 8H7"/>',
  redo: '<path d="M10.5 3.5l3 3-3 3"/><path d="M13.5 6.5h-7a4 4 0 0 0 0 8H9"/>',
  cut: '<circle cx="4.5" cy="11.5" r="2"/><circle cx="11.5" cy="11.5" r="2"/><path d="M6 10L12 2.5M10 10L4 2.5"/>',
  copy: '<rect x="5.5" y="5.5" width="8" height="8" rx="1.5"/><path d="M10.5 5.5V3.5a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2"/>',
  paste: '<path d="M10.5 3h1.5a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h1.5"/><rect x="5.5" y="1.8" width="5" height="2.5" rx=".8"/>',
  'select-all': '<path d="M2.5 5V3.5a1 1 0 0 1 1-1H5M11 2.5h1.5a1 1 0 0 1 1 1V5M13.5 11v1.5a1 1 0 0 1-1 1H11M5 13.5H3.5a1 1 0 0 1-1-1V11M7.5 2.5h1M7.5 13.5h1M2.5 7.5v1M13.5 7.5v1"/><rect x="5.5" y="5.5" width="5" height="5" rx=".8"/>',
  book: '<path d="M3 2.5h8a1.5 1.5 0 0 1 1.5 1.5v9.5H4.5A1.5 1.5 0 0 1 3 12z"/><path d="M3 12a1.5 1.5 0 0 1 1.5-1.5h8"/>',
  image: '<rect x="2" y="3" width="12" height="10" rx="2"/><circle cx="6" cy="6.5" r="1.2"/><path d="M2.5 12l3.5-3.5 2.5 2.5 2-2 3 3"/>',
  link: '<path d="M7 9a3 3 0 0 0 4.2.2l2-2a3 3 0 0 0-4.2-4.2l-1 1"/><path d="M9 7a3 3 0 0 0-4.2-.2l-2 2a3 3 0 0 0 4.2 4.2l1-1"/>',
  home: '<path d="M2.5 7.5L8 3l5.5 4.5M4 6.5v6.5a.5.5 0 0 0 .5.5h2.5v-4h2v4h2.5a.5.5 0 0 0 .5-.5V6.5"/>',
  folder: '<path d="M2 4.5a1 1 0 0 1 1-1h3.2l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/>',
  check: '<path d="M3.5 8.5l3 3 6-7"/>',
  minus: '<path d="M3.5 8h9"/>',
  fullscreen: '<path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10"/>',
  palette: '<path d="M8 2a6 6 0 1 0 0 12c.9 0 1.4-.6 1.4-1.3 0-.8-.6-1.2-.6-1.9 0-.7.6-1.2 1.3-1.2H12a2 2 0 0 0 2-2C14 4.4 11.3 2 8 2z"/><circle cx="5" cy="7.5" r=".7"/><circle cx="7.5" cy="5" r=".7"/><circle cx="10.5" cy="5.5" r=".7"/>',
  globe: '<circle cx="8" cy="8" r="6"/><path d="M2 8h12M8 2c1.7 1.8 2.5 3.8 2.5 6S9.7 12.2 8 14C6.3 12.2 5.5 10.2 5.5 8S6.3 3.8 8 2z"/>',
  lock: '<rect x="3.5" y="7" width="9" height="6.5" rx="1.6"/><path d="M5.5 7V5.2a2.5 2.5 0 0 1 5 0V7"/>',
  info: '<circle cx="8" cy="8" r="6"/><path d="M8 7.5v3.5M8 5h.01"/>',
  keyboard: '<rect x="1.5" y="4" width="13" height="8" rx="1.5"/><path d="M4 6.5h.01M6.5 6.5h.01M9 6.5h.01M11.5 6.5h.01M5 9.5h6"/>',
  rocket: '<path d="M9.5 2.5c2.5 0 4 1.5 4 4L9 11 5 7z"/><path d="M5 7L3 7.5 2 9.5l3 .5M9 11l-.5 2-2 1-.5-3M10.5 5.5h.01"/>',
  sliders: '<path d="M2.5 4.5h7M12.5 4.5h1M2.5 11.5h1M6.5 11.5h7"/><circle cx="11" cy="4.5" r="1.6"/><circle cx="5" cy="11.5" r="1.6"/>',
  layout: '<rect x="2" y="2.5" width="12" height="11" rx="2"/><path d="M2 6h12M6 6v7.5"/>',
  apps: '<rect x="2.5" y="2.5" width="4" height="4" rx="1"/><rect x="9.5" y="2.5" width="4" height="4" rx="1"/><rect x="2.5" y="9.5" width="4" height="4" rx="1"/><rect x="9.5" y="9.5" width="4" height="4" rx="1"/>',
  chevron: '<path d="M6 4l4 4-4 4"/>',
  pulse: '<path d="M1.5 8.5h3l2-5 3 9 2-4h3"/>',
  fingerprint: '<path d="M4.2 3.6A5.5 5.5 0 0 1 13.4 7.5"/><path d="M2.6 6.4a5.6 5.6 0 0 0-.1 3.1"/><path d="M5 13.2A6.3 6.3 0 0 1 5.4 8a2.6 2.6 0 0 1 5.2.2c0 1.9-.4 3.6-1.2 5"/><path d="M8 8.2c0 2-.5 3.9-1.5 5.5"/><path d="M13.4 10c-.2 1.3-.6 2.5-1.2 3.6"/>',
};

/** An icon as SVG markup. Unknown names give an empty icon, so layouts stay aligned. */
function onyxIcon(name, size = 16) {
  return `<svg class="ico" viewBox="0 0 16 16" width="${size}" height="${size}" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${ONYX_ICONS[name] || ''}</svg>`;
}

/** On a Mac, Onyx uses Cmd where Windows uses Ctrl; <html class="mac"> lets pages style for it. */
const ONYX_MAC = /Mac/.test(navigator.platform);
if (ONYX_MAC) document.documentElement.classList.add('mac');

// Mac spellings of Onyx's shortcuts (see shortcut() in client.rs); the ones that don't exist on a Mac go away.
const MAC_KEYS = [
  [/Alt\+←/g, '⌘['], [/Alt\+→/g, '⌘]'], [/Ctrl\+H\b/g, '⌘Y'],
  [/Ctrl\+(Shift\+)?Tab/g, (_, s) => `⌃${s ? '⇧' : ''}Tab`],
  [/ ?\(?\b(Ctrl\+M|Alt\+D|Alt\+Home)\b\)?/g, ''],
  [/Ctrl\+/g, '⌘'], [/Shift\+/g, '⇧'], [/Alt\+/g, '⌥'],
];

/** Shortcut text as this computer's keyboard spells it ("Ctrl+T" → "⌘T" on a Mac). */
function onyxKeys(text) {
  if (!ONYX_MAC || !text) return text;
  for (const [re, to] of MAC_KEYS) text = text.replace(re, to);
  return text;
}
console.assert(!ONYX_MAC || (onyxKeys('New tab (Ctrl+T)') === 'New tab (⌘T)' && onyxKeys('Back (Alt+←)') === 'Back (⌘[)' && onyxKeys('Mute (Ctrl+M)') === 'Mute'), 'onyxKeys');

/** Replaces every <i data-icon="name"> in the page with its icon. */
function fillIcons(root = document) {
  for (const el of root.querySelectorAll('i[data-icon]')) {
    el.outerHTML = onyxIcon(el.dataset.icon, Number(el.dataset.size) || 16);
  }
  if (ONYX_MAC) for (const el of root.querySelectorAll('[title]')) el.title = onyxKeys(el.title);
}
