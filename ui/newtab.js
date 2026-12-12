const $ = (id) => document.getElementById(id);

// ---------- Clock ----------
function tick() {
  const now = new Date();
  $('time').textContent = now.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  $('date').textContent = now.toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' });
}
tick();
setInterval(tick, 1000);

// ---------- Wallpaper: a wave theme, or the user's own photo (kept on this device) ----------
function applyBackground() {
  const photo = localStorage.getItem('tp-background');
  if (photo) {
    document.body.style.backgroundImage = `url("${photo}")`;
    document.documentElement.classList.remove('light');
  } else {
    applyWaves(document.body, localStorage.getItem('tp-theme') || DEFAULT_THEME);
  }
  document.body.classList.toggle('photo', Boolean(photo));
  for (const s of document.querySelectorAll('.swatch')) {
    s.classList.toggle('on', !photo && s.dataset.theme === (localStorage.getItem('tp-theme') || DEFAULT_THEME));
  }
}

for (const [key, theme] of Object.entries(THEMES)) {
  const swatch = document.createElement('button');
  swatch.className = 'swatch';
  swatch.dataset.theme = key;
  swatch.title = theme.name;
  swatch.setAttribute('aria-label', theme.name);
  swatch.style.backgroundImage = `url("data:image/svg+xml,${encodeURIComponent(waveSvg(key))}")`;
  swatch.onclick = () => {
    localStorage.setItem('tp-theme', key);
    localStorage.removeItem('tp-background');
    applyBackground();
  };
  $('swatches').append(swatch);
}
applyBackground();

const panel = $('panel');
$('customize').onclick = (e) => { e.stopPropagation(); panel.classList.toggle('open'); };
document.addEventListener('click', (e) => {
  if (!panel.contains(e.target)) panel.classList.remove('open');
  if (!$('addPanel').contains(e.target) && !e.target.closest('.add')) $('addPanel').classList.remove('open');
});
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { panel.classList.remove('open'); $('addPanel').classList.remove('open'); }
});

$('photo').onclick = () => $('file').click();
$('nophoto').onclick = () => { localStorage.removeItem('tp-background'); applyBackground(); };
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
      localStorage.setItem('tp-background', canvas.toDataURL('image/jpeg', 0.85));
      applyBackground();
    } catch {
      alert('That photo is too large. Try a smaller one.');
    }
    URL.revokeObjectURL(img.src);
  };
  img.src = URL.createObjectURL(picked);
};

// ---------- Shortcuts: letter tiles, so the new tab page contacts no website ----------
const MAX_SHORTCUTS = 10;
const loadShortcuts = () => { try { return JSON.parse(localStorage.getItem('tp-shortcuts')) || []; } catch { return []; } };
const saveShortcuts = (list) => localStorage.setItem('tp-shortcuts', JSON.stringify(list));

/** Normalizes typed input to an http(s) URL, or null if it isn't one. */
function toWebUrl(input) {
  const text = input.trim();
  if (!text || /\s/.test(text)) return null;
  try {
    const url = new URL(/^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`);
    return (url.protocol === 'https:' || url.protocol === 'http:') && url.hostname.includes('.') ? url.href : null;
  } catch { return null; }
}

function letterColor(text) {
  let h = 0;
  for (const c of text) h = (h * 31 + c.charCodeAt(0)) % 360;
  return `linear-gradient(145deg, hsl(${h} 75% 60%), hsl(${(h + 40) % 360} 70% 45%))`;
}

function renderShortcuts() {
  const box = $('shortcuts');
  box.replaceChildren();
  loadShortcuts().forEach((s, i) => {
    const a = document.createElement('a');
    a.className = 'site';
    a.href = s.url;
    a.innerHTML = '<span class="tile glass"><span class="letter"></span></span><span class="name"></span><button class="remove glass" aria-label="Remove shortcut"><svg viewBox="0 0 16 16"><path d="M5 5l6 6M11 5l-6 6"/></svg></button>';
    a.querySelector('.letter').textContent = (s.name || '?').trim()[0].toUpperCase();
    a.querySelector('.letter').style.background = letterColor(s.name);
    a.querySelector('.name').textContent = s.name;
    a.querySelector('.remove').onclick = (e) => {
      e.preventDefault();
      const list = loadShortcuts();
      list.splice(i, 1);
      saveShortcuts(list);
      renderShortcuts();
    };
    box.append(a);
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
  form.style.top = `${r.bottom + 10}px`;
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
  const name = $('addName').value.trim() || new URL(url).hostname.replace(/^www\./, '');
  saveShortcuts([...loadShortcuts(), { name, url }].slice(0, MAX_SHORTCUTS));
  $('addPanel').classList.remove('open');
  renderShortcuts();
};
renderShortcuts();

console.assert(toWebUrl('example.com') === 'https://example.com/' && toWebUrl('javascript:alert(1)') === null && toWebUrl('hello world') === null);
