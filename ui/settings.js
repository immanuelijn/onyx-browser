// Settings. Changes go to local storage; the toolbar passes them on to the browser right away.
const $ = (id) => document.getElementById(id);
fillIcons();
applyWaves($('bg'), 'midnight');
document.documentElement.classList.remove('light');

const ENGINE_NOTES = {
  ddg: 'Private search, no profile of you. Dark theme to match Onyx.',
  brave: 'Brave\'s own independent index.',
  startpage: 'Google results without Google tracking you.',
  mojeek: 'A small independent search engine with its own index.',
  ecosia: 'Uses its profits to plant trees.',
};

const KEYS = [
  ['New tab', 'Ctrl+T'], ['New private tab', 'Ctrl+Shift+N'], ['Close tab', 'Ctrl+W'], ['Reopen closed tab', 'Ctrl+Shift+T'],
  ['Next / previous tab', 'Ctrl+Tab', 'Ctrl+Shift+Tab'], ['Go to tab 1–8 / last tab', 'Ctrl+1…8', 'Ctrl+9'],
  ['Address bar', 'Ctrl+L', 'Alt+D'], ['Find on page', 'Ctrl+F'], ['Next / previous match', 'F3', 'Shift+F3'],
  ['Bookmark page', 'Ctrl+D'], ['History', 'Ctrl+H'], ['Bookmarks', 'Ctrl+Shift+O'], ['Downloads', 'Ctrl+J'],
  ['Zoom in / out / reset', 'Ctrl++', 'Ctrl+−', 'Ctrl+0'], ['Full screen', 'F11'], ['Mute tab', 'Ctrl+M'],
  ['Reload / without cache', 'F5', 'Ctrl+Shift+R'], ['Back / forward', 'Alt+←', 'Alt+→'], ['Home (new tab page)', 'Alt+Home'],
  ['Print', 'Ctrl+P'], ['View page source', 'Ctrl+U'], ['Developer tools', 'F12'], ['Settings', 'Ctrl+Shift+Delete'],
];

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

// Search engines (never Google by default: Startpage is the way to get its results privately).
for (const [key, engine] of Object.entries(SEARCH_ENGINES)) {
  const row = el('label', 'option');
  const text = el('span', '', engine.name);
  text.append(el('span', 'desc', ENGINE_NOTES[key]));
  const radio = el('input');
  Object.assign(radio, { type: 'radio', name: 'search', value: key });
  radio.onchange = () => setPref('search', key);
  row.append(text, radio);
  $('engines').append(row);
}
$('migrate').onclick = () => onyxSend('migrate-show');
for (const radio of document.querySelectorAll('input[name=startup]')) radio.onchange = () => setPref('startup', radio.value);
for (const box of document.querySelectorAll('[data-pref]')) box.onchange = () => { setPref(box.dataset.pref, box.checked); render(); };

for (const [name, color] of ACCENTS) {
  const b = el('button', 'accent');
  b.title = b.ariaLabel = name;
  b.dataset.color = color;
  b.style.background = b.style.color = color;
  b.onclick = () => { setPref('accent', color); applyAccent(); render(); };
  $('accents').append(b);
}

for (const [action, ...keys] of KEYS) {
  const name = el('div', '', action);
  const combo = el('div');
  for (const k of keys.map(onyxKeys).filter(Boolean)) combo.append(el('kbd', '', k));
  $('keyList').append(name, combo);
}

function render() {
  const prefs = loadPrefs();
  for (const r of document.querySelectorAll('input[name=search]')) r.checked = r.value === prefs.search;
  for (const r of document.querySelectorAll('input[name=startup]')) r.checked = r.value === prefs.startup;
  for (const box of document.querySelectorAll('[data-pref]')) box.checked = prefs[box.dataset.pref];
  for (const b of document.querySelectorAll('.accent')) b.classList.toggle('on', b.dataset.color === prefs.accent);
  document.body.classList.toggle('simple', prefs.simple);
  const off = $('offSites');
  off.replaceChildren();
  for (const site of prefs.off) {
    const row = el('div', 'option', site);
    const remove = el('button', 'btn', 'Turn Shields on');
    remove.onclick = () => { setPref('off', loadPrefs().off.filter((s) => s !== site)); render(); };
    row.append(remove);
    off.append(row);
  }
  if (!prefs.off.length) off.append(el('div', 'empty', 'Shields are on everywhere.'));

  const sites = $('sidebarSites');
  sites.replaceChildren();
  for (const site of loadSidebarSites()) {
    const row = el('div', 'option');
    const name = el('span', '', site.name || siteName(site.url));
    name.append(el('span', 'desc', site.url));
    const remove = el('button', 'btn');
    remove.innerHTML = `${onyxIcon('trash')}Remove`;
    remove.onclick = () => { saveSidebarSites(loadSidebarSites().filter((s) => s.url !== site.url)); render(); };
    row.append(name, remove);
    sites.append(row);
  }
}

$('addSite').onsubmit = (e) => {
  e.preventDefault();
  const url = toWebUrl($('siteUrl').value);
  if (!url) { $('siteUrl').focus(); $('siteUrl').select(); return; }
  if (!loadSidebarSites().some((s) => s.url === url)) saveSidebarSites([...loadSidebarSites(), { url, name: siteName(url) }]);
  $('siteUrl').value = '';
  render();
};
$('clearIcons').onclick = () => { if (confirm('Clear the saved icons of the sites you visited? They come back as you browse.')) onyxSend('icons-clear'); };

$('resetStats').onclick = () => { if (confirm('Reset the "blocked" counters on the new tab page to zero?')) onyxSend('stats-reset'); };
$('clearHistory').onclick = () => { if (confirm('Clear all browsing history? This can\'t be undone.')) onyxSend('history-clear'); };
$('clearData').onclick = () => { if (confirm('Clear all cookies and cached files? You will be signed out of websites.')) onyxSend('clear-site-data'); };
$('openNewTab').onclick = () => onyxSend('new');

window.onyxReceive = (kind, data) => {
  if (kind === 'about') $('version').textContent = `version ${data.version}`;
};
const chromium = navigator.userAgent.match(/Chrome\/([\d.]+)/);
$('engine').textContent = `Built in Rust on the Chromium Embedded Framework${chromium ? ` (Chromium ${chromium[1]})` : ''}. Ad blocking by Brave's adblock-rust with EasyList, EasyPrivacy and uBlock Origin filter lists.`;

// Highlight the section in view.
const links = [...document.querySelectorAll('nav a[href^="#"]')];
document.querySelector('main').addEventListener('scroll', () => {
  const sections = links.map((a) => document.querySelector(a.getAttribute('href')));
  const current = sections.filter((s) => s.getBoundingClientRect().top < 160).pop() || sections[0];
  for (const a of links) a.classList.toggle('on', a.getAttribute('href') === `#${current.id}`);
});

addEventListener('storage', render);
render();
onyxSend('data', 'about');
