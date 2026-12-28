// Onyx: a picture-in-picture button over videos, and mouse gestures. Runs before the page's own
// scripts, switched off: Onyx turns the parts on with an 'onyx-page' event as the page loads
// (client.rs). A page can fake that event, which only gets it the button, or its own right-click
// menu held back after a drag: the browser decides what a gesture does. It reports with login.js's
// private function, which login.js (run right after) takes away from the page.
(() => {
  const say = window.__onyxLogin;
  if (typeof say !== 'function') return;
  let pip = false;
  let gestures = false;
  addEventListener('onyx-page', (e) => {
    const on = String(e.detail);
    pip = on.includes('p');
    gestures = on.includes('g') && navigator.userAgent.includes('Windows');
  });

  if (document.pictureInPictureEnabled) {
    // The button lives in a closed shadow root, so the page's styles and scripts don't reach it.
    let host = null;
    let video = null;
    let last = 0;
    const show = (rect) => {
      if (!host) {
        host = document.createElement('div');
        const button = document.createElement('button');
        button.textContent = 'PiP';
        button.title = 'Picture in picture: keep this video on top while you do something else';
        button.setAttribute('aria-label', 'Picture in picture');
        button.style.cssText = 'all:initial;display:block;padding:5px 9px;border-radius:4px;background:rgba(0,0,0,.72);color:#fff;font:600 12px system-ui,sans-serif;cursor:pointer;border:1px solid rgba(255,255,255,.35)';
        // A real click only: the browser refuses picture-in-picture without one.
        button.addEventListener('click', (e) => {
          e.preventDefault();
          e.stopPropagation();
          if (e.isTrusted && video) video.requestPictureInPicture().catch(() => {});
        });
        host.attachShadow({ mode: 'closed' }).append(button);
      }
      if (!host.isConnected) document.documentElement.append(host);
      host.style.cssText = `all:initial;position:fixed;z-index:2147483647;left:${Math.max(4, rect.right - 52)}px;top:${Math.max(4, rect.top + 8)}px`;
    };
    addEventListener('mousemove', (e) => {
      if (!pip || !e.isTrusted || e.timeStamp - last < 150) return;
      last = e.timeStamp;
      const found = document.elementsFromPoint(e.clientX, e.clientY).find((el) => el instanceof HTMLVideoElement);
      const rect = found && found.getBoundingClientRect();
      if (found && found.readyState > 0 && !found.disablePictureInPicture && rect.width >= 240 && rect.height >= 135 && document.pictureInPictureElement !== found) {
        video = found;
        show(rect);
      } else if (host && e.target !== host) host.remove();
    }, true);
  }

  // Hold the right button and drag: left = back, right = forward, down = close tab, up = new tab.
  // shortcut: Windows only. Elsewhere the right-click menu opens on press, before a drag can start.
  {
    let start = null;
    let made = 0;
    addEventListener('mousedown', (e) => { start = gestures && e.isTrusted && e.button === 2 ? { x: e.clientX, y: e.clientY } : null; }, true);
    addEventListener('mouseup', (e) => {
      if (!e.isTrusted || e.button !== 2 || !start) return;
      const dx = e.clientX - start.x;
      const dy = e.clientY - start.y;
      start = null;
      if (Math.max(Math.abs(dx), Math.abs(dy)) < 80) return; // a plain right click: the menu
      made = e.timeStamp;
      say('gesture', Math.abs(dx) > Math.abs(dy) ? (dx < 0 ? 'back' : 'forward') : (dy > 0 ? 'close' : 'new'));
    }, true);
    // The menu that would follow the gesture's button release.
    addEventListener('contextmenu', (e) => { if (e.timeStamp - made < 400) { e.preventDefault(); e.stopPropagation(); } }, true);
  }
})();
