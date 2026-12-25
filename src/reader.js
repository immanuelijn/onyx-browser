// Reader view (browser.rs "reader"): replaces the page with its article, as plain readable text.
// Run again (or reload) to get the page back.
(() => {
  if (window.__onyxReader) { location.reload(); return; }
  // The element holding the most paragraph text: each paragraph counts for its parent, half for its grandparent.
  const scores = new Map();
  for (const p of document.querySelectorAll('p')) {
    const length = p.innerText.trim().length;
    if (length < 80) continue;
    const parent = p.parentElement;
    if (!parent) continue;
    scores.set(parent, (scores.get(parent) || 0) + length);
    if (parent.parentElement) scores.set(parent.parentElement, (scores.get(parent.parentElement) || 0) + length / 2);
  }
  let best = null;
  let most = 0;
  for (const [el, score] of scores) if (score > most) { best = el; most = score; }
  const article = best && best.closest('article');
  if (article) best = article; // the whole article, not just its longest part
  if (!best || most < 400) {
    const note = document.createElement('div');
    note.textContent = 'Onyx: no article found on this page.';
    note.style.cssText = 'position:fixed;z-index:2147483647;top:16px;left:50%;transform:translateX(-50%);padding:10px 16px;border-radius:6px;background:#1c1c1e;color:#f5f5f7;font:14px system-ui,sans-serif;box-shadow:0 6px 24px rgba(0,0,0,.4)';
    document.documentElement.append(note);
    setTimeout(() => note.remove(), 3000);
    return;
  }
  window.__onyxReader = true;
  const title = (document.querySelector('h1') || {}).innerText || document.title;
  const content = best.cloneNode(true);
  for (const junk of content.querySelectorAll('script,style,noscript,iframe,form,nav,aside,footer,button,input,select,textarea,svg,h1,[aria-hidden="true"],[role="navigation"],[role="complementary"]')) junk.remove();
  // Keep only what text and pictures need: no classes, inline styles or event handlers.
  const keep = new Set(['href', 'src', 'srcset', 'alt', 'colspan', 'rowspan']);
  for (const el of content.querySelectorAll('*')) {
    for (const attr of [...el.attributes]) if (!keep.has(attr.name)) el.removeAttribute(attr.name);
  }
  for (const sheet of document.querySelectorAll('style, link[rel~="stylesheet"]')) sheet.remove();
  const style = document.createElement('style');
  style.textContent = `
    html { background: #111113; }
    body { all: initial; display: block; max-width: 680px; margin: 0 auto; padding: 48px 24px 96px; background: #111113; color: #e5e5ea; font: 19px/1.7 Georgia, 'Times New Roman', serif; }
    h1 { font: 700 34px/1.2 system-ui, sans-serif; margin: 0 0 28px; color: #fff; }
    h2, h3, h4 { font-family: system-ui, sans-serif; line-height: 1.3; margin: 1.6em 0 .5em; color: #fff; }
    p, ul, ol, blockquote, pre, figure, table { margin: 0 0 1.2em; }
    a { color: #7aa7ff; }
    img, video { max-width: 100%; height: auto; border-radius: 4px; }
    blockquote { border-left: 3px solid #3a3a3c; padding-left: 16px; color: #c7c7cc; }
    pre, code { font: 15px/1.5 ui-monospace, Menlo, Consolas, monospace; background: #1c1c1e; border-radius: 4px; }
    pre { padding: 12px; overflow-x: auto; }
    figcaption { font: 14px system-ui, sans-serif; color: #8e8e93; }
  `;
  const heading = document.createElement('h1');
  heading.textContent = title;
  for (const attr of [...document.body.attributes]) document.body.removeAttribute(attr.name);
  document.body.replaceChildren(heading, ...content.childNodes);
  document.head.append(style);
  scrollTo(0, 0);
})();
