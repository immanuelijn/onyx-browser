const params = new URLSearchParams(location.search);
const url = new URL(params.get('url'));
const target = params.get('target');
if (url.protocol !== 'https:' && url.protocol !== 'http:') throw new Error('Unsupported link');

for (const el of document.querySelectorAll('.target')) el.textContent = target;
document.getElementById('host').textContent = url.hostname;
document.getElementById('host2').textContent = url.hostname;
document.getElementById('go').href = `https://${target}/`;
// Onyx remembers the choice for this session and opens the site.
document.getElementById('continue').onclick = () => window.onyxNative && onyxNative(`allow ${url.href}`);
