// Onyx toolbar. Talks to the browser with onyxSend (window.onyxNative("<command> <arg>"));
// the browser calls onyx.render(state), onyx.toast(text), onyx.focusAddress() and friends.
const send = onyxSend;
const $ = (id) => document.getElementById(id);
const address = $('address');
const tabsBox = $('tabs');
const tabEls = new Map(); // tab id -> element, reused across renders so clicks and animations survive
let state = { tabs: [], active: 0 };
let editing = false;
let shownTab = null; // tab whose URL the address bar shows
let hosts = []; // sites for address-bar completion, most visited first

const icon = (path, size = 16) => `<svg viewBox="0 0 16 16" style="width:${size}px;height:${size}px">${path}</svg>`;
const ICONS = {
  restore: icon('<rect x="3.5" y="5.5" width="7" height="7" rx="1.2"/><path d="M6 5.5V4.5a1 1 0 0 1 1-1h4.5a1 1 0 0 1 1 1V9a1 1 0 0 1-1 1h-1"/>'),
  reload: icon('<path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3"/>'),
  stop: icon('<path d="M4 4l8 8M12 4l-8 8"/>'),
  muted: onyxIcon('muted', 13),
  sound: onyxIcon('sound', 13),
  mask: '<svg viewBox="0 0 16 16" style="fill:currentColor;stroke:none"><path d="M1 6.5c2-1.5 4.5-1.6 7-.3 2.5-1.3 5-1.2 7 .3-.3 3-2 4.3-4 4.3-1.4 0-2.3-.8-3-1.8-.7 1-1.6 1.8-3 1.8-2 0-3.7-1.3-4-4.3z"/></svg>',
};
const maxIcon = $('max').innerHTML;

window.onyx = {
  render(next) {
    state = next;
    const ids = new Set(state.tabs.map((t) => t.id));
    for (const [id, el] of tabEls) {
      if (!ids.has(id)) { tabEls.delete(id); closeAnimation(el); }
    }
    state.tabs.forEach((tab, i) => {
      let el = tabEls.get(tab.id);
      if (!el) { el = createTab(tab.id); tabEls.set(tab.id, el); }
      updateTab(el, tab);
      const slot = tabsBox.querySelectorAll('.tab:not(.closing)')[i];
      if (slot !== el && !el.classList.contains('dragging')) tabsBox.insertBefore(el, slot || null);
    });

    const active = activeTab();
    // Keep what the user is typing, unless they switched to another tab.
    if (active && (!editing || active.id !== shownTab)) {
      address.value = active.url;
      shownTab = active.id;
    }
    const url = active ? active.url : '';
    $('secure').classList.toggle('on', url.startsWith('https://'));
    $('secure').classList.toggle('insecure', url.startsWith('http://'));
    $('secure').title = url.startsWith('https://') ? 'Secure connection' : url.startsWith('http://') ? 'Not secure: this site doesn\'t use HTTPS' : '';
    address.placeholder = `Search ${state.search || 'DuckDuckGo'} or type a web address`;
    $('back').disabled = !state.canBack;
    $('forward').disabled = !state.canForward;
    const loading = Boolean(active && active.loading);
    $('reload').innerHTML = loading ? ICONS.stop : ICONS.reload;
    $('reload').title = loading ? 'Stop (Esc)' : 'Reload (F5)';
    $('max').innerHTML = state.maximized ? ICONS.restore : maxIcon;
    $('max').title = state.maximized ? 'Restore' : 'Maximize';
    if (state.version) checkForUpdate(state.version);

    $('instance').hidden = !state.instance;
    if (state.instance) {
      $('instance').textContent = state.instance.name || `Instance ${state.instance.n}`;
      // Each instance its own colour, so two windows are easy to tell apart.
      $('instance').style.background = `hsl(${(state.instance.n * 67) % 360} 55% 32%)`;
      $('instance').style.color = '#fff';
      $('instance').title = state.instance.proxied ? 'A separate Onyx, browsing through its own proxy' : 'A separate Onyx with its own logins. No proxy: same IP address as your main window';
    }
    $('zoom').hidden = !state.zoom || state.zoom === 100;
    $('zoom').textContent = `${state.zoom}%`;
    $('shield').hidden = !state.site; // web pages only
    $('shield').classList.toggle('off', !state.shields);
    $('count').textContent = state.shields && state.blocked ? (state.blocked > 99 ? '99+' : state.blocked) : '';
    $('shield').title = !state.site ? 'Onyx Shields'
      : state.shields ? `Onyx Shields: ${state.blocked} blocked on ${state.site}` : `Onyx Shields are off for ${state.site}`;
    updateStar();
  },
  toast(text) {
    const toast = $('toast');
    toast.textContent = text;
    toast.classList.add('show');
    clearTimeout(toast.timer);
    toast.timer = setTimeout(() => toast.classList.remove('show'), 2600);
  },
  focusAddress() {
    address.focus();
    address.select();
  },
  hosts(list) {
    const bookmarked = loadBookmarks().map((b) => siteName(b.url));
    hosts = [...new Set([...list, ...bookmarked])];
  },
  /** Ctrl+D: bookmark the page, or remove the bookmark. */
  toggleBookmark() {
    const tab = activeTab();
    if (!tab || !/^https?:/.test(tab.url)) return;
    const list = loadBookmarks();
    const at = list.findIndex((b) => b.url === tab.url);
    if (at >= 0) {
      list.splice(at, 1);
      onyx.toast('Bookmark removed');
    } else {
      list.push({ url: tab.url, title: tab.title || siteName(tab.url), time: Date.now() });
      onyx.toast('Bookmarked');
    }
    saveBookmarks(list);
    updateStar();
    renderBookmarks();
  },
  /** Shields on/off for a site: saved with the preferences, then the page reloads with the change. */
  toggleSite(site) {
    const off = loadPrefs().off.filter((s) => s !== site);
    if (off.length === loadPrefs().off.length) off.push(site);
    setPref('off', off);
    send('prefs', JSON.stringify(loadPrefs()));
    send('reload');
    onyx.toast(off.includes(site) ? `Shields off for ${site}` : `Shields on for ${site}`);
  },
  /** "Add selection to notes" from a page's right-click menu. */
  addNote({ text, url }) {
    const old = localStorage.getItem('onyx-notes') || '';
    localStorage.setItem('onyx-notes', `${old}${old && !old.endsWith('\n') ? '\n' : ''}${old ? '\n' : ''}${text}\n— ${url}\n`);
  },
  /** Hidden field for copying text (the browser then copies the toolbar's selection). */
  selectForCopy(text) {
    const field = $('copy');
    field.value = text;
    field.focus();
    field.select();
  },
  endCopy() { $('copy').blur(); },
  togglePref(key) {
    if (typeof PREF_DEFAULTS[key] !== 'boolean') return;
    setPref(key, !loadPrefs()[key]);
    applyPrefs();
  },
  removeBookmark(url) {
    saveBookmarks(loadBookmarks().filter((b) => b.url !== url));
    renderBookmarks();
    updateStar();
    onyx.toast('Bookmark removed');
  },
  openFind() {
    $('find').hidden = false;
    $('findText').focus();
    $('findText').select();
    if ($('findText').value) send('find', $('findText').value);
  },
  findResult(ordinal, count) {
    const text = $('findText').value;
    if (ordinal > 0) findOrdinal = ordinal; // early updates report 0 before a match is selected
    $('findResult').textContent = text ? `${count ? findOrdinal || 1 : 0} of ${count}` : '';
    $('find').classList.toggle('none', Boolean(text) && !count);
  },
};

const activeTab = () => state.tabs.find((t) => t.id === state.active);

function updateStar() {
  const tab = activeTab();
  const url = tab ? tab.url : '';
  const web = /^https?:/.test(url);
  const on = web && loadBookmarks().some((b) => b.url === url);
  $('star').hidden = !web;
  $('star').classList.toggle('on', on);
  $('star').title = onyxKeys(on ? 'Remove bookmark (Ctrl+D)' : 'Bookmark this page (Ctrl+D)');
}

function createTab(id) {
  const el = document.createElement('div');
  el.className = 'tab';
  el.setAttribute('role', 'tab');
  el.innerHTML = `<span class="lead"><img class="icon" alt=""><span class="spinner"></span><span class="mask">${ICONS.mask}</span></span>
    <span class="title"></span>
    <button class="audio"></button>
    <button class="x" aria-label="Close tab">${icon('<path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/>', 12)}</button>`;
  const img = el.querySelector('img');
  img.onerror = () => { const fallback = fallbackIcon(el.dataset.url); if (img.getAttribute('src') !== fallback) img.src = fallback; };
  // Left click activates (and can start a drag); the close button and middle click close.
  // mousedown on ✕ must not activate: that re-render used to swallow the click.
  el.addEventListener('mousedown', (e) => {
    if (e.button === 1) e.preventDefault(); // no autoscroll cursor
    if (e.button === 0 && !e.target.closest('button')) send('activate', id);
  });
  el.addEventListener('auxclick', (e) => { if (e.button === 1) send('close', id); });
  el.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    send('tabmenu', `${Math.round(e.clientX)} ${Math.round(e.clientY)} ${id}`);
  });
  el.querySelector('.x').addEventListener('click', (e) => { e.stopPropagation(); send('close', id); });
  el.querySelector('.audio').addEventListener('click', (e) => { e.stopPropagation(); send('mute', id); });
  el.addEventListener('pointerdown', (e) => startDrag(e, el, id));
  return el;
}

function updateTab(el, tab) {
  const id = tab.id;
  el.classList.toggle('active', tab.id === state.active);
  el.classList.toggle('loading', tab.loading);
  el.classList.toggle('pinned', tab.pinned);
  el.classList.toggle('muted', tab.muted);
  el.classList.toggle('audible', tab.audible);
  const audio = el.querySelector('.audio');
  const audioState = tab.muted ? 'muted' : 'sound';
  if (audio.dataset.state !== audioState) {
    audio.dataset.state = audioState;
    audio.innerHTML = ICONS[audioState];
    audio.title = audio.ariaLabel = tab.muted ? 'Unmute tab' : 'Mute tab';
  }
  el.classList.toggle('private', tab.private);
  el.classList.toggle('container', tab.container > 0);
  el.classList.toggle('asleep', tab.asleep);
  // Tab groups: a coloured line under the group's tabs, the name on its first tab; a collapsed
  // group shows only that first tab's name chip.
  const tabs = state.tabs;
  const i = tabs.indexOf(tab);
  const first = Boolean(tab.group) && (i === 0 || tabs[i - 1].group !== tab.group);
  let chip = el.querySelector('.group');
  if (first && !chip) {
    chip = document.createElement('button');
    chip.className = 'group';
    chip.addEventListener('mousedown', (e) => e.stopPropagation());
    chip.addEventListener('click', (e) => { e.stopPropagation(); send('group-toggle', id); });
    el.prepend(chip);
  } else if (!first && chip) chip.remove();
  if (first) {
    const size = tabs.filter((t) => t.group === tab.group).length;
    chip.textContent = tab.collapsed ? `${tab.group} · ${size}` : tab.group;
    chip.title = chip.ariaLabel = tab.collapsed ? `Show the ${size} tabs of ${tab.group}` : `Hide the tabs of ${tab.group}`;
  }
  let hue = 0;
  for (const c of tab.group) hue = (hue * 31 + c.charCodeAt(0)) % 360;
  el.style.setProperty('--group', tab.group ? `hsl(${hue} 70% 60%)` : 'transparent');
  el.classList.toggle('grouped', Boolean(tab.group));
  el.classList.toggle('folded', tab.collapsed && !first);
  el.classList.toggle('chip-only', tab.collapsed && first);
  el.setAttribute('aria-selected', tab.id === state.active);
  const title = tab.title || tab.url || 'New Tab';
  const titleEl = el.querySelector('.title');
  if (titleEl.textContent !== title) titleEl.textContent = el.title = title;
  el.dataset.url = tab.url;
  const img = el.querySelector('img');
  const src = tab.favicon || fallbackIcon(tab.url);
  if (img.getAttribute('src') !== src) img.src = src;
}

/** Onyx's logo for the new tab page and Onyx's own pages, a globe for sites without an icon. */
function fallbackIcon(url) {
  if (!url || url.startsWith('onyx://')) return 'icon.png';
  return `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#c9c9d1" stroke-width="1.3">${ONYX_ICONS.globe}</svg>`)}`;
}

function closeAnimation(el) {
  el.classList.add('closing');
  el.addEventListener('transitionend', () => el.remove(), { once: true });
  setTimeout(() => el.remove(), 300); // in case transitions are off (reduced motion)
}

// ---------- Dragging tabs to reorder them ----------
function startDrag(e, el, id) {
  if (e.button !== 0 || e.target.closest('button')) return;
  const startX = e.clientX;
  let dragging = false;
  const move = (ev) => {
    const dx = ev.clientX - startX;
    if (!dragging && Math.abs(dx) < 6) return;
    if (!dragging) { dragging = true; el.classList.add('dragging'); el.setPointerCapture(e.pointerId); }
    el.style.transform = `translateX(${dx}px)`;
  };
  const end = (ev) => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', end);
    if (!dragging) return;
    const center = ev.clientX;
    const others = [...tabsBox.querySelectorAll('.tab:not(.closing)')].filter((t) => t !== el);
    const index = others.filter((t) => { const r = t.getBoundingClientRect(); return r.left + r.width / 2 < center; }).length;
    el.classList.remove('dragging');
    el.style.transform = '';
    send('move', `${id} ${index}`);
  };
  addEventListener('pointermove', move);
  addEventListener('pointerup', end);
}

// ---------- Update popup ----------
// Once per run, when the daily check (onyx.js) finds a newer release, ask the browser to pop a
// dialog. Shown once per version so it doesn't nag; the new tab page keeps its own Update button.
let updateChecked = false;
async function checkForUpdate(current) {
  if (updateChecked) return;
  updateChecked = true;
  const latest = await latestRelease();
  if (!latest || !newerVersion(latest.version, current)) return;
  // No popup. On Windows, download the installer quietly; it's applied when Onyx is next reopened.
  // The new-tab page's "Update" button is the only reminder. Elsewhere, that reminder is enough.
  if (latest.size && (latest.file || navigator.userAgent.includes('Windows'))) {
    send('update-download', `${latest.version} ${latest.size} ${latest.file || latest.url}`);
  }
}

// ---------- Buttons ----------
for (const id of ['new', 'back', 'forward', 'devtools', 'min', 'max', 'closewin']) {
  $(id).onclick = () => send(id);
}
$('downloads').onclick = () => send('panel', 'downloads');
$('reload').onclick = () => send(activeTab() && activeTab().loading ? 'stop' : 'reload');
$('zoom').onclick = () => send('zoom-reset');
$('star').onclick = () => onyx.toggleBookmark();
const below = (el) => { const r = el.getBoundingClientRect(); return `${Math.round(r.right)} ${Math.round(r.bottom + 4)}`; };
$('menu').onclick = () => send('menu', below($('menu')));
$('shield').onclick = () => send('shieldmenu', below($('shield')));
document.querySelector('.strip').ondblclick = (e) => {
  if (e.target.closest('.tab, button')) return;
  send('max');
};
// Any click in the toolbar closes an open menu (clicking ⋯ again closes it rather than reopening it).
addEventListener('pointerdown', () => send('menu-close'), true);
// No browser right-click menu in the toolbar, except for copy and paste in the text fields.
document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input')) e.preventDefault(); });

// ---------- Address bar ----------
let blurTeardown = 0;
address.onfocus = () => {
  const wasEditing = editing; // a reclaim after a transient blur, not a fresh click
  editing = true;
  sugSel = -1;
  clearTimeout(blurTeardown);
  if (!wasEditing) { address.select(); send('hosts'); clickSelects = true; }
};
// The click that starts an edit selects the whole address (the mouse-up after the focus would
// otherwise leave just a cursor, and typing would add to the old address). Also when the bar still
// held keyboard focus after an edit ended, so no focus event came. Later clicks place the cursor.
let clickSelects = false;
address.addEventListener('click', () => {
  if (!editing) address.onfocus();
  if (clickSelects && address.selectionStart === address.selectionEnd) address.select();
  clickSelects = false;
});
// A blur may be brief (the window losing and regaining focus): the teardown waits, so the typed
// text and dropdown survive if focus comes straight back.
address.onblur = () => {
  clearTimeout(blurTeardown);
  blurTeardown = setTimeout(onyx.stopEditing, 200);
};
// Ends the edit for good: Enter, a picked suggestion, or focus really leaving. Forgets what was
// typed, so suggestions still on their way can't reopen the dropdown or pull focus back.
onyx.stopEditing = () => {
  // Let go of the bar, so the next click focuses it afresh and selects the address.
  if (document.activeElement === address) address.blur();
  clearTimeout(blurTeardown);
  clearTimeout(sugFetchTimer);
  editing = false;
  sugSel = -1;
  sugRows = [];
  sugTyped = '';
  send('suggest-hide');
  const active = activeTab();
  if (active) address.value = active.url;
};
address.onkeydown = (e) => {
  if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && sugRows.length) {
    e.preventDefault();
    // Row 0 is the typed text itself and starts highlighted, so Down goes straight to row 1.
    const at = Math.max(sugSel, 0), n = sugRows.length;
    sugSel = (at + (e.key === 'ArrowDown' ? 1 : n - 1)) % n;
    address.value = sugSel === 0 ? sugTyped : sugRows[sugSel].value;
    address.setSelectionRange(address.value.length, address.value.length);
    sendSug();
  } else if (e.key === 'Enter') {
    const value = (sugSel > 0 ? sugRows[sugSel].value : address.value).trim();
    if (!value) return;
    onyx.stopEditing();
    send('go', value);
    address.blur();
  } else if (e.key === 'Escape') {
    // First Esc closes the dropdown (and keeps it closed until more is typed); the next leaves the bar.
    if (sugRows.length) { sugRows = []; sugSel = -1; sugClosed = true; clearTimeout(sugFetchTimer); send('suggest-hide'); }
    else address.blur();
  }
};
/** Completes a typed site name inline ("yo" → "youtube.com", the added part selected). */
function completion(typed, list = hosts) {
  if (!typed || /[\s/?#:]/.test(typed)) return null;
  const lower = typed.toLowerCase();
  return list.find((h) => h.startsWith(lower) && h.length > lower.length) || null;
}
address.addEventListener('input', (e) => {
  const typed = address.value; // what the user actually typed, before any inline completion
  editing = true; // typing is always an edit, so a page update can't overwrite it
  clickSelects = false;
  if (!e.inputType || e.inputType.startsWith('insert')) {
    const host = completion(typed);
    if (host && address.selectionStart === typed.length) {
      address.value = typed + host.slice(typed.length);
      address.setSelectionRange(typed.length, host.length);
    }
  }
  sugSel = -1;
  sugTyped = typed;
  sugClosed = false;
  refreshSug();
});

// ---------- Address-bar suggestions (dropdown drawn by the menu overlay) ----------
let sugRows = [], sugSel = -1, sugTyped = '', sugFetchTimer = 0, sugClosed = false;
const sugEngine = { query: '', list: [] };
const engineLabel = () => (SEARCH_ENGINES[state.search] || {}).name || 'DuckDuckGo';
// Mirrors to_url in browser.rs: decides the first row's icon (globe or search).
const looksUrl = (t) => {
  if (/^(https?|file):\/\//i.test(t)) return true;
  if (/\s/.test(t)) return false;
  const host = t.split(/[/?#]/)[0].replace(/:\d+$/, '');
  return host === 'localhost' || /^\d{1,3}(\.\d{1,3}){3}$/.test(host) || /^[\p{L}\p{N}-]+(\.[\p{L}\p{N}-]+)*\.\p{L}{2,}$/u.test(host);
};

/** Builds up to 8 dropdown rows for `typed`: the Enter action, live engine suggestions, then local
 * bookmarks and most-visited sites. Each row's `value` is fed straight to the "go" command. */
function buildRows(typed) {
  if (!typed) return [];
  const rows = [], seen = new Set();
  const add = (r) => { const k = r.value.toLowerCase(); if (!seen.has(k)) { seen.add(k); rows.push(r); } };
  if (looksUrl(typed)) add({ icon: 'globe', text: typed, sub: '', value: typed });
  else add({ icon: 'search', text: typed, sub: engineLabel(), value: typed });
  const low = typed.toLowerCase();
  if (sugEngine.query === typed) {
    for (const s of sugEngine.list) if (s && s.toLowerCase() !== low) add({ icon: 'search', text: s, sub: '', value: s });
  }
  for (const b of loadBookmarks()) {
    if ((b.title && b.title.toLowerCase().includes(low)) || b.url.toLowerCase().includes(low)) {
      add({ icon: 'star', text: b.title || siteName(b.url), sub: siteName(b.url), value: b.url });
    }
  }
  for (const h of hosts) if (h.toLowerCase().includes(low)) add({ icon: 'history', text: h, sub: '', value: `https://${h}` });
  return rows.slice(0, 8);
}

function sugRect() {
  const r = address.closest('.field').getBoundingClientRect();
  return { x: Math.round(r.left), y: Math.round(r.bottom + 4), w: Math.round(r.width) };
}
function sendSug() {
  if (!sugRows.length) return send('suggest-hide');
  send('suggest-show', JSON.stringify({ ...sugRect(), rows: sugRows, sel: Math.max(sugSel, 0) }));
}
function refreshSug() {
  const active = activeTab();
  if (!editing || !sugTyped || (active && sugTyped === active.url)) { sugRows = []; return send('suggest-hide'); }
  sugRows = buildRows(sugTyped);
  if (sugSel >= sugRows.length) sugSel = -1;
  sendSug();
  if (loadPrefs().searchSuggest && !looksUrl(sugTyped)) {
    clearTimeout(sugFetchTimer);
    const q = sugTyped;
    sugFetchTimer = setTimeout(() => { if (editing && sugTyped === q) send('suggest', q); }, 130);
  }
}
// The browser's native fetch calls this with the engine's suggestions for `query`.
onyx.suggestions = (list, query) => {
  if (!editing || sugClosed || query !== sugTyped) return;
  sugEngine.query = query;
  sugEngine.list = Array.isArray(list) ? list.filter((s) => typeof s === 'string') : [];
  sugRows = buildRows(sugTyped);
  if (sugSel >= sugRows.length) sugSel = -1;
  sendSug();
};

// ---------- Find on page ----------
let findTimer = 0;
let findOrdinal = 0;
$('findText').addEventListener('input', () => {
  clearTimeout(findTimer);
  findOrdinal = 0;
  findTimer = setTimeout(() => send('find', $('findText').value), 120);
});
$('findText').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') send(e.shiftKey ? 'find-prev' : 'find-next');
  if (e.key === 'Escape') closeFind();
});
$('findPrev').onclick = () => send('find-prev');
$('findNext').onclick = () => send('find-next');
$('findClose').onclick = closeFind;
function closeFind() {
  $('find').hidden = true;
  send('find-stop');
}

// ---------- Bookmarks bar ----------
let markIcons = {};
function renderBookmarks() {
  const box = $('marks');
  box.replaceChildren();
  const list = loadBookmarks();
  if (!list.length) {
    box.innerHTML = `<span class="hint">${onyxIcon('star', 13)}${onyxKeys('Bookmark pages with the star or Ctrl+D, and they show up here.')}</span>`;
    return;
  }
  for (const b of list) {
    const a = document.createElement('button');
    a.className = 'mark';
    a.title = `${b.title}\n${b.url}`;
    const site = siteName(b.url);
    if (markIcons[site]) {
      const img = document.createElement('img');
      img.src = markIcons[site];
      img.alt = '';
      a.append(img);
    } else {
      const dot = document.createElement('span');
      dot.className = 'dot';
      dot.textContent = (b.title || site)[0].toUpperCase();
      dot.style.background = letterColor(site);
      a.append(dot);
    }
    a.append(Object.assign(document.createElement('span'), { textContent: b.title || site }));
    a.onclick = () => send('go-url', b.url);
    a.onauxclick = (e) => { if (e.button === 1) send('tab', b.url); };
    a.onmousedown = (e) => { if (e.button === 1) e.preventDefault(); };
    a.oncontextmenu = (e) => { e.preventDefault(); send('bookmarkmenu', `${Math.round(e.clientX)} ${Math.round(e.clientY)} ${b.url}`); };
    box.append(a);
  }
}
function loadMarkIcons() {
  const sites = [...new Set(loadBookmarks().map((b) => siteName(b.url)))];
  if (sites.length) send('data', `icons ${sites.join(',')}`);
}
window.onyxReceive = (kind, data) => { if (kind === 'icons') { markIcons = data; renderBookmarks(); } };
$('allBookmarks').onclick = () => send('panel', 'bookmarks');

// ---------- Preferences: sent at start, and again when any Onyx page changes them ----------
function applyPrefs() {
  document.body.classList.toggle('bar', loadPrefs().bookmarksBar && !loadPrefs().simple);
  send('prefs', JSON.stringify(loadPrefs()));
}
addEventListener('storage', (e) => {
  if (e.key === 'onyx-prefs') applyPrefs();
  if (e.key === 'onyx-bookmarks') { updateStar(); renderBookmarks(); loadMarkIcons(); }
});
fillIcons();
document.body.classList.toggle('bar', loadPrefs().bookmarksBar && !loadPrefs().simple);
renderBookmarks();
loadMarkIcons();
setInterval(loadMarkIcons, 60000); // icons of newly visited sites arrive while browsing

hosts = loadBookmarks().map((b) => siteName(b.url));
console.assert(completion('yo', ['youtube.com']) === 'youtube.com' && completion('yo', []) === null && completion('youtube.com', ['youtube.com']) === null && completion('yo tu', ['yo tube']) === null);
send('ready', JSON.stringify(loadPrefs()));
