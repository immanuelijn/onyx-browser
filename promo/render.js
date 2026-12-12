// Renders onyx-promo.html to onyx-promo.mp4 (1920x1080, 30 fps), one seeked frame at a time.
// Usage: node render.js [seconds=43] [fps=30]. Needs Playwright and ffmpeg.
const { chromium } = require('playwright');
const { spawn } = require('child_process');
const path = require('path');

const seconds = +(process.argv[2] || 43), fps = +(process.argv[3] || 30);
(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
  await page.goto('file://' + path.join(__dirname, 'onyx-promo.html'));
  await page.evaluate(() => Promise.all([document.fonts.ready, ...[...document.images].map((i) => i.decode())]));
  const ffmpeg = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', String(fps), '-i', '-',
    '-c:v', 'libx264', '-preset', 'slow', '-crf', '18', '-pix_fmt', 'yuv420p', '-movflags', '+faststart',
    path.join(__dirname, 'onyx-promo.mp4')], { stdio: ['pipe', 'inherit', 'inherit'] });
  const frames = Math.round(seconds * fps);
  for (let f = 0; f < frames; f++) {
    // Every animation's delay is relative to page start, so one shared currentTime is the film's clock.
    await page.evaluate((ms) => document.getAnimations().forEach((a) => { a.pause(); a.currentTime = ms; }), (f * 1000) / fps);
    const jpg = await page.screenshot({ type: 'jpeg', quality: 95 });
    if (!ffmpeg.stdin.write(jpg)) await new Promise((r) => ffmpeg.stdin.once('drain', r));
    if (f % (fps * 5) === 0) console.log(`${f / fps}s`);
  }
  ffmpeg.stdin.end();
  await new Promise((r) => ffmpeg.on('close', r));
  await browser.close();
})();
