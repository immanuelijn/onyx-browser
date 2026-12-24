// Onyx fingerprinting protection, run in every page and frame before the page's own scripts
// (renderer.rs prepends `const ONYX_SEED = <number>;`). Like Brave's "farbling": the values
// trackers read to tell computers apart get small, made-up changes. The seed is new each time
// Onyx starts and different for each site, so one site sees the same values all session, but
// two sites (or the same site tomorrow) can't link them up. Pages still look and work the same.
(() => {
  'use strict';
  const seed = ONYX_SEED >>> 0;
  /** A number from 0 to 2^32-1 for (seed, n): the same n always gives the same number. */
  const hash = (n) => {
    let h = Math.imul(seed ^ n, 0x9e3779b1);
    h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
    return (h ^ (h >>> 13)) >>> 0;
  };

  // The activity feed (activity.rs): says once per page what the page read, in words and as code.
  const log = console.log.bind(console); // before the page can replace it
  const told = new Set();
  const tell = (w, c) => {
    if (told.has(c)) return;
    told.add(c);
    log('onyx-activity:' + JSON.stringify({ w, c }));
  };
  const CANVAS = 'Read back a drawing as pixels, which can identify your device (canvas fingerprinting). Onyx gave it slightly changed pixels.';
  const AUDIO = 'Read generated sound as numbers, which can identify your device (audio fingerprinting). Onyx gave it slightly changed numbers.';

  // Replaced functions still print as "[native code]", so pages can't spot them that way.
  const realToString = Function.prototype.toString;
  const originals = new WeakMap();
  const toString = {
    toString() {
      return Reflect.apply(realToString, originals.get(this) || this, []);
    },
  }.toString;
  originals.set(toString, realToString);
  Object.defineProperty(Function.prototype, 'toString', { value: toString, writable: true, configurable: true });

  /** Replaces proto[name] (a method) with make(original). */
  function replace(proto, name, make) {
    const d = proto && Object.getOwnPropertyDescriptor(proto, name);
    if (!d || typeof d.value !== 'function') return;
    const fake = make(d.value);
    originals.set(fake, d.value);
    Object.defineProperty(fake, 'name', { value: d.value.name });
    Object.defineProperty(fake, 'length', { value: d.value.length });
    Object.defineProperty(proto, name, { ...d, value: fake });
  }
  /** Replaces the getter of proto[name] with make(originalGetter). */
  function replaceGetter(proto, name, make) {
    const d = proto && Object.getOwnPropertyDescriptor(proto, name);
    if (!d || typeof d.get !== 'function') return;
    const fake = make(d.get);
    originals.set(fake, d.get);
    Object.defineProperty(fake, 'name', { value: d.get.name });
    Object.defineProperty(proto, name, { ...d, get: fake });
  }

  // ---------- Canvas: flip the lowest bit of a few pixels' colors ----------
  /** RGBA pixels: about one in 16 gets one color off by one. Same picture, same result. */
  // One pixel in each block of 16 (same density as before, a sixteenth of the hashing: games and editors read canvases every frame).
  function farblePixels(data) {
    const pixels = data.length >>> 2;
    // The noise also depends on the picture, so a page can't read it off a blank canvas and subtract it.
    let mix = 0;
    for (let i = 0; i < data.length; i += 61) mix = (mix * 31 + data[i]) | 0;
    mix = hash(mix);
    for (let block = 0; block < pixels; block += 16) {
      const h = hash(block ^ mix);
      const pixel = block + (h & 15);
      if (pixel < pixels) data[pixel * 4 + ((h >>> 4) % 3)] ^= 1;
    }
  }
  const realGetImageData = CanvasRenderingContext2D.prototype.getImageData;
  const realPutImageData = CanvasRenderingContext2D.prototype.putImageData;
  /** A farbled copy of a canvas, or null if it can't be read (empty, or tainted by other sites' images). */
  function farbledCopy(canvas, makeCanvas) {
    const { width, height } = canvas;
    if (!width || !height) return null;
    try {
      const copy = makeCanvas(width, height);
      const ctx = copy.getContext('2d');
      ctx.drawImage(canvas, 0, 0);
      const image = Reflect.apply(realGetImageData, ctx, [0, 0, width, height]);
      farblePixels(image.data);
      Reflect.apply(realPutImageData, ctx, [image, 0, 0]);
      return copy;
    } catch {
      return null;
    }
  }
  const newCanvas = (w, h) => {
    const c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    return c;
  };
  replace(CanvasRenderingContext2D.prototype, 'getImageData', (real) => ({
    getImageData(...args) {
      tell(CANVAS, 'CanvasRenderingContext2D.getImageData()');
      // A part of the canvas is cut from the farbled whole: noise placed per returned rectangle
      // could be voted away with a few overlapping small reads.
      // shortcut: WebGL readPixels still farbles per rectangle; do the same there if fingerprinters start using it.
      const canvas = this.canvas;
      const [, , w, h] = args;
      if (canvas && (Math.abs(w) < canvas.width || Math.abs(h) < canvas.height)) {
        const copy = farbledCopy(canvas, newCanvas);
        if (copy) return Reflect.apply(real, copy.getContext('2d'), args);
      }
      const image = Reflect.apply(real, this, args);
      farblePixels(image.data);
      return image;
    },
  }).getImageData);
  for (const name of ['toDataURL', 'toBlob']) {
    replace(HTMLCanvasElement.prototype, name, (real) => ({
      [name](...args) {
        tell(CANVAS, `HTMLCanvasElement.${name}()`);
        const copy = farbledCopy(this, newCanvas);
        return Reflect.apply(real, copy || this, args);
      },
    })[name]);
  }
  if (typeof OffscreenCanvas === 'function') {
    replace(OffscreenCanvas.prototype, 'convertToBlob', (real) => ({
      convertToBlob(...args) {
        const copy = farbledCopy(this, (w, h) => new OffscreenCanvas(w, h));
        return Reflect.apply(real, copy || this, args);
      },
    }).convertToBlob);
    replace(OffscreenCanvasRenderingContext2D.prototype, 'getImageData', (real) => ({
      getImageData(...args) {
        const image = Reflect.apply(real, this, args);
        farblePixels(image.data);
        return image;
      },
    }).getImageData);
  }

  // ---------- WebGL: hide the graphics card's name, farble read-back pixels ----------
  const UNMASKED_VENDOR = 0x9245, UNMASKED_RENDERER = 0x9246;
  for (const gl of [window.WebGLRenderingContext, window.WebGL2RenderingContext]) {
    if (!gl) continue;
    replace(gl.prototype, 'getParameter', (real) => ({
      getParameter(name) {
        if (name === UNMASKED_VENDOR) return 'Google Inc.';
        if (name === UNMASKED_RENDERER) {
          tell('Asked which graphics card you have. Onyx gave a generic answer.', 'gl.getParameter(UNMASKED_RENDERER_WEBGL)');
          return 'ANGLE (Onyx)';
        }
        return Reflect.apply(real, this, arguments);
      },
    }).getParameter);
    replace(gl.prototype, 'readPixels', (real) => ({
      readPixels(...args) {
        const result = Reflect.apply(real, this, args);
        const pixels = args[6];
        if (pixels instanceof Uint8Array) farblePixels(pixels);
        return result;
      },
    }).readPixels);
  }

  // ---------- Audio: tiny changes to rendered sound data ----------
  const farbledChannels = new WeakMap();
  /** Scales each sample by 1 ± 0.0000001, far below hearing. */
  function farbleSamples(samples, salt) {
    // As for pixels: the noise depends on the sound too.
    let mix = 0;
    for (let i = 0; i < samples.length; i += 61) mix = (mix * 31 + samples[i] * 1e6) | 0;
    mix = hash(mix);
    for (let i = 0; i < samples.length; i++) {
      samples[i] *= 1 + ((hash((salt + i) ^ mix) & 0xffff) / 0xffff - 0.5) * 2e-7;
    }
  }
  if (window.AudioBuffer) {
    replace(AudioBuffer.prototype, 'getChannelData', (real) => ({
      getChannelData(channel) {
        tell(AUDIO, 'AudioBuffer.getChannelData()');
        const samples = Reflect.apply(real, this, arguments);
        // getChannelData returns the buffer's own memory: change it once, not on every read.
        let done = farbledChannels.get(this);
        if (!done) farbledChannels.set(this, (done = new Set()));
        if (!done.has(channel)) {
          done.add(channel);
          farbleSamples(samples, channel * 0x10000);
        }
        return samples;
      },
    }).getChannelData);
    replace(AudioBuffer.prototype, 'copyFromChannel', (real) => ({
      copyFromChannel(destination, channel, start = 0) {
        // Through getChannelData, so both ways of reading give the same numbers.
        const samples = this.getChannelData(channel);
        if (!(destination instanceof Float32Array)) return Reflect.apply(real, this, arguments);
        destination.set(samples.subarray(start, start + destination.length));
      },
    }).copyFromChannel);
  }
  if (window.AnalyserNode) {
    replace(AnalyserNode.prototype, 'getFloatFrequencyData', (real) => ({
      getFloatFrequencyData(array) {
        tell(AUDIO, 'AnalyserNode.getFloatFrequencyData()');
        Reflect.apply(real, this, arguments);
        if (array instanceof Float32Array) farbleSamples(array, 0x7f000000);
      },
    }).getFloatFrequencyData);
  }

  // ---------- Watched for the activity feed only: nothing is changed ----------
  replace(Navigator.prototype, 'sendBeacon', (real) => ({
    sendBeacon(url) {
      tell('Sent data to a server in the background.', `navigator.sendBeacon(${JSON.stringify(String(url).slice(0, 200))})`);
      return Reflect.apply(real, this, arguments);
    },
  }).sendBeacon);
  if (window.Clipboard) {
    replace(Clipboard.prototype, 'writeText', (real) => ({
      writeText() {
        tell('Put text on your clipboard.', 'navigator.clipboard.writeText()');
        return Reflect.apply(real, this, arguments);
      },
    }).writeText);
  }

  // ---------- Hardware: report a plausible number of processor cores ----------
  replaceGetter(Navigator.prototype, 'hardwareConcurrency', (real) => ({
    get hardwareConcurrency() {
      const cores = Reflect.apply(real, this, []);
      return cores > 2 ? 2 + (hash(0x5eed) % (cores - 1)) : cores;
    },
  }).__lookupGetter__('hardwareConcurrency'));
})();
