/*
 * Panel UI. Runs in the plugin sandbox (no direct network), so it asks the
 * plugin brain over BroadcastChannel and renders the answer.
 */

const PLUGIN_ID = 'solar-energy-hub';
const CHANNEL = 'solar-energy-hub';
const channel = new BroadcastChannel(CHANNEL);
const pending = new Map();
let refreshing = false;

channel.onmessage = function (event) {
  const msg = event.data || {};
  const resolve = pending.get(msg.reqId);
  if (!resolve) return;
  pending.delete(msg.reqId);
  resolve(msg);
};

function ask(type, payload) {
  const reqId =
    typeof crypto !== 'undefined' && crypto.randomUUID
      ? crypto.randomUUID()
      : String(Date.now()) + '-' + Math.random().toString(16).slice(2);
  return new Promise((resolve, reject) => {
    let attempts = 0;
    const timer = setInterval(() => {
      if (attempts++ > 8) {
        clearInterval(timer);
        pending.delete(reqId);
        reject(new Error('The plugin brain did not answer.'));
        return;
      }
      channel.postMessage(Object.assign({ type, reqId }, payload || {}));
    }, 700);
    pending.set(reqId, (msg) => {
      clearInterval(timer);
      resolve(msg);
    });
    channel.postMessage(Object.assign({ type, reqId }, payload || {}));
  });
}

async function wake() {
  try {
    await fetch('cindy-ghost://' + PLUGIN_ID + '/wake');
  } catch (_) {
    /* older host: the brain may already be running */
  }
}

function watts(value) {
  if (value == null || isNaN(value)) return '–';
  const number = Number(value);
  if (Math.abs(number) >= 1000) return (number / 1000).toFixed(2) + ' kW';
  return Math.round(number) + ' W';
}

function percent(value) {
  return value == null || isNaN(value) ? '–' : Math.round(Number(value)) + '%';
}

function set(id, text) {
  const element = document.getElementById(id);
  if (element) element.textContent = text;
}

function setStale(cardId, stale) {
  const card = document.getElementById(cardId);
  if (card) card.classList.toggle('stale', !!stale);
}

function render(overview) {
  const values = (overview && overview.values) || {};
  const read = (name) => (values[name] ? values[name].value : null);
  set('pv', watts(read('pv_power')));
  set('grid', watts(read('grid_power')));
  set('load', watts(read('load_power')));
  set('soc', percent(read('battery_soc')));
  set('battery', watts(read('battery_power')));
  setStale('card-pv', values.pv_power && values.pv_power.stale);
  setStale('card-grid', values.grid_power && values.grid_power.stale);
  setStale('card-load', values.load_power && values.load_power.stale);
  setStale('card-soc', values.battery_soc && values.battery_soc.stale);
  setStale('card-battery', values.battery_power && values.battery_power.stale);

  const stale = (overview && overview.stale_metrics) || [];
  const updated = overview && overview.updated_at ? new Date(overview.updated_at) : null;
  const status = document.getElementById('status');
  const hint = document.getElementById('hint');
  if (status) {
    status.classList.remove('error');
    status.textContent = updated
      ? 'Updated ' + updated.toLocaleTimeString() + (stale.length ? ' · stale: ' + stale.join(', ') : '')
      : 'No readings yet.';
  }
  if (hint) hint.textContent = '';
}

function esc(text) {
  return String(text == null ? '' : text).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

const KEY_SETTINGS = [
  ['work_mode', 'Work mode'],
  ['energy_pattern', 'Energy pattern'],
  ['solar_sell', 'Solar sell'],
  ['battery_max_charge_current', 'Max charge current'],
  ['battery_max_discharge_current', 'Max discharge current'],
  ['grid_charge_enabled', 'Grid charge'],
  ['grid_charge_current', 'Grid charge current'],
  ['tou_enabled', 'Time of Use']
];

function renderSettingsPanel(data) {
  const body = document.getElementById('settings-body');
  if (!body) return;
  if (data && data.settings) {
    let html = '<div class="kv">';
    for (const [key, label] of KEY_SETTINGS) {
      const s = data.settings[key];
      if (!s) continue;
      html += '<span class="k">' + esc(label) + '</span><span class="v">' + esc(s.value) + (s.unit && !['enum', 'bool'].includes(s.unit) ? ' ' + esc(s.unit) : '') + '</span>';
    }
    html += '</div>';
    const tou = data.schedule && data.schedule.tou;
    if (tou && Array.isArray(tou.programs)) {
      html += '<div class="table-wrap"><table><thead><tr><th>Slot</th><th>Time</th><th>Power</th><th>SOC</th><th>Charge</th></tr></thead><tbody>' +
        tou.programs.map((p) => '<tr><td>' + esc(p.index) + '</td><td>' + esc(p.time) + '</td><td>' + esc(p.power_w) + ' W</td><td>' + esc(p.soc_percent) + ' %</td><td>' + esc(p.charge) + '</td></tr>').join('') +
        '</tbody></table></div>';
    }
    body.innerHTML = html;
  } else if (data && Array.isArray(data.dps)) {
    const sorted = [...data.dps].sort((a, b) => (Number(!!b.writable) - Number(!!a.writable)) || String(a.code).localeCompare(String(b.code)));
    const rows = sorted.map((dp) => {
      const range = Array.isArray(dp.choices) && dp.choices.length
        ? dp.choices.join(' | ')
        : (dp.min != null || dp.max != null ? (dp.min != null ? dp.min : '') + '..' + (dp.max != null ? dp.max : '') : (dp.kind || ''));
      let control = '<span>' + esc(JSON.stringify(dp.value)) + '</span>';
      if (dp.writable) {
        if (dp.kind === 'Boolean' || typeof dp.value === 'boolean') {
          const current = dp.value === true;
          control = '<button type="button" data-panel-apply="' + esc(dp.code) + '" data-kind="Boolean" data-value="' + (current ? 'false' : 'true') + '">' + (current ? 'Turn off' : 'Turn on') + '</button>';
        } else if (dp.kind === 'Enum' || (Array.isArray(dp.choices) && dp.choices.length)) {
          control = '<select data-panel-input="' + esc(dp.code) + '" aria-label="' + esc(dp.code) + '">' +
            (dp.choices || []).map((c) => '<option value="' + esc(c) + '"' + (c === dp.value ? ' selected' : '') + '>' + esc(c) + '</option>').join('') +
            '</select><button type="button" data-panel-apply="' + esc(dp.code) + '" data-kind="Enum">Set</button>';
        } else if (dp.kind === 'Float' || typeof dp.value === 'number') {
          control = '<input type="number" step="any" data-panel-input="' + esc(dp.code) + '" aria-label="' + esc(dp.code) + '"' +
            (dp.min != null ? ' min="' + esc(dp.min) + '"' : '') + (dp.max != null ? ' max="' + esc(dp.max) + '"' : '') +
            ' value="' + esc(dp.value == null ? '' : dp.value) + '"><button type="button" data-panel-apply="' + esc(dp.code) + '" data-kind="Float">Set</button>';
        } else {
          control = '<input type="text" data-panel-input="' + esc(dp.code) + '" aria-label="' + esc(dp.code) + '" value="' + esc(dp.value == null ? '' : dp.value) + '"><button type="button" data-panel-apply="' + esc(dp.code) + '" data-kind="String">Set</button>';
        }
      }
      return '<tr data-dp-row="' + esc(dp.code) + '"><td>' + esc(dp.code) + '</td><td><div class="dp-value">' + control + '</div></td>' +
        '<td>' + esc(range) + '</td><td>' + (dp.writable ? 'write' : 'read') + '</td></tr>';
    }).join('');
    body.innerHTML = '<div class="table-wrap"><table><thead><tr><th>Data point</th><th>Value / control</th><th>Range</th><th>Access</th></tr></thead><tbody>' + rows + '</tbody></table></div>' +
      '<div class="hint" id="dp-hint"></div>';
  } else {
    body.innerHTML = '<div class="hint">No settings available for this device.</div>';
  }
}

let panelDevices = [];
function renderSelectedDeviceIcon(device) {
  const host = document.getElementById('selected-device-icon');
  if (!host || !window.SolarHubIcons) return;
  host.classList.toggle('custom-icon', !!(device && window.SolarHubIcons.customClass(device)));
  host.innerHTML = device ? window.SolarHubIcons.inner(device) : '';
  host.title = device ? (device.role || device.kind || device.name || '') : '';
  host.hidden = !device;
}
async function refreshSettings() {
  const section = document.getElementById('schedule-section');
  const select = document.getElementById('device-select');
  if (!section || !select) return;
  try {
    const devicesReply = await ask('panel-devices');
    const devices = devicesReply && devicesReply.ok && Array.isArray(devicesReply.data) ? devicesReply.data : [];
    if (!devices.length) { section.hidden = true; return; }
    const previous = select.value;
    select.innerHTML = devices.map((d) => '<option value="' + esc(d.id) + '">' + esc(d.name) + '</option>').join('');
    if (previous && devices.some((d) => d.id === previous)) select.value = previous;
    else {
      const deye = devices.find((d) => String(d.kind).startsWith('deye'));
      select.value = (deye || devices[0]).id;
    }
    section.hidden = false;
    panelDevices = devices;
    renderSelectedDeviceIcon(devices.find((d) => d.id === select.value));
    const reply = await ask('panel-settings', { deviceId: select.value });
    if (reply && reply.ok) renderSettingsPanel(reply.data);
    else document.getElementById('settings-body').innerHTML = '<div class="hint">Settings unavailable.</div>';
  } catch (_) {
    section.hidden = true;
  }
}


/* ----- History charts + recent errors/logs (parity with standalone Web UI) ----- */
let panelHours = 24;
function errText(error) {
  const raw = error && (error.raw || error.message) ? (error.raw || error.message) : String(error || '');
  return window.SHErrors ? window.SHErrors.format(raw) : raw;
}
function errRaw(error) {
  return error && (error.raw || error.message) ? (error.raw || error.message) : String(error || '');
}
function chartFmt(metric, value) {
  if (value == null || isNaN(value)) return '–';
  if (metric === 'battery_soc') return percent(value);
  return watts(value);
}
function preparePanelChart(points) {
  const raw = (Array.isArray(points) ? points : [])
    .map((p) => ({ ts: new Date(p.ts).getTime(), value: Number(p.value) }))
    .filter((p) => Number.isFinite(p.ts) && Number.isFinite(p.value));
  if (!raw.length) return null;
  const w = 280, h = 84, padL = 8, padR = 8, padT = 8, padB = 14;
  const values = raw.map((p) => p.value);
  let min = Math.min(...values), max = Math.max(...values);
  if (min === max) { min -= 1; max += 1; }
  const span = max - min;
  min -= span * 0.12; max += span * 0.12;
  const x = (i) => padL + (raw.length === 1 ? (w - padL - padR) / 2 : (i / (raw.length - 1)) * (w - padL - padR));
  const y = (v) => padT + (1 - (v - min) / (max - min)) * (h - padT - padB);
  const coords = raw.map((p, i) => [x(i), y(p.value)]);
  return { raw, coords, min, max, w, h, padL, padR, padT, padB, x, y };
}
function panelSvg(metric, points, fmt, color) {
  const geo = preparePanelChart(points);
  if (!geo) return '<div class="hint">No data yet.</div>';
  const line = geo.coords.map(([px, py], i) => (i ? 'L' : 'M') + px.toFixed(1) + ' ' + py.toFixed(1)).join(' ');
  const area = line + ' L' + geo.x(geo.raw.length - 1).toFixed(1) + ' ' + (geo.h - geo.padB) + ' L' + geo.x(0).toFixed(1) + ' ' + (geo.h - geo.padB) + ' Z';
  const latest = geo.raw[geo.raw.length - 1].value;
  const aria = metric + ' — latest ' + fmt(latest) + ', ' + geo.raw.length + ' points';
  return '<svg class="chart" viewBox="0 0 ' + geo.w + ' ' + geo.h + '" role="img" aria-label="' + esc(aria) + '">' +
    '<path d="' + area + '" fill="' + color + '" opacity=".12"/>' +
    '<path d="' + line + '" fill="none" stroke="' + color + '" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>' +
    '<circle cx="' + geo.coords[geo.coords.length - 1][0].toFixed(1) + '" cy="' + geo.coords[geo.coords.length - 1][1].toFixed(1) + '" r="2.8" fill="' + color + '"/>' +
    '<g class="chart-cursor" style="display:none"><line class="chart-cursor-line" x1="0" y1="' + geo.padT + '" x2="0" y2="' + (geo.h - geo.padB) + '"/><circle class="chart-cursor-dot" cx="0" cy="0" r="3.8" fill="' + color + '"/></g>' +
    '</svg>';
}
function bindPanelChart(card, geo, metric, fmt) {
  if (!card || !geo) return;
  const svg = card.querySelector('svg.chart');
  const cursor = card.querySelector('.chart-cursor');
  const line = card.querySelector('.chart-cursor-line');
  const dot = card.querySelector('.chart-cursor-dot');
  const tip = card.querySelector('.chart-tooltip');
  let active = -1;
  const hide = () => { if (cursor) cursor.style.display = 'none'; if (tip) tip.hidden = true; };
  const show = (idx) => {
    active = Math.max(0, Math.min(geo.raw.length - 1, idx));
    const p = geo.raw[active];
    const [px, py] = geo.coords[active];
    if (cursor) cursor.style.display = '';
    if (line) { line.setAttribute('x1', px.toFixed(1)); line.setAttribute('x2', px.toFixed(1)); }
    if (dot) { dot.setAttribute('cx', px.toFixed(1)); dot.setAttribute('cy', py.toFixed(1)); }
    if (tip) {
      tip.hidden = false;
      tip.textContent = fmt(p.value) + ' · ' + new Date(p.ts).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
      const rect = card.getBoundingClientRect();
      const left = Math.max(46, Math.min(Math.max(46, rect.width - 46), (px / geo.w) * rect.width));
      tip.style.left = left + 'px';
    }
  };
  const indexFromX = (clientX) => {
    const rect = svg.getBoundingClientRect();
    if (!rect.width) return 0;
    const vx = ((clientX - rect.left) / rect.width) * geo.w;
    const ratio = Math.max(0, Math.min(1, (vx - geo.padL) / (geo.w - geo.padL - geo.padR)));
    return Math.round(ratio * (geo.raw.length - 1));
  };
  card.addEventListener('pointermove', (e) => show(indexFromX(e.clientX)));
  card.addEventListener('pointerleave', hide);
  card.addEventListener('focus', () => { if (active < 0) show(geo.raw.length - 1); });
  card.addEventListener('blur', hide);
  card.addEventListener('keydown', (e) => {
    let idx = active < 0 ? geo.raw.length - 1 : active;
    if (e.key === 'ArrowLeft') idx -= 1; else if (e.key === 'ArrowRight') idx += 1;
    else if (e.key === 'Home') idx = 0; else if (e.key === 'End') idx = geo.raw.length - 1; else return;
    e.preventDefault(); show(idx);
  });
}
function renderPanelCharts(report) {
  const host = document.getElementById('panel-charts');
  if (!host) return;
  const series = (report && report.series) || {};
  const defs = [['pv_power', 'Solar', '#eab308'], ['battery_soc', 'Battery', '#16a34a']];
  host.innerHTML = defs.map(([metric, label, color]) => {
    const points = series[metric] || [];
    const geo = preparePanelChart(points);
    const fmt = (v) => chartFmt(metric, v);
    const latest = points.length ? fmt(points[points.length - 1].value) : '–';
    return '<div class="chart-card" tabindex="0" data-panel-chart="' + esc(metric) + '">' +
      '<h3>' + esc(label) + '</h3><div class="chart-meta">' + esc(latest + (points.length ? ' · ' + points.length + ' pts' : '')) + '</div>' +
      panelSvg(metric, points, fmt, color) + '<div class="chart-tooltip" hidden></div></div>';
  }).join('');
  host.querySelectorAll('[data-panel-chart]').forEach((card) => {
    const metric = card.dataset.panelChart;
    const points = series[metric] || [];
    const geo = preparePanelChart(points);
    bindPanelChart(card, geo, metric, (v) => chartFmt(metric, v));
  });
}
async function refreshPanelReport(hours) {
  panelHours = hours || panelHours;
  document.querySelectorAll('[data-panel-hours]').forEach((btn) => btn.setAttribute('aria-pressed', btn.dataset.panelHours === String(panelHours) ? 'true' : 'false'));
  try {
    const reply = await ask('panel-report', { hours: panelHours, metrics: 'pv_power,battery_soc,grid_power,load_power' });
    if (reply && reply.ok) renderPanelCharts(reply.data);
    else {
      const host = document.getElementById('panel-charts');
      if (host) host.innerHTML = '<div class="hint">' + esc(errText(reply && reply.error ? reply.error : 'History unavailable')) + '</div>';
    }
  } catch (error) {
    const host = document.getElementById('panel-charts');
    if (host) host.innerHTML = '<div class="hint">' + esc(errText(error)) + '</div>';
  }
}
function renderPanelLogs(data) {
  const list = document.getElementById('panel-logs');
  if (!list) return;
  const logs = (data && Array.isArray(data.logs)) ? data.logs : [];
  const events = (data && Array.isArray(data.events)) ? data.events : [];
  const rows = [];
  for (const e of logs) {
    const level = String(e.level || 'info').toLowerCase();
    const msg = ['warn', 'error'].includes(level) ? (window.SHErrors ? SHErrors.format(e.message) : e.message) : e.message;
    rows.push({ ts: e.ts, level, text: msg, raw: e.message + (e.fields ? ' (' + e.fields + ')' : '') });
  }
  for (const e of events) {
    const level = String(e.level || 'info').toLowerCase();
    const msg = ['warn', 'error'].includes(level) ? (window.SHErrors ? SHErrors.format(e.message) : e.message) : e.message;
    rows.push({ ts: e.ts, level, text: (e.kind ? e.kind + ': ' : '') + msg, raw: e.message });
  }
  rows.sort((a, b) => new Date(b.ts) - new Date(a.ts));
  const problems = rows.filter((r) => ['warn', 'error', 'failed', 'rejected'].includes(r.level));
  const show = (problems.length ? problems : rows).slice(0, 8);
  if (!show.length) { list.innerHTML = '<li class="hint">No recent logs or errors.</li>'; return; }
  list.innerHTML = show.map((r) => '<li><span class="log-level ' + esc(r.level) + '">' + esc(r.level) + '</span><span class="log-msg" title="' + esc(r.raw) + '">' + esc(r.text) + '</span></li>').join('');
}
async function refreshPanelLogs() {
  try {
    const reply = await ask('panel-logs', { limit: 12 });
    if (reply && reply.ok) renderPanelLogs(reply.data);
    else {
      const list = document.getElementById('panel-logs');
      if (list) list.innerHTML = '<li class="hint">' + esc(errText(reply && reply.error ? reply.error : 'Logs unavailable')) + '</li>';
    }
  } catch (error) {
    const list = document.getElementById('panel-logs');
    if (list) list.innerHTML = '<li class="hint">' + esc(errText(error)) + '</li>';
  }
}

async function refresh() {
  if (refreshing) return;
  refreshing = true;
  const status = document.getElementById('status');
  if (status) status.textContent = window.SHErrors ? SHErrors.tf('err_refresh') : 'Refreshing…';
  try {
    await wake();
    const reply = await ask('panel-refresh');
    if (reply.ok) {
      render(reply.data);
      await Promise.allSettled([refreshSettings(), refreshPanelReport(panelHours), refreshPanelLogs()]);
    } else {
      throw Object.assign(new Error(reply.error || 'Unknown error'), { hint: reply.hint });
    }
  } catch (error) {
    if (status) {
      status.classList.add('error');
      status.textContent = errText(error);
      status.title = errRaw(error);
    }
    const hint = document.getElementById('hint');
    if (hint) hint.textContent = error.hint || 'Is `solarhub serve` running on the hub machine?';
  } finally {
    refreshing = false;
  }
}

function renderPanelAnalysis(data) {
  const body = document.getElementById('analysis-body');
  if (!body) return;
  const totals = (data && data.totals) || {};
  const cur = (data && data.prices && data.prices.currency) || 'EUR';
  const recs = (data && Array.isArray(data.recommendations)) ? data.recommendations : [];
  const fmt = (v, d) => (Number.isFinite(Number(v)) ? Number(v).toFixed(d == null ? 2 : d) : '–');
  const stat = (label, value) => '<div class="analysis-stat"><span>' + esc(label) + '</span><strong>' + esc(value) + '</strong></div>';
  let html = '<div class="analysis-stats">' +
    stat('PV', fmt(totals.pv_kwh) + ' kWh') +
    stat('Load', fmt(totals.load_kwh) + ' kWh') +
    stat('Import', fmt(totals.grid_import_kwh) + ' kWh') +
    stat('Export', fmt(totals.grid_export_kwh) + ' kWh') +
    stat('Net cost', fmt(totals.net_cost) + ' ' + cur) +
    stat('Savings', fmt(totals.savings_vs_grid) + ' ' + cur) +
    '</div>';
  if (recs.length) {
    html += '<ul class="rec-list">' + recs.slice(0, 5).map((r) => '<li><strong>' + esc(r.title || r.id || '') + '</strong>' +
      esc(r.detail || '') + (r.window ? '<div class="rec-meta">Window: ' + esc(r.window) + (r.template ? ' · ' + esc(r.template) : '') + '</div>' : (r.template ? '<div class="rec-meta">' + esc(r.template) + '</div>' : '')) + '</li>').join('') + '</ul>';
  }
  body.innerHTML = html;
}
async function runPanelAnalysis() {
  const body = document.getElementById('analysis-body');
  if (body) body.textContent = 'Analyzing…';
  try {
    const reply = await ask('panel-analysis', { hours: 24 });
    if (reply && reply.ok) renderPanelAnalysis(reply.data);
    else if (body) body.textContent = errText(reply && reply.error ? reply.error : 'Analysis unavailable.');
  } catch (error) {
    if (body) body.textContent = errText(error);
  }
}
const analysisBtn = document.getElementById('analysis-btn');
if (analysisBtn) analysisBtn.addEventListener('click', runPanelAnalysis);

document.getElementById('refresh').addEventListener('click', refresh);
const deviceSelect = document.getElementById('device-select');
if (deviceSelect) {
  deviceSelect.addEventListener('change', async () => {
    renderSelectedDeviceIcon(panelDevices.find((d) => d.id === deviceSelect.value));
    try {
      const reply = await ask('panel-settings', { deviceId: deviceSelect.value });
      if (reply && reply.ok) renderSettingsPanel(reply.data);
    } catch (_) { /* keep previous view */ }
  });
}
const settingsBody = document.getElementById('settings-body');
if (settingsBody) {
  settingsBody.addEventListener('click', async (event) => {
    const btn = event.target.closest('[data-panel-apply]');
    if (!btn || !deviceSelect) return;
    const code = btn.dataset.panelApply;
    const row = btn.closest('[data-dp-row]');
    let value;
    if (btn.dataset.kind === 'Boolean') {
      value = btn.dataset.value === 'true';
    } else {
      const input = row ? row.querySelector('[data-panel-input]') : null;
      if (!input) return;
      if (btn.dataset.kind === 'Float') value = Number(input.value);
      else value = input.value;
    }
    const hint = document.getElementById('dp-hint');
    if (hint) hint.textContent = 'Sending ' + code + ' = ' + JSON.stringify(value) + '…';
    btn.disabled = true;
    try {
      await wake();
      const reply = await ask('panel-command', { deviceId: deviceSelect.value, command: code, value, confirm: true });
      if (!reply || !reply.ok) throw new Error((reply && (reply.error || reply.message)) || 'Command failed');
      const result = reply.data || {};
      const message = (result.outcome || 'ok') + ': ' + (result.message || 'Command accepted');
      const settingsReply = await ask('panel-settings', { deviceId: deviceSelect.value });
      if (settingsReply && settingsReply.ok) renderSettingsPanel(settingsReply.data);
      const freshHint = document.getElementById('dp-hint');
      if (freshHint) freshHint.textContent = message;
    } catch (error) {
      if (hint) { hint.textContent = errText(error) + (error.hint ? ' (' + error.hint + ')' : ''); hint.title = errRaw(error); }
    } finally {
      btn.disabled = false;
    }
  });
}
document.querySelectorAll('[data-panel-hours]').forEach((btn) => {
  btn.addEventListener('click', () => refreshPanelReport(Number(btn.dataset.panelHours || 24)));
});
const logsRefresh = document.getElementById('logs-refresh');
if (logsRefresh) logsRefresh.addEventListener('click', refreshPanelLogs);
refresh();
setInterval(refresh, 15000);
