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
    const reply = await ask('panel-settings', { deviceId: select.value });
    if (reply && reply.ok) renderSettingsPanel(reply.data);
    else document.getElementById('settings-body').innerHTML = '<div class="hint">Settings unavailable.</div>';
  } catch (_) {
    section.hidden = true;
  }
}

async function refresh() {
  if (refreshing) return;
  refreshing = true;
  const status = document.getElementById('status');
  if (status) status.textContent = 'Refreshing…';
  try {
    await wake();
    const reply = await ask('panel-refresh');
    if (reply.ok) {
      render(reply.data);
      await refreshSettings();
    } else {
      throw Object.assign(new Error(reply.error || 'Unknown error'), { hint: reply.hint });
    }
  } catch (error) {
    if (status) {
      status.classList.add('error');
      status.textContent = error.message;
    }
    const hint = document.getElementById('hint');
    if (hint) hint.textContent = error.hint || 'Is `solarhub serve` running on the hub machine?';
  } finally {
    refreshing = false;
  }
}

document.getElementById('refresh').addEventListener('click', refresh);
const deviceSelect = document.getElementById('device-select');
if (deviceSelect) {
  deviceSelect.addEventListener('change', async () => {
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
      if (hint) hint.textContent = error.message + (error.hint ? ' (' + error.hint + ')' : '');
    } finally {
      btn.disabled = false;
    }
  });
}
refresh();
setInterval(refresh, 15000);
