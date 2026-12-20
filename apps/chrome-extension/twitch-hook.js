'use strict';

(() => {
  if (window.__netshieldTwitchHookInstalled) {
    return;
  }
  window.__netshieldTwitchHookInstalled = true;

  const HOOK_SOURCE = 'netshield-twitch-hook';
  const BRIDGE_SOURCE = 'netshield-twitch-bridge';
  const STYLE_ID = 'netshield-twitch-style';
  const WORKER_EVENT_KEY = '__netshieldTwitchEvent';
  const WORKER_STATE_KEY = '__netshieldTwitchState';

  const AD_MARKERS_RE = /stitched-ad|twitch-stitched-ad|amazon-adsystem|EXT-X-DATERANGE:[^\r\n]*(?:stitched|ad-|commercial|X-TV-AD|CLASS="twitch-stitched-ad")|\b(?:preroll|midroll)\b/i;
  const AD_TRACKING_HOST_RE = /(?:^|\.)(?:amazon-adsystem\.com|imasdk\.googleapis\.com|doubleclick\.net|googlesyndication\.com|scorecardresearch\.com|adnxs\.com|quantserve\.com|pubmatic\.com)$/i;
  const AD_URL_PATH_RE = /\/(?:ads?|ad-overlay|ad-tracking|video-ad|client-ad|stitched-ad)(?:[/?#]|$)/i;
  const GQL_AD_OPERATION_RE = /^(?:ClientSideAdEventHandling|RecordAdEvent|AdRequest|VideoAd|Midroll|CommercialBreak|ReportAd|StreamAd|PlaybackAccessToken_Template_Ad)/i;

  const PLAYER_TYPES_FALLBACK = ['embed', 'site', 'popout'];
  const GQL_CLIENT_ID_FALLBACK = 'kimne78kx3ncx6brgo4mv6wki5h1ko';
  const TOKEN_CACHE_TTL_MS = 25000;
  const REPORT_COOLDOWN_MS = 15000;

  const state = {
    enabled: true,
    hidePromoBanners: true,
    globalPaused: false,
    twitchWhitelisted: false,
  };

  const capturedGqlHeaders = {
    'Client-Id': GQL_CLIENT_ID_FALLBACK,
    'Device-Id': '',
    Authorization: '',
  };

  const tokenCache = new Map();
  const reportCooldowns = new Map();
  const wrappedWorkers = new Set();

  function isProtectionActive() {
    return Boolean(state.enabled && !state.globalPaused && !state.twitchWhitelisted);
  }

  function postToBridge(type, payload) {
    try {
      window.postMessage(
        {
          source: HOOK_SOURCE,
          type,
          payload,
        },
        window.location.origin
      );
    } catch {
      // ignore cross-origin/unload errors
    }
  }

  function reportAdBlocked(details) {
    const channel = (details && details.channel) || 'twitch';
    const kind = (details && details.kind) || 'ssai';
    const cooldownKey = `${channel}:${kind}`;
    const now = Date.now();
    const last = reportCooldowns.get(cooldownKey) || 0;
    if (now - last < REPORT_COOLDOWN_MS) {
      return;
    }
    reportCooldowns.set(cooldownKey, now);

    postToBridge('AD_BLOCKED', {
      channel,
      kind,
      segmentsRemoved: Number(details && details.segmentsRemoved) || 1,
      method: (details && details.method) || 'playlist-sanitize',
      estimatedSecondsSaved: 30,
      timestamp: now,
    });
  }

  function buildInjectedCss() {
    return `
/* NetShieldWin Twitch-Schutz: Promo-Banner ausblenden */
html[data-netshield-twitch-hide-promos="1"] [data-test-selector="bottom-banner"],
html[data-netshield-twitch-hide-promos="1"] [data-test-selector="promo-banner"],
html[data-netshield-twitch-hide-promos="1"] [data-test-selector="game-directory-banner"],
html[data-netshield-twitch-hide-promos="1"] [data-a-target="site-banner"],
html[data-netshield-twitch-hide-promos="1"] [data-a-target="promo-banner"],
html[data-netshield-twitch-hide-promos="1"] [data-a-target="subscribe-banner"],
html[data-netshield-twitch-hide-promos="1"] .top-nav__promo,
html[data-netshield-twitch-hide-promos="1"] .bottom-banner,
html[data-netshield-twitch-hide-promos="1"] .tw-ad-banner,
html[data-netshield-twitch-hide-promos="1"] .side-nav-card--promo,
html[data-netshield-twitch-hide-promos="1"] .community-highlight-stack__card--wide,
html[data-netshield-twitch-hide-promos="1"] .channel-info-content .prime-promo {
  display: none !important;
}

/* NetShieldWin Twitch-Schutz: Ad-Overlays, Anti-Adblock & Player-Shrink verhindern */
html[data-netshield-twitch-active="1"] [data-test-selector="ad-banner-default-text"],
html[data-netshield-twitch-active="1"] [data-a-target="video-ad-label"],
html[data-netshield-twitch-active="1"] [data-a-target="video-ad-countdown"],
html[data-netshield-twitch-active="1"] [data-a-target="tw-ad-label"],
html[data-netshield-twitch-active="1"] [data-test-selector="video-ad-banner"],
html[data-netshield-twitch-active="1"] .player-ad-notice,
html[data-netshield-twitch-active="1"] .tw-ad-notice {
  display: none !important;
}

html[data-netshield-twitch-active="1"] .video-player__container--resize-calc,
html[data-netshield-twitch-active="1"] .video-player__container--shrunk,
html[data-netshield-twitch-active="1"] .persistent-player.persistent-player--ad {
  width: 100% !important;
  height: 100% !important;
  max-width: none !important;
  max-height: none !important;
  transform: none !important;
  top: 0 !important;
  right: auto !important;
  bottom: auto !important;
  left: 0 !important;
}

html[data-netshield-twitch-active="1"] .video-player__container video {
  transform: none !important;
}
`;
  }

  function applyDomFlagsAndStyle() {
    const root = document.documentElement;
    if (!root) {
      return;
    }
    const active = isProtectionActive();
    root.dataset.netshieldTwitchActive = active ? '1' : '0';
    root.dataset.netshieldTwitchHidePromos = active && state.hidePromoBanners ? '1' : '0';

    let styleEl = document.getElementById(STYLE_ID);
    if (!styleEl) {
      styleEl = document.createElement('style');
      styleEl.id = STYLE_ID;
      styleEl.textContent = buildInjectedCss();
      (document.head || root).appendChild(styleEl);
    }
  }

  function broadcastStateToWorkers() {
    const payload = {
      active: isProtectionActive(),
      enabled: state.enabled,
      globalPaused: state.globalPaused,
      twitchWhitelisted: state.twitchWhitelisted,
    };
    for (const worker of wrappedWorkers) {
      try {
        worker.postMessage({ [WORKER_STATE_KEY]: payload });
      } catch {
        wrappedWorkers.delete(worker);
      }
    }
  }

  function restoreShrunkPlayerAndDismissPopups() {
    if (!isProtectionActive()) {
      return;
    }

    // Verhindert, dass Twitch den Player während Werbepausen in die Ecke verkleinert
    const containers = document.querySelectorAll(
      '.video-player__container, .video-player, [data-a-target="video-player"]'
    );
    for (const container of containers) {
      if (!(container instanceof HTMLElement)) {
        continue;
      }
      const inline = container.style;
      if (
        inline.transform &&
        /scale\s*\(\s*0?\.[0-8]/i.test(inline.transform)
      ) {
        inline.transform = '';
      }
      if (inline.width && /^[1-5]?\d%$/.test(inline.width.trim())) {
        inline.width = '100%';
      }
    }

    // Unterdrückt reine Anti-Adblock-Warnmodale (Chat & Stream-Elemente bleiben unberührt)
    const modals = document.querySelectorAll('[role="dialog"], .tw-modal');
    for (const modal of modals) {
      if (!(modal instanceof HTMLElement)) {
        continue;
      }
      const text = (modal.textContent || '').trim();
      if (
        text.length > 0 &&
        text.length < 700 &&
        /\b(?:ad\s*blocker|werbeblocker|disable your ad|deaktiviere.*werbeblocker|commercial break in progress|werbepause)\b/i.test(
          text
        )
      ) {
        modal.style.setProperty('display', 'none', 'important');
        reportAdBlocked({
          channel: getCurrentChannelFromLocation(),
          kind: 'anti-adblock-popup',
          segmentsRemoved: 1,
          method: 'ui-suppress',
        });
      }
    }
  }

  function getCurrentChannelFromLocation() {
    try {
      const seg = window.location.pathname.replace(/^\/+/, '').split('/')[0];
      if (!seg || /^(directory|downloads|settings|subscriptions|wallet|inventory|videos|clips)$/i.test(seg)) {
        return 'twitch';
      }
      return seg.toLowerCase();
    } catch {
      return 'twitch';
    }
  }

  function parseUsherTarget(urlStr) {
    try {
      const url = new URL(urlStr, window.location.href);
      const isLive = /\/api\/channel\/hls\/([^/]+)\.m3u8$/i.exec(url.pathname);
      if (isLive) {
        return { isVod: false, id: decodeURIComponent(isLive[1]).toLowerCase(), url };
      }
      const isVod = /\/vod\/([^/]+)\.m3u8$/i.exec(url.pathname);
      if (isVod) {
        return { isVod: true, id: decodeURIComponent(isVod[1]), url };
      }
      return null;
    } catch {
      return null;
    }
  }

  function isM3u8PlaylistUrl(urlStr) {
    try {
      const url = new URL(urlStr, window.location.href);
      return (
        /(?:^|\.)ttvnw\.net$/i.test(url.hostname) &&
        /\.m3u8(?:$|\?)/i.test(url.pathname + url.search)
      );
    } catch {
      return false;
    }
  }

  function isAdTrackingRequest(urlStr) {
    try {
      const url = new URL(urlStr, window.location.href);
      if (AD_TRACKING_HOST_RE.test(url.hostname)) {
        return true;
      }
      if (/(?:^|\.)twitch\.tv$/i.test(url.hostname) && AD_URL_PATH_RE.test(url.pathname)) {
        return true;
      }
      return false;
    } catch {
      return false;
    }
  }

  function captureHeadersFromRequest(headers) {
    if (!headers) {
      return;
    }
    try {
      const getVal = (key) => {
        if (headers instanceof Headers) {
          return headers.get(key) || '';
        }
        if (Array.isArray(headers)) {
          const found = headers.find(([k]) => String(k).toLowerCase() === key.toLowerCase());
          return found ? String(found[1]) : '';
        }
        if (typeof headers === 'object') {
          for (const [k, v] of Object.entries(headers)) {
            if (k.toLowerCase() === key.toLowerCase() && v) {
              return String(v);
            }
          }
        }
        return '';
      };

      const clientId = getVal('Client-Id');
      const deviceId = getVal('Device-Id') || getVal('X-Device-Id');
      const auth = getVal('Authorization');
      if (clientId) {
        capturedGqlHeaders['Client-Id'] = clientId;
      }
      if (deviceId) {
        capturedGqlHeaders['Device-Id'] = deviceId;
      }
      if (auth) {
        capturedGqlHeaders.Authorization = auth;
      }
    } catch {
      // ignore
    }
  }

  function hasAdMarkers(playlistText) {
    return typeof playlistText === 'string' && AD_MARKERS_RE.test(playlistText);
  }

  function sanitizeM3u8Playlist(playlistText) {
    const lines = playlistText.split(/\r?\n/);
    const out = [];
    let skipNextUri = false;
    let skipAdBlock = false;
    let removedCount = 0;

    for (let i = 0; i < lines.length; i += 1) {
      const line = lines[i];
      const trimmed = line.trim();

      if (trimmed.startsWith('#EXT-X-DATERANGE:')) {
        if (/stitched|twitch-stitched-ad|amazon-adsystem|ad-|X-TV-AD|commercial/i.test(trimmed)) {
          removedCount += 1;
          continue;
        }
      }

      if (/^#EXT-X-DISCONTINUITY/i.test(trimmed) && skipAdBlock) {
        skipAdBlock = false;
        continue;
      }

      if (trimmed.startsWith('#EXTINF:')) {
        if (/stitched|amazon-ad|commercial|live-ad|preroll|midroll/i.test(trimmed)) {
          skipNextUri = true;
          removedCount += 1;
          continue;
        }
        // Peek next non-empty line for ad URL/segment
        let j = i + 1;
        while (j < lines.length && lines[j].trim() === '') {
          j += 1;
        }
        if (j < lines.length && /stitched-ad|amazon-adsystem|twitch-stitched-ad|\/ads?\//i.test(lines[j])) {
          skipNextUri = true;
          skipAdBlock = true;
          removedCount += 1;
          continue;
        }
      }

      if (skipNextUri) {
        if (trimmed === '' || trimmed.startsWith('#')) {
          out.push(line);
          continue;
        }
        skipNextUri = false;
        continue;
      }

      if (
        trimmed !== '' &&
        !trimmed.startsWith('#') &&
        /stitched-ad|amazon-adsystem|twitch-stitched-ad/i.test(trimmed)
      ) {
        removedCount += 1;
        continue;
      }

      if (/^#EXT-X-TWITCH-ELAPSED-SECS|^#EXT-X-SCTE35/i.test(trimmed) && /ad|commercial/i.test(trimmed)) {
        removedCount += 1;
        continue;
      }

      out.push(line);
    }

    // Sicherheitsnetz: Niemals eine kaputte/leere Playlist ohne #EXTM3U zurückliefern
    const hasMediaLines = out.some((l) => l.trim() !== '' && !l.trim().startsWith('#'));
    if (!hasMediaLines) {
      return { text: playlistText, removedCount: 0, usable: false };
    }

    return { text: out.join('\n'), removedCount, usable: true };
  }

  const originalFetch = window.fetch.bind(window);

  async function fetchPlaybackAccessToken(target, playerType) {
    const cacheKey = `${target.isVod ? 'vod' : 'live'}:${target.id}:${playerType}`;
    const cached = tokenCache.get(cacheKey);
    if (cached && Date.now() - cached.ts < TOKEN_CACHE_TTL_MS) {
      return cached.token;
    }

    const body = {
      operationName: 'PlaybackAccessToken_Template',
      query: target.isVod
        ? 'query PlaybackAccessToken_Template($vodID: ID!, $playerType: String!) { videoPlaybackAccessToken(id: $vodID, params: { platform: "web", playerBackend: "mediaplayer", playerType: $playerType }) { value signature __typename } }'
        : 'query PlaybackAccessToken_Template($login: String!, $isLive: Boolean!, $playerType: String!) { streamPlaybackAccessToken(channelName: $login, params: { platform: "web", playerBackend: "mediaplayer", playerType: $playerType }) { value signature __typename } }',
      variables: target.isVod
        ? { vodID: String(target.id), playerType }
        : { isLive: true, login: target.id, playerType },
    };

    const headers = {
      'Content-Type': 'application/json',
      'Client-Id': capturedGqlHeaders['Client-Id'] || GQL_CLIENT_ID_FALLBACK,
    };
    if (capturedGqlHeaders['Device-Id']) {
      headers['Device-Id'] = capturedGqlHeaders['Device-Id'];
    }
    if (capturedGqlHeaders.Authorization) {
      headers.Authorization = capturedGqlHeaders.Authorization;
    }

    try {
      const resp = await originalFetch('https://gql.twitch.tv/gql', {
        method: 'POST',
        headers,
        body: JSON.stringify(body),
      });
      if (!resp.ok) {
        return null;
      }
      const json = await resp.json();
      const token =
        json &&
        json.data &&
        (target.isVod
          ? json.data.videoPlaybackAccessToken
          : json.data.streamPlaybackAccessToken);
      if (token && token.value && token.signature) {
        tokenCache.set(cacheKey, { ts: Date.now(), token });
        return token;
      }
    } catch {
      return null;
    }
    return null;
  }

  async function tryFetchCleanBackupPlaylist(target) {
    if (!target) {
      return null;
    }
    for (const playerType of PLAYER_TYPES_FALLBACK) {
      const token = await fetchPlaybackAccessToken(target, playerType);
      if (!token) {
        continue;
      }
      try {
        const backupUrl = new URL(target.url.toString());
        backupUrl.searchParams.set('token', token.value);
        backupUrl.searchParams.set('sig', token.signature);
        backupUrl.searchParams.set('player_type', playerType);
        backupUrl.searchParams.set('allow_source', 'true');
        backupUrl.searchParams.set('fast_bread', 'true');

        const backupResp = await originalFetch(backupUrl.toString(), {
          method: 'GET',
          cache: 'no-store',
        });
        if (!backupResp.ok) {
          continue;
        }
        const backupText = await backupResp.text();
        if (!hasAdMarkers(backupText)) {
          return { text: backupText, playerType };
        }
        const sanitized = sanitizeM3u8Playlist(backupText);
        if (sanitized.usable && sanitized.removedCount > 0) {
          return { text: sanitized.text, playerType, sanitizedCount: sanitized.removedCount };
        }
      } catch {
        // Nächsten playerType probieren
      }
    }
    return null;
  }

  function isGqlAdOnlyPayload(bodyText) {
    if (!bodyText || typeof bodyText !== 'string') {
      return false;
    }
    try {
      const parsed = JSON.parse(bodyText);
      const items = Array.isArray(parsed) ? parsed : [parsed];
      if (items.length === 0) {
        return false;
      }
      return items.every(
        (item) =>
          item &&
          typeof item.operationName === 'string' &&
          GQL_AD_OPERATION_RE.test(item.operationName)
      );
    } catch {
      return false;
    }
  }

  window.fetch = async function netshieldPatchedFetch(input, init) {
    const urlStr = typeof input === 'string' ? input : input instanceof URL ? input.toString() : (input && input.url) || '';
    const isGql = /^https?:\/\/gql\.twitch\.tv\/gql/i.test(urlStr);

    if (isGql) {
      captureHeadersFromRequest((init && init.headers) || (input && input.headers));
      if (isProtectionActive() && init && typeof init.body === 'string' && isGqlAdOnlyPayload(init.body)) {
        reportAdBlocked({
          channel: getCurrentChannelFromLocation(),
          kind: 'gql-ad-event',
          segmentsRemoved: 1,
          method: 'gql-block',
        });
        return new Response(JSON.stringify({ data: {} }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      }
      return originalFetch(input, init);
    }

    if (isProtectionActive() && isAdTrackingRequest(urlStr)) {
      reportAdBlocked({
        channel: getCurrentChannelFromLocation(),
        kind: 'ad-tracker',
        segmentsRemoved: 1,
        method: 'request-block',
      });
      return new Response('', { status: 204 });
    }

    const response = await originalFetch(input, init);

    if (!isProtectionActive() || !isM3u8PlaylistUrl(urlStr) || !response.ok) {
      return response;
    }

    const contentType = response.headers.get('content-type') || '';
    if (contentType && !/mpegurl|text\/plain|application\/octet-stream/i.test(contentType)) {
      return response;
    }

    let playlistText = '';
    try {
      playlistText = await response.clone().text();
    } catch {
      return response;
    }

    if (!hasAdMarkers(playlistText)) {
      return response;
    }

    const target = parseUsherTarget(urlStr);
    const channel = target ? target.id : getCurrentChannelFromLocation();

    // 1. Versuche saubere Backup-Playlist über alternative playerTypes (embed / site / popout)
    const backup = await tryFetchCleanBackupPlaylist(target);
    if (backup && backup.text) {
      reportAdBlocked({
        channel,
        kind: target && target.isVod ? 'vod-ssai' : 'live-ssai',
        segmentsRemoved: backup.sanitizedCount || 1,
        method: `backup-${backup.playerType}`,
      });
      return new Response(backup.text, {
        status: 200,
        statusText: 'OK',
        headers: { 'Content-Type': contentType || 'application/vnd.apple.mpegurl' },
      });
    }

    // 2. Fallback: Ad-Segmente direkt in der Playlist bereinigen (kein Purple Screen)
    const sanitized = sanitizeM3u8Playlist(playlistText);
    if (sanitized.usable && sanitized.removedCount > 0) {
      reportAdBlocked({
        channel,
        kind: target && target.isVod ? 'vod-ssai' : 'live-ssai',
        segmentsRemoved: sanitized.removedCount,
        method: 'playlist-sanitize',
      });
      return new Response(sanitized.text, {
        status: 200,
        statusText: 'OK',
        headers: { 'Content-Type': contentType || 'application/vnd.apple.mpegurl' },
      });
    }

    return response;
  };

  // Worker-Wrapper für den Twitch HLS-Player-Worker
  const OriginalWorker = window.Worker;

  function buildWorkerPrelude(initialActive) {
    return `
(function() {
  if (self.__netshieldWorkerPatched) return;
  self.__netshieldWorkerPatched = true;
  var __nsActive = ${initialActive ? 'true' : 'false'};
  var __nsAdRe = /stitched-ad|twitch-stitched-ad|amazon-adsystem|EXT-X-DATERANGE:[^\\r\\n]*(?:stitched|ad-|commercial|X-TV-AD|CLASS="twitch-stitched-ad")|\\b(?:preroll|midroll)\\b/i;
  var __nsTrackRe = /(?:^|\\.)(?:amazon-adsystem\\.com|imasdk\\.googleapis\\.com|doubleclick\\.net|googlesyndication\\.com)$/i;
  self.addEventListener('message', function(ev) {
    if (ev && ev.data && ev.data['${WORKER_STATE_KEY}']) {
      __nsActive = Boolean(ev.data['${WORKER_STATE_KEY}'].active);
    }
  });
  var __origFetch = self.fetch.bind(self);
  function __sanitize(text) {
    var lines = text.split(/\\r?\\n/);
    var out = [];
    var skipNext = false;
    var removed = 0;
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i];
      var t = line.trim();
      if (t.indexOf('#EXT-X-DATERANGE:') === 0 && /stitched|twitch-stitched-ad|amazon-adsystem|ad-|X-TV-AD|commercial/i.test(t)) {
        removed++;
        continue;
      }
      if (t.indexOf('#EXTINF:') === 0) {
        if (/stitched|amazon-ad|commercial|live-ad|preroll|midroll/i.test(t)) {
          skipNext = true;
          removed++;
          continue;
        }
        var j = i + 1;
        while (j < lines.length && lines[j].trim() === '') j++;
        if (j < lines.length && /stitched-ad|amazon-adsystem|twitch-stitched-ad|\\\/ads?\\\//i.test(lines[j])) {
          skipNext = true;
          removed++;
          continue;
        }
      }
      if (skipNext) {
        if (t === '' || t.charAt(0) === '#') {
          out.push(line);
          continue;
        }
        skipNext = false;
        continue;
      }
      if (t !== '' && t.charAt(0) !== '#' && /stitched-ad|amazon-adsystem|twitch-stitched-ad/i.test(t)) {
        removed++;
        continue;
      }
      out.push(line);
    }
    var hasMedia = out.some(function(l) { var x = l.trim(); return x !== '' && x.charAt(0) !== '#'; });
    return hasMedia ? { text: out.join('\\n'), removed: removed } : { text: text, removed: 0 };
  }
  self.fetch = async function(input, init) {
    var urlStr = typeof input === 'string' ? input : (input && input.url) || '';
    try {
      var u = new URL(urlStr, self.location.href);
      if (__nsActive && __nsTrackRe.test(u.hostname)) {
        self.postMessage({ '${WORKER_EVENT_KEY}': { kind: 'worker-ad-tracker', segmentsRemoved: 1, method: 'worker-block' } });
        return new Response('', { status: 204 });
      }
    } catch (e) {}
    var resp = await __origFetch(input, init);
    if (!__nsActive || !resp.ok || !/ttvnw\\.net.*\\.m3u8/i.test(urlStr)) {
      return resp;
    }
    try {
      var text = await resp.clone().text();
      if (__nsAdRe.test(text)) {
        var res = __sanitize(text);
        if (res.removed > 0) {
          self.postMessage({ '${WORKER_EVENT_KEY}': { kind: 'worker-ssai', segmentsRemoved: res.removed, method: 'worker-sanitize' } });
          return new Response(res.text, {
            status: 200,
            headers: { 'Content-Type': resp.headers.get('content-type') || 'application/vnd.apple.mpegurl' }
          });
        }
      }
    } catch (e) {}
    return resp;
  };
})();
`;
  }

  function isTwitchPlayerWorkerUrl(urlStr) {
    if (!urlStr || typeof urlStr !== 'string') {
      return false;
    }
    return /^blob:/i.test(urlStr) || /(?:twitchcdn\.net|jtvnw\.net|twitch\.tv)/i.test(urlStr);
  }

  function PatchedWorker(scriptURL, options) {
    const urlStr = typeof scriptURL === 'string' ? scriptURL : scriptURL ? String(scriptURL) : '';
    const isModule = options && options.type === 'module';

    if (!isModule && isTwitchPlayerWorkerUrl(urlStr)) {
      try {
        const wrapperCode = `${buildWorkerPrelude(isProtectionActive())}\nimportScripts(${JSON.stringify(urlStr)});\n`;
        const blob = new Blob([wrapperCode], { type: 'application/javascript' });
        const blobUrl = URL.createObjectURL(blob);
        const worker = new OriginalWorker(blobUrl, options);

        wrappedWorkers.add(worker);
        worker.addEventListener(
          'message',
          (ev) => {
            if (ev && ev.data && ev.data[WORKER_EVENT_KEY]) {
              ev.stopImmediatePropagation();
              const info = ev.data[WORKER_EVENT_KEY];
              reportAdBlocked({
                channel: getCurrentChannelFromLocation(),
                kind: info.kind || 'worker-ssai',
                segmentsRemoved: info.segmentsRemoved || 1,
                method: info.method || 'worker-sanitize',
              });
            }
          },
          true
        );

        setTimeout(() => {
          try {
            URL.revokeObjectURL(blobUrl);
          } catch {
            // ignore
          }
        }, 5000);

        return worker;
      } catch {
        return new OriginalWorker(scriptURL, options);
      }
    }

    return new OriginalWorker(scriptURL, options);
  }

  PatchedWorker.prototype = OriginalWorker.prototype;
  Object.setPrototypeOf(PatchedWorker, OriginalWorker);
  window.Worker = PatchedWorker;

  // Synchronisation mit twitch-bridge.js (ISOLATED World)
  window.addEventListener('message', (event) => {
    if (event.source !== window || !event.data || typeof event.data !== 'object') {
      return;
    }
    if (event.data.source !== BRIDGE_SOURCE || event.data.type !== 'SYNC_STATE') {
      return;
    }
    const payload = event.data.payload;
    if (!payload || typeof payload !== 'object') {
      return;
    }
    state.enabled = typeof payload.enabled === 'boolean' ? payload.enabled : state.enabled;
    state.hidePromoBanners =
      typeof payload.hidePromoBanners === 'boolean'
        ? payload.hidePromoBanners
        : state.hidePromoBanners;
    state.globalPaused =
      typeof payload.globalPaused === 'boolean' ? payload.globalPaused : state.globalPaused;
    state.twitchWhitelisted =
      typeof payload.twitchWhitelisted === 'boolean'
        ? payload.twitchWhitelisted
        : state.twitchWhitelisted;

    applyDomFlagsAndStyle();
    broadcastStateToWorkers();
    restoreShrunkPlayerAndDismissPopups();
  });

  // Sofort anwenden & DOM-Observer für SPA-Navigationen
  applyDomFlagsAndStyle();
  postToBridge('HOOK_READY', { url: window.location.href });

  let observerScheduled = false;
  const observer = new MutationObserver(() => {
    if (observerScheduled) {
      return;
    }
    observerScheduled = true;
    setTimeout(() => {
      observerScheduled = false;
      applyDomFlagsAndStyle();
      restoreShrunkPlayerAndDismissPopups();
    }, 250);
  });

  const startObserver = () => {
    if (document.documentElement) {
      applyDomFlagsAndStyle();
      observer.observe(document.documentElement, {
        childList: true,
        subtree: true,
      });
    }
  };

  if (document.documentElement) {
    startObserver();
  } else {
    document.addEventListener('DOMContentLoaded', startObserver, { once: true });
  }
})();
