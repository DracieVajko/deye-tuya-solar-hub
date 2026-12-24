/*
 * Deye & Tuya Solar Hub settings page.
 *
 * Hub URL lives in the host-managed /kv store. Everything else (env,
 * credentials, AI, MQTT, safety, polling, device roles, automation rules)
 * lives on the Solar Hub computer and is edited through the plugin brain over
 * BroadcastChannel; secrets go to the hub's git-ignored .env and are never
 * returned by the API.
 */

const CHANNEL = 'solar-energy-hub';
const DEFAULT_HUB = 'http://127.0.0.1:8787';
const channel = new BroadcastChannel(CHANNEL);
const pending = new Map();
let currentSettings = null;
let currentRules = [];
let meta = {
  roles: [
    { id: 'inverter', label: 'Inverter / hybrid' },
    { id: 'battery', label: 'Battery / storage' },
    { id: 'meter', label: 'Energy meter' },
    { id: 'sensor', label: 'Sensor' },
    { id: 'ev_charger', label: 'EV charger' },
    { id: 'smart_plug', label: 'Smart plug' },
    { id: 'boiler', label: 'Boiler / water heater' },
    { id: 'heat_pump', label: 'Heat pump' },
    { id: 'pool_pump', label: 'Pool pump' },
    { id: 'irrigation', label: 'Irrigation / pump' },
    { id: 'lighting', label: 'Lighting' },
    { id: 'air_conditioner', label: 'Air conditioner' },
    { id: 'appliance', label: 'Appliance' },
    { id: 'other', label: 'Other' }
  ],
  commands: []
};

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
        reject(new Error('The plugin brain did not answer. Is the Solar Hub plugin awake?'));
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

function status(id, text, isError) {
  const element = document.getElementById(id);
  if (!element) return;
  if (isError && window.SHErrors) {
    element.textContent = SHErrors.format(text);
    element.title = 'Click to copy detail: ' + text;
    element.dataset.raw = text;
  } else {
    element.textContent = text;
    if (!isError) { element.title = ''; delete element.dataset.raw; }
  }
  element.classList.toggle('error', !!isError);
}
function bindStatusCopy() {
  document.querySelectorAll('.status').forEach((element) => {
    element.addEventListener('click', () => {
      if (!element.dataset.raw) return;
      const text = element.dataset.raw;
      if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).catch(() => {});
      else { const area = document.createElement('textarea'); area.value = text; document.body.appendChild(area); area.select(); try { document.execCommand('copy'); } catch (_) {} area.remove(); }
      element.textContent = window.SHErrors ? SHErrors.tf('err_copied') : 'Error detail copied';
      setTimeout(() => { element.textContent = window.SHErrors ? SHErrors.format(text) : text; }, 1400);
    });
  });
}
bindStatusCopy();

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = String(text);
  return node;
}

function setSecret(inputId, isSet, what) {
  const input = document.getElementById(inputId);
  if (!input) return;
  input.value = '';
  input.placeholder = isSet ? '•••• set — leave blank to keep' : 'not set';
  input.dataset.set = isSet ? '1' : '0';
  input.title = isSet ? what + ' is set; type a new value to replace it, or - to clear' : what + ' is not set';
}

function setValue(id, value) {
  const element = document.getElementById(id);
  if (element) element.value = value == null ? '' : String(value);
}

function setChecked(id, value) {
  const element = document.getElementById(id);
  if (element) element.checked = !!value;
}

function valueOf(id) {
  const element = document.getElementById(id);
  return element ? element.value.trim() : '';
}

function checked(id) {
  const element = document.getElementById(id);
  return element ? element.checked : false;
}

const SEASON_MODES = ['auto', 'winter', 'summer', 'off'];
const SEASON_LABELS = { auto: 'Auto', winter: 'Winter', summer: 'Summer', off: 'Off' };

function seasonMode() {
  const input = document.querySelector('input[name="energy-season"]:checked');
  return input && SEASON_MODES.includes(input.value) ? input.value : 'auto';
}

function setSeasonMode(value) {
  const mode = SEASON_MODES.includes(value) ? value : 'auto';
  const input = document.querySelector('input[name="energy-season"][value="' + mode + '"]');
  if (input) input.checked = true;
  const hero = document.getElementById('hero-season');
  if (hero) hero.textContent = SEASON_LABELS[mode];
  const monitor = document.getElementById('mon-season');
  if (monitor) monitor.textContent = SEASON_LABELS[mode];
}

function setHeroState(text, state) {
  const pill = document.getElementById('hero-state');
  const label = document.getElementById('hero-state-text');
  if (label) label.textContent = text;
  if (pill) {
    pill.classList.toggle('ok', state === 'ok');
    pill.classList.toggle('err', state === 'err');
  }
}

function updateHeroStats() {
  const devices = (currentSettings && currentSettings.devices) || [];
  const online = devices.filter((d) => d.online).length;
  const hub = (currentSettings && currentSettings.hub) || {};
  const hubEl = document.getElementById('hero-hub');
  if (hubEl) hubEl.textContent = hub.host || hub.port ? (hub.host || '?') + ':' + (hub.port || '?') : '–';
  const devEl = document.getElementById('hero-devices');
  if (devEl) devEl.textContent = devices.length ? online + ' / ' + devices.length : '0';
  const rules = currentRules.length ? currentRules : [];
  const enabled = rules.filter((r) => r.enabled).length;
  const polEl = document.getElementById('hero-policies');
  if (polEl) polEl.textContent = rules.length ? enabled + ' / ' + rules.length : String((currentSettings && currentSettings.rules_count) || 0);
  setSeasonMode((currentSettings && currentSettings.energy && currentSettings.energy.season_mode) || 'auto');
}

function updateMonitorDevices() {
  const select = document.getElementById('mon-device');
  if (!select) return;
  const devices = (currentSettings && currentSettings.devices) || [];
  const prev = select.value;
  while (select.firstChild) select.removeChild(select.firstChild);
  if (!devices.length) {
    const option = document.createElement('option');
    option.value = '';
    option.textContent = 'No devices';
    select.appendChild(option);
    return;
  }
  for (const d of devices) {
    const option = document.createElement('option');
    option.value = d.id;
    option.textContent = d.name + (d.role ? ' · ' + d.role : d.kind ? ' · ' + d.kind : '');
    select.appendChild(option);
  }
  const preferred = devices.find((d) => d.role === 'inverter') ||
    devices.find((d) => String(d.kind || '').toLowerCase().includes('deye') || String(d.manufacturer || '').toLowerCase().includes('deye')) ||
    devices[0];
  select.value = prev && devices.some((d) => d.id === prev) ? prev : preferred.id;
}

function updateEndpointLabel() {
  const hubInput = document.getElementById('hub');
  const endpoint = document.getElementById('openai-endpoint');
  const webui = document.getElementById('webui-url');
  if (!hubInput || !endpoint) return;
  try {
    const hub = validateHub(hubInput.value.trim() || DEFAULT_HUB);
    endpoint.textContent = hub + '/v1';
    if (webui) webui.textContent = hub + '/';
  } catch (_) {
    endpoint.textContent = DEFAULT_HUB + '/v1';
    if (webui) webui.textContent = DEFAULT_HUB + '/';
  }
}

function applySettings(data) {
  currentSettings = data;
  if (!data) return;
  const hub = data.hub || {};
  const network = data.network || {};
  setValue('gen-poll', hub.poll_interval_secs || 15);
  setValue('gen-stale', hub.stale_after_secs || 120);
  setValue('gen-retention', hub.retention_days || 365);
  setValue('gen-log-level', hub.log_level || 'info');
  setChecked('gen-watch', hub.watch_config);
  setValue('gen-subnet', network.subnet || '');
  setValue('gen-scan-ports', (network.scan_ports || []).join(', '));
  setValue('gen-scan-timeout', network.scan_timeout_ms || 400);
  setChecked('gen-tuya-discovery', network.tuya_discovery);

  const credentials = data.credentials || {};
  setSecret('tuya-key', credentials.tuya_api_key_set, 'Tuya API key');
  setSecret('tuya-access-id', credentials.tuya_access_id_set, 'Tuya Access ID');
  setSecret('tuya-access-secret', credentials.tuya_access_secret_set, 'Tuya Access Secret');
  setSecret('deye-app-id', credentials.deye_app_id_set, 'Deye App ID');
  setSecret('deye-app-secret', credentials.deye_app_secret_set, 'Deye App Secret');
  setSecret('deye-email', credentials.deye_email_set, 'Deye e-mail');
  setSecret('deye-password', credentials.deye_password_set, 'Deye password');
  setSecret('deye-logger-password', credentials.deye_logger_password_set, 'Logger password');
  setValue('deye-modbus-host', credentials.deye_modbus_host || '');
  setValue('deye-modbus-port', credentials.deye_modbus_port || '');
  setValue('deye-solarman-port', credentials.deye_solarman_port || '');
  setValue('deye-logger-url', credentials.deye_logger_url || '');
  setValue('deye-logger-user', credentials.deye_logger_user || '');
  setValue('tuya-uid', credentials.tuya_uid || '');
  const regions = data.regions || {};
  const regionSelect = document.getElementById('deye-region');
  if (regionSelect) regionSelect.value = ['eu', 'us', 'india'].includes(regions.deye) ? regions.deye : '';
  const tuyaRegion = document.getElementById('tuya-region');
  if (tuyaRegion) tuyaRegion.value = ['eu', 'us', 'cn', 'in', 'sg'].includes(regions.tuya) ? regions.tuya : '';

  const ai = data.ai || {};
  setChecked('ai-enabled', ai.enabled);
  setValue('ai-base-url', ai.base_url);
  setValue('ai-model', ai.model);
  setValue('ai-timeout', ai.timeout_secs || 60);
  setValue('ai-max-tokens', ai.max_tokens || 600);
  setValue('ai-system-prompt', ai.system_prompt || '');
  const effort = document.getElementById('ai-reasoning');
  if (effort) {
    const value = ai.reasoning_effort || '';
    effort.value = Array.from(effort.options).some((option) => option.value === value) ? value : '';
  }
  setSecret('ai-key', ai.api_key_set, 'AI API key');

  const mqtt = data.mqtt || {};
  setChecked('mqtt-enabled', mqtt.enabled);
  setValue('mqtt-host', mqtt.host || '127.0.0.1');
  setValue('mqtt-port', mqtt.port || 1883);
  setValue('mqtt-client-id', mqtt.client_id || 'solarhub');
  setValue('mqtt-username', mqtt.username || '');
  setValue('mqtt-topic-prefix', mqtt.topic_prefix || 'solarhub');
  setChecked('mqtt-discovery', mqtt.home_assistant_discovery);
  setSecret('mqtt-password', mqtt.password_set, 'MQTT password');

  const safety = data.safety || {};
  setChecked('safety-control', safety.control_enabled);
  setChecked('safety-dry-run', safety.dry_run);
  setChecked('safety-cloud', safety.allow_cloud_control);
  setChecked('safety-confirm', safety.require_confirmation);
  setValue('safety-allowlist', (safety.allowlist || []).join(', '));
  setValue('safety-rate', safety.max_commands_per_minute || 10);

  const energy = data.energy || {};
  setValue('energy-currency', energy.currency || 'EUR');
  setValue('energy-import', energy.import_price_per_kwh != null ? energy.import_price_per_kwh : 0.2);
  setValue('energy-export', energy.export_price_per_kwh != null ? energy.export_price_per_kwh : 0.08);
  setValue('energy-grid-fee', energy.grid_fee_per_day != null ? energy.grid_fee_per_day : 0);
  setValue('energy-low-import', energy.low_tariff_import_price_per_kwh != null ? energy.low_tariff_import_price_per_kwh : 0.12);
  setValue('energy-low-export', energy.low_tariff_export_price_per_kwh != null ? energy.low_tariff_export_price_per_kwh : 0.05);
  setValue('energy-low-start', energy.low_tariff_start || '22:00');
  setValue('energy-low-end', energy.low_tariff_end || '06:00');
  setValue('energy-offset', energy.timezone_offset_minutes != null ? energy.timezone_offset_minutes : 60);
  setValue('energy-co2', energy.co2_kg_per_kwh != null ? energy.co2_kg_per_kwh : 0.15);
  setChecked('energy-low-enabled', energy.low_tariff_enabled);
  setSeasonMode(energy.season_mode);

  const summary = document.getElementById('hub-summary');
  if (summary) {
    const devices = (data.devices || []).length;
    summary.textContent = 'Connected to hub ' + (hub.host || '?') + ':' + (hub.port || '?') +
      ' · ' + devices + ' device(s) · ' + (data.rules_count || 0) + ' policy(ies)' +
      (hub.api_token_set ? ' · API token set' : '');
  }
  const endpoint = document.getElementById('openai-endpoint');
  if (endpoint && data.openai_endpoint) endpoint.textContent = data.openai_endpoint;
  updateRuleDeviceSelects();
  updateMonitorDevices();
  updateHeroStats();
  renderRoles();
  renderPoliciesSummary();
}

function renderPoliciesSummary() {
  const policies = document.getElementById('policies-summary');
  if (!policies) return;
  const devices = (currentSettings && currentSettings.devices) || [];
  policies.textContent = 'Devices: ' +
    (devices.length ? devices.map((d) => d.name + ' (' + (d.role || d.kind) + ')').join(', ') : 'none configured') +
    ' · Policies: ' + (currentRules.length || (currentSettings && currentSettings.rules_count) || 0);
}

function roleOptions(select, current) {
  while (select.firstChild) select.removeChild(select.firstChild);
  const none = document.createElement('option');
  none.value = '';
  none.textContent = '— untyped —';
  select.appendChild(none);
  for (const role of meta.roles || []) {
    const option = document.createElement('option');
    option.value = role.id;
    option.textContent = role.label || role.id;
    select.appendChild(option);
  }
  select.value = current && (meta.roles || []).some((r) => r.id === current) ? current : (current || '');
  if (current && select.value !== current) {
    const option = document.createElement('option');
    option.value = current;
    option.textContent = current;
    select.appendChild(option);
    select.value = current;
  }
}

function renderRoles() {
  const list = document.getElementById('roles-list');
  if (!list) return;
  const devices = (currentSettings && currentSettings.devices) || [];
  while (list.firstChild) list.removeChild(list.firstChild);
  if (!devices.length) {
    list.appendChild(el('div', 'hint', 'No devices found yet.'));
    return;
  }
  for (const device of devices) {
    const row = el('div', 'role-row');
    const info = el('div');
    info.appendChild(el('div', 'item-title', device.name));
    info.appendChild(el('div', 'item-sub', device.id + ' · ' + device.kind + (device.online ? ' · online' : ' · offline')));
    row.appendChild(info);
    const select = document.createElement('select');
    select.setAttribute('aria-label', 'Role for ' + device.name);
    select.id = 'role-' + device.id;
    roleOptions(select, device.role);
    row.appendChild(select);
    const save = el('button', '', 'Save role');
    save.type = 'button';
    save.addEventListener('click', async () => {
      const role = select.value || null;
      try {
        const reply = await ask('settings-set-role', { deviceId: device.id, role });
        if (!reply || !reply.ok) throw new Error((reply && (reply.error || reply.message)) || 'Role save failed');
        device.role = role;
        status('roles-status', 'Saved role for ' + device.name + ': ' + (role || 'untyped'));
        if (currentSettings) {
          currentSettings.roles = currentSettings.roles || {};
          if (role) currentSettings.roles[device.id] = role;
          else delete currentSettings.roles[device.id];
        }
        renderPoliciesSummary();
      } catch (error) {
        status('roles-status', error.message + (error.hint ? ' (' + error.hint + ')' : ''), true);
      }
    });
    row.appendChild(save);
    list.appendChild(row);
  }
}

function updateRuleDeviceSelects() {
  const devices = (currentSettings && currentSettings.devices) || [];
  const deviceSelect = document.getElementById('rule-device');
  if (deviceSelect) {
    const prev = deviceSelect.value;
    while (deviceSelect.firstChild) deviceSelect.removeChild(deviceSelect.firstChild);
    for (const d of devices) {
      const option = document.createElement('option');
      option.value = d.id;
      option.textContent = d.name + ' (' + d.id + ')';
      deviceSelect.appendChild(option);
    }
    if (prev && devices.some((d) => d.id === prev)) deviceSelect.value = prev;
  }
  const roleSelect = document.getElementById('rule-role');
  if (roleSelect) {
    const prev = roleSelect.value;
    while (roleSelect.firstChild) roleSelect.removeChild(roleSelect.firstChild);
    for (const role of meta.roles || []) {
      const option = document.createElement('option');
      option.value = role.id;
      option.textContent = role.label || role.id;
      roleSelect.appendChild(option);
    }
    if (prev) roleSelect.value = prev;
  }
  const targetRule = document.getElementById('rule-target-rule');
  if (targetRule) {
    const prev = targetRule.value;
    while (targetRule.firstChild) targetRule.removeChild(targetRule.firstChild);
    for (const rule of currentRules || []) {
      const option = document.createElement('option');
      option.value = rule.id;
      option.textContent = rule.name + ' (' + rule.id + ')';
      targetRule.appendChild(option);
    }
    if (prev && (currentRules || []).some((r) => r.id === prev)) targetRule.value = prev;
  }
}

function actionText(action) {
  if (!action) return '';
  if (action.type === 'command') return 'command ' + action.device + ':' + action.command + ' = ' + JSON.stringify(action.value);
  if (action.type === 'command_role') return 'all "' + action.role + '" → ' + action.command + ' = ' + JSON.stringify(action.value);
  if (action.type === 'notify') return 'notify: ' + (action.message || '');
  if (action.type === 'set_rule_enabled') return (action.enabled ? 'enable ' : 'disable ') + action.rule;
  return action.type;
}

function parseValue(text) {
  const value = String(text == null ? '' : text).trim();
  if (value === 'true') return true;
  if (value === 'false') return false;
  if (value !== '' && !Number.isNaN(Number(value))) return Number(value);
  return value;
}

function renderRules() {
  const list = document.getElementById('rules-list');
  if (!list) return;
  while (list.firstChild) list.removeChild(list.firstChild);
  if (!currentRules.length) {
    list.appendChild(el('div', 'hint', 'No automation policies yet. Create one below.'));
    updateRuleDeviceSelects();
    renderPoliciesSummary();
    return;
  }
  for (const rule of currentRules) {
    const item = el('div', 'item');
    const head = el('div', 'item-head');
    const titleWrap = el('div');
    titleWrap.appendChild(el('div', 'item-title', rule.name + '  ·  ' + rule.id));
    titleWrap.appendChild(el('div', 'item-sub', 'When ' + rule.when + ' for ' + (rule.for_seconds || 0) + 's · cooldown ' + (rule.cooldown_seconds || 0) + 's'));
    titleWrap.appendChild(el('div', 'item-sub', actionText(rule.action)));
    const last = ruleActivity[rule.id];
    if (last) titleWrap.appendChild(el('div', 'item-sub', 'Last activity: ' + last.kind + ' · ' + relTime(last.ts)));
    head.appendChild(titleWrap);
    const badges = el('div', 'rule-actions');
    badges.appendChild(el('span', 'badge ' + (rule.enabled ? 'on' : 'off'), rule.enabled ? 'enabled' : 'disabled'));
    if (rule.dry_run) badges.appendChild(el('span', 'badge', 'dry-run'));
    head.appendChild(badges);
    item.appendChild(head);

    const actions = el('div', 'actions-bottom');
    const toggle = el('button', '', rule.enabled ? 'Disable' : 'Enable');
    toggle.type = 'button';
    toggle.addEventListener('click', async () => {
      try {
        const reply = await ask('settings-toggle-rule', { ruleId: rule.id, enabled: !rule.enabled });
        if (!reply || !reply.ok) throw new Error((reply && (reply.error || reply.message)) || 'Toggle failed');
        status('rule-status', 'Rule ' + rule.id + (rule.enabled ? ' disabled' : ' enabled'));
        await loadRules();
      } catch (error) {
        status('rule-status', error.message, true);
      }
    });
    actions.appendChild(toggle);
    const edit = el('button', '', 'Edit');
    edit.type = 'button';
    edit.addEventListener('click', () => fillRuleForm(rule));
    actions.appendChild(edit);
    const del = el('button', 'danger', 'Delete');
    del.type = 'button';
    del.addEventListener('click', async () => {
      if (typeof confirm === 'function' && !confirm('Delete policy "' + rule.id + '"?')) return;
      try {
        const reply = await ask('settings-delete-rule', { ruleId: rule.id });
        if (!reply || !reply.ok) throw new Error((reply && (reply.error || reply.message)) || 'Delete failed');
        status('rule-status', 'Deleted policy ' + rule.id);
        await loadRules();
      } catch (error) {
        status('rule-status', error.message, true);
      }
    });
    actions.appendChild(del);
    item.appendChild(actions);
    list.appendChild(item);
  }
  updateRuleDeviceSelects();
  renderPoliciesSummary();
  updateHeroStats();
}

function setActionVisibility() {
  const type = valueOf('rule-action-type') || 'command_role';
  const cmd = document.getElementById('rule-command-fields');
  const role = document.getElementById('rule-role-fields');
  const notify = document.getElementById('rule-notify-fields');
  const target = document.getElementById('rule-target-fields');
  if (cmd) cmd.classList.toggle('hidden', type !== 'command');
  if (role) role.classList.toggle('hidden', type !== 'command_role');
  if (notify) notify.classList.toggle('hidden', type !== 'notify');
  if (target) target.classList.toggle('hidden', type !== 'set_rule_enabled');
}

function resetRuleForm() {
  setValue('rule-id', '');
  setValue('rule-name', '');
  setValue('rule-when', '');
  setValue('rule-for', 60);
  setValue('rule-cooldown', 300);
  setChecked('rule-enabled', false);
  setChecked('rule-dry-run', true);
  setValue('rule-action-type', 'command_role');
  setValue('rule-command', 'switch_1');
  setValue('rule-value', 'false');
  setValue('rule-role-command', 'switch_1');
  setValue('rule-role-value', 'false');
  setValue('rule-message', '');
  setActionVisibility();
  const title = document.getElementById('rule-form-title');
  if (title) title.textContent = 'New policy';
}

function fillRuleForm(rule) {
  setValue('rule-id', rule.id);
  setValue('rule-name', rule.name);
  setValue('rule-when', rule.when);
  setValue('rule-for', rule.for_seconds || 0);
  setValue('rule-cooldown', rule.cooldown_seconds || 0);
  setChecked('rule-enabled', rule.enabled);
  setChecked('rule-dry-run', rule.dry_run);
  const action = rule.action || { type: 'notify' };
  setValue('rule-action-type', action.type || 'notify');
  if (action.type === 'command') {
    setValue('rule-device', action.device);
    setValue('rule-command', action.command);
    setValue('rule-value', JSON.stringify(action.value));
  } else if (action.type === 'command_role') {
    setValue('rule-role', action.role);
    setValue('rule-role-command', action.command);
    setValue('rule-role-value', JSON.stringify(action.value));
  } else if (action.type === 'notify') {
    setValue('rule-message', action.message || '');
  } else if (action.type === 'set_rule_enabled') {
    setValue('rule-target-rule', action.rule);
    setValue('rule-target-enabled', action.enabled ? 'true' : 'false');
  }
  setActionVisibility();
  const title = document.getElementById('rule-form-title');
  if (title) title.textContent = 'Edit policy ' + rule.id;
  const form = document.getElementById('rule-form-title');
  if (form && form.scrollIntoView) form.scrollIntoView({ behavior: 'smooth', block: 'start' });
}

function buildRule() {
  const id = valueOf('rule-id');
  const name = valueOf('rule-name');
  const when = valueOf('rule-when');
  if (!id || !name || !when) throw new Error('Rule ID, name and When expression are required.');
  const enabled = checked('rule-enabled');
  const dryRun = checked('rule-dry-run');
  const forSeconds = Math.max(0, Number(valueOf('rule-for') || 0));
  const cooldown = Math.max(0, Number(valueOf('rule-cooldown') || 0));
  const type = valueOf('rule-action-type');
  let action;
  if (type === 'command') {
    action = { type: 'command', device: valueOf('rule-device'), command: valueOf('rule-command'), value: parseValue(valueOf('rule-value')) };
  } else if (type === 'command_role') {
    action = { type: 'command_role', role: valueOf('rule-role'), command: valueOf('rule-role-command'), value: parseValue(valueOf('rule-role-value')) };
  } else if (type === 'notify') {
    action = { type: 'notify', message: valueOf('rule-message') };
  } else if (type === 'set_rule_enabled') {
    action = { type: 'set_rule_enabled', rule: valueOf('rule-target-rule'), enabled: valueOf('rule-target-enabled') === 'true' };
  } else {
    throw new Error('Unknown action type');
  }
  return { id, name, enabled, dry_run: dryRun, when, for_seconds: forSeconds, cooldown_seconds: cooldown, action };
}

async function loadRules() {
  try {
    const reply = await ask('settings-rules');
    if (!reply || !reply.ok) throw new Error((reply && (reply.error || reply.message)) || 'Cannot load policies');
    currentRules = Array.isArray(reply.data) ? reply.data : [];
    renderRules();
  } catch (error) {
    const list = document.getElementById('rules-list');
    if (list) {
      while (list.firstChild) list.removeChild(list.firstChild);
      list.appendChild(el('div', 'hint', 'Policies unavailable: ' + error.message));
    }
  }
}

async function refreshModels() {
  const picker = document.getElementById('ai-model-picker');
  const modelInput = document.getElementById('ai-model');
  if (!picker) return;
  const current = modelInput ? modelInput.value.trim() : '';
  try {
    const reply = await ask('settings-models');
    if (!reply || !reply.ok) {
      throw new Error((reply && (reply.error || reply.message)) || 'Cannot load models');
    }
    const data = reply.data || {};
    const models = Array.isArray(data.models) ? data.models : [];
    while (picker.firstChild) picker.removeChild(picker.firstChild);
    const placeholder = document.createElement('option');
    placeholder.value = '';
    placeholder.textContent = models.length ? '— pick a model —' : '— no models found —';
    picker.appendChild(placeholder);
    for (const id of models) {
      const option = document.createElement('option');
      option.value = id;
      option.textContent = id === (data.current_model || '') ? id + ' (current)' : id;
      picker.appendChild(option);
    }
    const target = current || data.current_model || '';
    picker.value = models.includes(target) ? target : '';
    if (data.error) {
      status('ai-models-status', data.error, true);
    } else if (models.length) {
      status('ai-models-status', models.length + ' model(s) from ' + (data.base_url || 'endpoint'));
    } else {
      status('ai-models-status', 'The endpoint returned no models; type the model id manually.', true);
    }
  } catch (error) {
    status('ai-models-status', error.message + (error.hint ? ' (' + error.hint + ')' : ''), true);
  }
}

async function refreshMeta() {
  try {
    const reply = await ask('settings-meta');
    if (reply && reply.ok && reply.data) {
      if (Array.isArray(reply.data.roles) && reply.data.roles.length) meta.roles = reply.data.roles;
      if (Array.isArray(reply.data.commands)) meta.commands = reply.data.commands;
    }
  } catch (_) { /* fallback defaults stay */ }
}

async function refreshHubSettings() {
  try {
    const reply = await ask('settings-load');
    if (reply && reply.ok) {
      applySettings(reply.data);
      setHeroState('Hub connected', 'ok');
      await Promise.all([refreshModels(), loadRules()]);
      refreshMonitor();
    } else {
      const message = (reply && (reply.error || reply.message)) || 'Hub settings unavailable';
      setHeroState('Hub unavailable', 'err');
      const summary = document.getElementById('hub-summary');
      if (summary) summary.textContent = 'Hub settings unavailable: ' + message;
      const policies = document.getElementById('policies-summary');
      if (policies) policies.textContent = 'Start Solar Hub (`solarhub serve`) to load settings and policies.';
    }
  } catch (error) {
    setHeroState('Hub unavailable', 'err');
    const summary = document.getElementById('hub-summary');
    if (summary) summary.textContent = 'Hub settings unavailable: ' + error.message;
  }
}

async function sendSettings(section, payload, statusId) {
  status(statusId, 'Saving…');
  try {
    const reply = await ask('settings-save', { section, payload });
    if (!reply || !reply.ok) {
      throw new Error((reply && (reply.error || reply.message)) || 'Save failed');
    }
    applySettings(reply.data);
    if (section === 'ai') await refreshModels();
    status(statusId, 'Saved. Hub reconnected with the new settings.');
  } catch (error) {
    status(statusId, error.message + (error.hint ? ' (' + error.hint + ')' : ''), true);
  }
}

async function load() {
  try {
    const response = await fetch('/kv');
    const config = await response.json();
    document.getElementById('hub').value = config.hub_url || DEFAULT_HUB;
  } catch (_) {
    document.getElementById('hub').value = DEFAULT_HUB;
  }
  updateEndpointLabel();
  await refreshMeta();
  await refreshHubSettings();
}

// --- Hub URL + connection test ---------------------------------------------
const ALLOWED_ORIGINS = ['http://127.0.0.1:8787', 'http://localhost:8787'];

function validateHub(value) {
  let url;
  try {
    url = new URL(value);
  } catch (_) {
    throw new Error('Enter a full URL such as http://127.0.0.1:8787');
  }
  if (url.protocol !== 'http:') throw new Error('The hub URL must start with http://');
  if (!ALLOWED_ORIGINS.includes(url.origin)) {
    throw new Error('Only ' + ALLOWED_ORIGINS.join(' or ') + ' is allowed by this plugin. For a hub on another computer use the MCP server.');
  }
  return url.origin;
}

document.getElementById('save').addEventListener('click', async () => {
  let hub;
  try {
    hub = validateHub(document.getElementById('hub').value.trim() || DEFAULT_HUB);
  } catch (error) {
    status('status', error.message, true);
    return;
  }
  await fetch('/kv', {
    method: 'PUT',
    body: JSON.stringify({ hub_url: hub })
  });
  channel.postMessage({ type: 'settings-changed' });
  updateEndpointLabel();
  status('status', 'Saved ' + hub);
});

document.getElementById('test').addEventListener('click', async () => {
  status('status', 'Testing…');
  try {
    await fetch('cindy-ghost://solar-energy-hub/wake').catch(() => {});
    const reply = await ask('panel-refresh');
    if (!reply || !reply.ok) throw Object.assign(new Error((reply && reply.error) || 'Unknown error'), { hint: (reply && reply.hint) || '' });
    const metrics = Object.keys((reply.data && reply.data.values) || {}).length;
    status('status', 'Hub reachable · ' + metrics + ' metrics');
    setHeroState('Hub reachable', 'ok');
    await refreshHubSettings();
  } catch (error) {
    status('status', error.message + (error.hint ? ' (' + error.hint + ')' : ''), true);
  }
});

// --- Polling / data / network ----------------------------------------------
document.getElementById('save-general').addEventListener('click', async () => {
  const ports = valueOf('gen-scan-ports')
    .split(',')
    .map((s) => Number(s.trim()))
    .filter((n) => Number.isInteger(n) && n > 0 && n < 65536);
  const payload = {
    poll_interval_secs: Number(valueOf('gen-poll') || 15),
    stale_after_secs: Number(valueOf('gen-stale') || 120),
    retention_days: Number(valueOf('gen-retention') || 365),
    log_level: valueOf('gen-log-level') || 'info',
    watch_config: checked('gen-watch'),
    subnet: valueOf('gen-subnet'),
    scan_ports: ports,
    scan_timeout_ms: Number(valueOf('gen-scan-timeout') || 400),
    tuya_discovery: checked('gen-tuya-discovery')
  };
  await sendSettings('general', payload, 'general-status');
});

// --- Credentials ------------------------------------------------------------
document.getElementById('save-keys').addEventListener('click', async () => {
  const payload = {};
  const fields = {
    'tuya-key': 'tuya_api_key',
    'tuya-access-id': 'tuya_access_id',
    'tuya-access-secret': 'tuya_access_secret',
    'tuya-uid': 'tuya_uid',
    'tuya-region': 'tuya_region',
    'deye-app-id': 'deye_app_id',
    'deye-app-secret': 'deye_app_secret',
    'deye-email': 'deye_email',
    'deye-password': 'deye_password',
    'deye-region': 'deye_region',
    'deye-modbus-host': 'deye_modbus_host',
    'deye-modbus-port': 'deye_modbus_port',
    'deye-solarman-port': 'deye_solarman_port',
    'deye-logger-url': 'deye_logger_url',
    'deye-logger-user': 'deye_logger_user',
    'deye-logger-password': 'deye_logger_password'
  };
  for (const [id, name] of Object.entries(fields)) {
    const value = valueOf(id);
    if (value) payload[name] = value;
  }
  if (!Object.keys(payload).length) {
    status('keys-status', 'Fill at least one field (use - to clear a stored value).', true);
    return;
  }
  await sendSettings('credentials', payload, 'keys-status');
});

// --- AI advisor -------------------------------------------------------------
document.getElementById('save-ai').addEventListener('click', async () => {
  const payload = {
    enabled: checked('ai-enabled'),
    base_url: valueOf('ai-base-url'),
    model: valueOf('ai-model'),
    timeout_secs: Number(valueOf('ai-timeout') || 60),
    max_tokens: Number(valueOf('ai-max-tokens') || 600),
    reasoning_effort: valueOf('ai-reasoning')
  };
  const prompt = valueOf('ai-system-prompt');
  if (prompt) payload.system_prompt = prompt;
  const key = valueOf('ai-key');
  if (key) payload.api_key = key;
  await sendSettings('ai', payload, 'ai-status');
});

// --- MQTT -------------------------------------------------------------------
document.getElementById('save-mqtt').addEventListener('click', async () => {
  const payload = {
    enabled: checked('mqtt-enabled'),
    host: valueOf('mqtt-host'),
    port: Number(valueOf('mqtt-port') || 1883),
    client_id: valueOf('mqtt-client-id'),
    username: valueOf('mqtt-username'),
    topic_prefix: valueOf('mqtt-topic-prefix'),
    home_assistant_discovery: checked('mqtt-discovery')
  };
  const password = valueOf('mqtt-password');
  if (password) payload.password = password;
  await sendSettings('mqtt', payload, 'mqtt-status');
});

// --- Safety -----------------------------------------------------------------
document.getElementById('save-safety').addEventListener('click', async () => {
  const payload = {
    control_enabled: checked('safety-control'),
    dry_run: checked('safety-dry-run'),
    allow_cloud_control: checked('safety-cloud'),
    require_confirmation: checked('safety-confirm'),
    allowlist: valueOf('safety-allowlist')
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean),
    max_commands_per_minute: Number(valueOf('safety-rate') || 10)
  };
  await sendSettings('safety', payload, 'safety-status');
});

// --- Automation rule form ---------------------------------------------------
document.getElementById('rule-action-type').addEventListener('change', setActionVisibility);
document.getElementById('reset-rule').addEventListener('click', () => {
  resetRuleForm();
  status('rule-status', 'Form cleared.');
});
document.getElementById('save-rule').addEventListener('click', async () => {
  let rule;
  try {
    rule = buildRule();
  } catch (error) {
    status('rule-status', error.message, true);
    return;
  }
  status('rule-status', 'Saving…');
  try {
    const reply = await ask('settings-save-rule', { rule });
    if (!reply || !reply.ok) throw new Error((reply && (reply.error || reply.message)) || 'Save failed');
    status('rule-status', 'Saved policy ' + rule.id);
    await loadRules();
  } catch (error) {
    status('rule-status', error.message + (error.hint ? ' (' + error.hint + ')' : ''), true);
  }
});

document.getElementById('ai-model-picker').addEventListener('change', (event) => {
  const value = event.target.value;
  if (!value) return;
  const modelInput = document.getElementById('ai-model');
  if (modelInput) modelInput.value = value;
  status('ai-models-status', 'Selected ' + value + '. Click "Save AI settings" to apply.');
});

document.getElementById('refresh-models').addEventListener('click', refreshModels);

// --- Energy & season mode ---------------------------------------------------
document.getElementById('save-energy').addEventListener('click', async () => {
  const payload = {
    currency: valueOf('energy-currency') || 'EUR',
    import_price_per_kwh: Number(valueOf('energy-import') || 0),
    export_price_per_kwh: Number(valueOf('energy-export') || 0),
    low_tariff_enabled: checked('energy-low-enabled'),
    low_tariff_import_price_per_kwh: Number(valueOf('energy-low-import') || 0),
    low_tariff_export_price_per_kwh: Number(valueOf('energy-low-export') || 0),
    low_tariff_start: valueOf('energy-low-start') || '22:00',
    low_tariff_end: valueOf('energy-low-end') || '06:00',
    grid_fee_per_day: Number(valueOf('energy-grid-fee') || 0),
    timezone_offset_minutes: Number(valueOf('energy-offset') || 0),
    co2_kg_per_kwh: Number(valueOf('energy-co2') || 0),
    season_mode: seasonMode()
  };
  await sendSettings('energy', payload, 'energy-status');
  if (currentSettings && currentSettings.energy) setSeasonMode(currentSettings.energy.season_mode);
});

// --- Schedule & live monitor -----------------------------------------------
let ruleActivity = {};
let touLoaded = false;

function relTime(ts) {
  const date = new Date(ts);
  if (Number.isNaN(date.getTime())) return String(ts || '');
  const diff = Math.max(0, Math.round((Date.now() - date.getTime()) / 1000));
  if (diff < 60) return 'just now';
  if (diff < 3600) return Math.floor(diff / 60) + ' min ago';
  if (diff < 86400) return Math.floor(diff / 3600) + ' h ago';
  return date.toLocaleString();
}

function fmtWatts(value) {
  if (value == null || Number.isNaN(Number(value))) return '–';
  const number = Number(value);
  if (Math.abs(number) >= 1000) return (number / 1000).toFixed(2) + ' kW';
  return Math.round(number) + ' W';
}

function renderMonitorTiles(overview) {
  const values = (overview && overview.values) || {};
  const read = (name) => (values[name] ? values[name].value : null);
  const setTile = (id, text) => {
    const node = document.getElementById(id);
    if (node) node.textContent = text;
  };
  setTile('mon-pv', fmtWatts(read('pv_power')));
  setTile('mon-grid', fmtWatts(read('grid_power')));
  setTile('mon-load', fmtWatts(read('load_power')));
  const soc = read('battery_soc');
  setTile('mon-soc', soc == null || Number.isNaN(Number(soc)) ? '–' : Math.round(Number(soc)) + '%');
  const updated = overview && overview.updated_at ? new Date(overview.updated_at) : null;
  const stale = (overview && overview.stale_metrics) || [];
  setTile('mon-updated', updated && !Number.isNaN(updated.getTime()) ? updated.toLocaleTimeString() + (stale.length ? ' · stale' : '') : '–');
  setSeasonMode((currentSettings && currentSettings.energy && currentSettings.energy.season_mode) || 'auto');
}

function renderSources(data) {
  const list = document.getElementById('mon-sources');
  if (!list) return;
  while (list.firstChild) list.removeChild(list.firstChild);
  const sources = (data && data.sources) || [];
  if (!sources.length) {
    list.appendChild(el('div', 'hint', 'No connectors configured.'));
    return;
  }
  for (const source of sources) {
    const health = source.health || {};
    const state = String(health.state || 'unknown').toLowerCase();
    const item = el('div', 'item');
    const head = el('div', 'item-head');
    head.appendChild(el('div', 'item-title', (source.name || source.id || 'Connector') + ' · ' + (source.kind || source.source || '')));
    const badgeClass = state === 'online' ? 'on' : state === 'degraded' ? 'warn' : state === 'offline' ? 'err' : '';
    head.appendChild(el('span', 'badge ' + badgeClass, state));
    item.appendChild(head);
    const detail = [health.message || '', health.latency_ms != null ? health.latency_ms + ' ms' : '', health.checked_at ? relTime(health.checked_at) : ''].filter(Boolean).join(' · ');
    item.appendChild(el('div', 'item-sub', detail || 'No health details yet.'));
    list.appendChild(item);
  }
}

function renderMonitorEvents(events) {
  const list = document.getElementById('mon-events');
  if (!list) return;
  while (list.firstChild) list.removeChild(list.firstChild);
  ruleActivity = {};
  const relevant = (events || [])
    .filter((ev) => {
      const kind = String(ev.kind || '').toLowerCase();
      return kind.startsWith('rule') || kind.includes('schedule') || kind.includes('tou');
    })
    .sort((a, b) => new Date(b.ts).getTime() - new Date(a.ts).getTime());
  for (const ev of relevant) {
    let ruleId = '';
    try {
      const parsed = ev.data ? JSON.parse(ev.data) : null;
      if (parsed && parsed.rule) ruleId = String(parsed.rule);
    } catch (_) { /* data may be plain text */ }
    if (!ruleId) {
      const match = /rule '([^']+)'/.exec(ev.message || '');
      if (match) ruleId = match[1];
    }
    if (ruleId && !ruleActivity[ruleId]) {
      ruleActivity[ruleId] = { kind: ev.kind || 'event', ts: ev.ts, message: ev.message || '' };
    }
  }
  if (currentRules.length) renderRules();
  if (!relevant.length) {
    list.appendChild(el('div', 'hint', 'No automation or schedule activity recorded yet.'));
    return;
  }
  for (const ev of relevant.slice(0, 10)) {
    const item = el('div', 'item');
    const head = el('div', 'item-head');
    const kind = String(ev.kind || 'event');
    const cls = kind.includes('error') ? 'err' : kind === 'rule_dry_run' ? 'warn' : kind === 'rule_command' || kind === 'rule_notify' ? 'on' : '';
    head.appendChild(el('span', 'badge ' + cls, kind));
    head.appendChild(el('span', 'event-time', relTime(ev.ts)));
    item.appendChild(head);
    item.appendChild(el('div', 'item-sub', ev.message || ''));
    list.appendChild(item);
  }
}

async function loadTouSchedule() {
  const container = document.getElementById('mon-tou');
  const deviceId = valueOf('mon-device');
  if (!container) return;
  if (!deviceId) {
    while (container.firstChild) container.removeChild(container.firstChild);
    container.appendChild(el('div', 'hint', 'No device selected.'));
    return;
  }
  status('mon-status', 'Loading device schedule…');
  try {
    const reply = await ask('settings-device-settings', { deviceId });
    while (container.firstChild) container.removeChild(container.firstChild);
    if (!reply || !reply.ok) throw new Error((reply && (reply.error || reply.message)) || 'Schedule unavailable');
    const data = reply.data || {};
    const tou = data.schedule && data.schedule.tou;
    if (!tou) {
      container.appendChild(el('div', 'hint', 'This device does not report a Time-of-Use schedule (TOU is provided by Deye inverters).'));
      status('mon-status', 'No TOU schedule for this device.');
      return;
    }
    const head = el('div', 'item-head');
    head.appendChild(el('span', 'badge ' + (tou.enabled ? 'on' : 'off'), tou.enabled ? 'TOU enabled' : 'TOU disabled'));
    const days = Array.isArray(tou.days) && tou.days.length ? tou.days.join(', ') : 'no days selected';
    head.appendChild(el('span', 'item-sub', days));
    container.appendChild(head);
    const programs = Array.isArray(tou.programs) ? tou.programs : [];
    const wrap = el('div', 'tou-table-wrap');
    const table = el('table', 'tou');
    const thead = document.createElement('thead');
    const headRow = document.createElement('tr');
    for (const label of ['Slot', 'Time', 'Power', 'SOC', 'Charge', 'Mode', 'Sell']) {
      headRow.appendChild(el('th', '', label));
    }
    thead.appendChild(headRow);
    table.appendChild(thead);
    const tbody = document.createElement('tbody');
    for (const p of programs) {
      const row = document.createElement('tr');
      const cell = (text, numeric) => el('td', numeric ? 'num' : '', text == null || text === '' ? '–' : text);
      row.appendChild(cell('#' + (p.index != null ? p.index : '')));
      row.appendChild(cell(p.time));
      row.appendChild(cell(p.power_w != null ? p.power_w + ' W' : null, true));
      row.appendChild(cell(p.soc_percent != null ? p.soc_percent + '%' : null, true));
      row.appendChild(cell(p.charge));
      row.appendChild(cell(p.mode));
      row.appendChild(cell(p.sell));
      tbody.appendChild(row);
    }
    table.appendChild(tbody);
    wrap.appendChild(table);
    container.appendChild(wrap);
    status('mon-status', 'Loaded schedule · ' + programs.length + ' slot(s) from ' + (data.kind || 'device') + ' · ' + new Date().toLocaleTimeString());
  } catch (error) {
    while (container.firstChild) container.removeChild(container.firstChild);
    container.appendChild(el('div', 'hint', 'Schedule unavailable: ' + error.message));
    status('mon-status', error.message + (error.hint ? ' (' + error.hint + ')' : ''), true);
  }
}

async function refreshMonitor() {
  if (!currentSettings) return;
  try {
    const [overview, health, events] = await Promise.all([
      ask('settings-overview').catch((e) => ({ ok: false, error: e.message })),
      ask('settings-health').catch((e) => ({ ok: false, error: e.message })),
      ask('settings-events', { limit: 100 }).catch((e) => ({ ok: false, error: e.message }))
    ]);
    if (overview && overview.ok) {
      renderMonitorTiles(overview.data || {});
    } else {
      const message = (overview && (overview.error || overview.message)) || 'Overview unavailable';
      const sources = document.getElementById('mon-sources');
      if (sources) {
        while (sources.firstChild) sources.removeChild(sources.firstChild);
        sources.appendChild(el('div', 'hint', 'Hub unavailable: ' + message));
      }
    }
    if (health && health.ok) renderSources(health.data || {});
    if (events && events.ok) renderMonitorEvents(Array.isArray(events.data) ? events.data : []);
    if (!touLoaded) {
      touLoaded = true;
      await loadTouSchedule();
    }
  } catch (error) {
    status('mon-status', error.message + (error.hint ? ' (' + error.hint + ')' : ''), true);
  }
}

document.getElementById('mon-refresh').addEventListener('click', async () => {
  await refreshMonitor();
  await loadTouSchedule();
});
document.getElementById('mon-tou-refresh').addEventListener('click', loadTouSchedule);
document.getElementById('mon-device').addEventListener('change', loadTouSchedule);
setInterval(() => {
  if (!document.hidden && currentSettings) refreshMonitor();
}, 30000);

// --- Section chip navigation -----------------------------------------------
document.querySelectorAll('.nav [data-jump]').forEach((button) => {
  button.addEventListener('click', () => {
    const target = document.getElementById(button.dataset.jump);
    if (target && target.scrollIntoView) target.scrollIntoView({ behavior: 'smooth', block: 'start' });
  });
});

resetRuleForm();
setActionVisibility();
load();
