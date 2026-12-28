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
  ['New tab', 'Ctrl+T'], ['New private tab', 'Ctrl+Shift+N'], ['New instance (own logins, own proxy)', 'Ctrl+Alt+Q'], ['Close tab', 'Ctrl+W'], ['Reopen closed tab', 'Ctrl+Shift+T'], ['Search tabs', 'Ctrl+Shift+A'], ['Commands', 'Ctrl+K'], ['Find in all tabs', 'Ctrl+Shift+F'], ['Panic: close and wipe this session', 'Ctrl+Alt+Shift+X'], ['Reader view', 'F9'], ['Screenshot of the page', 'Ctrl+Shift+S'],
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
$('googleImport').onclick = () => onyxSend('google-import');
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
$('makeDefault').onclick = () => onyxSend('set-default');
$('newInstance').onclick = () => onyxSend('new-instance');
$('saveProxies').onclick = () => onyxSend('set-proxies', $('proxies').value);
// shortcut: macOS isn't supported yet (default_browser.rs).
$('defaultRow').hidden = navigator.userAgent.includes('Mac');

// ---------- Passwords: the browser sends sites and usernames; a password only on Show or Copy ----------
let vault = { logins: [], never: [] };
const revealed = new Map();
let wantCopy = null;
let copyRow = null;

function renderPasswords() {
  const query = $('pwSearch').value.trim().toLowerCase();
  const list = $('pwList');
  list.replaceChildren();
  const shownLogins = vault.logins.filter((l) => !query || `${l.origin} ${l.username}`.toLowerCase().includes(query));
  for (const login of shownLogins) {
    const row = el('div', 'login');
    const site = el('span', 'site');
    site.append(el('span', '', siteName(login.origin)));
    site.title = login.origin;
    const user = el('span', '', login.username || '(no username)');
    const secret = el('span', 'secret', revealed.has(login.id) ? revealed.get(login.id) : '••••••••');
    const actions = el('span', 'actions');
    const show = el('button', 'btn', revealed.has(login.id) ? 'Hide' : 'Show');
    show.onclick = () => {
      if (revealed.has(login.id)) { revealed.delete(login.id); renderPasswords(); } else onyxSend('password-reveal', login.id);
    };
    const copy = el('button', 'btn');
    copy.innerHTML = `${onyxIcon('copy')}Copy`;
    copy.title = 'Copy password';
    copy.onclick = () => { wantCopy = login.id; copyRow = row; onyxSend('password-reveal', login.id); };
    const remove = el('button', 'btn');
    remove.innerHTML = onyxIcon('trash');
    remove.title = 'Delete';
    remove.ariaLabel = `Delete the password for ${login.username} on ${siteName(login.origin)}`;
    remove.onclick = () => {
      if (!confirm(`Delete the saved password for ${login.username || 'this login'} on ${siteName(login.origin)}?`)) return;
      onyxSend('password-delete', login.id);
      onyxSend('data', 'passwords');
    };
    actions.append(show, copy, remove);
    row.append(site, user, secret, actions);
    list.append(row);
  }
  if (!shownLogins.length) list.append(el('div', 'empty', query ? 'No saved passwords match.' : 'No saved passwords yet. Sign in to a site and Onyx offers to save it.'));
  const never = $('pwNever');
  never.replaceChildren();
  for (const origin of vault.never) {
    const row = el('div', 'option', siteName(origin));
    const remove = el('button', 'btn', 'Remove');
    remove.onclick = () => { onyxSend('password-never-remove', origin); onyxSend('data', 'passwords'); };
    row.append(remove);
    never.append(row);
  }
  if (!vault.never.length) never.append(el('div', 'empty', 'Sites where you choose "Never for this site" show up here.'));
}
$('pwSearch').oninput = renderPasswords;

function copyText(text) {
  const area = el('textarea');
  area.value = text;
  document.body.append(area);
  area.select();
  document.execCommand('copy');
  area.remove();
}

// ---------- Updates ----------
let current = null;
async function showUpdate(force) {
  const status = $('updateStatus');
  if (!force && !loadPrefs().updates) { status.textContent = 'Automatic update checks are off.'; return; }
  status.textContent = 'Checking for updates…';
  const latest = await latestRelease(force);
  status.replaceChildren();
  if (!latest) { status.textContent = 'Onyx couldn\'t reach GitHub to check for updates.'; return; }
  if (!newerVersion(latest.version, current)) { status.textContent = `Onyx is up to date (${current}).`; return; }
  status.append(`Onyx ${latest.version} is available. `);
  const link = el('button', 'btn primary', 'Download');
  link.onclick = () => onyxSend('go-url', latest.url);
  status.append(link);
}
$('checkUpdate').onclick = () => current && showUpdate(true);

window.onyxReceive = (kind, data) => {
  if (kind === 'about') { $('version').textContent = `version ${data.version}`; current = data.version; showUpdate(false); }
  if (kind === 'passwords') { vault = data; renderPasswords(); }
  if (kind === 'drm') $('drm').checked = data;
  if (kind === 'rules') {
    $('rules').value = data.sites.join('\n');
    $('rulesStatus').textContent = data.saved ? `${data.sites.length} saved. They apply now.` : '';
  }
  if (kind === 'instance-names') $('instanceNames').value = data.join('\n');
  if (kind === 'extensions') {
    $('extensionFolders').value = data.folders.join('\n');
    $('extensionStatus').textContent = data.bad.length ? `Not saved: ${data.bad.join('; ')}`
      : data.saved ? 'Saved. Restart Onyx to load them.' : data.folders.length ? `${data.folders.length} loaded at start.` : '';
  }
  if (kind === 'breach') {
    const site = (s) => s.replace(/^https?:\/\//, '');
    const failed = data.failed ? ` ${data.failed} could not be checked (no connection to the service). Try again later.` : '';
    $('breachStatus').textContent = !data.checked ? 'No saved passwords to check.'
      : data.failed >= data.checked ? 'Couldn\'t reach haveibeenpwned.com, so nothing was checked. Try again later.'
      : data.leaked.length
        ? `Found in known leaks, change these: ${data.leaked.map((l) => `${site(l.site)}${l.user ? ` (${l.user})` : ''}, seen ${l.seen.toLocaleString()} times`).join('; ')}.${failed}`
        : `Checked ${data.checked - data.failed} saved ${data.checked - data.failed === 1 ? 'password' : 'passwords'}: none found in known leaks.${failed}`;
  }
  if (kind === 'proxy-test') {
    $('proxyStatus').textContent = data.length
      ? data.map((p) => `${p.proxy.replace(/^.*@/, '').replace(/^\w+:\/\//, '')}: ${p.ok ? `answers in ${p.ms} ms` : `can't connect (${p.error})`}`).join(' · ')
      : 'No proxies saved yet.';
  }
  if (kind === 'permissions') {
    $('sitePermissions').replaceChildren(...data.map(({ site, list }) => {
      const row = el('div', 'option');
      const text = el('span', '', site.replace(/^https?:\/\//, ''));
      text.append(el('span', 'desc', list.map((p) => `${p.allowed ? 'Allowed' : 'Blocked'}: ${p.wants.join(', ')}`).join(' · ')));
      const forget = el('button', 'btn', 'Forget');
      forget.onclick = () => onyxSend('permission-forget', site);
      row.append(text, forget);
      return row;
    }));
  }
  if (kind === 'proxies') {
    $('proxies').value = data.proxies.join('\n');
    $('proxyStatus').textContent = data.bad.length ? `Not saved: ${data.bad.join(', ')}`
      : data.proxies.length ? `${data.proxies.length} saved. New instances use them; open ones keep theirs.` : 'No proxies: instances share your IP address.';
  }
  if (kind === 'password') {
    if (data.password == null) { alert('Onyx couldn\'t unlock this password.'); return; }
    if (wantCopy === data.id) {
      wantCopy = null;
      copyText(data.password);
      const button = [...document.querySelectorAll('#pwList .btn')].find((b) => b.title === 'Copy password' && b.closest('.login') === copyRow);
      if (button) { button.textContent = 'Copied'; setTimeout(renderPasswords, 1500); }
      return;
    } else {
      revealed.set(data.id, data.password);
      setTimeout(() => { revealed.delete(data.id); renderPasswords(); }, 30000); // hide again after 30 s
    }
    renderPasswords();
  }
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
onyxSend('data', 'passwords');
onyxSend('data', 'proxies');
onyxSend('data', 'permissions');
// shortcut: gestures are Windows only (page.js says why).
$('gesturesRow').hidden = !navigator.userAgent.includes('Windows');
$('doh').value = loadPrefs().doh;
$('doh').onchange = () => { setPref('doh', $('doh').value); onyxSend('prefs', JSON.stringify(loadPrefs())); };
$('saveRules').onclick = () => onyxSend('set-rules', $('rules').value);
$('saveNames').onclick = () => onyxSend('set-instance-names', $('instanceNames').value);
onyxSend('data', 'rules');
onyxSend('data', 'instance-names');
$('drm').onchange = () => onyxSend('set-drm', $('drm').checked ? '1' : '0');
$('saveExtensions').onclick = () => onyxSend('set-extensions', $('extensionFolders').value);
onyxSend('data', 'drm');
onyxSend('data', 'extensions');

// ---------- Backup: Onyx's own settings (local storage), AES-GCM with a key made from the password ----------
const backupKey = async (password, salt) => crypto.subtle.deriveKey(
  { name: 'PBKDF2', salt, iterations: 310000, hash: 'SHA-256' },
  await crypto.subtle.importKey('raw', new TextEncoder().encode(password), 'PBKDF2', false, ['deriveKey']),
  { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
const b64 = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes)));
const unb64 = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
$('backupSave').onclick = async () => {
  const password = $('backupPassword').value;
  if (password.length < 8) { alert('Choose a backup password of at least 8 characters first.'); return; }
  const data = {};
  for (let i = 0; i < localStorage.length; i++) {
    const key = localStorage.key(i);
    if (key.startsWith('onyx-') && key !== 'onyx-background' && key !== 'onyx-update') data[key] = localStorage.getItem(key);
  }
  const salt = crypto.getRandomValues(new Uint8Array(16));
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const sealed = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, await backupKey(password, salt), new TextEncoder().encode(JSON.stringify(data)));
  const file = JSON.stringify({ onyxBackup: 1, salt: b64(salt), iv: b64(iv), data: b64(sealed) });
  const link = Object.assign(document.createElement('a'), { href: URL.createObjectURL(new Blob([file], { type: 'application/octet-stream' })), download: 'onyx.onyxbackup' });
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10000);
};
$('backupLoad').onclick = () => {
  if (!$('backupPassword').value) { alert('Type the backup\'s password first.'); return; }
  $('backupFile').click();
};
$('backupFile').onchange = async () => {
  const picked = $('backupFile').files[0];
  $('backupFile').value = '';
  if (!picked) return;
  try {
    const file = JSON.parse(await picked.text());
    const opened = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: unb64(file.iv) }, await backupKey($('backupPassword').value, unb64(file.salt)), unb64(file.data));
    const data = JSON.parse(new TextDecoder().decode(opened));
    if (!confirm('Replace this Onyx\'s bookmarks and settings with the backup?')) return;
    for (const [key, value] of Object.entries(data)) if (key.startsWith('onyx-') && typeof value === 'string') localStorage.setItem(key, value);
    location.reload();
  } catch {
    alert('That file could not be opened: wrong password, or not an Onyx backup.');
  }
};
$('breachCheck').onclick = () => { $('breachStatus').textContent = 'Checking…'; onyxSend('breach-check'); };
$('testProxies').onclick = () => { $('proxyStatus').textContent = 'Testing…'; onyxSend('test-proxies'); };
document.querySelector('[data-pref="updates"]').addEventListener('change', () => current && showUpdate(false));
