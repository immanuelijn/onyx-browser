// Library: history (kept by the browser in the profile), bookmarks (local storage) and this session's downloads.
const $ = (id) => document.getElementById(id);
fillIcons();
// ?panel: shown in the side panel, next to a page. Links then open in a tab, not in the panel.
const PANEL = new URLSearchParams(location.search).has('panel');
document.body.classList.toggle('panel', PANEL);
if (PANEL) {
  document.addEventListener('click', (e) => {
    const a = e.target.closest('a.item');
    if (!a || e.target.closest('button') || !/^https?:/.test(a.href)) return;
    e.preventDefault();
    onyxSend(e.ctrlKey || e.button === 1 ? 'tab' : 'go-url', a.href);
  });
}
let icons = {};
applyWaves($('bg'), 'graphite');
document.documentElement.classList.remove('light');

let view = 'history';
let history = [];
let downloads = [];

const ICON = { remove: onyxIcon('close'), folder: onyxIcon('folder') };

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function letter(name) {
  if (icons[name]) {
    const img = el('img', 'letter');
    img.src = icons[name];
    img.alt = '';
    return img;
  }
  const tile = el('span', 'letter', (name || '?')[0].toUpperCase());
  tile.style.background = letterColor(name);
  return tile;
}

let askedIcons = '';
/** Saved icons for the sites in the list (asked once per set of sites). */
function wantIcons(urls) {
  const sites = [...new Set(urls.map(siteName))].filter((s) => !(s in icons)).slice(0, 200).join(',');
  if (sites && sites !== askedIcons) { askedIcons = sites; onyxSend('data', `icons ${sites}`); }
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
  $('export').hidden = view !== 'bookmarks' || !loadBookmarks().length;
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
    const words = { history: 'Pages you visit show up here.', bookmarks: onyxKeys('Press Ctrl+D or the star in the address bar to bookmark a page.'), downloads: 'Files you download in this session show up here.' };
    card.append(el('div', 'empty', filter ? 'Nothing matches your search.' : words[view]));
  }
}

window.onyxReceive = (kind, data) => {
  if (kind === 'icons') { icons = { ...icons, ...data }; render(); return; }
  if (kind === 'history') { history = data; wantIcons(history.slice(0, 300).map((v) => v.url)); }
  if (kind === 'downloads') downloads = data;
  if (kind === view) render();
};

function show() {
  view = ['history', 'bookmarks', 'downloads'].includes(location.hash.slice(1)) ? location.hash.slice(1) : 'history';
  $('filter').value = '';
  if (view === 'bookmarks') { render(); wantIcons(loadBookmarks().map((b) => b.url)); }
  else onyxSend('data', view);
}
addEventListener('hashchange', show);
addEventListener('storage', (e) => { if (e.key === 'onyx-bookmarks' && view === 'bookmarks') render(); });
$('filter').oninput = render;
// Bookmarks as the HTML file every browser can import: a backup, or the way out of Onyx.
$('export').onclick = () => {
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const rows = loadBookmarks().map((b) => `    <DT><A HREF="${esc(b.url)}">${esc(b.title || b.url)}</A>`).join('\n');
  const html = `<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n${rows}\n</DL><p>\n`;
  const link = Object.assign(document.createElement('a'), { href: URL.createObjectURL(new Blob([html], { type: 'text/html' })), download: 'onyx-bookmarks.html' });
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10000);
};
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
