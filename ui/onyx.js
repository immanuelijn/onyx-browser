// Shared by Onyx's own pages: talking to the browser, preferences and the accent color.
// Pages send `console.log("onyx:<command> <arg>")`; the browser answers through window.onyxReceive(kind, data).
const onyxSend = (cmd, arg = '') => console.log(`onyx:${cmd} ${arg}`.trim());

// Preferences live in this profile's local storage (shared by all of Onyx's pages). The toolbar
// sends them to the browser at start and whenever they change.
const PREF_DEFAULTS = {
  search: 'ddg', startup: 'newtab',
  gpc: true, strip: true, youtube: true, off: [],
  accent: '#0a84ff',
  clock: true, clock24: false, seconds: false, greeting: true, searchBox: true, stats: true,
  shortcuts: 'mine', motion: false, dim: 30, blur: 0,
};

const SEARCH_ENGINES = {
  ddg: { name: 'DuckDuckGo', url: (q) => `https://duckduckgo.com/?q=${encodeURIComponent(q)}&kae=d` },
  brave: { name: 'Brave Search', url: (q) => `https://search.brave.com/search?q=${encodeURIComponent(q)}` },
  startpage: { name: 'Startpage', url: (q) => `https://www.startpage.com/do/search?q=${encodeURIComponent(q)}` },
  mojeek: { name: 'Mojeek', url: (q) => `https://www.mojeek.com/search?q=${encodeURIComponent(q)}` },
  ecosia: { name: 'Ecosia', url: (q) => `https://www.ecosia.org/search?q=${encodeURIComponent(q)}` },
};

const ACCENTS = [
  ['Blue', '#0a84ff'], ['Indigo', '#5e5ce6'], ['Purple', '#bf5af2'], ['Pink', '#ff375f'],
  ['Orange', '#ff9f0a'], ['Green', '#30d158'], ['Teal', '#40c8e0'], ['Graphite', '#8e8e93'],
];

// Onyx used to be TP: carry over the new tab page's settings once.
for (const key of ['theme', 'background', 'shortcuts']) {
  const old = localStorage.getItem(`tp-${key}`);
  if (old !== null && localStorage.getItem(`onyx-${key}`) === null) localStorage.setItem(`onyx-${key}`, old);
  localStorage.removeItem(`tp-${key}`);
}

function loadPrefs() {
  try {
    return { ...PREF_DEFAULTS, ...JSON.parse(localStorage.getItem('onyx-prefs') || '{}') };
  } catch {
    return { ...PREF_DEFAULTS };
  }
}

function setPref(key, value) {
  const prefs = loadPrefs();
  prefs[key] = value;
  localStorage.setItem('onyx-prefs', JSON.stringify(prefs));
  return prefs;
}

function loadList(key) {
  try { return JSON.parse(localStorage.getItem(key)) || []; } catch { return []; }
}

/** Bookmarks: [{ url, title, time }], newest last. */
const loadBookmarks = () => loadList('onyx-bookmarks');
const saveBookmarks = (list) => localStorage.setItem('onyx-bookmarks', JSON.stringify(list));

function applyAccent() {
  const accent = loadPrefs().accent;
  // Only accept a plain hex color: this value ends up in CSS.
  if (/^#[0-9a-f]{6}$/i.test(accent)) document.documentElement.style.setProperty('--accent', accent);
}
applyAccent();
addEventListener('storage', (e) => { if (e.key === 'onyx-prefs') applyAccent(); });

/** "example.com" from a URL, for labels. */
function siteName(url) {
  try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return url; }
}

/** A colored letter tile, so Onyx's pages never load icons from websites. */
function letterColor(text) {
  let h = 0;
  for (const c of text || '?') h = (h * 31 + c.charCodeAt(0)) % 360;
  return `linear-gradient(145deg, hsl(${h} 75% 60%), hsl(${(h + 40) % 360} 70% 45%))`;
}

function formatBytes(n) {
  if (!(n > 0)) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.min(units.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
  return `${(n / 1024 ** i).toFixed(i ? 1 : 0)} ${units[i]}`;
}

console.assert(formatBytes(1536) === '1.5 KB' && formatBytes(0) === '0 B' && siteName('https://www.a.com/x') === 'a.com');
