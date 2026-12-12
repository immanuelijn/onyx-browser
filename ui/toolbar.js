// TP toolbar. Talks to the Rust side with console.log("tp:<command> <arg>");
// Rust calls tp.render(state), tp.toast(text) and tp.focusAddress().
const send = (cmd, arg = '') => console.log(`tp:${cmd} ${arg}`.trim());
const $ = (id) => document.getElementById(id);
const address = $('address');
let state = { tabs: [], active: 0 };
let editing = false;
let shownTab = null; // tab whose URL the address bar shows

const closeIcon = '<svg viewBox="0 0 16 16" style="width:12px;height:12px"><path d="M4 4l8 8M12 4l-8 8"/></svg>';
const restoreIcon = '<svg viewBox="0 0 16 16"><rect x="3.5" y="5.5" width="7" height="7" rx="1.2"/><path d="M6 5.5V4.5a1 1 0 0 1 1-1h4.5a1 1 0 0 1 1 1V9a1 1 0 0 1-1 1h-1"/></svg>';
const maxIcon = $('max').innerHTML;

window.tp = {
  render(next) {
    state = next;
    const tabs = $('tabs');
    tabs.replaceChildren(...state.tabs.map(renderTab));
    const active = state.tabs.find((t) => t.id === state.active);
    // Keep what the user is typing, unless they switched to another tab.
    if (active && (!editing || active.id !== shownTab)) {
      address.value = active.url;
      shownTab = active.id;
    }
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

function renderTab(tab) {
  const el = document.createElement('div');
  el.className = 'tab' + (tab.id === state.active ? ' active' : '');
  el.setAttribute('role', 'tab');
  el.setAttribute('aria-selected', tab.id === state.active);
  el.title = tab.title;
  if (tab.loading) {
    const spin = document.createElement('div');
    spin.className = 'spinner';
    el.append(spin);
  } else {
    const icon = document.createElement('img');
    icon.className = 'icon';
    icon.alt = '';
    if (tab.favicon) icon.src = tab.favicon;
    else icon.style.background = 'rgba(255,255,255,.12)';
    icon.onerror = () => { icon.removeAttribute('src'); icon.style.background = 'rgba(255,255,255,.12)'; };
    el.append(icon);
  }
  const title = document.createElement('span');
  title.className = 'title';
  title.textContent = tab.title || tab.url || 'New Tab';
  const x = document.createElement('button');
  x.className = 'x';
  x.innerHTML = closeIcon;
  x.setAttribute('aria-label', 'Close tab');
  x.onclick = (e) => { e.stopPropagation(); send('close', tab.id); };
  el.append(title, x);
  el.onmousedown = (e) => {
    if (e.button === 1) { e.preventDefault(); send('close', tab.id); } // middle click closes
    else if (e.button === 0) send('activate', tab.id);
  };
  return el;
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
