'use strict';

const PAUSE_SECS = 300;
const REFRESH_MS = 3000;

const $ = (id) => document.getElementById(id);
const t = (key, value) => chrome.i18n.getMessage(key, value);
const language = chrome.i18n.getUILanguage();

let snapshot = null;
let busy = false;

function translatePage() {
  document.documentElement.lang = language;
  for (const el of document.querySelectorAll('[data-i18n]')) {
    el.textContent = t(el.dataset.i18n);
  }
  for (const el of document.querySelectorAll('[data-i18n-label]')) {
    el.setAttribute('aria-label', t(el.dataset.i18nLabel));
  }
}

async function send(message) {
  try {
    return (await chrome.runtime.sendMessage(message)) ?? { ok: false };
  } catch {
    // Der Hintergrunddienst startet gerade neu.
    return { ok: false };
  }
}

function showError(visible, detail) {
  $('error').hidden = !visible;
  $('error').textContent = visible ? t('failed') : '';
  $('error').title = detail ?? '';
}

function eventTarget(ev) {
  try {
    const url = new URL(ev.url);
    return url.pathname === '/' ? url.host : url.host + url.pathname;
  } catch {
    return ev.host;
  }
}

function renderEvents(events) {
  $('noEvents').hidden = events.length > 0;
  $('events').replaceChildren(
    ...events.map((ev) => {
      const row = document.createElement('li');
      const target = document.createElement('span');
      target.textContent = eventTarget(ev);
      target.title = ev.url;
      const outcome = document.createElement('span');
      outcome.textContent = t(`out_${ev.disposition}`);
      outcome.dataset.outcome = ev.disposition;
      row.append(target, outcome);
      return row;
    })
  );
}

function render() {
  const { status, domain, domainStats: stats } = snapshot;
  const connected = snapshot.connected && status;
  document.querySelector('main').hidden = false;
  $('offline').hidden = Boolean(connected);
  $('protection').hidden = !connected;
  $('site').hidden = !connected || !domain;
  $('noSite').hidden = !connected || Boolean(domain);

  if (!connected) {
    const kind = snapshot.hostInstalled ? 'offline' : 'notConnected';
    $('offlineTitle').textContent = t(kind);
    $('offlineHint').textContent = t(`${kind}Hint`);
    return;
  }

  const { state, until } = status.mode;
  const time = until && new Date(until).toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit' });
  const [title, hint, action] = {
    running: [t('on'), t('onHint'), t('pause')],
    paused: [t('paused'), t('pausedHint', time), t('resume')],
    stopped: [t('off'), t('offHint'), t('turnOn')],
  }[state];
  $('modeTitle').textContent = title;
  $('modeHint').textContent = hint;
  $('action').textContent = action;
  $('action').classList.toggle('solid', state !== 'running');
  $('power').checked = state !== 'stopped';

  $('domain').textContent = domain ?? '';
  $('blocked').textContent = (stats?.blocked_requests ?? 0).toLocaleString(language);
  $('allowAds').checked = Boolean(stats?.is_whitelisted);
  $('leave').checked = Boolean(stats?.is_bypassed);
  $('blockSite').checked = Boolean(stats?.is_blocked_by_user);
  $('cosmetic').checked = status.cosmetic_filtering_enabled && !stats?.cosmetic_disabled;
  $('cosmeticHint').hidden = status.cosmetic_filtering_enabled;
  $('autoReload').checked = snapshot.autoReload;
  renderEvents(snapshot.events);

  for (const el of document.querySelectorAll('main button, main input')) {
    el.disabled = busy;
  }
  $('cosmetic').disabled = busy || !status.cosmetic_filtering_enabled;
}

async function load() {
  const response = await send({ type: 'GET_SNAPSHOT' });
  // Eine Antwort von vor dem Klick würde den Schalter kurz zurückspringen lassen.
  if (response.snapshot && !busy) {
    snapshot = response.snapshot;
    render();
  }
}

async function run(command, reload = false) {
  if (busy) {
    return;
  }
  busy = true;
  showError(false);
  render();
  const response = await send({ type: 'COMMAND', command });
  busy = false;
  if (response.snapshot) {
    snapshot = response.snapshot;
  }
  render();
  if (!response.ok) {
    showError(snapshot.connected, response.error);
  } else if (reload && snapshot.autoReload && snapshot.tabId !== null) {
    await send({ type: 'RELOAD_ACTIVE_TAB', tabId: snapshot.tabId });
  }
}

/** Schalter, der für die geöffnete Seite eine Regel setzt oder entfernt. */
function siteSwitch(id, command) {
  $(id).addEventListener('change', (e) => run({ domain: snapshot.domain, ...command(e.target.checked) }, true));
}

translatePage();

$('power').addEventListener('change', (e) =>
  run({ type: e.target.checked ? 'start_protection' : 'stop_protection' })
);
$('action').addEventListener('click', () => {
  const commands = {
    running: { type: 'pause', duration_secs: PAUSE_SECS },
    paused: { type: 'resume' },
    stopped: { type: 'start_protection' },
  };
  run(commands[snapshot.status.mode.state]);
});
siteSwitch('allowAds', (on) => ({ type: on ? 'quick_allow_domain' : 'remove_domain_rules' }));
siteSwitch('blockSite', (on) => ({ type: on ? 'quick_block_domain' : 'remove_domain_rules' }));
siteSwitch('leave', (on) => ({ type: on ? 'add_bypass_domain' : 'remove_bypass_domain' }));
siteSwitch('cosmetic', (on) => ({ type: 'set_domain_cosmetic_disabled', disabled: !on }));
$('autoReload').addEventListener('change', (e) => {
  snapshot.autoReload = e.target.checked;
  send({ type: 'SET_AUTO_RELOAD', enabled: e.target.checked });
});
$('retry').addEventListener('click', async () => {
  $('retry').disabled = true;
  await send({ type: 'RECONNECT' });
  await load();
  $('retry').disabled = false;
});

load();
setInterval(load, REFRESH_MS);
