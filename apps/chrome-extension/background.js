'use strict';

const NATIVE_HOST_NAME = 'com.nopane.win';
const OFFLINE_ERROR_PREFIX = 'NOPANE_OFFLINE:';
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
let versionChecked = false;

const pendingRequests = new Map();

// `hostInstalled` unterscheidet „App läuft nicht“ von „Browser noch nicht eingerichtet“.
const connectionState = { connected: false, hostInstalled: true };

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

function settleAllPending() {
  for (const entry of pendingRequests.values()) {
    clearTimeout(entry.timer);
    entry.resolve(null);
  }
  pendingRequests.clear();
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

function handleNativeDisconnect(port) {
  // Firefox meldet den Grund am Port, Chromium über `lastError`.
  const lastErr = port?.error?.message || chrome.runtime.lastError?.message || '';
  nativePort = null;
  versionChecked = false;
  connectionState.connected = false;
  connectionState.hostInstalled =
    !/not found|no such native application|specified native messaging host|forbidden|denied/i.test(lastErr);

  settleAllPending();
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
  } catch {
    connectionState.connected = false;
    connectionState.hostInstalled = false;
    scheduleReconnect();
    return null;
  }
}

/** Liefert die Daten der Antwort. `error` ist die Meldung der App, bei fehlender Verbindung leer. */
async function sendControlCommand(command) {
  const port = ensurePort();
  if (!port) {
    return { ok: false };
  }
  const id = nextRequestId();
  const response = await new Promise((resolve) => {
    const timer = setTimeout(() => {
      pendingRequests.delete(id);
      resolve(null);
    }, REQUEST_TIMEOUT_MS);
    pendingRequests.set(id, { timer, resolve });
    try {
      port.postMessage({ id, command });
    } catch {
      clearTimeout(timer);
      pendingRequests.delete(id);
      nativePort = null;
      scheduleReconnect();
      resolve(null);
    }
  });

  if (!response) {
    connectionState.connected = false;
    return { ok: false };
  }
  // Der Host hat geantwortet, ist also eingerichtet.
  connectionState.hostInstalled = true;
  if (response.ok) {
    connectionState.connected = true;
    reconnectDelayMs = MIN_RECONNECT_DELAY_MS;
    return { ok: true, payload: response.payload };
  }
  if (String(response.error).startsWith(OFFLINE_ERROR_PREFIX)) {
    connectionState.connected = false;
    scheduleReconnect();
    return { ok: false };
  }
  return { ok: false, error: response.error };
}

/**
 * Ein Update der App tauscht auch die Dateien dieser Erweiterung aus. Der Browser liest sie erst
 * nach einem Neuladen. Pro App-Version höchstens einmal, falls der Ordner woanders liegt.
 */
async function reloadAfterUpdate() {
  if (versionChecked) {
    return;
  }
  versionChecked = true;
  const { payload } = await sendControlCommand({ type: 'ping' });
  const version = payload?.data?.version;
  if (!version || version === chrome.runtime.getManifest().version) {
    return;
  }
  const { reloadedFor } = await chrome.storage.local.get('reloadedFor');
  if (reloadedFor !== version) {
    await chrome.storage.local.set({ reloadedFor: version });
    chrome.runtime.reload();
  }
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

/** Zeichen statt Wörter, damit das Symbol in jeder Sprache passt. */
async function applyBadge(tabId, status, domainStats) {
  const state = connectionState.connected ? status?.mode?.state : 'offline';
  const [text, color] = {
    offline: ['!', '#565a80'],
    paused: ['II', '#825204'],
    stopped: ['×', '#565a80'],
  }[state] ?? [formatBadgeCount(domainStats?.blocked_requests), '#5c5eb6'];

  const target = typeof tabId === 'number' ? { tabId } : {};
  try {
    await chrome.action.setBadgeText({ ...target, text });
    await chrome.action.setBadgeBackgroundColor({ ...target, color });
    await chrome.action.setBadgeTextColor?.({ ...target, color: '#ffffff' });
  } catch {
    // Der Tab kann inzwischen geschlossen sein.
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
      status: null,
      tabId,
      domain,
      domainStats: null,
      events: [],
      autoReload,
    };
  }

  reloadAfterUpdate().catch(() => {});
  const status = statusResp.payload.data;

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
          sendResponse({ ok: false });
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
        sendResponse({ ok: false });
        break;
    }
  })().catch((err) => sendResponse({ ok: false, error: err?.message }));

  return true;
});

startPolling();
refreshActiveTabBadge().catch(() => {});
