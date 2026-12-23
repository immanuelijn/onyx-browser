const $ = (id) => document.getElementById(id);
fillIcons();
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

// ---------- Wallpaper: a wave theme, or the user's own photo or GIF (kept on this device) ----------
const bg = $('bg');
// A GIF or video is kept whole in IndexedDB (local storage holds about 5 MB, and re-encoding would stop it
// moving); local storage then just says 'gif' or 'video'.
const gifStore = (mode, use) => new Promise((resolve, reject) => {
  const open = indexedDB.open('onyx-wallpaper', 1);
  open.onupgradeneeded = () => open.result.createObjectStore('files');
  open.onerror = () => reject(open.error);
  open.onsuccess = () => {
    const tx = open.result.transaction('files', mode);
    const req = use(tx.objectStore('files'));
    tx.oncomplete = () => { open.result.close(); resolve(req.result); };
    // onabort too: running out of space aborts without an error event.
    tx.onerror = tx.onabort = () => { open.result.close(); reject(tx.error); };
  };
});
let gifUrl = null; // object URL of the GIF (or of its first frame, with Reduced animations)
let gifCall = 0;
async function gifBackground(still) {
  const call = ++gifCall;
  if (gifUrl?.still !== still) {
    const blob = await gifStore('readonly', (files) => files.get('gif'));
    if (!blob) return '';
    let url = URL.createObjectURL(blob);
    if (still) {
      const img = new Image();
      img.src = url;
      await img.decode();
      const canvas = Object.assign(document.createElement('canvas'), { width: img.naturalWidth, height: img.naturalHeight });
      canvas.getContext('2d').drawImage(img, 0, 0);
      URL.revokeObjectURL(url);
      url = canvas.toDataURL('image/jpeg', 0.9);
    }
    // A newer call started meanwhile (the setting was flipped back): its result wins.
    if (call !== gifCall) { if (url.startsWith('blob:')) URL.revokeObjectURL(url); throw new Error('superseded'); }
    if (gifUrl?.url.startsWith('blob:')) URL.revokeObjectURL(gifUrl.url);
    gifUrl = { url, still };
  }
  return gifUrl.url;
}
function setBackground(value) {
  if (value) localStorage.setItem('onyx-background', value);
  else localStorage.removeItem('onyx-background');
  if (!/^(gif|video)\b/.test(value || '')) gifStore('readwrite', (files) => files.delete('gif')).catch(() => {});
  applyBackground();
}
function applyBackground() {
  const prefs = loadPrefs();
  const photo = PRIVATE ? null : localStorage.getItem('onyx-background');
  const theme = PRIVATE ? 'orchid' : localStorage.getItem('onyx-theme') || DEFAULT_THEME;
  const video = $('bgVideo');
  const moving = /^(gif|video)\b/.exec(photo || '')?.[1];
  if (moving !== 'video') { video.hidden = true; video.pause(); }
  if (moving === 'video') {
    gifBackground(false).then((url) => {
      if (video.src !== url) video.src = url;
      video.hidden = false;
      bg.style.backgroundImage = '';
      // Reduced animations: the first frame only.
      if (prefs.reduceMotion) video.pause(); else video.play().catch(() => {});
    }, () => {});
    document.documentElement.classList.remove('light');
  } else if (moving === 'gif') {
    gifBackground(!!prefs.reduceMotion).then((url) => { bg.style.backgroundImage = url ? `url("${url}")` : ''; }, () => {});
    document.documentElement.classList.remove('light');
  } else if (photo) {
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
    setBackground(null);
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
$('nophoto').onclick = () => setBackground(null);
$('file').onchange = () => {
  const picked = $('file').files[0];
  $('file').value = ''; // so picking the same file again later still fires
  if (!picked) return;
  const moving = picked.type === 'image/gif' ? 'gif' : picked.type.startsWith('video/') ? 'video' : null;
  if (moving) {
    if (picked.size > (moving === 'gif' ? 50e6 : 200e6)) { alert(`That ${moving} is too large (over ${moving === 'gif' ? 50 : 200} MB).`); return; }
    const keep = () => gifStore('readwrite', (files) => files.put(picked, 'gif'))
      // The time in the marker: other open new tabs notice a replaced file.
      .then(() => { gifUrl = null; setBackground(`${moving}:${Date.now()}`); }, () => alert(`Onyx couldn't save that ${moving}.`));
    if (moving === 'gif') { keep(); return; }
    // Only keep a video Onyx can play (WebM always; MP4 depends on its codec).
    const probe = document.createElement('video');
    const url = URL.createObjectURL(picked);
    probe.onloadeddata = () => { URL.revokeObjectURL(url); keep(); };
    probe.onerror = () => { URL.revokeObjectURL(url); alert('Onyx can\'t play that video. Try a WebM file.'); };
    probe.muted = true;
    probe.preload = 'auto';
    probe.src = url;
    return;
  }
  if (!picked.type.startsWith('image/')) return;
  // Shrink big photos so they fit in local storage (about 5 MB).
  const img = new Image();
  img.onload = () => {
    const scale = Math.min(1, 2560 / img.width);
    const canvas = document.createElement('canvas');
    canvas.width = img.width * scale;
    canvas.height = img.height * scale;
    canvas.getContext('2d').drawImage(img, 0, 0, canvas.width, canvas.height);
    try {
      setBackground(canvas.toDataURL('image/jpeg', 0.85));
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

// ---------- Speed dial and suggestions. Icons were saved by Onyx while you browsed; for sites it
// hasn't seen yet it fetches the site's own /favicon.ico (never a third-party icon service), and
// sites without one get a letter tile. ----------
const MAX_SHORTCUTS = 12;
const loadShortcuts = () => loadList('onyx-shortcuts');
const saveShortcuts = (list) => localStorage.setItem('onyx-shortcuts', JSON.stringify(list));
let topSites = [];
let icons = {};

function tile(name, url, onRemove, extraClass = '') {
  const a = document.createElement('a');
  a.className = `site ${extraClass}`;
  a.href = url;
  a.title = url;
  a.innerHTML = '<span class="tile glass"></span><span class="name"></span>';
  const icon = !loadPrefs().simple && icons[siteName(url)];
  if (icon) {
    const img = document.createElement('img');
    img.src = icon;
    img.alt = '';
    a.querySelector('.tile').append(img);
  } else {
    const letter = document.createElement('span');
    letter.className = 'letter';
    letter.textContent = ((name || '').trim()[0] || '?').toUpperCase();
    letter.style.background = letterColor(name);
    a.querySelector('.tile').append(letter);
  }
  a.querySelector('.name').textContent = name;
  if (onRemove) {
    const remove = document.createElement('button');
    remove.className = 'remove glass';
    remove.title = remove.ariaLabel = 'Remove from speed dial';
    remove.innerHTML = onyxIcon('close', 13);
    remove.onclick = (e) => { e.preventDefault(); onRemove(); };
    a.append(remove);
  }
  return a;
}

function renderShortcuts() {
  const box = $('shortcuts');
  const prefs = loadPrefs();
  const mode = prefs.shortcuts;
  box.replaceChildren();
  $('dial').hidden = mode === 'off';
  const mine = loadShortcuts();
  // Suggestions: most visited sites that aren't in the speed dial already.
  const inDial = new Set((mode === 'top' ? topSites.map((s) => s.url) : mine.map((s) => s.url)).map(siteName));
  const suggested = topSites.filter((s) => !inDial.has(s.site)).slice(0, 6);
  $('suggestions').hidden = !prefs.suggestions || mode === 'top' || !suggested.length;
  $('suggested').replaceChildren(...suggested.map((s) => tile(s.title && s.title.length < 28 ? s.title : s.site, s.url, null, 'suggest')));
  if (mode === 'top') {
    for (const s of topSites) box.append(tile(s.site, s.url));
    return;
  }
  mine.forEach((s, i) => {
    box.append(tile(s.name, s.url, () => {
      const list = loadShortcuts();
      list.splice(i, 1);
      saveShortcuts(list);
      renderShortcuts();
    }));
  });
  if (mine.length < MAX_SHORTCUTS) {
    const add = document.createElement('button');
    add.className = 'site add';
    add.style.cssText = 'border:0;background:none;padding:0;font-family:inherit;color:inherit;cursor:pointer';
    add.innerHTML = `<span class="tile glass">${onyxIcon('plus', 26)}</span><span class="name">${loadPrefs().simple ? 'Add' : 'Add a site'}</span>`;
    add.onclick = () => openAdd(add);
    box.append(add);
  }
}

/** Asks the browser for the saved icons of every site on the page. */
function loadIcons() {
  const sites = [...loadShortcuts().map((s) => siteName(s.url)), ...topSites.map((s) => s.site)];
  if (sites.length && !PRIVATE) onyxSend('data', `icons ${[...new Set(sites)].join(',')}`);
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
  loadIcons();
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
  if (kind === 'about') showUpdate(data.version);
  if (kind === 'stats') showStats(data.blocked);
  if (kind === 'topsites') { topSites = data; renderShortcuts(); loadIcons(); }
  if (kind === 'icons') { icons = data; renderShortcuts(); }
};
// ---------- Update button: shown when GitHub has a newer Onyx ----------
async function showUpdate(current) {
  const latest = await latestRelease();
  if (!latest || !newerVersion(latest.version, current)) return;
  $('updateText').textContent = `Update to ${latest.version}`;
  $('update').title = `Onyx ${latest.version} is out. Download it and run setup: it keeps your passwords, bookmarks and settings.`;
  $('update').onclick = () => onyxSend('go-url', latest.url);
  $('update').hidden = false;
}

$('hideSuggestions').onclick = () => { setPref('suggestions', false); render(); };

// ---------- Everything that follows the preferences ----------
function render() {
  const prefs = loadPrefs();
  document.body.classList.toggle('simple', prefs.simple && !PRIVATE);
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
  if ((prefs.shortcuts === 'top' || prefs.suggestions) && !PRIVATE) onyxSend('data', 'topsites');
  loadIcons();
}
addEventListener('storage', (e) => {
  if (e.key === 'onyx-background') gifUrl = null; // another tab chose a different wallpaper file
  render(); // changed in another tab or in Settings
});

render();
setInterval(tick, 1000);
if (!PRIVATE) {
  onyxSend('data', 'stats');
  if (!PRIVATE) onyxSend('data', 'about');
  setInterval(() => { if (!document.hidden) onyxSend('data', 'stats'); }, 5000);
}

console.assert(formatTime(30000) === '30 s' && formatTime(90000) === '1.5 min' && formatTime(7200000) === '2.0 h');
