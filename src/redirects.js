// Onyx's stand-ins for ad and tracker scripts. Filter rules with `$redirect=<name>` get one of these
// instead of a blocked request: the page finds the object it expects (googletag, adsbygoogle, ga...)
// and carries on, instead of noticing the block and showing an "ad blocker detected" wall.
// Written for Onyx. shields.rs splits this file at the `// @redirect <name> [alias...]` lines.

// @redirect noop.js noopjs abp-resource:blank-js
(function () {})();

// @redirect googlesyndication_adsbygoogle.js googlesyndication.com/adsbygoogle.js googlesyndication-adsbygoogle
(function () {
  const queue = window.adsbygoogle;
  const ads = { loaded: true, push() { fill(); } };
  window.adsbygoogle = ads;
  // Pages check that their ad slots were "filled": mark them, with an empty frame inside.
  function fill() {
    for (const slot of document.querySelectorAll('ins.adsbygoogle:not([data-adsbygoogle-status])')) {
      slot.setAttribute('data-adsbygoogle-status', 'done');
      slot.setAttribute('data-ad-status', 'filled');
      const frame = document.createElement('iframe');
      frame.style.cssText = 'border:0;width:0;height:0;display:none';
      slot.appendChild(frame);
    }
  }
  if (Array.isArray(queue)) fill();
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', fill, { once: true }); else fill();
})();

// @redirect googletagservices_gpt.js googletagservices.com/gpt.js googletagservices-gpt
(function () {
  const noop = function () {};
  const chain = function () { return slot; };
  const slot = new Proxy({}, {
    get(target, key) {
      if (key === 'getSlotElementId') return function () { return ''; };
      if (key === 'getAdUnitPath') return function () { return ''; };
      if (key === 'getTargeting' || key === 'getTargetingKeys' || key === 'getSizes') return function () { return []; };
      if (key === 'getResponseInformation') return function () { return null; };
      return chain;
    },
  });
  const pubads = new Proxy({}, {
    get(target, key) {
      if (key === 'getSlots' || key === 'getTargeting' || key === 'getTargetingKeys') return function () { return []; };
      if (key === 'isInitialLoadDisabled') return function () { return true; };
      if (key === 'refresh' || key === 'clear') return noop;
      return function () { return pubads; };
    },
  });
  const old = window.googletag || {};
  const queue = Array.isArray(old.cmd) ? old.cmd : [];
  const run = function (fn) { try { fn(); } catch (e) {} return 1; };
  const tag = {
    apiReady: true, pubadsReady: true,
    cmd: { push: function () { for (const fn of arguments) if (typeof fn === 'function') run(fn); return 1; } },
    pubads: function () { return pubads; }, companionAds: function () { return pubads; }, content: function () { return pubads; },
    defineSlot: function () { return slot; }, defineOutOfPageSlot: function () { return slot; }, sizeMapping: function () {
      const map = { addSize: function () { return map; }, build: function () { return []; } };
      return map;
    },
    display: noop, destroySlots: noop, enableServices: noop, disablePublisherConsole: noop, openConsole: noop,
    setAdIframeTitle: noop, getVersion: function () { return '0'; },
  };
  window.googletag = tag;
  queue.forEach((fn) => typeof fn === 'function' && run(fn));
})();

// @redirect google-analytics_analytics.js google-analytics.com/analytics.js google-analytics_ga.js
(function () {
  const ga = function () {
    const last = arguments[arguments.length - 1];
    if (last && typeof last === 'object' && typeof last.hitCallback === 'function') { try { last.hitCallback(); } catch (e) {} }
  };
  ga.create = function () { return { get: function () {}, set: function () {}, send: function () {} }; };
  ga.getByName = function () { return null; };
  ga.getAll = function () { return []; };
  ga.remove = function () {};
  ga.loaded = true;
  const name = window.GoogleAnalyticsObject || 'ga';
  const queued = window[name] && window[name].q;
  window[name] = ga;
  if (Array.isArray(queued)) queued.forEach((args) => ga.apply(null, args));
})();

// @redirect googletagmanager_gtm.js googletagmanager.com/gtm.js google-analytics_gtm.js
(function () {
  const layer = window.dataLayer = window.dataLayer || [];
  const call = (item) => {
    if (item && typeof item === 'object' && typeof item.eventCallback === 'function') setTimeout(() => { try { item.eventCallback(); } catch (e) {} }, 1);
  };
  layer.forEach(call);
  const push = layer.push.bind(layer);
  layer.push = function () { for (const item of arguments) call(item); return push.apply(null, arguments); };
  window.google_tag_manager = window.google_tag_manager || {};
})();

// @redirect amazon_apstag.js amazon-adsystem.com/aax2/apstag.js
(function () {
  const done = function (config, callback) { if (typeof callback === 'function') setTimeout(() => callback([], {}), 1); };
  window.apstag = {
    _Q: [], init: function () {}, fetchBids: done, setDisplayBids: function () {}, targetingKeys: function () { return []; },
    renderImp: function () {}, punt: function () {}, dpa: function () {}, rpa: function () {}, upa: function () {},
  };
})();

// @redirect google-ima.js google-ima3 imasdk.googleapis.com/js/sdkloader/ima3.js
// Video players load Google's ad SDK first. This one reports "no ads" right away, so the video starts.
(function () {
  if (window.google && window.google.ima && window.google.ima.VERSION) return;
  const listeners = new WeakMap();
  const on = function (type, fn) {
    if (!listeners.has(this)) listeners.set(this, {});
    const all = listeners.get(this);
    for (const t of [].concat(type)) (all[t] = all[t] || []).push(fn);
  };
  const off = function (type, fn) {
    const all = listeners.get(this) || {};
    for (const t of [].concat(type)) all[t] = (all[t] || []).filter((f) => f !== fn);
  };
  const fire = (target, type, event) => {
    for (const fn of ((listeners.get(target) || {})[type] || []).slice()) { try { fn.call(target, event); } catch (e) {} }
  };
  const AdError = function (message) { this.message = message || 'No ads'; };
  AdError.prototype = {
    getErrorCode: function () { return 1009; }, getVastErrorCode: function () { return 303; },
    getMessage: function () { return this.message; }, getInnerError: function () { return null; },
    getType: function () { return 'adLoadError'; }, toString: function () { return 'AdError 1009: ' + this.message; },
  };
  AdError.ErrorCode = { VAST_EMPTY_RESPONSE: 1009 };
  AdError.Type = { AD_LOAD: 'adLoadError', AD_PLAY: 'adPlayError' };
  const AdErrorEvent = function (error) { this.error = error; };
  AdErrorEvent.prototype = { getError: function () { return this.error; }, getUserRequestContext: function () { return {}; } };
  AdErrorEvent.Type = { AD_ERROR: 'adError' };
  const settings = new Proxy({}, { get: (t, key) => (String(key).startsWith('get') ? () => undefined : () => {}) });
  const AdsLoader = function () {};
  AdsLoader.prototype = {
    addEventListener: on, removeEventListener: off,
    requestAds: function () {
      setTimeout(() => fire(this, AdErrorEvent.Type.AD_ERROR, new AdErrorEvent(new AdError('No ads'))), 1);
    },
    contentComplete: function () {}, destroy: function () {}, getSettings: function () { return settings; },
    getVersion: function () { return '3.0'; },
  };
  const AdDisplayContainer = function () {};
  AdDisplayContainer.prototype = { initialize: function () {}, destroy: function () {} };
  const constants = (names) => Object.fromEntries(names.map((n) => [n, n.toLowerCase()]));
  const AdEvent = function () {};
  AdEvent.Type = constants(['ALL_ADS_COMPLETED', 'AD_BREAK_READY', 'AD_METADATA', 'CLICK', 'COMPLETE', 'CONTENT_PAUSE_REQUESTED', 'CONTENT_RESUME_REQUESTED', 'DURATION_CHANGE', 'FIRST_QUARTILE', 'IMPRESSION', 'LINEAR_CHANGED', 'LOADED', 'LOG', 'MIDPOINT', 'PAUSED', 'RESUMED', 'SKIPPED', 'STARTED', 'THIRD_QUARTILE', 'USER_CLOSE', 'VOLUME_CHANGED', 'VOLUME_MUTED']);
  const AdsManagerLoadedEvent = function () {};
  AdsManagerLoadedEvent.Type = { ADS_MANAGER_LOADED: 'adsManagerLoaded' };
  const AdsRequest = function () {};
  AdsRequest.prototype = { setAdWillAutoPlay: function () {}, setAdWillPlayMuted: function () {}, setContinuousPlayback: function () {} };
  const AdsRenderingSettings = function () {};
  window.google = window.google || {};
  window.google.ima = {
    VERSION: '3.0', settings, AdDisplayContainer, AdError, AdErrorEvent, AdEvent, AdsLoader, AdsManagerLoadedEvent,
    AdsRenderingSettings, AdsRequest, ImaSdkSettings: function () {},
    ViewMode: { NORMAL: 'normal', FULLSCREEN: 'fullscreen' },
    UiElements: { AD_ATTRIBUTION: 'adAttribution', COUNTDOWN: 'countdown' },
    CompanionAdSelectionSettings: function () {},
  };
})();

// @redirect fingerprint2.js
(function () {
  const hash = '0123456789abcdef0123456789abcdef';
  const Fingerprint2 = function () {};
  Fingerprint2.get = function (options, callback) { const done = typeof options === 'function' ? options : callback; if (done) setTimeout(() => done([]), 1); };
  Fingerprint2.getPromise = function () { return Promise.resolve([]); };
  Fingerprint2.getV18 = function (options, callback) { const done = typeof options === 'function' ? options : callback; if (done) setTimeout(() => done(hash, []), 1); };
  Fingerprint2.x64hash128 = function () { return hash; };
  Fingerprint2.prototype.get = function (callback) { if (callback) setTimeout(() => callback(hash, []), 1); };
  window.Fingerprint2 = Fingerprint2;
})();

// @redirect prebid-ads.js
(function () {
  window.canRunAds = true;
  window.isAdBlockActive = false;
})();

// @redirect fuckadblock.js-3.2.0 fuckadblock.js nofab.js
(function () {
  const Detector = function () {};
  Detector.prototype = {
    check: function () { return false; }, clearEvent: function () {}, emitEvent: function () { return this; },
    on: function (detected, fn) { if (!detected && typeof fn === 'function') setTimeout(fn, 1); return this; },
    onDetected: function () { return this; },
    onNotDetected: function (fn) { if (typeof fn === 'function') setTimeout(fn, 1); return this; },
    setOption: function () { return this; },
  };
  window.FuckAdBlock = window.BlockAdBlock = window.SniffAdBlock = Detector;
  window.fuckAdBlock = window.blockAdBlock = window.sniffAdBlock = new Detector();
})();

// @redirect nobab2.js nobab.js
(function () {
  const Detector = function () {};
  Detector.prototype = {
    check: function () { return false; }, clearEvent: function () {}, emitEvent: function () { return this; },
    on: function (detected, fn) { if (!detected && typeof fn === 'function') setTimeout(fn, 1); return this; },
    onDetected: function () { return this; },
    onNotDetected: function (fn) { if (typeof fn === 'function') setTimeout(fn, 1); return this; },
    setOption: function () { return this; },
  };
  window.BlockAdBlock = Detector;
  window.blockAdBlock = new Detector();
})();

// @redirect popads-dummy.js popads.net.js
(function () {
  window.PopAds = window.popns = { config: function () {}, load: function () {} };
})();
