// Onyx's own scriptlets: the small page scripts that filter rules like `example.com##+js(set, a.b, false)`
// call to defuse anti-adblock checks, popups and ad loaders. Written for Onyx, following the
// argument conventions of the uBlock Origin filter syntax so the bundled lists work.
//
// shields.rs splits this file at the `// @` lines:
//   // @helper <name>                        shared functions every scriptlet gets
//   // @scriptlet <name> [alias...] [trusted] one function; trusted ones only run from uBO's own lists
// Each scriptlet catches its own errors: one broken rule must not stop the others.

// @helper onyx-helpers.fn
function onyxMatcher(pattern) {
  let text = String(pattern ?? '');
  let not = false;
  if (text.startsWith('!')) { not = true; text = text.slice(1); }
  let test;
  if (text === '' || text === '*') {
    test = () => true;
  } else {
    const re = /^\/(.+)\/([imsu]*)$/.exec(text);
    if (re) {
      const regex = new RegExp(re[1], re[2]);
      test = (s) => regex.test(s);
    } else {
      test = (s) => s.includes(text);
    }
  }
  return (value) => test(String(value)) !== not;
}
function onyxMagic() {
  if (!window.__onyxMagic) {
    const magic = 'onyx' + Math.random().toString(36).slice(2);
    Object.defineProperty(window, '__onyxMagic', { value: magic });
    // Our own aborts shouldn't show up as page errors.
    window.addEventListener('error', (e) => { if (String(e.message).includes(magic)) e.preventDefault(); }, true);
  }
  return window.__onyxMagic;
}
function onyxConstant(raw) {
  const fns = {
    undefined: undefined, null: null, true: true, false: false, yes: true, no: false,
    emptyStr: '', "''": '', '': '',
    noopFunc: function () {}, trueFunc: function () { return true; }, falseFunc: function () { return false; },
    throwFunc: function () { throw new Error(); }, noopCallbackFunc: function () { return function () {}; },
    emptyObj: {}, '{}': {}, emptyArr: [], '[]': [], noopThisFunc: function () { return this; },
  };
  if (Object.prototype.hasOwnProperty.call(fns, raw)) return { ok: true, value: fns[raw] };
  if (/^-?\d+(\.\d+)?$/.test(raw) && Math.abs(Number(raw)) <= 0x7fff) return { ok: true, value: Number(raw) };
  return { ok: false };
}
// Walks "a.b.c" from window; waits (with a setter) for missing objects on the way, then calls install(owner, prop).
function onyxChain(chain, install) {
  const parts = String(chain).replace(/^window\./, '').split('.').filter(Boolean);
  if (!parts.length) return;
  const walk = (owner, i) => {
    const prop = parts[i];
    if (i === parts.length - 1) { install(owner, prop); return; }
    const desc = Object.getOwnPropertyDescriptor(owner, prop);
    let value = owner[prop];
    if (value !== null && (typeof value === 'object' || typeof value === 'function')) { walk(value, i + 1); return; }
    if (desc && desc.configurable === false) return;
    Object.defineProperty(owner, prop, {
      configurable: true,
      enumerable: true,
      get() { return value; },
      set(v) {
        value = v;
        if (v !== null && (typeof v === 'object' || typeof v === 'function')) walk(v, i + 1);
      },
    });
  };
  walk(window, 0);
}
// "url:/ads/ method:POST" or a bare pattern (matched against the URL).
function onyxProps(spec) {
  const rules = [];
  for (const part of String(spec ?? '').split(/\s+/).filter(Boolean)) {
    const at = part.indexOf(':');
    if (at > 0 && /^[a-zA-Z]+$/.test(part.slice(0, at))) rules.push([part.slice(0, at), onyxMatcher(part.slice(at + 1))]);
    else rules.push(['url', onyxMatcher(part)]);
  }
  return (details) => rules.length > 0 && rules.every(([key, match]) => details[key] !== undefined && match(details[key]));
}
function onyxDelay(spec) {
  let text = String(spec ?? '');
  if (text === '' || text === '*') return () => true;
  const not = text.startsWith('!');
  if (not) text = text.slice(1);
  const n = Number(text);
  return (delay) => ((Number(delay) || 0) === n) !== not;
}
function onyxWhenReady(fn) {
  fn();
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', fn, { once: true });
  window.addEventListener('load', fn, { once: true });
}

// @scriptlet set-constant.js set.js
function onyxSetConstant(chain = '', raw = '') {
  try {
    const constant = onyxConstant(raw);
    if (!chain || !constant.ok) return;
    onyxChain(chain, (owner, prop) => {
      const desc = Object.getOwnPropertyDescriptor(owner, prop);
      if (desc && desc.configurable === false) return;
      const value = constant.value;
      Object.defineProperty(owner, prop, { configurable: false, enumerable: true, get() { return value; }, set() {} });
    });
  } catch (e) {}
}

// @scriptlet abort-on-property-read.js aopr.js
function onyxAbortOnRead(chain = '') {
  try {
    if (!chain) return;
    const magic = onyxMagic();
    onyxChain(chain, (owner, prop) => {
      const desc = Object.getOwnPropertyDescriptor(owner, prop);
      if (desc && desc.configurable === false) return;
      Object.defineProperty(owner, prop, { configurable: true, get() { throw new ReferenceError(magic); }, set() {} });
    });
  } catch (e) {}
}

// @scriptlet abort-on-property-write.js aopw.js
function onyxAbortOnWrite(chain = '') {
  try {
    if (!chain) return;
    const magic = onyxMagic();
    onyxChain(chain, (owner, prop) => {
      const desc = Object.getOwnPropertyDescriptor(owner, prop);
      if (desc && desc.configurable === false) return;
      Object.defineProperty(owner, prop, { configurable: true, get() { return undefined; }, set() { throw new ReferenceError(magic); } });
    });
  } catch (e) {}
}

// @scriptlet abort-current-script.js acs.js abort-current-inline-script.js acis.js
function onyxAbortCurrentScript(chain = '', needle = '', context = '') {
  try {
    if (!chain) return;
    const magic = onyxMagic();
    const match = onyxMatcher(needle);
    const inContext = onyxMatcher(context);
    const self = document.currentScript;
    onyxChain(chain, (owner, prop) => {
      const desc = Object.getOwnPropertyDescriptor(owner, prop);
      if (desc && desc.configurable === false) return;
      let value = owner[prop];
      const check = () => {
        const script = document.currentScript;
        if (!(script instanceof HTMLScriptElement) || script === self) return;
        if (context !== '' && !inContext(script.src)) return;
        if (!match(script.src ? script.src + '\n' + script.text : script.text)) return;
        throw new ReferenceError(magic);
      };
      Object.defineProperty(owner, prop, {
        configurable: true,
        get() { check(); return desc && desc.get ? desc.get.call(this) : value; },
        set(v) { check(); if (desc && desc.set) desc.set.call(this, v); else value = v; },
      });
    });
  } catch (e) {}
}

// @scriptlet abort-on-stack-trace.js aost.js
function onyxAbortOnStackTrace(chain = '', needle = '') {
  try {
    if (!chain) return;
    const magic = onyxMagic();
    const match = onyxMatcher(needle);
    onyxChain(chain, (owner, prop) => {
      const desc = Object.getOwnPropertyDescriptor(owner, prop);
      if (desc && desc.configurable === false) return;
      let value = owner[prop];
      const check = () => {
        let stack = new Error().stack || '';
        // Filters call scripts written into the page itself "inlineScript".
        if (stack.includes(location.href.split('#')[0] + ':')) stack += '\ninlineScript';
        if (match(stack)) throw new ReferenceError(magic);
      };
      Object.defineProperty(owner, prop, {
        configurable: true,
        get() { check(); return desc && desc.get ? desc.get.call(this) : value; },
        set(v) { check(); if (desc && desc.set) desc.set.call(this, v); else value = v; },
      });
    });
  } catch (e) {}
}

// @scriptlet no-setTimeout-if.js nostif.js prevent-setTimeout.js setTimeout-defuser.js
function onyxNoSetTimeout(needle = '', delay = '') {
  try {
    if (needle === '' && delay === '') return;
    const match = onyxMatcher(needle);
    const delayOk = onyxDelay(delay);
    window.setTimeout = new Proxy(window.setTimeout, {
      apply(target, thisArg, args) {
        const [fn, ms] = args;
        if (match(String(fn)) && delayOk(ms)) return Reflect.apply(target, thisArg, [function () {}, ms]);
        return Reflect.apply(target, thisArg, args);
      },
    });
  } catch (e) {}
}

// @scriptlet no-setInterval-if.js nosiif.js prevent-setInterval.js setInterval-defuser.js
function onyxNoSetInterval(needle = '', delay = '') {
  try {
    if (needle === '' && delay === '') return;
    const match = onyxMatcher(needle);
    const delayOk = onyxDelay(delay);
    window.setInterval = new Proxy(window.setInterval, {
      apply(target, thisArg, args) {
        const [fn, ms] = args;
        if (match(String(fn)) && delayOk(ms)) return Reflect.apply(target, thisArg, [function () {}, ms]);
        return Reflect.apply(target, thisArg, args);
      },
    });
  } catch (e) {}
}

// @scriptlet nano-setTimeout-booster.js nano-stb.js
function onyxBoostTimeout(needle = '', delay = '1000', boost = '0.05') {
  try {
    const match = onyxMatcher(needle);
    const wanted = delay === '*' ? null : Number(delay) || 1000;
    const factor = Math.min(50, Math.max(0.001, Number(boost) || 0.05));
    window.setTimeout = new Proxy(window.setTimeout, {
      apply(target, thisArg, args) {
        if ((wanted === null || Number(args[1]) === wanted) && match(String(args[0]))) args[1] = (Number(args[1]) || 0) * factor;
        return Reflect.apply(target, thisArg, args);
      },
    });
  } catch (e) {}
}

// @scriptlet nano-setInterval-booster.js nano-sib.js
function onyxBoostInterval(needle = '', delay = '1000', boost = '0.05') {
  try {
    const match = onyxMatcher(needle);
    const wanted = delay === '*' ? null : Number(delay) || 1000;
    const factor = Math.min(50, Math.max(0.001, Number(boost) || 0.05));
    window.setInterval = new Proxy(window.setInterval, {
      apply(target, thisArg, args) {
        if ((wanted === null || Number(args[1]) === wanted) && match(String(args[0]))) args[1] = (Number(args[1]) || 0) * factor;
        return Reflect.apply(target, thisArg, args);
      },
    });
  } catch (e) {}
}

// @scriptlet addEventListener-defuser.js aeld.js prevent-addEventListener.js
function onyxNoListener(type = '', needle = '') {
  try {
    if (type === '' && needle === '') return;
    const typeOk = onyxMatcher(type);
    const match = onyxMatcher(needle);
    EventTarget.prototype.addEventListener = new Proxy(EventTarget.prototype.addEventListener, {
      apply(target, thisArg, args) {
        const [kind, handler] = args;
        let text = '';
        try { text = String(typeof handler === 'function' ? handler : handler && handler.handleEvent); } catch (e) {}
        if (typeOk(kind) && match(text)) return undefined;
        return Reflect.apply(target, thisArg, args);
      },
    });
  } catch (e) {}
}

// @scriptlet no-fetch-if.js prevent-fetch.js
function onyxNoFetch(spec = '', body = '') {
  try {
    if (spec === '' || typeof fetch !== 'function') return;
    const matches = onyxProps(spec);
    const text = body === 'emptyObj' ? '{}' : body === 'emptyArr' ? '[]' : '';
    window.fetch = new Proxy(window.fetch, {
      apply(target, thisArg, args) {
        const [input, init] = args;
        const details = { url: String(input instanceof Request ? input.url : input), method: 'GET' };
        if (input instanceof Request) Object.assign(details, { method: input.method, mode: input.mode });
        if (init && typeof init === 'object') {
          for (const key of ['method', 'mode', 'credentials', 'cache', 'body']) if (init[key] !== undefined) details[key] = String(init[key]);
        }
        if (!matches(details)) return Reflect.apply(target, thisArg, args);
        const response = new Response(text, { status: 200, statusText: 'OK', headers: { 'Content-Type': 'text/plain' } });
        Object.defineProperty(response, 'url', { value: details.url });
        return Promise.resolve(response);
      },
    });
  } catch (e) {}
}

// @scriptlet no-xhr-if.js prevent-xhr.js
function onyxNoXhr(spec = '') {
  try {
    if (spec === '') return;
    const matches = onyxProps(spec);
    const fake = new WeakMap();
    const proto = XMLHttpRequest.prototype;
    proto.open = new Proxy(proto.open, {
      apply(target, thisArg, args) {
        const details = { method: String(args[0]).toUpperCase(), url: String(args[1]) };
        if (matches(details)) fake.set(thisArg, details); else fake.delete(thisArg);
        return Reflect.apply(target, thisArg, args);
      },
    });
    proto.send = new Proxy(proto.send, {
      apply(target, thisArg, args) {
        const details = fake.get(thisArg);
        if (!details) return Reflect.apply(target, thisArg, args);
        const json = thisArg.responseType === 'json';
        Object.defineProperties(thisArg, {
          readyState: { value: 4 }, status: { value: 200 }, statusText: { value: 'OK' }, responseURL: { value: details.url },
          response: { value: json ? null : '' }, responseText: { value: '' },
        });
        setTimeout(() => {
          for (const type of ['readystatechange', 'load', 'loadend']) thisArg.dispatchEvent(new Event(type));
        }, 1);
        return undefined;
      },
    });
  } catch (e) {}
}

// @scriptlet window.open-defuser.js nowoif.js prevent-window-open.js
function onyxNoPopup(needle = '', delay = '') {
  try {
    const match = onyxMatcher(needle);
    window.open = new Proxy(window.open, {
      apply(target, thisArg, args) {
        const url = String(args[0] ?? '');
        if (!match(url)) return Reflect.apply(target, thisArg, args);
        // A stand-in window, so pages that check the result don't notice.
        const stand = { closed: false, opener: window, name: String(args[1] ?? ''), location: { href: url } };
        for (const name of ['close', 'focus', 'blur', 'postMessage', 'moveTo', 'resizeTo', 'print']) stand[name] = function () {};
        stand.close = function () { stand.closed = true; };
        return stand;
      },
    });
  } catch (e) {}
}

// @scriptlet remove-node-text.js rmnt.js
function onyxRemoveNodeText(nodeName = '', needle = '') {
  try {
    if (nodeName === '' || needle === '') return;
    const nameOk = onyxMatcher(/^[\w#-]+$/.test(nodeName) ? `/^${nodeName}$/i` : nodeName);
    const match = onyxMatcher(needle);
    const clean = (node) => {
      if (nameOk(node.nodeName) && match(node.textContent)) node.textContent = '';
    };
    const observer = new MutationObserver((records) => {
      for (const record of records) for (const node of record.addedNodes) clean(node);
    });
    observer.observe(document, { childList: true, subtree: true });
    document.querySelectorAll('*').forEach((el) => el.childNodes.forEach(clean));
    window.addEventListener('load', () => observer.disconnect(), { once: true });
  } catch (e) {}
}

// @scriptlet replace-node-text.js rpnt.js trusted-replace-node-text.js trusted-rpnt.js trusted
function onyxReplaceNodeText(nodeName = '', pattern = '', replacement = '') {
  try {
    if (nodeName === '' || pattern === '') return;
    const nameOk = onyxMatcher(/^[\w#-]+$/.test(nodeName) ? `/^${nodeName}$/i` : nodeName);
    const re = /^\/(.+)\/([gimsu]*)$/.exec(pattern);
    const regex = re ? new RegExp(re[1], re[2].includes('g') ? re[2] : re[2] + 'g') : null;
    const swap = (node) => {
      if (!nameOk(node.nodeName)) return;
      const text = node.textContent;
      const next = regex ? text.replace(regex, replacement) : text.split(pattern).join(replacement);
      if (next !== text) node.textContent = next;
    };
    const observer = new MutationObserver((records) => {
      for (const record of records) for (const node of record.addedNodes) swap(node);
    });
    observer.observe(document, { childList: true, subtree: true });
    window.addEventListener('load', () => observer.disconnect(), { once: true });
  } catch (e) {}
}

// @scriptlet noeval-if.js prevent-eval-if.js
function onyxNoEvalIf(needle = '') {
  try {
    const match = onyxMatcher(needle);
    window.eval = new Proxy(window.eval, {
      apply(target, thisArg, args) {
        if (match(String(args[0]))) return undefined;
        return Reflect.apply(target, thisArg, args);
      },
    });
  } catch (e) {}
}

// @scriptlet noeval.js silent-noeval.js
function onyxNoEval() {
  try {
    window.eval = new Proxy(window.eval, { apply() { return undefined; } });
  } catch (e) {}
}

// @scriptlet json-prune.js
function onyxJsonPrune(prune = '', needed = '') {
  try {
    if (prune === '') return;
    const toRemove = prune.split(/\s+/).filter(Boolean);
    const toFind = needed.split(/\s+/).filter(Boolean);
    // "a.b", "a.[].b" (every array item), "a.*.b" (every key).
    const visit = (obj, path, action) => {
      const [head, ...rest] = path;
      if (obj === null || typeof obj !== 'object') return false;
      if (head === '[]' || head === '*') {
        let hit = false;
        for (const key of Object.keys(obj)) hit = (rest.length ? visit(obj[key], rest, action) : action(obj, key)) || hit;
        return hit;
      }
      if (!(head in obj)) return false;
      return rest.length ? visit(obj[head], rest, action) : action(obj, head);
    };
    const prunes = (data) => {
      if (toFind.length && !toFind.every((p) => visit(data, p.split('.'), () => true))) return data;
      for (const p of toRemove) visit(data, p.split('.'), (owner, key) => { delete owner[key]; return true; });
      return data;
    };
    JSON.parse = new Proxy(JSON.parse, { apply(target, thisArg, args) { return prunes(Reflect.apply(target, thisArg, args)); } });
    Response.prototype.json = new Proxy(Response.prototype.json, {
      apply(target, thisArg, args) { return Reflect.apply(target, thisArg, args).then(prunes); },
    });
  } catch (e) {}
}

// @scriptlet remove-attr.js ra.js
function onyxRemoveAttr(attrs = '', selector = '', behavior = '') {
  try {
    const names = attrs.split(/\s*\|\s*/).filter(Boolean);
    if (!names.length) return;
    const query = selector || names.map((n) => `[${CSS.escape(n)}]`).join(',');
    const run = () => {
      try { document.querySelectorAll(query).forEach((el) => names.forEach((n) => el.removeAttribute(n))); } catch (e) {}
    };
    onyxWhenReady(run);
    if (behavior.includes('stay')) new MutationObserver(run).observe(document, { childList: true, subtree: true, attributes: true });
  } catch (e) {}
}

// @scriptlet remove-class.js rc.js
function onyxRemoveClass(classes = '', selector = '', behavior = '') {
  try {
    const names = classes.split(/\s*\|\s*/).filter(Boolean);
    if (!names.length) return;
    const query = selector || names.map((n) => `.${CSS.escape(n)}`).join(',');
    const run = () => {
      try { document.querySelectorAll(query).forEach((el) => el.classList.remove(...names)); } catch (e) {}
    };
    onyxWhenReady(run);
    if (behavior.includes('stay')) new MutationObserver(run).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
  } catch (e) {}
}

// @scriptlet set-cookie.js
function onyxSetCookie(name = '', value = '', path = '') {
  try {
    const safe = ['true', 'false', 'yes', 'no', 'ok', 'on', 'off', 'accept', 'accepted', 'reject', 'rejected', 'allow', 'allowed', 'deny', 'denied', 'necessary', 'required', 'hide', 'hidden', 'essential', 'nonessential', 'checked', 'unchecked', 'dismiss', 'dismissed', ''];
    if (!name || !(safe.includes(value.toLowerCase()) || /^\d{1,15}$/.test(value))) return;
    if (document.cookie.split('; ').includes(`${encodeURIComponent(name)}=${encodeURIComponent(value)}`)) return;
    document.cookie = `${encodeURIComponent(name)}=${encodeURIComponent(value)}; path=${path === 'none' ? location.pathname : '/'}; max-age=31536000`;
  } catch (e) {}
}

// @scriptlet trusted-set-cookie.js trusted
function onyxTrustedSetCookie(name = '', value = '', offset = '', path = '') {
  try {
    if (!name) return;
    const text = value.replace('$now$', String(Date.now())).replace('$currentDate$', new Date().toUTCString());
    let expires = '';
    if (offset === '1day') expires = '; max-age=86400';
    else if (offset === '1year') expires = '; max-age=31536000';
    else if (/^\d+$/.test(offset)) expires = `; max-age=${offset}`;
    document.cookie = `${name}=${text}; path=${path === 'none' ? location.pathname : '/'}${expires}`;
  } catch (e) {}
}

// @scriptlet remove-cookie.js cookie-remover.js
function onyxRemoveCookie(needle = '') {
  try {
    const match = onyxMatcher(needle);
    const remove = () => {
      for (const pair of document.cookie.split(';')) {
        const name = pair.split('=')[0].trim();
        if (!name || !match(name)) continue;
        const host = location.hostname;
        for (const domain of ['', host, '.' + host, '.' + host.split('.').slice(-2).join('.')]) {
          document.cookie = `${name}=; max-age=0; path=/${domain ? '; domain=' + domain : ''}`;
        }
      }
    };
    remove();
    window.addEventListener('beforeunload', remove);
  } catch (e) {}
}

// @scriptlet set-local-storage-item.js
function onyxSetLocalItem(key = '', value = '') {
  try { onyxStorageItem(localStorage, key, value, false); } catch (e) {}
}

// @scriptlet set-session-storage-item.js
function onyxSetSessionItem(key = '', value = '') {
  try { onyxStorageItem(sessionStorage, key, value, false); } catch (e) {}
}

// @scriptlet trusted-set-local-storage-item.js trusted
function onyxTrustedLocalItem(key = '', value = '') {
  try { onyxStorageItem(localStorage, key, value, true); } catch (e) {}
}

// @scriptlet trusted-set-session-storage-item.js trusted
function onyxTrustedSessionItem(key = '', value = '') {
  try { onyxStorageItem(sessionStorage, key, value, true); } catch (e) {}
}

// @helper onyx-storage.fn
function onyxStorageItem(storage, key, value, trusted) {
  if (!key) return;
  if (value === '$remove$') { storage.removeItem(key); return; }
  const safe = { undefined: 'undefined', false: 'false', true: 'true', null: 'null', emptyArr: '[]', emptyObj: '{}', '': '', yes: 'yes', no: 'no', on: 'on', off: 'off', accept: 'accept', accepted: 'accepted', reject: 'reject', rejected: 'rejected' };
  let text;
  if (trusted) text = value.replace('$now$', String(Date.now())).replace('$currentDate$', new Date().toISOString());
  else if (Object.prototype.hasOwnProperty.call(safe, value)) text = safe[value];
  else if (/^\d{1,8}$/.test(value)) text = value;
  else return;
  storage.setItem(key, text);
}

// @scriptlet trusted-click-element.js trusted
function onyxClickElement(selectors = '', extra = '', delay = '') {
  try {
    const list = selectors.split(/\s*,\s+/).filter(Boolean);
    if (!list.length) return;
    const wait = Math.min(10000, Math.max(0, Number(delay) || 0));
    const deadline = Date.now() + 10000;
    let next = 0;
    const tick = () => {
      if (next >= list.length || Date.now() > deadline) { observer.disconnect(); return; }
      const el = document.querySelector(list[next]);
      if (!el) return;
      next += 1;
      setTimeout(() => { try { el.click(); } catch (e) {} tick(); }, wait);
    };
    const observer = new MutationObserver(tick);
    observer.observe(document, { childList: true, subtree: true });
    onyxWhenReady(tick);
  } catch (e) {}
}

// @scriptlet nowebrtc.js
function onyxNoWebRtc() {
  try {
    const Fake = function () {
      return {
        close() {}, createDataChannel() { return { close() {} }; }, createOffer() { return Promise.resolve({}); },
        setLocalDescription() { return Promise.resolve(); }, setRemoteDescription() { return Promise.resolve(); },
        addEventListener() {}, removeEventListener() {}, addIceCandidate() { return Promise.resolve(); },
      };
    };
    for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection']) if (window[name]) window[name] = Fake;
  } catch (e) {}
}
