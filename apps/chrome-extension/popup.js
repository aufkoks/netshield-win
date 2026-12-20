'use strict';

const PAUSE_DURATION_SECS = 300;
const POPUP_REFRESH_MS = 3000;

const els = {
  connectionPill: document.getElementById('connectionPill'),
  connectionLabel: document.getElementById('connectionLabel'),
  refreshBtn: document.getElementById('refreshBtn'),
  errorBanner: document.getElementById('errorBanner'),
  offlineCard: document.getElementById('offlineCard'),
  offlineMessage: document.getElementById('offlineMessage'),
  reconnectBtn: document.getElementById('reconnectBtn'),
  globalCard: document.getElementById('globalCard'),
  modeSubtitle: document.getElementById('modeSubtitle'),
  globalBlockedBadge: document.getElementById('globalBlockedBadge'),
  toggleProtectionBtn: document.getElementById('toggleProtectionBtn'),
  pauseResumeBtn: document.getElementById('pauseResumeBtn'),
  domainCard: document.getElementById('domainCard'),
  activeDomain: document.getElementById('activeDomain'),
  reloadTabBtn: document.getElementById('reloadTabBtn'),
  noDomainNotice: document.getElementById('noDomainNotice'),
  domainControls: document.getElementById('domainControls'),
  statBlocked: document.getElementById('statBlocked'),
  statAllowed: document.getElementById('statAllowed'),
  statBypassed: document.getElementById('statBypassed'),
  toggleAllowAds: document.getElementById('toggleAllowAds'),
  toggleHttpsBypass: document.getElementById('toggleHttpsBypass'),
  toggleBlockDomain: document.getElementById('toggleBlockDomain'),
  toggleCosmetic: document.getElementById('toggleCosmetic'),
  cosmeticHint: document.getElementById('cosmeticHint'),
  autoReloadCheckbox: document.getElementById('autoReloadCheckbox'),
  twitchCard: document.getElementById('twitchCard'),
  twitchStatusBadge: document.getElementById('twitchStatusBadge'),
  twitchSubtitle: document.getElementById('twitchSubtitle'),
  twitchResetBtn: document.getElementById('twitchResetBtn'),
  toggleTwitchAdblock: document.getElementById('toggleTwitchAdblock'),
  toggleTwitchPromoBanners: document.getElementById('toggleTwitchPromoBanners'),
  twitchAdsBlocked: document.getElementById('twitchAdsBlocked'),
  twitchTimeSaved: document.getElementById('twitchTimeSaved'),
  twitchBadges: document.getElementById('twitchBadges'),
  logCard: document.getElementById('logCard'),
  eventCountBadge: document.getElementById('eventCountBadge'),
  eventList: document.getElementById('eventList'),
  footerProxy: document.getElementById('footerProxy'),
  footerRules: document.getElementById('footerRules'),
};

let currentSnapshot = null;
let busy = false;
let refreshInterval = null;

function sendBgMessage(message) {
  return new Promise((resolve) => {
    chrome.runtime.sendMessage(message, (response) => {
      if (chrome.runtime.lastError) {
        resolve({ ok: false, error: chrome.runtime.lastError.message });
        return;
      }
      resolve(response || { ok: false, error: 'Keine Antwort vom Hintergrunddienst' });
    });
  });
}

function showError(message) {
  if (!message) {
    els.errorBanner.classList.add('hidden');
    els.errorBanner.textContent = '';
    return;
  }
  els.errorBanner.textContent = message;
  els.errorBanner.classList.remove('hidden');
}

function formatNumber(n) {
  return new Intl.NumberFormat('de-DE').format(Number(n) || 0);
}

function formatTime(isoString) {
  if (!isoString) {
    return '';
  }
  const date = new Date(isoString);
  if (Number.isNaN(date.getTime())) {
    return '';
  }
  return date.toLocaleTimeString('de-DE', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

function formatShortTime(isoString) {
  if (!isoString) {
    return '';
  }
  const date = new Date(isoString);
  if (Number.isNaN(date.getTime())) {
    return '';
  }
  return date.toLocaleTimeString('de-DE', {
    hour: '2-digit',
    minute: '2-digit',
  });
}

function dispositionLabel(disposition) {
  switch (disposition) {
    case 'blocked':
      return 'Block';
    case 'allowed':
      return 'OK';
    case 'bypassed':
      return 'Bypass';
    case 'paused_allow':
      return 'Pause';
    case 'error':
      return 'Fehler';
    default:
      return String(disposition || '?');
  }
}

function compactEventUrl(ev) {
  if (!ev) {
    return '';
  }
  const raw = ev.url || ev.host || '';
  try {
    const parsed = new URL(raw);
    const path = `${parsed.pathname}${parsed.search}`;
    return path === '/' ? parsed.host : `${parsed.host}${path}`;
  } catch {
    return raw;
  }
}

function renderEvents(events) {
  els.eventList.replaceChildren();
  const list = Array.isArray(events) ? events : [];
  els.eventCountBadge.textContent = String(list.length);

  if (list.length === 0) {
    const empty = document.createElement('div');
    empty.className = 'empty-notice';
    empty.textContent =
      currentSnapshot && currentSnapshot.domain
        ? 'Noch keine Anfragen für diese Domain.'
        : 'Keine aktive Domain für das Mini-Log.';
    els.eventList.appendChild(empty);
    return;
  }

  for (const ev of list.slice(0, 8)) {
    const row = document.createElement('div');
    row.className = 'event-row';
    const tooltipParts = [ev.url || ev.host || ''];
    if (ev.matched_rule) {
      tooltipParts.push(`Regel: ${ev.matched_rule}`);
    }
    if (ev.list_id) {
      tooltipParts.push(`Liste: ${ev.list_id}`);
    }
    row.title = tooltipParts.join(' — ');

    const tag = document.createElement('span');
    tag.className = `disp-tag disp-tag--${ev.disposition || 'error'}`;
    tag.textContent = dispositionLabel(ev.disposition);

    const target = document.createElement('span');
    target.className = 'event-target mono';
    target.textContent = compactEventUrl(ev);

    const meta = document.createElement('span');
    meta.className = 'event-meta';
    if (ev.cosmetic_applied) {
      const cssPill = document.createElement('span');
      cssPill.className = 'css-pill';
      cssPill.textContent = 'CSS';
      meta.appendChild(cssPill);
    }
    const ts = document.createElement('span');
    ts.textContent = formatTime(ev.timestamp);
    meta.appendChild(ts);

    row.appendChild(tag);
    row.appendChild(target);
    row.appendChild(meta);
    els.eventList.appendChild(row);
  }
}

function formatDurationCompact(totalSeconds) {
  const secs = Math.max(0, Math.floor(Number(totalSeconds) || 0));
  if (secs >= 3600) {
    const hours = Math.floor(secs / 3600);
    const mins = Math.floor((secs % 3600) / 60);
    return `${String(hours).padStart(2, '0')}:${String(mins).padStart(2, '0')} h`;
  }
  const mins = Math.floor(secs / 60);
  const rem = secs % 60;
  return `${String(mins).padStart(2, '0')}:${String(rem).padStart(2, '0')}`;
}

function renderTwitchCard(twitch) {
  if (!twitch || typeof twitch !== 'object') {
    return;
  }
  const settings = twitch.settings || { enabled: true, hidePromoBanners: true };
  const stats = twitch.stats || { adsBlocked: 0, estimatedSecondsSaved: 0, achievements: [] };
  const catalog = Array.isArray(twitch.achievementsCatalog) ? twitch.achievementsCatalog : [];
  const unlocked = new Set(Array.isArray(stats.achievements) ? stats.achievements : []);

  els.toggleTwitchAdblock.checked = Boolean(settings.enabled);
  els.toggleTwitchPromoBanners.checked = Boolean(settings.hidePromoBanners);
  els.toggleTwitchAdblock.disabled = busy;
  els.toggleTwitchPromoBanners.disabled = busy || !settings.enabled;
  els.twitchResetBtn.disabled = busy || (stats.adsBlocked === 0 && stats.estimatedSecondsSaved === 0);

  els.twitchStatusBadge.classList.remove('metric-chip--twitch-off', 'metric-chip--twitch-paused');
  if (!settings.enabled) {
    els.twitchStatusBadge.textContent = 'Aus';
    els.twitchStatusBadge.classList.add('metric-chip--twitch-off');
    els.twitchSubtitle.textContent = 'Twitch-Adblock deaktiviert';
  } else if (twitch.globalPaused || twitch.twitchWhitelisted) {
    els.twitchStatusBadge.textContent = 'Pausiert';
    els.twitchStatusBadge.classList.add('metric-chip--twitch-paused');
    els.twitchSubtitle.textContent = twitch.twitchWhitelisted
      ? 'Pausiert · twitch.tv erlaubt'
      : 'Pausiert durch NetShieldWin';
  } else {
    els.twitchStatusBadge.textContent = 'Aktiv';
    els.twitchSubtitle.textContent = 'SSAI-Werbung & Purple Screen';
  }

  els.twitchAdsBlocked.textContent = formatNumber(stats.adsBlocked);
  els.twitchTimeSaved.textContent = formatDurationCompact(stats.estimatedSecondsSaved);

  els.twitchBadges.replaceChildren();
  for (const item of catalog) {
    const isUnlocked = unlocked.has(item.id);
    const badge = document.createElement('span');
    badge.className = isUnlocked
      ? 'achievement-badge achievement-badge--unlocked'
      : 'achievement-badge';
    badge.title = isUnlocked ? `${item.label} (freigeschaltet)` : `${item.label} (noch gesperrt)`;

    const icon = document.createElement('span');
    icon.className = 'achievement-badge__icon';
    icon.textContent = item.icon || '★';

    const label = document.createElement('span');
    label.textContent = item.label;

    badge.appendChild(icon);
    badge.appendChild(label);
    els.twitchBadges.appendChild(badge);
  }
}

function renderSnapshot(snapshot) {
  currentSnapshot = snapshot;
  if (!snapshot) {
    return;
  }

  els.autoReloadCheckbox.checked = Boolean(snapshot.autoReload);
  renderTwitchCard(snapshot.twitch);

  const isConnected = Boolean(snapshot.connected && snapshot.status);
  const status = snapshot.status;
  const modeState = status && status.mode ? status.mode.state : 'stopped';

  // Connection pill
  els.connectionPill.classList.remove(
    'status-pill--online',
    'status-pill--paused',
    'status-pill--offline'
  );
  if (!isConnected) {
    els.connectionPill.classList.add('status-pill--offline');
    els.connectionLabel.textContent = 'App nicht gestartet';
  } else if (modeState === 'paused') {
    els.connectionPill.classList.add('status-pill--paused');
    els.connectionLabel.textContent = 'Pausiert';
  } else {
    els.connectionPill.classList.add('status-pill--online');
    els.connectionLabel.textContent = 'Verbunden';
  }

  // Offline Card visibility
  if (!isConnected) {
    els.offlineCard.classList.remove('hidden');
    els.offlineMessage.textContent =
      snapshot.hostInstalled === false
        ? 'Der Native Messaging Host (com.netshield.win) ist noch nicht registriert. Bitte führe register-native-host.ps1 aus und lade danach neu.'
        : 'NetShieldWin ist aktuell nicht gestartet. Starte die Desktop-App oder den CLI-Runner und klicke auf „Erneut verbinden“.';
    els.globalCard.classList.add('hidden');
    els.domainCard.classList.add('hidden');
    els.logCard.classList.add('hidden');
    els.footerProxy.textContent = 'Offline';
    els.footerRules.textContent = 'Pipe nicht erreichbar';
    return;
  }

  els.offlineCard.classList.add('hidden');
  els.globalCard.classList.remove('hidden');
  els.domainCard.classList.remove('hidden');
  els.logCard.classList.remove('hidden');

  // Global protection card
  const totalBlocked = status.proxy_stats ? status.proxy_stats.blocked_requests : 0;
  els.globalBlockedBadge.textContent = `${formatNumber(totalBlocked)} blockiert`;

  els.toggleProtectionBtn.disabled = busy;
  els.pauseResumeBtn.disabled = busy;

  els.toggleProtectionBtn.classList.remove('btn--primary', 'btn--success', 'btn--secondary');
  els.pauseResumeBtn.classList.remove('btn--secondary', 'btn--warning');

  if (modeState === 'running') {
    els.modeSubtitle.textContent = status.system_proxy_active
      ? 'Schutz aktiv · Systemproxy EIN'
      : 'Schutz aktiv · Proxy lokal aktiv';
    els.toggleProtectionBtn.textContent = 'Schutz Aus';
    els.toggleProtectionBtn.classList.add('btn--secondary');
    els.pauseResumeBtn.textContent = '5 Min pausieren';
    els.pauseResumeBtn.classList.add('btn--secondary');
    els.pauseResumeBtn.disabled = busy;
  } else if (modeState === 'paused') {
    const untilText = status.mode.until ? ` bis ${formatShortTime(status.mode.until)}` : '';
    els.modeSubtitle.textContent = `Schutz pausiert${untilText}`;
    els.toggleProtectionBtn.textContent = 'Schutz Aus';
    els.toggleProtectionBtn.classList.add('btn--secondary');
    els.pauseResumeBtn.textContent = 'Fortsetzen';
    els.pauseResumeBtn.classList.add('btn--warning');
    els.pauseResumeBtn.disabled = busy;
  } else {
    els.modeSubtitle.textContent = 'Schutz deaktiviert';
    els.toggleProtectionBtn.textContent = 'Schutz Ein';
    els.toggleProtectionBtn.classList.add('btn--primary');
    els.pauseResumeBtn.textContent = '5 Min pausieren';
    els.pauseResumeBtn.classList.add('btn--secondary');
    els.pauseResumeBtn.disabled = true;
  }

  // Active tab domain card
  const domain = snapshot.domain;
  const stats = snapshot.domainStats;
  if (!domain) {
    els.activeDomain.textContent = 'Keine Webseite';
    els.reloadTabBtn.disabled = true;
    els.noDomainNotice.classList.remove('hidden');
    els.domainControls.classList.add('hidden');
  } else {
    els.activeDomain.textContent = domain;
    els.activeDomain.title = domain;
    els.reloadTabBtn.disabled = busy;
    els.noDomainNotice.classList.add('hidden');
    els.domainControls.classList.remove('hidden');

    els.statBlocked.textContent = formatNumber(stats ? stats.blocked_requests : 0);
    els.statAllowed.textContent = formatNumber(stats ? stats.allowed_requests : 0);
    els.statBypassed.textContent = formatNumber(stats ? stats.bypassed_connections : 0);

    const isWhitelisted = Boolean(stats && stats.is_whitelisted);
    const isBypassed = Boolean(stats && stats.is_bypassed);
    const isBlockedByUser = Boolean(stats && stats.is_blocked_by_user);
    const cosmeticDisabled = Boolean(stats && stats.cosmetic_disabled);

    els.toggleAllowAds.checked = isWhitelisted;
    els.toggleHttpsBypass.checked = isBypassed;
    els.toggleBlockDomain.checked = isBlockedByUser;
    els.toggleCosmetic.checked = !cosmeticDisabled;

    els.toggleAllowAds.disabled = busy;
    els.toggleHttpsBypass.disabled = busy;
    els.toggleBlockDomain.disabled = busy;
    els.toggleCosmetic.disabled = busy || !status.cosmetic_filtering_enabled;

    if (!status.cosmetic_filtering_enabled) {
      els.cosmeticHint.textContent = 'Global in NetShieldWin deaktiviert';
    } else if (isBypassed) {
      els.cosmeticHint.textContent = 'Bei aktivem HTTPS-Bypass automatisch inaktiv';
    } else {
      els.cosmeticHint.textContent = 'Werbe-Elemente per CSS ausblenden';
    }
  }

  // Mini-log
  renderEvents(snapshot.events);

  // Footer
  const port = status.bind_addr;
  els.footerProxy.textContent = port ? `127.0.0.1:${port}` : 'Proxy inaktiv';
  const activeRules = status.filter_stats ? status.filter_stats.active_rules : 0;
  const activeLists = status.filter_stats ? status.filter_stats.active_lists : 0;
  els.footerRules.textContent = `${formatNumber(activeRules)} Regeln · ${activeLists} Listen`;
}

async function loadSnapshot() {
  const resp = await sendBgMessage({ type: 'GET_SNAPSHOT' });
  if (resp && resp.snapshot) {
    renderSnapshot(resp.snapshot);
  }
}

async function runCommand(command, options = {}) {
  if (busy) {
    return;
  }
  busy = true;
  showError('');
  if (currentSnapshot) {
    renderSnapshot(currentSnapshot);
  }

  try {
    const resp = await sendBgMessage({ type: 'COMMAND', command });
    if (resp && resp.snapshot) {
      renderSnapshot(resp.snapshot);
    }
    if (!resp || !resp.ok) {
      showError((resp && resp.error) || 'Befehl konnte nicht ausgeführt werden.');
      return;
    }
    if (options.reloadIfEnabled && currentSnapshot && currentSnapshot.autoReload && currentSnapshot.tabId !== null) {
      await sendBgMessage({ type: 'RELOAD_ACTIVE_TAB', tabId: currentSnapshot.tabId });
    }
  } finally {
    busy = false;
    if (currentSnapshot) {
      renderSnapshot(currentSnapshot);
    }
  }
}

els.refreshBtn.addEventListener('click', async () => {
  showError('');
  await loadSnapshot();
});

els.reconnectBtn.addEventListener('click', async () => {
  if (busy) {
    return;
  }
  busy = true;
  els.reconnectBtn.disabled = true;
  showError('');
  try {
    const resp = await sendBgMessage({ type: 'RECONNECT' });
    if (resp && resp.snapshot) {
      renderSnapshot(resp.snapshot);
    }
  } finally {
    busy = false;
    els.reconnectBtn.disabled = false;
  }
});

els.toggleProtectionBtn.addEventListener('click', async () => {
  if (!currentSnapshot || !currentSnapshot.status) {
    return;
  }
  const state = currentSnapshot.status.mode ? currentSnapshot.status.mode.state : 'stopped';
  const command =
    state === 'stopped' ? { type: 'start_protection' } : { type: 'stop_protection' };
  await runCommand(command);
});

els.pauseResumeBtn.addEventListener('click', async () => {
  if (!currentSnapshot || !currentSnapshot.status) {
    return;
  }
  const state = currentSnapshot.status.mode ? currentSnapshot.status.mode.state : 'stopped';
  const command =
    state === 'paused'
      ? { type: 'resume' }
      : { type: 'pause', duration_secs: PAUSE_DURATION_SECS };
  await runCommand(command);
});

els.toggleAllowAds.addEventListener('change', async () => {
  if (!currentSnapshot || !currentSnapshot.domain) {
    return;
  }
  const domain = currentSnapshot.domain;
  const command = els.toggleAllowAds.checked
    ? { type: 'quick_allow_domain', domain }
    : { type: 'remove_domain_rules', domain };
  await runCommand(command, { reloadIfEnabled: true });
});

els.toggleHttpsBypass.addEventListener('change', async () => {
  if (!currentSnapshot || !currentSnapshot.domain) {
    return;
  }
  const domain = currentSnapshot.domain;
  const command = els.toggleHttpsBypass.checked
    ? { type: 'add_bypass_domain', domain }
    : { type: 'remove_bypass_domain', domain };
  await runCommand(command, { reloadIfEnabled: true });
});

els.toggleBlockDomain.addEventListener('change', async () => {
  if (!currentSnapshot || !currentSnapshot.domain) {
    return;
  }
  const domain = currentSnapshot.domain;
  const command = els.toggleBlockDomain.checked
    ? { type: 'quick_block_domain', domain }
    : { type: 'remove_domain_rules', domain };
  await runCommand(command, { reloadIfEnabled: true });
});

els.toggleCosmetic.addEventListener('change', async () => {
  if (!currentSnapshot || !currentSnapshot.domain) {
    return;
  }
  const domain = currentSnapshot.domain;
  const disabled = !els.toggleCosmetic.checked;
  await runCommand(
    { type: 'set_domain_cosmetic_disabled', domain, disabled },
    { reloadIfEnabled: true }
  );
});

els.autoReloadCheckbox.addEventListener('change', async () => {
  const enabled = els.autoReloadCheckbox.checked;
  await sendBgMessage({ type: 'SET_AUTO_RELOAD', enabled });
  if (currentSnapshot) {
    currentSnapshot.autoReload = enabled;
  }
});

els.reloadTabBtn.addEventListener('click', async () => {
  if (!currentSnapshot || currentSnapshot.tabId === null) {
    return;
  }
  await sendBgMessage({ type: 'RELOAD_ACTIVE_TAB', tabId: currentSnapshot.tabId });
});

async function updateTwitchSettings(partial) {
  if (busy) {
    return;
  }
  busy = true;
  showError('');
  try {
    const resp = await sendBgMessage({ type: 'SET_TWITCH_SETTINGS', settings: partial });
    if (resp && resp.snapshot) {
      renderSnapshot(resp.snapshot);
    }
    if (!resp || !resp.ok) {
      showError((resp && resp.error) || 'Twitch-Einstellung konnte nicht gespeichert werden.');
    }
  } finally {
    busy = false;
    if (currentSnapshot) {
      renderSnapshot(currentSnapshot);
    }
  }
}

els.toggleTwitchAdblock.addEventListener('change', async () => {
  await updateTwitchSettings({ enabled: els.toggleTwitchAdblock.checked });
});

els.toggleTwitchPromoBanners.addEventListener('change', async () => {
  await updateTwitchSettings({ hidePromoBanners: els.toggleTwitchPromoBanners.checked });
});

els.twitchResetBtn.addEventListener('click', async () => {
  if (busy) {
    return;
  }
  busy = true;
  showError('');
  try {
    const resp = await sendBgMessage({ type: 'RESET_TWITCH_STATS' });
    if (resp && resp.snapshot) {
      renderSnapshot(resp.snapshot);
    }
  } finally {
    busy = false;
    if (currentSnapshot) {
      renderSnapshot(currentSnapshot);
    }
  }
});

window.addEventListener('unload', () => {
  if (refreshInterval !== null) {
    clearInterval(refreshInterval);
    refreshInterval = null;
  }
});

loadSnapshot().then(() => {
  refreshInterval = setInterval(() => {
    if (!busy) {
      loadSnapshot().catch(() => {});
    }
  }, POPUP_REFRESH_MS);
});
