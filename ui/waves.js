// Layered-wave wallpapers, drawn as SVG (no image files, sharp at any size).
// Each theme: background gradient, a glow, and five wave colors from back to front.
const THEMES = {
  cozy:     { name: 'Cozy',     bg: ['#120d0a', '#1c1512'], glow: '#6b4a34', waves: ['#241813', '#33231a', '#443022', '#5a4030', '#71543f'] },
  midnight: { name: 'Midnight', bg: ['#04050b', '#0a0c1c'], glow: '#283a8a', waves: ['#11163a', '#1b2254', '#262c74', '#3f3aa0', '#6550d2'] },
  graphite: { name: 'Graphite', bg: ['#000000', '#060607'], glow: '#3a3a44', waves: ['#0c0c0e', '#141417', '#1c1c21', '#26262d', '#34343d'] },
  ocean:    { name: 'Ocean',    bg: ['#030916', '#07122b'], glow: '#2f66c4', waves: ['#0c2552', '#13428a', '#1c68c0', '#3a92e4', '#79c4f6'] },
  aurora:   { name: 'Aurora',   bg: ['#040d0f', '#08191b'], glow: '#23806a', waves: ['#0f3a39', '#1b665d', '#2a8a7d', '#4659cc', '#6b4fd8'] },
  ember:    { name: 'Ember',    bg: ['#0f050a', '#1a0912'], glow: '#5c1838', waves: ['#330d1f', '#611632', '#a2263e', '#cf463b', '#f08a3c'] },
  orchid:   { name: 'Orchid',   bg: ['#0c0613', '#180a22'], glow: '#7a3586', waves: ['#33134a', '#56206f', '#8536a2', '#bb58c6', '#ee8ade'] },
  lagoon:   { name: 'Lagoon',   bg: ['#eef9f8', '#d7f0f1'], glow: '#ffffff', waves: ['#a7dde1', '#67c6d2', '#30abc6', '#1a90c1', '#127cbc'], light: true },
  citrus:   { name: 'Citrus',   bg: ['#fbfbe4', '#f1f4c8'], glow: '#ffffff', waves: ['#f3e89c', '#dbea7c', '#b7df7d', '#71cf96', '#35b79b'], light: true },
  blush:    { name: 'Blush',    bg: ['#fdf0e8', '#f7ded8'], glow: '#ffffff', waves: ['#f4d1c6', '#edc4ca', '#dca9d7', '#c493e6', '#a87ee9'], light: true },
  mist:     { name: 'Mist',     bg: ['#f3f5fa', '#e5e9f3'], glow: '#ffffff', waves: ['#dbe2f1', '#c9d4ed', '#b5c5e7', '#a1b4df', '#8ea4d6'], light: true },
};
const DEFAULT_THEME = 'cozy';

// Small deterministic random generator, so a theme always draws the same waves.
function seeded(seed) {
  return () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return seed / 4294967296;
  };
}

function wavePath(rand, baseY, amp, width, height) {
  const points = 5;
  const step = width / (points - 1);
  const ys = Array.from({ length: points }, () => baseY + (rand() * 2 - 1) * amp);
  let d = `M -40 ${ys[0]}`;
  for (let i = 1; i < points; i++) {
    const x0 = (i - 1) * step, x1 = i * step;
    d += ` C ${x0 + step / 2} ${ys[i - 1]}, ${x1 - step / 2} ${ys[i]}, ${x1 + (i === points - 1 ? 40 : 0)} ${ys[i]}`;
  }
  return `${d} L ${width + 40} ${height + 40} L -40 ${height + 40} Z`;
}

function waveSvg(key) {
  const theme = THEMES[key] || THEMES[DEFAULT_THEME];
  const W = 1600, H = 1000;
  const rand = seeded([...key].reduce((n, c) => n * 31 + c.charCodeAt(0), 7));
  const edge = theme.light ? 'rgba(255,255,255,.7)' : 'rgba(255,255,255,.22)';
  const shade = theme.light ? 'rgba(60,60,90,.18)' : 'rgba(0,0,0,.55)';
  const layers = theme.waves.map((color, i) => {
    const d = wavePath(rand, 470 + i * 105, 55 + rand() * 30, W, H);
    return `<path d="${d}" fill="url(#w${i})" filter="url(#s)"/><path d="${d}" fill="none" stroke="${edge}" stroke-width="1.4"/>`;
  }).join('');
  const grads = theme.waves.map((color, i) =>
    `<linearGradient id="w${i}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${color}"/><stop offset="1" stop-color="${color}" stop-opacity="${theme.light ? 0.85 : 0.75}"/></linearGradient>`).join('');
  const glowX = 30 + rand() * 40;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" preserveAspectRatio="xMidYMid slice">
    <defs>
      <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${theme.bg[0]}"/><stop offset="1" stop-color="${theme.bg[1]}"/></linearGradient>
      <radialGradient id="glow" cx="${glowX}%" cy="8%" r="60%"><stop offset="0" stop-color="${theme.glow}" stop-opacity="${theme.light ? 0.9 : 0.75}"/><stop offset="1" stop-color="${theme.glow}" stop-opacity="0"/></radialGradient>
      <filter id="s" x="-5%" y="-20%" width="110%" height="140%"><feDropShadow dx="0" dy="-6" stdDeviation="14" flood-color="${shade}"/></filter>
      ${grads}
    </defs>
    <rect width="${W}" height="${H}" fill="url(#bg)"/><rect width="${W}" height="${H}" fill="url(#glow)"/>${layers}
  </svg>`;
}

/** Puts theme `key`'s waves behind `el` and marks light themes, so text can switch to dark. */
function applyWaves(el, key) {
  const theme = THEMES[key] || THEMES[DEFAULT_THEME];
  el.style.backgroundImage = `url("data:image/svg+xml,${encodeURIComponent(waveSvg(key))}")`;
  document.documentElement.classList.toggle('light', Boolean(theme.light));
}
