'use strict';

const NATIVE_HOST_NAME = 'com.netshield.win';
const OFFLINE_ERROR_PREFIX = 'NETSHIELD_OFFLINE:';
const REQUEST_TIMEOUT_MS = 5000;
const POLL_INTERVAL_MS = 4000;
const MIN_RECONNECT_DELAY_MS = 2000;
const MAX_RECONNECT_DELAY_MS = 15000;
const DEFAULT_EVENT_LIMIT = 8;

let nativePort = null;
let requestCounter = 0;
let reconnectTimer = null;
let reconnectDelayMs = MIN_RECONNECT_DELAY_MS;
let pollTimer = null;

const pendingRequests = new Map();

const connectionState = {
  connected: false,
  hostInstalled: true,
  offlineReason: 'NetShieldWin nicht gestartet',
  lastStatus: null,
};

function nextRequestId() {
  requestCounter += 1;
  return `ext-${requestCounter}-${Date.now()}`;
}

function clearReconnectTimer() {
  if (reconnectTimer !== null) {
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
  }
}

function scheduleReconnect() {
  if (reconnectTimer !== null) {
    return;
  }
  const delay = reconnectDelayMs;
  reconnectDelayMs = Math.min(reconnectDelayMs * 2, MAX_RECONNECT_DELAY_MS);
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    refreshActiveTabBadge().catch(() => {});
  }, delay);
}

function rejectAllPending(reason) {
  for (const [id, entry] of pendingRequests.entries()) {
    clearTimeout(entry.timer);
    entry.reject(new Error(reason));
    pendingRequests.delete(id);
  }
}

function handleNativeMessage(message) {
  if (!message || typeof message !== 'object' || typeof message.id !== 'string') {
    return;
  }
  const entry = pendingRequests.get(message.id);
  if (!entry) {
    return;
  }
  clearTimeout(entry.timer);
  pendingRequests.delete(message.id);
  entry.resolve(message);
}

function handleNativeDisconnect() {
  const lastErr = chrome.runtime.lastError ? chrome.runtime.lastError.message : '';
  nativePort = null;
  connectionState.connected = false;
  connectionState.lastStatus = null;

  const isMissingHost =
    /not found|specified native messaging host/i.test(lastErr) ||
    /forbidden|access.*denied/i.test(lastErr);

  connectionState.hostInstalled = !isMissingHost;
  connectionState.offlineReason = isMissingHost
    ? 'Native Messaging Host nicht registriert (register-native-host.ps1 ausführen)'
    : 'NetShieldWin nicht gestartet';

  rejectAllPending(connectionState.offlineReason);
  scheduleReconnect();
}

function ensurePort() {
  if (nativePort) {
    return nativePort;
  }
  clearReconnectTimer();
  try {
    const port = chrome.runtime.connectNative(NATIVE_HOST_NAME);
    port.onMessage.addListener(handleNativeMessage);
    port.onDisconnect.addListener(handleNativeDisconnect);
    nativePort = port;
    return port;
  } catch (err) {
    connectionState.connected = false;
    connectionState.hostInstalled = false;
    connectionState.offlineReason =
      err && err.message ? err.message : 'Verbindung zum Native Messaging Host fehlgeschlagen';
    scheduleReconnect();
    return null;
  }
}

function sendControlCommand(command) {
  return new Promise((resolve) => {
    const port = ensurePort();
    if (!port) {
      resolve({
        ok: false,
        offline: true,
        payload: null,
        error: connectionState.offlineReason,
      });
      return;
    }

    const id = nextRequestId();
    const timer = setTimeout(() => {
      pendingRequests.delete(id);
      connectionState.connected = false;
      connectionState.offlineReason = 'Zeitüberschreitung bei NetShieldWin';
      resolve({
        ok: false,
        offline: true,
        payload: null,
        error: connectionState.offlineReason,
      });
    }, REQUEST_TIMEOUT_MS);

    pendingRequests.set(id, {
      timer,
      resolve: (resp) => {
        if (resp.ok) {
          connectionState.connected = true;
          connectionState.hostInstalled = true;
          connectionState.offlineReason = '';
          reconnectDelayMs = MIN_RECONNECT_DELAY_MS;
          resolve({
            ok: true,
            offline: false,
            payload: resp.payload || null,
            error: null,
          });
          return;
        }

        const errText = typeof resp.error === 'string' ? resp.error : 'Unbekannter Fehler';
        const isOffline = errText.startsWith(OFFLINE_ERROR_PREFIX);
        if (isOffline) {
          connectionState.connected = false;
          connectionState.hostInstalled = true;
          connectionState.lastStatus = null;
          connectionState.offlineReason = 'NetShieldWin nicht gestartet';
          scheduleReconnect();
        }
        resolve({
          ok: false,
          offline: isOffline,
          payload: null,
          error: isOffline ? 'NetShieldWin nicht gestartet' : errText,
        });
      },
      reject: (err) => {
        resolve({
          ok: false,
          offline: true,
          payload: null,
          error: err && err.message ? err.message : connectionState.offlineReason,
        });
      },
    });

    try {
      port.postMessage({ id, command });
    } catch (err) {
      clearTimeout(timer);
      pendingRequests.delete(id);
      nativePort = null;
      connectionState.connected = false;
      connectionState.offlineReason =
        err && err.message ? err.message : 'Verbindung zu NetShieldWin verloren';
      scheduleReconnect();
      resolve({
        ok: false,
        offline: true,
        payload: null,
        error: connectionState.offlineReason,
      });
    }
  });
}

function extractDomainFromUrl(rawUrl) {
  if (!rawUrl || typeof rawUrl !== 'string') {
    return null;
  }
  try {
    const parsed = new URL(rawUrl);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return null;
    }
    const host = parsed.hostname.toLowerCase().replace(/\.$/, '');
    return host.length > 0 ? host : null;
  } catch {
    return null;
  }
}

async function getActiveTab() {
  try {
    const tabs = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
    if (tabs && tabs.length > 0) {
      return tabs[0];
    }
    const fallbackTabs = await chrome.tabs.query({ active: true, currentWindow: true });
    return fallbackTabs && fallbackTabs.length > 0 ? fallbackTabs[0] : null;
  } catch {
    return null;
  }
}

function formatBadgeCount(count) {
  const n = Number(count) || 0;
  if (n <= 0) {
    return '';
  }
  if (n < 1000) {
    return String(n);
  }
  if (n < 10000) {
    return `${(n / 1000).toFixed(1)}k`;
  }
  return '9k+';
}

async function applyBadge(tabId, status, domainStats) {
  let text = '';
  let bgColor = '#fa5252';
  let textColor = '#ffffff';

  if (!connectionState.connected) {
    text = 'OFF';
    bgColor = '#5c5f66';
    textColor = '#ffffff';
  } else if (status && status.mode && status.mode.state === 'paused') {
    text = 'PAU';
    bgColor = '#fab005';
    textColor = '#1a1b1e';
  } else if (status && status.mode && status.mode.state === 'stopped') {
    text = 'AUS';
    bgColor = '#5c5f66';
    textColor = '#ffffff';
  } else {
    text = formatBadgeCount(domainStats ? domainStats.blocked_requests : 0);
    bgColor = '#fa5252';
    textColor = '#ffffff';
  }

  const target = typeof tabId === 'number' ? { tabId } : {};
  try {
    await chrome.action.setBadgeText({ ...target, text });
    await chrome.action.setBadgeBackgroundColor({ ...target, color: bgColor });
    if (typeof chrome.action.setBadgeTextColor === 'function') {
      await chrome.action.setBadgeTextColor({ ...target, color: textColor });
    }
  } catch {
    // Tab kann zwischenzeitlich geschlossen worden sein — sicher ignorieren.
  }
}

async function getAutoReloadPref() {
  try {
    const stored = await chrome.storage.local.get({ autoReloadOnRuleChange: true });
    return Boolean(stored.autoReloadOnRuleChange);
  } catch {
    return true;
  }
}

async function buildSnapshot(includeEvents) {
  const [tab, autoReload] = await Promise.all([getActiveTab(), getAutoReloadPref()]);
  const tabId = tab && typeof tab.id === 'number' ? tab.id : null;
  const domain = tab ? extractDomainFromUrl(tab.url) : null;

  const statusResp = await sendControlCommand({ type: 'get_status' });
  if (!statusResp.ok || !statusResp.payload || statusResp.payload.type !== 'status') {
    await applyBadge(tabId, null, null);
    return {
      connected: false,
      hostInstalled: connectionState.hostInstalled,
      offlineReason: statusResp.error || connectionState.offlineReason,
      status: null,
      tabId,
      domain,
      domainStats: null,
      events: [],
      autoReload,
    };
  }

  const status = statusResp.payload.data;
  connectionState.lastStatus = status;

  let domainStats = null;
  let events = [];

  if (domain) {
    const requests = [sendControlCommand({ type: 'get_domain_stats', domain })];
    if (includeEvents) {
      requests.push(
        sendControlCommand({
          type: 'recent_events',
          limit: DEFAULT_EVENT_LIMIT,
          domain_filter: domain,
        })
      );
    }

    const [statsResp, eventsResp] = await Promise.all(requests);
    if (statsResp && statsResp.ok && statsResp.payload && statsResp.payload.type === 'domain_stats') {
      domainStats = statsResp.payload.data;
    }
    if (eventsResp && eventsResp.ok && eventsResp.payload && eventsResp.payload.type === 'events') {
      events = Array.isArray(eventsResp.payload.data) ? eventsResp.payload.data : [];
    }
  }

  await applyBadge(tabId, status, domainStats);

  return {
    connected: true,
    hostInstalled: true,
    offlineReason: '',
    status,
    tabId,
    domain,
    domainStats,
    events,
    autoReload,
  };
}

async function refreshActiveTabBadge() {
  await buildSnapshot(false);
}

function startPolling() {
  if (pollTimer !== null) {
    return;
  }
  pollTimer = setInterval(() => {
    refreshActiveTabBadge().catch(() => {});
  }, POLL_INTERVAL_MS);
}

chrome.runtime.onInstalled.addListener(() => {
  startPolling();
  refreshActiveTabBadge().catch(() => {});
});

chrome.runtime.onStartup.addListener(() => {
  startPolling();
  refreshActiveTabBadge().catch(() => {});
});

chrome.tabs.onActivated.addListener(() => {
  refreshActiveTabBadge().catch(() => {});
});

chrome.tabs.onUpdated.addListener((_tabId, changeInfo, tab) => {
  if (!tab || !tab.active) {
    return;
  }
  if (changeInfo.status === 'complete' || typeof changeInfo.url === 'string') {
    refreshActiveTabBadge().catch(() => {});
  }
});

chrome.windows.onFocusChanged.addListener((windowId) => {
  if (windowId !== chrome.windows.WINDOW_ID_NONE) {
    refreshActiveTabBadge().catch(() => {});
  }
});

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (!message || typeof message !== 'object') {
    return false;
  }

  (async () => {
    switch (message.type) {
      case 'GET_SNAPSHOT': {
        const snapshot = await buildSnapshot(true);
        sendResponse({ ok: true, snapshot });
        break;
      }
      case 'COMMAND': {
        if (!message.command || typeof message.command !== 'object') {
          sendResponse({ ok: false, error: 'Ungültiges Kommando' });
          break;
        }
        const cmdResp = await sendControlCommand(message.command);
        const snapshot = await buildSnapshot(true);
        sendResponse({
          ok: cmdResp.ok,
          error: cmdResp.error,
          snapshot,
        });
        break;
      }
      case 'RECONNECT': {
        if (nativePort) {
          try {
            nativePort.disconnect();
          } catch {
            // ignorieren
          }
          nativePort = null;
        }
        clearReconnectTimer();
        reconnectDelayMs = MIN_RECONNECT_DELAY_MS;
        const snapshot = await buildSnapshot(true);
        sendResponse({ ok: snapshot.connected, snapshot });
        break;
      }
      case 'SET_AUTO_RELOAD': {
        const enabled = Boolean(message.enabled);
        await chrome.storage.local.set({ autoReloadOnRuleChange: enabled });
        sendResponse({ ok: true, autoReload: enabled });
        break;
      }
      case 'RELOAD_ACTIVE_TAB': {
        let targetTabId = typeof message.tabId === 'number' ? message.tabId : null;
        if (targetTabId === null) {
          const tab = await getActiveTab();
          targetTabId = tab && typeof tab.id === 'number' ? tab.id : null;
        }
        if (targetTabId !== null) {
          await chrome.tabs.reload(targetTabId);
        }
        sendResponse({ ok: true });
        break;
      }
      default:
        sendResponse({ ok: false, error: `Unbekannter Nachrichtentyp: ${message.type}` });
        break;
    }
  })().catch((err) => {
    sendResponse({
      ok: false,
      error: err && err.message ? err.message : 'Interner Erweiterungsfehler',
    });
  });

  return true;
});

startPolling();
refreshActiveTabBadge().catch(() => {});
