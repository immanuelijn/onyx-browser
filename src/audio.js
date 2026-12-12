// Onyx: tells the browser when this frame starts or stops making sound, for the tab's speaker icon.
// Runs before the page's own scripts. Covers <video>/<audio> (in the page or not) and Web Audio.
(() => {
  const report = window.__onyxAudio;
  delete window.__onyxAudio;
  if (typeof report !== 'function') return;
  const media = new Set();
  const contexts = new Set();
  let last = false;
  let queued = false;
  const playing = (m) => !m.paused && !m.ended && !m.muted && m.volume > 0;
  const check = () => {
    queued = false;
    for (const m of media) if (!m.isConnected && m.paused) media.delete(m);
    const now = [...media].some(playing) || [...contexts].some((c) => c.state === 'running');
    if (now !== last) { last = now; report(now); }
  };
  // A short delay, so a quick pause while buffering or seeking doesn't flicker the icon.
  const soon = () => { if (!queued) { queued = true; setTimeout(check, 300); } };
  const EVENTS = ['play', 'playing', 'pause', 'ended', 'volumechange', 'emptied'];
  const watch = (m) => {
    if (!media.has(m)) { media.add(m); for (const e of EVENTS) m.addEventListener(e, soon); }
    soon();
  };
  addEventListener('play', (e) => { if (e.target instanceof HTMLMediaElement) watch(e.target); }, true);
  // Elements that are never added to the page (new Audio()) only show up here.
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () { watch(this); return play.apply(this, arguments); };
  for (const name of ['AudioContext', 'webkitAudioContext']) {
    const Real = window[name];
    if (typeof Real !== 'function') continue;
    window[name] = new Proxy(Real, {
      construct(target, args, newTarget) {
        const context = Reflect.construct(target, args, newTarget);
        contexts.add(context);
        context.addEventListener('statechange', soon);
        soon();
        return context;
      },
    });
  }
  addEventListener('pagehide', () => { if (last) { last = false; report(false); } });
})();
