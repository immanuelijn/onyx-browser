// Onyx YouTube ad blocking. Runs before YouTube's own scripts in every youtube.com page.
// 1. Removes the ad parts (adPlacements, playerAds, adSlots) from the data YouTube loads, so the player
//    never schedules ads. 2. Hides ad boxes in the feed and on watch pages. 3. If an ad still plays,
//    skips it: jumps to its end and presses "Skip".
(function () {
  if (window.__onyxYouTube) return;
  window.__onyxYouTube = true;

  const AD_KEYS = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
  const prune = (data) => {
    if (data && typeof data === 'object') {
      for (const key of AD_KEYS) if (key in data) delete data[key];
      if (data.playerResponse) prune(data.playerResponse);
      if (Array.isArray(data)) for (const part of data) prune(part);
    }
    return data;
  };

  // Data embedded in the page: `var ytInitialPlayerResponse = {...}` assigns through this setter.
  let initial;
  Object.defineProperty(window, 'ytInitialPlayerResponse', {
    configurable: true,
    get: () => initial,
    set: (value) => { initial = prune(value); },
  });

  // Data loaded later (opening another video): it is parsed with JSON.parse or Response.json.
  const parse = JSON.parse;
  JSON.parse = function () { return prune(parse.apply(this, arguments)); };
  const json = Response.prototype.json;
  Response.prototype.json = function () { return json.call(this).then(prune); };

  const css = `
    ytd-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, ytd-promoted-sparkles-web-renderer,
    ytd-promoted-video-renderer, ytd-display-ad-renderer, ytd-banner-promo-renderer, ytd-statement-banner-renderer,
    ytd-player-legacy-desktop-watch-ads-renderer, ytd-companion-slot-renderer, ytd-action-companion-ad-renderer,
    ytd-rich-item-renderer:has(ytd-ad-slot-renderer), ytd-rich-section-renderer:has(ytd-statement-banner-renderer),
    ytd-search-pyv-renderer, #masthead-ad, #player-ads, #panels > ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"],
    .ytp-ad-overlay-container, .ytp-ad-message-container, .ytp-suggested-action-badge,
    ytd-merch-shelf-renderer, ytd-enforcement-message-view-model,
    tp-yt-paper-dialog:has(ytd-enforcement-message-view-model) { display: none !important; }`;
  const addStyle = () => {
    const style = document.createElement('style');
    style.textContent = css;
    (document.head || document.documentElement).appendChild(style);
  };
  if (document.documentElement) addStyle();
  else document.addEventListener('DOMContentLoaded', addStyle, { once: true });

  // Fallback for ads that still get through.
  setInterval(() => {
    const player = document.querySelector('.html5-video-player.ad-showing, .html5-video-player.ad-interrupting');
    if (player) {
      const video = player.querySelector('video');
      if (video && Number.isFinite(video.duration) && video.duration > 0) {
        video.muted = true;
        video.currentTime = video.duration;
      }
    }
    const skip = document.querySelector('.ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button');
    if (skip) skip.click();
  }, 300);
})();
