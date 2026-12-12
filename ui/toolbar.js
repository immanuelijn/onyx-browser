// TP toolbar. Talks to the Rust side with console.log("tp:<command> <arg>");
// Rust calls tp.render(state), tp.toast(text) and tp.focusAddress().
const send = (cmd, arg = '') => console.log(`tp:${cmd} ${arg}`.trim());
const $ = (id) => document.getElementById(id);
const address = $('address');
const tabsBox = $('tabs');
const tabEls = new Map(); // tab id -> element, reused across renders so clicks and animations survive
let state = { tabs: [], active: 0 };
let editing = false;
let shownTab = null; // tab whose URL the address bar shows

const icon = (path, size = 16) => `<svg viewBox="0 0 16 16" style="width:${size}px;height:${size}px">${path}</svg>`;
const maxIcon = $('max').innerHTML;
const restoreIcon = icon('<rect x="3.5" y="5.5" width="7" height="7" rx="1.2"/><path d="M6 5.5V4.5a1 1 0 0 1 1-1h4.5a1 1 0 0 1 1 1V9a1 1 0 0 1-1 1h-1"/>');

window.tp = {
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
      if (slot !== el) tabsBox.insertBefore(el, slot || null);
    });

    const active = state.tabs.find((t) => t.id === state.active);
    // Keep what the user is typing, unless they switched to another tab.
    if (active && (!editing || active.id !== shownTab)) {
      address.value = active.url;
      shownTab = active.id;
    }
    $('secure').classList.toggle('on', Boolean(active && active.url.startsWith('https://')));
    $('back').disabled = !state.canBack;
    $('forward').disabled = !state.canForward;
    $('max').innerHTML = state.maximized ? restoreIcon : maxIcon;
    $('max').title = state.maximized ? 'Restore' : 'Maximize';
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
};

function createTab(id) {
  const el = document.createElement('div');
  el.className = 'tab';
  el.setAttribute('role', 'tab');
  el.innerHTML = `<span class="lead"><img class="icon" alt=""><span class="spinner"></span></span><span class="title"></span>
    <button class="x" aria-label="Close tab">${icon('<path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/>', 12)}</button>`;
  const img = el.querySelector('img');
  img.onerror = () => img.removeAttribute('src');
  // Left click activates; the close button and middle click close. mousedown on ✕ must not activate:
  // that re-render used to swallow the click, so tabs could not be closed.
  el.addEventListener('mousedown', (e) => {
    if (e.button === 1) e.preventDefault(); // no autoscroll cursor
    if (e.button === 0 && !e.target.closest('.x')) send('activate', id);
  });
  el.addEventListener('auxclick', (e) => { if (e.button === 1) send('close', id); });
  el.querySelector('.x').addEventListener('click', (e) => { e.stopPropagation(); send('close', id); });
  return el;
}

function updateTab(el, tab) {
  el.classList.toggle('active', tab.id === state.active);
  el.classList.toggle('loading', tab.loading);
  el.setAttribute('aria-selected', tab.id === state.active);
  const title = tab.title || tab.url || 'New Tab';
  const titleEl = el.querySelector('.title');
  if (titleEl.textContent !== title) titleEl.textContent = el.title = title;
  const img = el.querySelector('img');
  if (tab.favicon) { if (img.getAttribute('src') !== tab.favicon) img.src = tab.favicon; }
  else img.removeAttribute('src');
}

function closeAnimation(el) {
  el.classList.add('closing');
  el.addEventListener('transitionend', () => el.remove(), { once: true });
  setTimeout(() => el.remove(), 300); // in case transitions are off (reduced motion)
}

for (const id of ['new', 'back', 'forward', 'reload', 'devtools', 'min', 'max', 'closewin']) {
  $(id).onclick = () => send(id);
}
document.querySelector('.strip').ondblclick = (e) => {
  if (e.target.closest('.tab, button')) return;
  send('max');
};

address.onfocus = () => { editing = true; address.select(); };
address.onblur = () => {
  editing = false;
  const active = state.tabs.find((t) => t.id === state.active);
  if (active) address.value = active.url;
};
address.onkeydown = (e) => {
  if (e.key === 'Enter' && address.value.trim()) {
    send('go', address.value.trim());
    address.blur();
  } else if (e.key === 'Escape') {
    address.blur();
  }
};

send('ready');
