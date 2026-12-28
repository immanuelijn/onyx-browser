// Shared by Onyx's own pages: talking to the browser, preferences and the accent color.
// Pages send commands with window.onyxNative (only Onyx's own pages have it, see renderer.rs);
// the browser answers through window.onyxReceive(kind, data).
const onyxSend = (cmd, arg = '') => window.onyxNative && onyxNative(`${cmd} ${arg}`.trim());

// Preferences live in this profile's local storage (shared by all of Onyx's pages). The toolbar
// sends them to the browser at start and whenever they change.
const PREF_DEFAULTS = {
  search: 'ddg', startup: 'restore', confirmClose: true,
  gpc: true, strip: true, youtube: true, off: [], forget: [], fingerprint: true, fpOff: [],
  accent: '#0a84ff',
  clock: true, clock24: false, seconds: false, greeting: true, searchBox: true, stats: true,
  shortcuts: 'mine', suggestions: true, motion: false, dim: 30, blur: 0,
  sidebar: true, bookmarksBar: true, simple: false, reduceMotion: false, savePasswords: true,
  updates: true, searchSuggest: true, cookieBanners: true, httpsOnly: false,
  doh: 'off', translateTo: (navigator.language || 'en').slice(0, 2), sleepTabs: false, gestures: false, pipButton: true,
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

// 0.7.0: reopening your tabs became the default. Profiles from before switch over once.
if (!localStorage.getItem('onyx-restore-default')) {
  localStorage.setItem('onyx-restore-default', '1');
  try {
    const saved = JSON.parse(localStorage.getItem('onyx-prefs') || 'null');
    if (saved) localStorage.setItem('onyx-prefs', JSON.stringify({ ...saved, startup: 'restore' }));
  } catch { /* unreadable prefs fall back to the defaults anyway */ }
}

function loadPrefs() {
  try {
    return { ...PREF_DEFAULTS, ...JSON.parse(localStorage.getItem('onyx-prefs') || '{}') };
  } catch {
    return { ...PREF_DEFAULTS };
  }
}

// ---------- Update check ----------
// Asks GitHub for the latest release at most once a day (GitHub sees your IP address, nothing
// else is sent) and remembers the answer in localStorage so every page can show it.
const RELEASES = 'https://github.com/immanuelijn/onyx-browser/releases/latest';

function newerVersion(latest, current) {
  const a = latest.split('.').map(Number), b = current.split('.').map(Number);
  for (let i = 0; i < 3; i++) if ((a[i] || 0) !== (b[i] || 0)) return (a[i] || 0) > (b[i] || 0);
  return false;
}

// The latest release as { version, url, checked }, or null when the check is off or failed.
async function latestRelease(force = false) {
  if (!force && !loadPrefs().updates) return null;
  let saved = null;
  try { saved = JSON.parse(localStorage.getItem('onyx-update') || 'null'); } catch { /* checked again below */ }
  if (!force && saved && Date.now() - saved.checked < 864e5) return saved;
  try {
    const r = await fetch('https://api.github.com/repos/immanuelijn/onyx-browser/releases/latest', { credentials: 'omit', cache: 'no-store' });
    if (!r.ok) return saved;
    const release = await r.json();
    const version = String(release.tag_name || '').replace(/^v/, '');
    if (!/^\d+\.\d+\.\d+$/.test(version)) return saved;
    const windows = navigator.userAgent.includes('Windows');
    // Windows updates with its installer; a Linux AppImage replaces its own file (browser.rs checks it is one).
    const linux = navigator.userAgent.includes('Linux x86_64');
    // A Mac updates with the setup zip for its chip (the address bar's "Intel" says nothing: ask the system).
    const mac = navigator.userAgent.includes('Macintosh');
    const chip = mac && navigator.userAgentData ? (await navigator.userAgentData.getHighEntropyValues(['architecture'])).architecture : '';
    const name = windows ? `Onyx-Setup-${version}.exe` : linux ? `Onyx-${version}-x86_64.AppImage`
      : chip ? `Onyx-Setup-${version}-mac-${chip === 'arm' ? 'arm64' : 'x86_64'}.zip` : '';
    const asset = (release.assets || []).find((a) => a.name === name);
    // Only send people to this repository's own downloads.
    const direct = asset && asset.browser_download_url.startsWith('https://github.com/immanuelijn/onyx-browser/');
    const url = direct && windows ? asset.browser_download_url : RELEASES;
    const result = { version, url, checked: Date.now(), size: direct ? asset.size : 0, file: direct ? asset.browser_download_url : '' };
    localStorage.setItem('onyx-update', JSON.stringify(result));
    return result;
  } catch {
    return saved;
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

/** Sites in the sidebar, opened in the side panel: [{ url, name }]. */
const loadSidebarSites = () => loadList('onyx-sidebar-sites');
const saveSidebarSites = (list) => localStorage.setItem('onyx-sidebar-sites', JSON.stringify(list));

/** Normalizes typed input to an http(s) URL, or null if it isn't one. */
function toWebUrl(input) {
  const text = input.trim();
  if (!text || /\s/.test(text)) return null;
  try {
    const url = new URL(/^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`);
    return (url.protocol === 'https:' || url.protocol === 'http:') && url.hostname.includes('.') ? url.href : null;
  } catch { return null; }
}

function applyAccent() {
  const accent = loadPrefs().accent;
  // Only accept a plain hex color: this value ends up in CSS.
  if (/^#[0-9a-f]{6}$/i.test(accent)) document.documentElement.style.setProperty('--accent', accent);
}
// Reduced animations: one class on every Onyx page (onyx.css turns animations off for it).
function applyMotion() {
  document.documentElement.classList.toggle('reduce-motion', !!loadPrefs().reduceMotion);
}
applyAccent();
applyMotion();
addEventListener('storage', (e) => { if (e.key === 'onyx-prefs') { applyAccent(); applyMotion(); } });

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

console.assert(toWebUrl('example.com') === 'https://example.com/' && toWebUrl('javascript:alert(1)') === null && toWebUrl('hello world') === null);
console.assert(formatBytes(1536) === '1.5 KB' && formatBytes(0) === '0 B' && siteName('https://www.a.com/x') === 'a.com');
