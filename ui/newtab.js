const $ = (id) => document.getElementById(id);
const PRIVATE = new URLSearchParams(location.search).has('private');
document.body.classList.toggle('private', PRIVATE);
if (PRIVATE) document.title = 'Private Tab';

// ---------- Clock and greeting ----------
function tick() {
  const prefs = loadPrefs();
  const now = new Date();
  $('time').textContent = now.toLocaleTimeString([], {
    hour: prefs.clock24 ? '2-digit' : 'numeric', minute: '2-digit',
    second: prefs.seconds ? '2-digit' : undefined, hour12: !prefs.clock24,
  });
  $('date').textContent = now.toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' });
  const h = now.getHours();
  $('greeting').textContent = h < 5 ? 'Good night' : h < 12 ? 'Good morning' : h < 18 ? 'Good afternoon' : 'Good evening';
}

// ---------- Wallpaper: a wave theme, or the user's own photo (kept on this device) ----------
const bg = $('bg');
function applyBackground() {
  const prefs = loadPrefs();
  const photo = PRIVATE ? null : localStorage.getItem('onyx-background');
  const theme = PRIVATE ? 'orchid' : localStorage.getItem('onyx-theme') || DEFAULT_THEME;
  if (photo) {
    bg.style.backgroundImage = `url("${photo}")`;
    document.documentElement.classList.remove('light');
  } else {
    applyWaves(bg, theme);
  }
  document.body.classList.toggle('photo', Boolean(photo));
  document.body.classList.toggle('motion', prefs.motion);
  document.body.style.setProperty('--dim', prefs.dim / 100);
  document.body.style.setProperty('--blur', `${prefs.blur}px`);
  for (const s of document.querySelectorAll('.swatch')) s.classList.toggle('on', !photo && s.dataset.theme === theme);
}

for (const [key, theme] of Object.entries(THEMES)) {
  const swatch = document.createElement('button');
  swatch.className = 'swatch';
  swatch.dataset.theme = key;
  swatch.title = theme.name;
  swatch.setAttribute('aria-label', theme.name);
  swatch.style.backgroundImage = `url("data:image/svg+xml,${encodeURIComponent(waveSvg(key))}")`;
  swatch.onclick = () => {
    localStorage.setItem('onyx-theme', key);
    localStorage.removeItem('onyx-background');
    applyBackground();
  };
  $('swatches').append(swatch);
}

for (const [name, color] of ACCENTS) {
  const b = document.createElement('button');
  b.className = 'accent';
  b.title = b.ariaLabel = name;
  b.dataset.color = color;
  b.style.background = b.style.color = color;
  b.onclick = () => { setPref('accent', color); applyAccent(); render(); };
  $('accents').append(b);
}

for (const [key, engine] of Object.entries(SEARCH_ENGINES)) $('engine').add(new Option(engine.name, key));

// ---------- Customize panel ----------
const panel = $('panel');
$('customize').onclick = (e) => { e.stopPropagation(); panel.classList.toggle('open'); };
$('openSettings').onclick = $('allSettings').onclick = () => onyxSend('open', 'settings');
document.addEventListener('click', (e) => {
  if (!panel.contains(e.target)) panel.classList.remove('open');
  if (!$('addPanel').contains(e.target) && !e.target.closest('.add')) $('addPanel').classList.remove('open');
});
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { panel.classList.remove('open'); $('addPanel').classList.remove('open'); }
});
for (const box of document.querySelectorAll('[data-pref]')) {
  box.onchange = () => { setPref(box.dataset.pref, box.checked); render(); };
}
$('shortcutMode').onchange = () => { setPref('shortcuts', $('shortcutMode').value); render(); };
$('engine').onchange = () => { setPref('search', $('engine').value); render(); };
$('dim').oninput = () => { setPref('dim', Number($('dim').value)); applyBackground(); };
$('blur').oninput = () => { setPref('blur', Number($('blur').value)); applyBackground(); };

$('photo').onclick = () => $('file').click();
$('nophoto').onclick = () => { localStorage.removeItem('onyx-background'); applyBackground(); };
$('file').onchange = () => {
  const picked = $('file').files[0];
  if (!picked || !picked.type.startsWith('image/')) return;
  // Shrink big photos so they fit in local storage (about 5 MB).
  const img = new Image();
  img.onload = () => {
    const scale = Math.min(1, 2560 / img.width);
    const canvas = document.createElement('canvas');
    canvas.width = img.width * scale;
    canvas.height = img.height * scale;
    canvas.getContext('2d').drawImage(img, 0, 0, canvas.width, canvas.height);
    try {
      localStorage.setItem('onyx-background', canvas.toDataURL('image/jpeg', 0.85));
      applyBackground();
    } catch {
      alert('That photo is too large. Try a smaller one.');
    }
    URL.revokeObjectURL(img.src);
  };
  img.src = URL.createObjectURL(picked);
};

// ---------- Search ----------
$('searchForm').onsubmit = (e) => {
  e.preventDefault();
  const q = $('search').value.trim();
  if (q) location.href = (SEARCH_ENGINES[loadPrefs().search] || SEARCH_ENGINES.ddg).url(q);
};

// ---------- Shortcuts: letter tiles, so the new tab page contacts no website ----------
const MAX_SHORTCUTS = 10;
const loadShortcuts = () => loadList('onyx-shortcuts');
const saveShortcuts = (list) => localStorage.setItem('onyx-shortcuts', JSON.stringify(list));
let topSites = [];

/** Normalizes typed input to an http(s) URL, or null if it isn't one. */
function toWebUrl(input) {
  const text = input.trim();
  if (!text || /\s/.test(text)) return null;
  try {
    const url = new URL(/^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`);
    return (url.protocol === 'https:' || url.protocol === 'http:') && url.hostname.includes('.') ? url.href : null;
  } catch { return null; }
}

function tile(name, url, onRemove) {
  const a = document.createElement('a');
  a.className = 'site';
  a.href = url;
  a.title = url;
  a.innerHTML = '<span class="tile glass"><span class="letter"></span></span><span class="name"></span>';
  a.querySelector('.letter').textContent = (name || '?').trim()[0].toUpperCase();
  a.querySelector('.letter').style.background = letterColor(name);
  a.querySelector('.name').textContent = name;
  if (onRemove) {
    const remove = document.createElement('button');
    remove.className = 'remove glass';
    remove.ariaLabel = 'Remove shortcut';
    remove.innerHTML = '<svg viewBox="0 0 16 16"><path d="M5 5l6 6M11 5l-6 6"/></svg>';
    remove.onclick = (e) => { e.preventDefault(); onRemove(); };
    a.append(remove);
  }
  return a;
}

function renderShortcuts() {
  const box = $('shortcuts');
  const mode = loadPrefs().shortcuts;
  box.replaceChildren();
  box.hidden = mode === 'off';
  if (mode === 'top') {
    for (const s of topSites) box.append(tile(s.site, s.url));
    return;
  }
  loadShortcuts().forEach((s, i) => {
    box.append(tile(s.name, s.url, () => {
      const list = loadShortcuts();
      list.splice(i, 1);
      saveShortcuts(list);
      renderShortcuts();
    }));
  });
  if (loadShortcuts().length < MAX_SHORTCUTS) {
    const add = document.createElement('button');
    add.className = 'site add';
    add.style.cssText = 'border:0;background:none;padding:0;font-family:inherit;color:inherit;cursor:pointer';
    add.innerHTML = '<span class="tile glass">+</span><span class="name">Add</span>';
    add.onclick = () => openAdd(add);
    box.append(add);
  }
}

function openAdd(anchor) {
  const form = $('addPanel');
  const r = anchor.getBoundingClientRect();
  form.style.left = `${Math.min(window.innerWidth - 366, Math.max(22, r.left + r.width / 2 - 172))}px`;
  form.style.top = `${Math.min(window.innerHeight - 200, r.bottom + 10)}px`;
  form.classList.add('open');
  $('addName').value = '';
  $('addUrl').value = '';
  $('addName').focus();
}
$('addCancel').onclick = () => $('addPanel').classList.remove('open');
$('addPanel').onsubmit = (e) => {
  e.preventDefault();
  const url = toWebUrl($('addUrl').value);
  if (!url) { $('addUrl').focus(); $('addUrl').select(); return; }
  const name = $('addName').value.trim() || siteName(url);
  saveShortcuts([...loadShortcuts(), { name, url }].slice(0, MAX_SHORTCUTS));
  $('addPanel').classList.remove('open');
  renderShortcuts();
};

// ---------- Shields stats (Brave-style). Bandwidth and time are estimates per blocked request. ----------
const BYTES_PER_BLOCK = 50 * 1024;
const MS_PER_BLOCK = 50;
function formatTime(ms) {
  const s = ms / 1000;
  if (s < 60) return `${Math.round(s)} s`;
  if (s < 3600) return `${(s / 60).toFixed(s < 600 ? 1 : 0)} min`;
  if (s < 86400) return `${(s / 3600).toFixed(1)} h`;
  return `${(s / 86400).toFixed(1)} days`;
}
function showStats(blocked) {
  $('statBlocked').textContent = blocked.toLocaleString();
  $('statData').textContent = formatBytes(blocked * BYTES_PER_BLOCK);
  $('statTime').textContent = formatTime(blocked * MS_PER_BLOCK);
}

window.onyxReceive = (kind, data) => {
  if (kind === 'stats') showStats(data.blocked);
  if (kind === 'topsites') { topSites = data; renderShortcuts(); }
};

// ---------- Everything that follows the preferences ----------
function render() {
  const prefs = loadPrefs();
  $('stats').hidden = !prefs.stats;
  $('clock').hidden = !prefs.clock;
  $('greeting').hidden = !prefs.greeting;
  $('searchForm').hidden = !prefs.searchBox;
  const engine = (SEARCH_ENGINES[prefs.search] || SEARCH_ENGINES.ddg).name;
  $('search').placeholder = $('search').ariaLabel = `Search with ${engine}`;
  $('engine').value = prefs.search;
  $('shortcutMode').value = prefs.shortcuts;
  $('dim').value = prefs.dim;
  $('blur').value = prefs.blur;
  for (const box of document.querySelectorAll('[data-pref]')) box.checked = prefs[box.dataset.pref];
  for (const b of document.querySelectorAll('.accent')) b.classList.toggle('on', b.dataset.color === prefs.accent);
  $('shieldNote').hidden = prefs.stats && !PRIVATE;
  applyBackground();
  renderShortcuts();
  tick();
  if (prefs.shortcuts === 'top' && !PRIVATE) onyxSend('data', 'topsites');
}
addEventListener('storage', render); // changed in another tab or in Settings

render();
setInterval(tick, 1000);
if (!PRIVATE) {
  onyxSend('data', 'stats');
  setInterval(() => { if (!document.hidden) onyxSend('data', 'stats'); }, 5000);
}

console.assert(toWebUrl('example.com') === 'https://example.com/' && toWebUrl('javascript:alert(1)') === null && toWebUrl('hello world') === null);
console.assert(formatTime(30000) === '30 s' && formatTime(90000) === '1.5 min' && formatTime(7200000) === '2.0 h');
