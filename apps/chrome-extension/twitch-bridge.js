'use strict';

(() => {
  if (window.__netshieldTwitchBridgeInstalled) {
    return;
  }
  window.__netshieldTwitchBridgeInstalled = true;

  const HOOK_SOURCE = 'netshield-twitch-hook';
  const BRIDGE_SOURCE = 'netshield-twitch-bridge';
  const DEFAULT_TWITCH_SETTINGS = {
    enabled: true,
    hidePromoBanners: true,
  };

  let currentState = {
    enabled: DEFAULT_TWITCH_SETTINGS.enabled,
    hidePromoBanners: DEFAULT_TWITCH_SETTINGS.hidePromoBanners,
    globalPaused: false,
    twitchWhitelisted: false,
  };

  function applyQuickDomFlags(state) {
    const root = document.documentElement;
    if (!root) {
      return;
    }
    const active = Boolean(state.enabled && !state.globalPaused && !state.twitchWhitelisted);
    root.dataset.netshieldTwitchActive = active ? '1' : '0';
    root.dataset.netshieldTwitchHidePromos = active && state.hidePromoBanners ? '1' : '0';
  }

  function pushStateToMainWorld(state) {
    currentState = {
      enabled: Boolean(state.enabled),
      hidePromoBanners: Boolean(state.hidePromoBanners),
      globalPaused: Boolean(state.globalPaused),
      twitchWhitelisted: Boolean(state.twitchWhitelisted),
    };
    applyQuickDomFlags(currentState);
    try {
      window.postMessage(
        {
          source: BRIDGE_SOURCE,
          type: 'SYNC_STATE',
          payload: currentState,
        },
        window.location.origin
      );
    } catch {
      // ignore if unloading
    }
  }

  function requestFullContext() {
    chrome.runtime.sendMessage({ type: 'GET_TWITCH_CONTEXT' }, (resp) => {
      if (chrome.runtime.lastError || !resp || !resp.ok || !resp.context) {
        return;
      }
      pushStateToMainWorld(resp.context);
    });
  }

  // Direkt aus chrome.storage.local vorladen, um Promo-Banner-Flash zu vermeiden
  try {
    chrome.storage.local.get({ twitchSettings: DEFAULT_TWITCH_SETTINGS }, (stored) => {
      const settings = (stored && stored.twitchSettings) || DEFAULT_TWITCH_SETTINGS;
      pushStateToMainWorld({
        ...currentState,
        enabled:
          typeof settings.enabled === 'boolean'
            ? settings.enabled
            : DEFAULT_TWITCH_SETTINGS.enabled,
        hidePromoBanners:
          typeof settings.hidePromoBanners === 'boolean'
            ? settings.hidePromoBanners
            : DEFAULT_TWITCH_SETTINGS.hidePromoBanners,
      });
      requestFullContext();
    });
  } catch {
    requestFullContext();
  }

  // Live-Updates vom Background-Worker (Pause, Whitelist, Toggle)
  chrome.runtime.onMessage.addListener((message) => {
    if (!message || typeof message !== 'object') {
      return;
    }
    if (message.type === 'TWITCH_STATE_UPDATED' && message.context) {
      pushStateToMainWorld(message.context);
    }
  });

  // Fallback-Sync über Storage-Änderungen
  chrome.storage.onChanged.addListener((changes, areaName) => {
    if (areaName !== 'local' || !changes.twitchSettings) {
      return;
    }
    const next = changes.twitchSettings.newValue || DEFAULT_TWITCH_SETTINGS;
    pushStateToMainWorld({
      ...currentState,
      enabled:
        typeof next.enabled === 'boolean' ? next.enabled : DEFAULT_TWITCH_SETTINGS.enabled,
      hidePromoBanners:
        typeof next.hidePromoBanners === 'boolean'
          ? next.hidePromoBanners
          : DEFAULT_TWITCH_SETTINGS.hidePromoBanners,
    });
  });

  // Nachrichten vom MAIN-World-Hook empfangen
  window.addEventListener('message', (event) => {
    if (event.source !== window || !event.data || typeof event.data !== 'object') {
      return;
    }
    if (event.data.source !== HOOK_SOURCE) {
      return;
    }

    if (event.data.type === 'HOOK_READY') {
      pushStateToMainWorld(currentState);
      requestFullContext();
      return;
    }

    if (event.data.type === 'AD_BLOCKED' && event.data.payload) {
      chrome.runtime.sendMessage(
        {
          type: 'TWITCH_AD_BLOCKED',
          payload: event.data.payload,
        },
        () => {
          // Fehler beim Service-Worker-Wakeup ignorieren
          void chrome.runtime.lastError;
        }
      );
    }
  });
})();
