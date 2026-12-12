// Library: history (kept by the browser in the profile), bookmarks (local storage) and this session's downloads.
const $ = (id) => document.getElementById(id);
applyWaves($('bg'), 'graphite');
document.documentElement.classList.remove('light');

let view = 'history';
let history = [];
let downloads = [];

const ICON = {
  remove: '<svg viewBox="0 0 16 16"><path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/></svg>',
  folder: '<svg viewBox="0 0 16 16"><path d="M2 4.5a1 1 0 0 1 1-1h3.2l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/></svg>',
};

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function letter(name) {
  const tile = el('span', 'letter', (name || '?')[0].toUpperCase());
  tile.style.background = letterColor(name);
  return tile;
}

/** One row: a link to the page with a letter tile, title and address, plus optional extras. */
function pageRow(url, title, extras = []) {
  const row = el('a', 'item');
  row.href = /^https?:/.test(url) ? url : '#';
  const text = el('span', 'text');
  text.append(el('div', 'title', title || siteName(url)), el('div', 'sub', url));
  row.append(letter(siteName(url)), text, ...extras);
  return row;
}

function button(html, label, onClick) {
  const b = el('button', 'icon-btn');
  b.innerHTML = html;
  b.title = b.ariaLabel = label;
  b.onclick = (e) => { e.preventDefault(); e.stopPropagation(); onClick(); };
  return b;
}

const matches = (filter, ...fields) => !filter || fields.some((f) => (f || '').toLowerCase().includes(filter));

function dayLabel(time) {
  const day = new Date(time).toDateString();
  const today = new Date();
  if (day === today.toDateString()) return 'Today';
  if (day === new Date(today - 864e5).toDateString()) return 'Yesterday';
  return new Date(time).toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' });
}

function render() {
  const filter = $('filter').value.trim().toLowerCase();
  const list = $('list');
  list.replaceChildren();
  $('heading').textContent = { history: 'History', bookmarks: 'Bookmarks', downloads: 'Downloads' }[view];
  $('clear').hidden = view !== 'history';
  for (const a of document.querySelectorAll('nav a[data-view]')) a.classList.toggle('on', a.dataset.view === view);
  let card = null;
  let shown = 0;
  const newCard = (heading) => {
    if (heading) list.append(el('h2', '', heading));
    card = el('div', 'card glass');
    list.append(card);
  };

  if (view === 'history') {
    let lastDay = null;
    for (const v of history) {
      if (!matches(filter, v.title, v.url)) continue;
      if (shown++ >= 500) break; // long histories: search to find older pages
      const day = dayLabel(v.time);
      if (day !== lastDay) { newCard(day); lastDay = day; }
      const time = el('span', 'time', new Date(v.time).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }));
      card.append(pageRow(v.url, v.title, [time, button(ICON.remove, 'Remove from history', () => {
        onyxSend('history-delete', v.url);
        history = history.filter((h) => h.url !== v.url);
        render();
      })]));
    }
  } else if (view === 'bookmarks') {
    newCard();
    for (const b of [...loadBookmarks()].reverse()) {
      if (!matches(filter, b.title, b.url)) continue;
      shown++;
      card.append(pageRow(b.url, b.title, [button(ICON.remove, 'Remove bookmark', () => {
        saveBookmarks(loadBookmarks().filter((x) => x.url !== b.url));
        render();
      })]));
    }
  } else {
    newCard();
    for (const d of downloads) {
      if (!matches(filter, d.name, d.url)) continue;
      shown++;
      const row = el('div', 'item');
      const text = el('span', 'text');
      const status = d.canceled ? 'Canceled' : d.done ? formatBytes(d.total || d.received)
        : `${formatBytes(d.received)} of ${d.total > 0 ? formatBytes(d.total) : '?'}`;
      text.append(el('div', 'title', d.name), el('div', 'sub', `${status} · ${siteName(d.url)}`));
      if (!d.done && !d.canceled) {
        const bar = el('div', 'bar');
        const fill = el('i');
        fill.style.width = d.total > 0 ? `${Math.round((100 * d.received) / d.total)}%` : '30%';
        bar.append(fill);
        text.append(bar);
      }
      row.append(letter(d.name), text);
      if (d.done) row.append(button(ICON.folder, 'Show in folder', () => onyxSend('show-download', d.id)));
      card.append(row);
    }
  }
  if (!shown) {
    if (!card) newCard();
    const words = { history: 'Pages you visit show up here.', bookmarks: 'Press Ctrl+D or the star in the address bar to bookmark a page.', downloads: 'Files you download in this session show up here.' };
    card.append(el('div', 'empty', filter ? 'Nothing matches your search.' : words[view]));
  }
}

window.onyxReceive = (kind, data) => {
  if (kind === 'history') history = data;
  if (kind === 'downloads') downloads = data;
  if (kind === view) render();
};

function show() {
  view = ['history', 'bookmarks', 'downloads'].includes(location.hash.slice(1)) ? location.hash.slice(1) : 'history';
  $('filter').value = '';
  if (view === 'bookmarks') render();
  else onyxSend('data', view);
}
addEventListener('hashchange', show);
addEventListener('storage', (e) => { if (e.key === 'onyx-bookmarks' && view === 'bookmarks') render(); });
$('filter').oninput = render;
$('clear').onclick = () => {
  if (!confirm('Clear all browsing history? This can\'t be undone.')) return;
  onyxSend('history-clear');
  history = [];
  render();
};
// Downloads move while you watch.
setInterval(() => { if (view === 'downloads' && !document.hidden) onyxSend('data', 'downloads'); }, 1000);
show();

console.assert(matches('', 'a') && matches('ex', 'Example') && !matches('zz', 'Example', ''));
