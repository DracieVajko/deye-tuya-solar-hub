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
      await Promise.all([refreshModels(), loadRules()]);
    } else {
      const message = (reply && (reply.error || reply.message)) || 'Hub settings unavailable';
      const summary = document.getElementById('hub-summary');
      if (summary) summary.textContent = 'Hub settings unavailable: ' + message;
      const policies = document.getElementById('policies-summary');
      if (policies) policies.textContent = 'Start Solar Hub (`solarhub serve`) to load settings and policies.';
    }
  } catch (error) {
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

resetRuleForm();
setActionVisibility();
load();
