// Playwright + axe UI suite for Solar Hub (dashboard) and the Cindy plugin
// pages (panel/settings). Runs against a live hub and a local static server.
const { test, expect } = require('@playwright/test');
const { AxeBuilder } = require('@axe-core/playwright');
const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');

const HUB_URL = process.env.HUB_URL || 'http://127.0.0.1:18787';
const PLUGIN_DIR = process.env.PLUGIN_DIR;
const ARTIFACTS = process.env.ARTIFACTS || path.join(process.cwd(), 'artifacts');

const DEVICES = [
  { id: 'demo-inverter', name: 'Demo inverter', kind: 'deye_modbus', online: true, capabilities: [] },
  { id: 'demo-boiler', name: 'Demo boiler', kind: 'tuya_device', online: true, capabilities: [] }
];

const SETTINGS = {
  device_id: 'demo-inverter',
  kind: 'deye_modbus',
  model: 'SG05LP3',
  settings: {
    work_mode: { value: 'zero_export_to_ct', label: 'Work mode', group: 'Energy management', unit: 'enum', writable: true },
    energy_pattern: { value: 'load_first', label: 'Energy pattern', group: 'Energy management', unit: 'enum', writable: true },
    battery_max_charge_current: { value: 210, label: 'Battery max charge current', group: 'Battery', unit: 'A', writable: true, min: 0, max: 350 },
    battery_max_discharge_current: { value: 210, label: 'Battery max discharge current', group: 'Battery', unit: 'A', writable: true, min: 0, max: 350 },
    grid_charge_enabled: { value: true, label: 'Grid charge enabled', group: 'Grid & backup', unit: 'bool', writable: true },
    grid_charge_current: { value: 14, label: 'Grid charge current', group: 'Grid & backup', unit: 'A', writable: true },
    tou_enabled: { value: true, label: 'Time of Use enabled', group: 'Schedule', unit: 'bool', writable: true }
  },
  schedule: { tou: { enabled: true, days: ['monday', 'tuesday'], programs: [
    { index: 1, time: '15:00', power_w: 10000, voltage_v: 49, soc_percent: 100, charge: 'grid', mode: 'none', sell: false }
  ] } }
};

const TUYA_SETTINGS = {
  device_id: 'demo-boiler',
  kind: 'tuya_device',
  dps: [
    { code: 'switch_1', kind: 'Boolean', value: true, writable: true, choices: [], min: null, max: null, raw: true, scale: 0 },
    { code: 'Set32A', kind: 'Float', value: 16, writable: true, choices: [], min: 8, max: 32, raw: 160, scale: 1 },
    { code: 'cur_current', kind: 'Float', value: 0, writable: false, choices: [], min: null, max: null, raw: 0, scale: 0 }
  ]
};

const PANEL_REPORT = {
  hours: 24,
  series: {
    pv_power: [
      { ts: new Date(Date.now() - 3600000).toISOString(), value: 500 },
      { ts: new Date(Date.now() - 1800000).toISOString(), value: 1800 },
      { ts: new Date().toISOString(), value: 3200 }
    ],
    battery_soc: [
      { ts: new Date(Date.now() - 3600000).toISOString(), value: 75 },
      { ts: new Date(Date.now() - 1800000).toISOString(), value: 79 },
      { ts: new Date().toISOString(), value: 82 }
    ],
    grid_power: [],
    load_power: []
  },
  values: {}
};
const PANEL_LOGS = {
  logs: [
    { ts: new Date().toISOString(), level: 'warn', message: 'Tuya error 1199: your requests are too frequent', fields: 'device=demo', target: 'solar_connectors::tuya' },
    { ts: new Date().toISOString(), level: 'info', message: 'initial poll finished', fields: '', target: 'solarhub' }
  ],
  events: [
    { ts: new Date().toISOString(), level: 'warn', kind: 'device_refresh_error', message: 'Tuya error 1199: rate limit cooldown active' }
  ]
};

const HUB_CONFIG = {
  hub: { host: '127.0.0.1', port: 8787, api_token_set: false, poll_interval_secs: 15, stale_after_secs: 120, log_level: 'info', retention_days: 365, watch_config: true },
  network: { subnet: '192.168.1.0/24', scan_ports: [502, 8899, 6668], scan_timeout_ms: 400, tuya_discovery: false },
  mqtt: { enabled: false, host: '127.0.0.1', port: 1883, client_id: 'solarhub', username: '', password_set: false, topic_prefix: 'solarhub', home_assistant_discovery: true },
  safety: { control_enabled: true, dry_run: false, allow_cloud_control: false, require_confirmation: true, allowlist: ['deye-main:*'], max_commands_per_minute: 10 },
  energy: { currency: 'EUR', import_price_per_kwh: 0.2, export_price_per_kwh: 0.08, low_tariff_enabled: true, low_tariff_import_price_per_kwh: 0.12, low_tariff_export_price_per_kwh: 0.05, low_tariff_start: '22:00', low_tariff_end: '06:00', grid_fee_per_day: 0.5, timezone_offset_minutes: 60, co2_kg_per_kwh: 0.15, season_mode: 'winter' },
  ai: { enabled: true, base_url: 'http://127.0.0.1:1234/v1', model: 'local-model', timeout_secs: 60, max_tokens: 600, reasoning_effort: 'none', system_prompt: 'You are an energy advisor.', api_key_set: false },
  credentials: {
    tuya_api_key_set: true, tuya_access_id_set: false, tuya_access_secret_set: false, tuya_uid: '', tuya_uid_set: false,
    deye_app_id_set: false, deye_app_secret_set: false, deye_email_set: false, deye_password_set: false,
    deye_modbus_host_set: true, deye_modbus_host: '192.168.1.50', deye_modbus_port: '502', deye_solarman_port: '8899',
    deye_logger_url: 'http://192.168.1.50', deye_logger_user: '', deye_logger_url_set: true, deye_logger_user_set: false, deye_logger_password_set: false
  },
  regions: { deye: 'eu', tuya: 'eu' },
  devices: DEVICES.map((d) => Object.assign({ role: null }, d)),
  roles: {},
  rules_count: 1,
};

const META = {
  roles: [
    { id: 'inverter', label: 'Inverter / hybrid' },
    { id: 'smart_plug', label: 'Smart plug' },
    { id: 'ev_charger', label: 'EV charger' },
    { id: 'boiler', label: 'Boiler / water heater' },
    { id: 'other', label: 'Other' }
  ],
  commands: ['switch_1', 'switch', 'battery_max_charge_current']
};

const RULES = [
  { id: 'demo-rule', name: 'Demo notify', enabled: true, dry_run: true, when: 'pv_power > 1000', for_seconds: 30, cooldown_seconds: 60, action: { type: 'notify', message: 'Demo' } }
];

const OVERVIEW = {
  values: {
    pv_power: { value: 3200, unit: 'W', ts: new Date().toISOString(), device_id: 'demo-inverter', source: 'simulated', quality: 'good', stale: false },
    grid_power: { value: -1800, unit: 'W', ts: new Date().toISOString(), device_id: 'demo-inverter', source: 'simulated', quality: 'good', stale: false },
    load_power: { value: 1400, unit: 'W', ts: new Date().toISOString(), device_id: 'demo-inverter', source: 'simulated', quality: 'good', stale: false },
    battery_soc: { value: 82, unit: '%', ts: new Date().toISOString(), device_id: 'demo-inverter', source: 'simulated', quality: 'good', stale: false },
    battery_power: { value: -500, unit: 'W', ts: new Date().toISOString(), device_id: 'demo-inverter', source: 'simulated', quality: 'good', stale: false },
    inverter_temperature: { value: 41.5, unit: '°C', ts: new Date().toISOString(), device_id: 'demo-inverter', source: 'simulated', quality: 'good', stale: false }
  },
  updated_at: new Date().toISOString(),
  stale_metrics: []
};

const WCAG_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

let server;
let base;
let savedKv = null;

test.beforeAll(async () => {
  fs.mkdirSync(ARTIFACTS, { recursive: true });
  server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://localhost');
    if (url.pathname === '/kv') {
      if (req.method === 'PUT' || req.method === 'POST') {
        let body = '';
        req.on('data', (chunk) => (body += chunk));
        req.on('end', () => {
          savedKv = body;
          res.writeHead(204).end();
        });
        return;
      }
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ hub_url: HUB_URL }));
      return;
    }
    const file = path.join(PLUGIN_DIR, decodeURIComponent(url.pathname));
    fs.readFile(file, (error, data) => {
      if (error) {
        res.writeHead(404).end('not found');
        return;
      }
      const ext = path.extname(file);
      const type = ext === '.js' ? 'text/javascript' : ext === '.html' ? 'text/html' : 'text/plain';
      res.writeHead(200, { 'content-type': type });
      res.end(data);
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  base = 'http://127.0.0.1:' + server.address().port;
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

async function pluginPage(page, file) {
  await page.addInitScript(({ overview, devices, settings, hubConfig, meta, rules, tuyaSettings, panelReport, panelLogs }) => {
    window.__overview = overview;
    window.__devices = devices;
    window.__settings = settings;
    window.__hubConfig = hubConfig;
    window.__meta = meta;
    window.__rules = rules.map((r) => JSON.parse(JSON.stringify(r)));
    window.__tuyaSettings = tuyaSettings;
    window.__panelReport = panelReport;
    window.__panelLogs = panelLogs;
    window.__panelCommands = [];
    const channels = [];
    class FakeBroadcastChannel {
      constructor(name) {
        this.name = name;
        this.onmessage = null;
        channels.push(this);
      }
      postMessage(data) {
        const deliver = (payload) => {
          for (const channel of channels) {
            if (channel.onmessage) channel.onmessage({ data: payload });
          }
        };
        if (data && data.type === 'panel-refresh') {
          deliver({ type: 'panel-data', reqId: data.reqId, ok: true, data: window.__overview });
        } else if (data && data.type === 'panel-report') {
          deliver({ type: 'panel-data', reqId: data.reqId, ok: true, data: window.__panelReport });
        } else if (data && data.type === 'panel-logs') {
          deliver({ type: 'panel-data', reqId: data.reqId, ok: true, data: window.__panelLogs });
        } else if (data && data.type === 'panel-analysis') {
          deliver({ type: 'panel-data', reqId: data.reqId, ok: true, data: {
            hours: 24,
            prices: { currency: 'EUR' },
            totals: { pv_kwh: 12.5, load_kwh: 9.2, grid_import_kwh: 1.1, grid_export_kwh: 4.4, net_cost: -0.15, savings_vs_grid: 2.6 },
            recommendations: [{ id: 'boiler-solar-window', title: 'Shift boiler to PV surplus', detail: 'Best window 12:00', window: '12:00–15:00', template: 'pv-surplus-boiler' }]
          } });
        } else if (data && data.type === 'panel-commands') {
        } else if (data && data.type === 'panel-devices') {
          deliver({ type: 'panel-data', reqId: data.reqId, ok: true, data: window.__devices });
        } else if (data && data.type === 'panel-settings') {
          const payload = data.deviceId === 'demo-boiler' ? window.__tuyaSettings : window.__settings;
          deliver({ type: 'panel-data', reqId: data.reqId, ok: true, data: payload });
        } else if (data && data.type === 'panel-command') {
          window.__panelCommands.push({ deviceId: data.deviceId, command: data.command, value: data.value });
          deliver({ type: 'panel-data', reqId: data.reqId, ok: true, data: { outcome: 'executed', message: 'simulated command' } });
        } else if (data && data.type === 'settings-load') {
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: window.__hubConfig });
        } else if (data && data.type === 'settings-models') {
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: {
            base_url: 'http://127.0.0.1:1234/v1',
            current_model: window.__hubConfig.ai.model,
            models: ['google/gemma-4-e4b', 'local-model']
          } });
        } else if (data && data.type === 'settings-meta') {
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: window.__meta });
        } else if (data && data.type === 'settings-rules') {
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: window.__rules });
        } else if (data && data.type === 'settings-overview') {
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: window.__overview });
        } else if (data && data.type === 'settings-health') {
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: { sources: [
            { id: 'demo-inverter', name: 'Demo inverter', kind: 'deye_modbus', source: 'local', health: { state: 'online', message: 'poll ok', checked_at: new Date().toISOString(), latency_ms: 12 } }
          ] } });
        } else if (data && data.type === 'settings-events') {
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: [
            { id: 2, ts: new Date().toISOString(), level: 'info', kind: 'rule_notify', message: "rule 'demo-rule': PV surplus available", data: JSON.stringify({ rule: 'demo-rule' }) },
            { id: 1, ts: new Date(Date.now() - 3600000).toISOString(), level: 'info', kind: 'rule_saved', message: "rule 'demo-rule' saved (enabled)", data: JSON.stringify({ rule: 'demo-rule' }) }
          ] });
        } else if (data && data.type === 'settings-device-settings') {
          const payload = data.deviceId === 'demo-boiler' ? window.__tuyaSettings : window.__settings;
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: payload });
        } else if (data && data.type === 'settings-save') {
          if (data.section === 'ai') {
            window.__hubConfig.ai = Object.assign({}, window.__hubConfig.ai, data.payload);
            window.__hubConfig.ai.api_key_set = window.__hubConfig.ai.api_key_set || !!(data.payload && data.payload.api_key);
          }
          if (data.section === 'safety') {
            window.__hubConfig.safety = Object.assign({}, window.__hubConfig.safety, data.payload);
          }
          if (data.section === 'energy') {
            window.__hubConfig.energy = Object.assign({}, window.__hubConfig.energy, data.payload);
          }
          if (data.section === 'general') {
            const p = data.payload || {};
            window.__hubConfig.hub = Object.assign({}, window.__hubConfig.hub, {
              poll_interval_secs: p.poll_interval_secs, stale_after_secs: p.stale_after_secs,
              log_level: p.log_level, watch_config: p.watch_config, retention_days: p.retention_days
            });
            window.__hubConfig.network = Object.assign({}, window.__hubConfig.network, {
              subnet: p.subnet, scan_ports: p.scan_ports, scan_timeout_ms: p.scan_timeout_ms, tuya_discovery: p.tuya_discovery
            });
          }
          if (data.section === 'mqtt') {
            window.__hubConfig.mqtt = Object.assign({}, window.__hubConfig.mqtt, data.payload);
            window.__hubConfig.mqtt.password_set = window.__hubConfig.mqtt.password_set || !!(data.payload && data.payload.password);
          }
          if (data.section === 'credentials') {
            const p = data.payload || {};
            window.__hubConfig.credentials = Object.assign({}, window.__hubConfig.credentials, {
              tuya_api_key_set: window.__hubConfig.credentials.tuya_api_key_set || !!p.tuya_api_key,
              deye_modbus_host: p.deye_modbus_host || window.__hubConfig.credentials.deye_modbus_host
            });
          }
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: window.__hubConfig });
        } else if (data && data.type === 'settings-save-rule') {
          const rule = data.rule;
          const idx = window.__rules.findIndex((r) => r.id === rule.id);
          if (idx >= 0) window.__rules[idx] = rule; else window.__rules.push(rule);
          window.__hubConfig.rules_count = window.__rules.length;
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: { rules: window.__rules } });
        } else if (data && data.type === 'settings-delete-rule') {
          window.__rules = window.__rules.filter((r) => r.id !== data.ruleId);
          window.__hubConfig.rules_count = window.__rules.length;
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: { rules: window.__rules } });
        } else if (data && data.type === 'settings-toggle-rule') {
          const rule = window.__rules.find((r) => r.id === data.ruleId);
          if (rule) rule.enabled = !!data.enabled;
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: { rule: data.ruleId, enabled: !!data.enabled } });
        } else if (data && data.type === 'settings-set-role') {
          const dev = window.__hubConfig.devices.find((d) => d.id === data.deviceId);
          if (dev) dev.role = data.role || null;
          window.__hubConfig.roles[data.deviceId] = data.role || '';
          deliver({ type: 'settings-data', reqId: data.reqId, ok: true, data: { device_id: data.deviceId, role: data.role || null } });
        } else {
          deliver(data);
        }
      }
      addEventListener() {}
      removeEventListener() {}
      close() {}
    }
    window.BroadcastChannel = FakeBroadcastChannel;
  }, { overview: OVERVIEW, devices: DEVICES, settings: SETTINGS, hubConfig: HUB_CONFIG, meta: META, rules: RULES, tuyaSettings: TUYA_SETTINGS, panelReport: PANEL_REPORT, panelLogs: PANEL_LOGS });
  await page.goto(base + '/' + file);
}

test.describe('Solar Hub dashboard', () => {
  test('shows live cards, devices, sources and events', async ({ page }) => {
    await page.goto(HUB_URL);
    await expect(page.locator('h1')).toHaveText('Deye & Tuya Solar Hub');
    await expect(page.locator('#cards .card')).toHaveCount(6);
    await expect(page.locator('#cards')).toContainText('3.20 kW');
    await expect(page.locator('#cards')).toContainText('82%');
    await expect(page.locator('#devices')).toContainText('Demo inverter');
    await expect(page.locator('#sources')).toContainText('demo-inverter');
    await expect(page.locator('#hub-state')).toHaveText('connected');
    await expect(page.locator('#error')).toHaveText('');
  });

  test('has no horizontal overflow at 375/390/640/768/1280/1920 and in RTL', async ({ page }) => {
    for (const width of [375, 390, 640, 768, 1280, 1920]) {
      await page.setViewportSize({ width, height: 900 });
      await page.goto(HUB_URL);
      await expect(page.locator('#cards .card').first()).toBeVisible();
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflow, `horizontal overflow at ${width}px`).toBeLessThanOrEqual(1);
      await page.screenshot({ path: path.join(ARTIFACTS, `dashboard-${width}.png`), fullPage: true });
    }
    await page.setViewportSize({ width: 390, height: 900 });
    await page.goto(HUB_URL);
    await page.evaluate(() => { document.documentElement.dir = 'rtl'; });
    await expect(page.locator('#cards .card').first()).toBeVisible();
    const rtlOverflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(rtlOverflow, 'horizontal overflow in RTL').toBeLessThanOrEqual(1);
    await page.screenshot({ path: path.join(ARTIFACTS, 'dashboard-rtl-390.png'), fullPage: true });
  });

  test('renders a dark theme when the OS prefers dark', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.goto(HUB_URL);
    await expect(page.locator('#cards .card').first()).toBeVisible();
    const background = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const [r, g, b] = background.match(/\d+/g).map(Number);
    expect((r + g + b) / 3).toBeLessThan(80);
    await page.screenshot({ path: path.join(ARTIFACTS, 'dashboard-dark.png'), fullPage: true });
  });

  test('passes WCAG 2.2 AA axe scan', async ({ page }) => {
    await page.goto(HUB_URL);
    await expect(page.locator('#cards .card').first()).toBeVisible();
    const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    fs.writeFileSync(path.join(ARTIFACTS, 'axe-dashboard.json'), JSON.stringify(results.violations, null, 2));
    expect(results.violations.map((v) => `${v.id} (${v.nodes.length})`)).toEqual([]);
  });

  test('toggles light and dark theme', async ({ page }) => {
    await page.goto(HUB_URL);
    await expect(page.locator('#theme-toggle')).toBeVisible();
    const before = await page.evaluate(() => document.documentElement.dataset.theme || '');
    await page.locator('#theme-toggle').click();
    const after = await page.evaluate(() => document.documentElement.dataset.theme || '');
    expect(after).not.toBe(before);
    expect(['light', 'dark']).toContain(after);
    const stored = await page.evaluate(() => localStorage.getItem('solarhub-theme'));
    expect(stored).toBe(after);
    const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    expect(bg).toMatch(/rgb/);
    await page.locator('#theme-toggle').click();
    await expect(page.locator('#theme-toggle')).toBeVisible();
  });

  test('navigates devices, automation, settings and activity pages', async ({ page }) => {
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    await expect(page.locator('#page-devices')).toBeVisible();
    await expect(page.locator('#devices')).toContainText('Demo boiler');
    await expect(page.locator('#role-demo-boiler')).toBeVisible();
    await page.locator('[data-nav="automation"]').click();
    await expect(page.locator('#page-automation')).toBeVisible();
    await expect(page.locator('#rule-form')).toBeVisible();
    await page.locator('[data-nav="settings"]').click();
    await expect(page.locator('#page-settings')).toBeVisible();
    await expect(page.locator('#cfg-poll')).not.toHaveValue('');
    await expect(page.locator('#cfg-safety-allowlist')).not.toHaveValue('');
    await expect(page.locator('#cfg-openai-endpoint')).toContainText('/v1');
    await page.locator('[data-nav="activity"]').click();
    await expect(page.locator('#page-activity')).toBeVisible();
    await expect(page.locator('#sources')).toContainText('demo-inverter');
    await page.screenshot({ path: path.join(ARTIFACTS, 'dashboard-activity.png'), fullPage: true });
  });

  test('assigns a device role and creates/deletes a policy through the UI', async ({ page, request }) => {
    const ruleId = 'ui-test-' + Date.now();
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    await page.locator('#role-demo-boiler').selectOption('smart_plug');
    await page.locator('[data-action="save-role"][data-device="demo-boiler"]').click();
    await expect(page.locator('#toast')).toContainText('Saved role');
    await expect(page.locator('#devices')).toContainText('Smart plug');
    const roleResp = await request.get(HUB_URL + '/api/v1/devices');
    const devices = await roleResp.json();
    expect(devices.find((d) => d.id === 'demo-boiler').role).toBe('smart_plug');
    // create a role-based policy
    await page.locator('[data-nav="automation"]').click();
    await page.locator('#rule-id').fill(ruleId);
    await page.locator('#rule-name').fill('UI test policy ' + ruleId);
    await page.locator('#rule-when').fill('pv_power > 2000 AND battery_soc > 50');
    await page.locator('#rule-role').selectOption('smart_plug');
    await page.locator('#rule-role-command').fill('switch_1');
    await page.locator('#rule-role-value').fill('false');
    await page.locator('#save-rule-btn').click();
    await expect(page.locator('#rule-status')).toContainText('Saved policy ' + ruleId);
    await expect(page.locator('#rules')).toContainText('UI test policy ' + ruleId);
    // delete it via UI (confirm dialog)
    page.on('dialog', (dialog) => dialog.accept());
    await page.locator('[data-rule-action="delete"][data-rule="' + ruleId + '"]').click();
    await expect(page.locator('#rules')).not.toContainText('UI test policy ' + ruleId);
    // cleanup role
    await request.put(HUB_URL + '/api/v1/devices/demo-boiler/role', { data: { role: null } });
  });

  test('renders history charts, totals, history log and system logs', async ({ page }) => {
    await page.goto(HUB_URL);
    await page.locator('[data-nav="history"]').click();
    await expect(page.locator('#page-history')).toBeVisible();
    await expect(page.locator('#history-charts .chart-card')).toHaveCount(4);
    await expect(page.locator('#history-totals .card')).toHaveCount(6);
    await expect(page.locator('#history-charts svg.chart').first()).toBeVisible();
    await page.locator('[data-history-hours="168"]').click();
    await expect(page.locator('[data-history-hours="168"]')).toHaveAttribute('aria-pressed', 'true');
    await page.locator('[data-history-metric="battery_soc"]').uncheck();
    await expect(page.locator('#history-charts .chart-card')).toHaveCount(3);
    await expect(page.locator('#history-log')).toBeVisible();
    await expect(page.locator('#history-export-btn')).toBeVisible();
    await page.locator('[data-nav="activity"]').click();
    await expect(page.locator('#page-activity')).toBeVisible();
    await expect(page.locator('#logs')).toBeVisible();
    await expect(page.locator('#logs li').first()).toBeVisible();
    await page.locator('#logs-level').selectOption('info');
    await expect(page.locator('#logs-level')).toHaveValue('info');
  });

  test('changes history time window, custom hours and chart zoom', async ({ page }) => {
    await page.goto(HUB_URL);
    await page.locator('[data-nav="history"]').click();
    await expect(page.locator('#history-charts .chart-card')).toHaveCount(4);
    await page.locator('#history-zoom-in').click();
    await expect(page.locator('#history-zoom-label')).toHaveText('2×');
    await page.locator('#history-zoom-in').click();
    await expect(page.locator('#history-zoom-label')).toHaveText('4×');
    await page.locator('#history-zoom-out').click();
    await expect(page.locator('#history-zoom-label')).toHaveText('2×');
    await page.locator('#history-zoom-reset').click();
    await expect(page.locator('#history-zoom-label')).toHaveText('1×');
    await page.locator('#history-range-select').selectOption('1');
    await expect(page.locator('#history-range-select')).toHaveValue('1');
    await page.locator('#history-custom-hours').fill('3');
    await page.locator('#history-apply-custom').click();
    await expect(page.locator('#history-range-select')).toHaveValue('3');
    await expect(page.locator('#history-zoom-label')).toHaveText('1×');
  });

  test('inspects chart values on hover and keyboard focus', async ({ page }) => {
    await page.goto(HUB_URL);
    await page.locator('[data-nav="history"]').click();
    const card = page.locator('#history-charts .chart-card').first();
    await expect(card).toBeVisible();
    const svg = card.locator('svg.chart');
    const box = await svg.boundingBox();
    await page.mouse.move(box.x + box.width * 0.55, box.y + box.height * 0.5);
    await expect(card.locator('.chart-tooltip')).toBeVisible();
    const hoverText = await card.locator('.chart-tooltip').textContent();
    expect(hoverText.length).toBeGreaterThan(3);
    await card.focus();
    await expect(card.locator('.chart-tooltip')).toBeVisible();
    await page.keyboard.press('ArrowLeft');
    await expect(card.locator('.chart-tooltip')).toBeVisible();
    await expect(card.locator('.chart-cursor')).toBeVisible();
    await page.mouse.move(10, 10);
  });

  test('applies widget presets, removes widgets and restores layout', async ({ page }) => {
    await page.goto(HUB_URL);
    await page.locator('#widget-customize-btn').click();
    await expect(page.locator('#widget-presets [data-widget-preset]')).toHaveCount(5);
    await page.locator('[data-widget-preset="minimal"]').click();
    await expect(page.locator('#cards .card')).toHaveCount(4);
    await expect(page.locator('#ai-panel')).toBeHidden();
    await expect(page.locator('#widget-list .widget-row')).toHaveCount(4);
    await page.locator('#widget-list .widget-row').first().locator('[data-widget-action="remove"]').click();
    await expect(page.locator('#widget-list .widget-row')).toHaveCount(3);
    await expect(page.locator('#cards .card')).toHaveCount(3);
    page.on('dialog', (dialog) => dialog.accept());
    await page.locator('#widget-clear-btn').click();
    await expect(page.locator('#widget-list .widget-row')).toHaveCount(0);
    await expect(page.locator('#cards .card')).toHaveCount(0);
    await page.locator('#widget-reset-btn').click();
    await expect(page.locator('#cards .card')).toHaveCount(6);
    await page.locator('#widget-save-btn').click();
    await page.locator('[data-nav="advisor"]').click();
    await expect(page.locator('#ai-panel')).toBeVisible();
  });

  test('switches UI language to Slovak, Arabic RTL and back', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 900 });
    await page.goto(HUB_URL);
    await page.locator('#lang-select').selectOption('sk');
    await expect(page.locator('[data-nav="overview"]')).toContainText('Prehľad');
    await expect(page.locator('#ov-title')).toHaveText('Prehľad');
    await expect(page.locator('html')).toHaveAttribute('lang', 'sk');
    await page.locator('#lang-select').selectOption('ar');
    await expect(page.locator('html')).toHaveAttribute('dir', 'rtl');
    await expect(page.locator('[data-nav="history"]')).toContainText('السجل');
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow).toBeLessThanOrEqual(1);
    await page.locator('#lang-select').selectOption('en');
    await expect(page.locator('html')).toHaveAttribute('dir', 'ltr');
    await expect(page.locator('[data-nav="overview"]')).toContainText('Overview');
  });

  test('customizes dashboard widgets and persists the layout', async ({ page }) => {
    await page.goto(HUB_URL);
    await expect(page.locator('#cards .card')).toHaveCount(6);
    await page.locator('#widget-customize-btn').click();
    await expect(page.locator('#widget-dialog')).toBeVisible();
    const tempRow = page.locator('#widget-list .widget-row').filter({ hasText: 'inverter_temperature' });
    await tempRow.locator('input[type="checkbox"]').uncheck();
    await expect(page.locator('#cards .card')).toHaveCount(5);
    await page.locator('#widget-add-metric').selectOption('battery_voltage');
    await page.locator('#widget-add-btn').click();
    await expect(page.locator('#cards .card')).toHaveCount(6);
    await page.locator('#widget-save-btn').click();
    await expect(page.locator('#widget-dialog')).not.toBeVisible();
    await page.reload();
    await expect(page.locator('#cards .card')).toHaveCount(6);
    await expect(page.locator('#cards')).toContainText('Battery voltage');
    await page.locator('#widget-customize-btn').click();
    await page.locator('#widget-reset-btn').click();
    await page.locator('#widget-save-btn').click();
    await expect(page.locator('#cards .card')).toHaveCount(6);
    await expect(page.locator('#cards')).toContainText('Inverter temp');
  });

  test('sets a custom type tag and applies an editable rule template', async ({ page, request }) => {
    const roleValue = 'solar_pump_' + Date.now().toString().slice(-5);
    const ruleId = 'tpl-boiler-' + Date.now();
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    await page.locator('#role-demo-boiler').selectOption('__custom');
    await page.locator('[data-custom-role="demo-boiler"]').fill(roleValue);
    await page.locator('[data-action="save-role"][data-device="demo-boiler"]').click();
    await expect(page.locator('#toast')).toContainText('Saved role: ' + roleValue);
    const devices = await (await request.get(HUB_URL + '/api/v1/devices')).json();
    expect(devices.find((d) => d.id === 'demo-boiler').role).toBe(roleValue);
    await page.locator('[data-nav="automation"]').click();
    await page.locator('#rule-template').selectOption('pv-surplus-boiler');
    await expect(page.locator('#rule-id')).toHaveValue('pv-surplus-boiler');
    await expect(page.locator('#rule-role-command')).toHaveValue('switch_1');
    await page.locator('#rule-id').fill(ruleId);
    await page.locator('#rule-name').fill('Template test ' + ruleId);
    await page.locator('#save-rule-btn').click();
    await expect(page.locator('#rule-status')).toContainText('Saved policy ' + ruleId);
    await expect(page.locator('#rules')).toContainText('Template test ' + ruleId);
    page.on('dialog', (dialog) => dialog.accept());
    await page.locator('[data-rule-action="delete"][data-rule="' + ruleId + '"]').click();
    await expect(page.locator('#rules')).not.toContainText('Template test ' + ruleId);
    await request.put(HUB_URL + '/api/v1/devices/demo-boiler/role', { data: { role: null } });
  });

  test('quick-switches Tuya device and filters full DP controls in the dialog', async ({ page }) => {
    let command = null;
    await page.route('**/api/v1/devices', async (route) => {
      const response = await route.fetch();
      const devices = await response.json();
      const boiler = devices.find((d) => d.id === 'demo-boiler');
      if (boiler) {
        boiler.controls = [
          { code: 'switch_1', kind: 'Boolean', writable: true },
          { code: 'Set32A', kind: 'Float', writable: true, min: 8, max: 32, unit: 'A' },
          { code: 'cur_current', kind: 'Float', writable: false }
        ];
      }
      await route.fulfill({ response, json: devices });
    });
    await page.route('**/api/v1/devices/demo-boiler/command', async (route) => {
      command = route.request().postDataJSON();
      await route.fulfill({ json: { outcome: 'executed', message: 'simulated' } });
    });
    await page.route('**/api/v1/devices/demo-boiler/settings', async (route) => {
      await route.fulfill({ json: { device_id: 'demo-boiler', kind: 'tuya_device', dps: [
        { code: 'switch_1', kind: 'Boolean', value: false, writable: true },
        { code: 'Set32A', kind: 'Float', value: 16, writable: true, min: 8, max: 32 },
        { code: 'cur_current', kind: 'Float', value: 0, writable: false }
      ] } });
    });
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    const card = page.locator('.device-card[data-device-id="demo-boiler"]');
    await expect(card.locator('.device-tags')).not.toHaveAttribute('open', '');
    await card.locator('.device-tags summary').click();
    await expect(card).toContainText('Set32A 8–32');
    await expect(card.locator('.device-tags')).toHaveAttribute('open', '');
    await card.locator('[data-action="quick-toggle"]').click();
    await expect.poll(() => command && command.command).toBe('switch_1');
    expect(command.params.value).toBe(true);
    expect(command.confirm).toBe(true);
    await card.locator('[data-action="open-controls"]').click();
    await expect(page.locator('#device-dialog')).toBeVisible();
    await expect(page.locator('[data-dp-row="Set32A"]')).toBeVisible();
    await page.locator('#dp-filter').fill('Set32');
    await expect(page.locator('[data-dp-row="Set32A"]')).toBeVisible();
    await expect(page.locator('[data-dp-row="switch_1"]')).toBeHidden();
    await page.locator('#dp-filter').fill('');
    await page.locator('#dp-writable-only').check();
    await expect(page.locator('[data-dp-row="cur_current"]')).toBeHidden();
    await expect(page.locator('[data-dp-row="Set32A"]')).toBeVisible();
    await page.locator('#dialog-close').click();
  });

  test('passes WCAG 2.2 AA axe on history, activity and widget dialog', async ({ page }) => {
    await page.goto(HUB_URL);
    await page.locator('#widget-customize-btn').click();
    await expect(page.locator('#widget-dialog')).toBeVisible();
    let results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    expect(results.violations.map((v) => `${v.id} (${v.nodes.length})`)).toEqual([]);
    await page.locator('#widget-dialog-close').click();
    await page.locator('[data-nav="history"]').click();
    await expect(page.locator('#history-charts .chart-card').first()).toBeVisible();
    results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    expect(results.violations.map((v) => `${v.id} (${v.nodes.length})`)).toEqual([]);
    await page.locator('[data-nav="activity"]').click();
    await expect(page.locator('#logs')).toBeVisible();
    results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    expect(results.violations.map((v) => `${v.id} (${v.nodes.length})`)).toEqual([]);
  });

  test('advisor chat mode keeps conversation bubbles and suggestions', async ({ page }) => {
    let lastBody = null;
    await page.route('**/api/v1/ai/chat', async (route) => {
      lastBody = route.request().postDataJSON();
      await route.fulfill({ json: { answer: 'Hello from the energy advisor', actions: [], needs_confirmation: false, mode: lastBody.mode } });
    });
    await page.goto(HUB_URL);
    await page.locator('[data-nav="advisor"]').click();
    await expect(page.locator('#ai-chat-log')).toBeVisible();
    await expect(page.locator('#ai-skills-body')).toContainText('Skills');
    await page.locator('[data-suggestion="suggest_status"]').click();
    await expect(page.locator('#ai-chat-log .chat-msg.user')).toHaveCount(1);
    await expect(page.locator('#ai-chat-log .chat-msg.assistant')).toContainText('Hello from the energy advisor');
    expect(lastBody.mode).toBe('chat');
    expect(lastBody.confirm).toBe(false);
    await page.locator('#ai-mode-agent').click();
    await expect(page.locator('#ai-mode-agent')).toHaveAttribute('aria-pressed', 'true');
    await page.locator('#ai-mode-chat').click();
    await page.locator('#ai-clear-btn').click();
    await expect(page.locator('#ai-chat-log .chat-msg.user')).toHaveCount(0);
    await expect(page.locator('#ai-chat-log')).toContainText('Ask about');
  });

  test('advisor agent plans, confirms and executes device and UI actions', async ({ page }) => {
    await page.goto(HUB_URL);
    await page.locator('[data-nav="advisor"]').click();
    await page.locator('#ai-mode-agent').click();
    await page.locator('#ai-question').fill('skry demo boiler');
    await page.locator('#ai-ask-btn').click();
    await expect(page.locator('#ai-chat-log')).toContainText('hide_device');
    await page.locator('[data-nav="devices"]').click();
    await expect(page.locator('.device-card[data-device-id="demo-boiler"]')).toHaveCount(0);
    await page.locator('#device-show-hidden').click();
    await expect(page.locator('.device-card[data-device-id="demo-boiler"]')).toBeVisible();
    await page.locator('[data-action="restore-device"][data-device="demo-boiler"]').click();
    await expect(page.locator('.device-card[data-device-id="demo-boiler"]')).toBeVisible();
    await page.locator('[data-nav="advisor"]').click();
    await page.locator('#ai-question').fill('Zapni demo boiler');
    await page.locator('#ai-ask-btn').click();
    await expect(page.locator('[data-action="confirm-chat"]')).toBeVisible();
    await page.locator('[data-action="confirm-chat"]').click();
    await expect(page.locator('#ai-chat-log')).toContainText('dry_run');
    await expect(page.locator('#ai-chat-log')).toContainText('Demo boiler');
  });

  test('logger user placeholder follows the language and flow labels line up', async ({ page }) => {
    await page.goto(HUB_URL);
    await page.locator('#lang, #language, header select').first().selectOption('sk');
    const node = page.locator('.flow-node').first();
    await expect(node).toHaveCSS('text-align', 'start');
    await page.locator('[data-nav="settings"]').click();
    await expect(page.locator('#cfg-deye-logger-user')).toHaveAttribute('placeholder', 'nenastavené');
  });

  test('sorts devices by room, edits rooms, hides/restores and reorders cards', async ({ page, request }) => {
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    await page.locator('#room-demo-boiler').fill('Kúpeľňa');
    await page.locator('[data-action="save-room"][data-device="demo-boiler"]').click();
    await expect(page.locator('#toast')).toContainText('Saved · Room: Kúpeľňa');
    const devices = await (await request.get(HUB_URL + '/api/v1/devices')).json();
    expect(devices.find((d) => d.id === 'demo-boiler').room).toBe('Kúpeľňa');
    await page.locator('#device-sort').selectOption('room');
    await expect(page.locator('.device-room-group[data-room="Kúpeľňa"]')).toContainText('Demo boiler');
    await page.locator('[data-action="hide-device"][data-device="demo-boiler"]').click();
    await expect(page.locator('.device-card[data-device-id="demo-boiler"]')).toHaveCount(0);
    await expect(page.locator('#device-show-hidden')).toContainText('(1)');
    await page.locator('#device-show-hidden').click();
    await expect(page.locator('.device-card[data-device-id="demo-boiler"]')).toBeVisible();
    await page.locator('[data-action="restore-device"][data-device="demo-boiler"]').click();
    await page.locator('#device-sort').selectOption('custom');
    const firstBefore = await page.locator('#devices .device-card').first().getAttribute('data-device-id');
    await page.locator('#devices .device-card').first().locator('[data-action="move-device"][data-dir="1"]').click();
    const firstAfter = await page.locator('#devices .device-card').first().getAttribute('data-device-id');
    expect(firstAfter).not.toBe(firstBefore);
    await request.put(HUB_URL + '/api/v1/devices/demo-boiler/room', { data: { room: null } });
  });

  test('groups offline devices into a collapsible section', async ({ page }) => {
    await page.route('**/api/v1/devices', async (route) => {
      const response = await route.fetch();
      const devices = await response.json();
      const boiler = devices.find((d) => d.id === 'demo-boiler');
      if (boiler) boiler.online = false;
      await route.fulfill({ response, json: devices });
    });
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    await expect(page.locator('#offline-devices')).toContainText('Offline devices (1)');
    await page.locator('#offline-devices > summary').click();
    await expect(page.locator('#offline-devices .device-card[data-device-id="demo-boiler"]')).toBeVisible();
  });

  test('keeps offline section, unsaved device drafts and open tags across periodic refresh', async ({ page }) => {
    await page.route('**/api/v1/devices', async (route) => {
      const response = await route.fetch();
      const devices = await response.json();
      const boiler = devices.find((d) => d.id === 'demo-boiler');
      if (boiler) boiler.online = false;
      await route.fulfill({ response, json: devices });
    });
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    await expect(page.locator('#offline-devices')).toBeVisible();
    await page.locator('#offline-devices > summary').click();
    await expect(page.locator('#offline-devices')).toHaveAttribute('open', '');
    const boilerCard = page.locator('.device-card[data-device-id="demo-boiler"]');
    await boilerCard.locator('#room-demo-boiler').fill('Draft room');
    await boilerCard.locator('[data-role-select="demo-boiler"]').selectOption('__custom');
    await boilerCard.locator('[data-custom-role="demo-boiler"]').fill('my_custom_tag');
    const inverterCard = page.locator('.device-card[data-device-id="demo-inverter"]');
    await inverterCard.locator('.device-tags summary').click();
    await expect(inverterCard.locator('.device-tags')).toHaveAttribute('open', '');
    // Let at least one 5 s poll cycle run; open details and drafts must survive.
    await page.waitForTimeout(5600);
    await expect(page.locator('#offline-devices')).toHaveAttribute('open', '');
    await expect(boilerCard.locator('#room-demo-boiler')).toHaveValue('Draft room');
    await expect(boilerCard.locator('[data-role-select="demo-boiler"]')).toHaveValue('__custom');
    await expect(boilerCard.locator('[data-custom-role="demo-boiler"]')).toBeVisible();
    await expect(boilerCard.locator('[data-custom-role="demo-boiler"]')).toHaveValue('my_custom_tag');
    await expect(inverterCard.locator('.device-tags')).toHaveAttribute('open', '');
  });

  test('localizes errors, keeps copyable raw detail and sends recent errors to the agent', async ({ page }) => {
    await page.route('**/api/v1/devices/demo-boiler/role', async (route) => {
      await route.fulfill({ status: 400, contentType: 'application/json', body: JSON.stringify({ error: 'explicit confirmation is required (set "confirm": true)' }) });
    });
    let chatBody = null;
    await page.route('**/api/v1/ai/chat', async (route) => {
      chatBody = route.request().postDataJSON();
      await route.fulfill({ json: { answer: 'ok', actions: [], needs_confirmation: false, mode: chatBody.mode } });
    });
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    await page.locator('[data-action="save-role"][data-device="demo-boiler"]').click();
    await expect(page.locator('#toast')).toContainText('[SAFETY-CONFIRM]');
    await expect(page.locator('#toast')).toContainText('Explicit confirmation is required');
    await expect(page.locator('#toast .toast-copy')).toBeVisible();
    const errors = await page.evaluate(() => JSON.parse(localStorage.getItem('solarhub-recent-errors') || '[]'));
    expect(errors[errors.length - 1].code).toBe('SAFETY-CONFIRM');
    await page.locator('#lang-select').selectOption('sk');
    await page.locator('[data-action="save-role"][data-device="demo-boiler"]').click();
    await expect(page.locator('#toast')).toContainText('[SAFETY-CONFIRM]');
    await expect(page.locator('#toast')).toContainText('Vyžaduje sa výslovné potvrdenie');
    await page.locator('[data-nav="advisor"]').click();
    await page.locator('#ai-question').fill('Prečo je chyba?');
    await page.locator('#ai-ask-btn').click();
    await expect(page.locator('#ai-chat-log')).toContainText('ok');
    expect(Array.isArray(chatBody.client_errors)).toBe(true);
    expect(chatBody.client_errors.some((e) => e.includes('SAFETY-CONFIRM'))).toBe(true);
  });

  test('shows a clear error when the API is unreachable', async ({ page }) => {
    await page.route('**/api/v1/**', (route) => route.abort());
    await page.goto(HUB_URL);
    await expect(page.locator('#error')).toContainText('Cannot reach the hub');
  });
});

  test('assigns a built-in and custom device icon through the picker', async ({ page }) => {
    const bodies = [];
    await page.route('**/api/v1/devices/demo-boiler/icon', async (route) => {
      const body = route.request().postDataJSON();
      bodies.push(body);
      await route.fulfill({ json: { icon: body.icon || null } });
    });
    await page.goto(HUB_URL);
    await page.locator('[data-nav="devices"]').click();
    const card = page.locator('.device-card[data-device-id="demo-boiler"]');
    const avatar = card.locator('.device-avatar');
    await expect(avatar).toBeVisible();
    await avatar.click();
    await expect(page.locator('#icon-dialog')).toBeVisible();
    expect(await page.locator('[data-icon-pick]').count()).toBeGreaterThanOrEqual(30);
    await page.locator('[data-icon-pick="ev_charger"]').click();
    await expect(page.locator('#icon-dialog')).not.toBeVisible();
    await expect.poll(() => bodies.length).toBe(1);
    expect(bodies[0].icon).toBe('ev_charger');
    // custom emoji through the picker input
    await avatar.click();
    await page.locator('#icon-custom-input').fill('🔥');
    await page.locator('#icon-custom-save').click();
    await expect(page.locator('#icon-dialog')).not.toBeVisible();
    await expect.poll(() => bodies.length).toBe(2);
    expect(bodies[1].icon).toBe('🔥');
    await expect(avatar).toHaveClass(/custom-icon/);
    await expect(avatar).toHaveText('🔥');
    // reset back to automatic
    await avatar.click();
    await page.locator('#icon-reset').click();
    await expect.poll(() => bodies.length).toBe(3);
    expect(bodies[2].icon).toBeNull();
    await expect(avatar).not.toHaveClass(/custom-icon/);
  });

  test('runs AI optimization analysis, exports Excel and saves energy prices', async ({ page }) => {
    let energyBody = null;
    const analysis = {
      hours: 24,
      prices: { currency: 'EUR', import_price_per_kwh: 0.22, export_price_per_kwh: 0.09 },
      totals: { pv_kwh: 18.5, load_kwh: 12.2, grid_import_kwh: 2.1, grid_export_kwh: 8.4, net_cost: 0.12, savings_vs_grid: 2.45, self_sufficiency_rate: 82.8 },
      peak_pv_window: '11:00, 12:00, 13:00',
      recommendations: [
        { id: 'boiler-solar-window', priority: 'high', title: 'Shift boiler heating into the PV surplus window', detail: 'PV surplus was 8.4 kWh; run boiler at noon.', window: '12:00–15:00', template: 'pv-surplus-boiler' },
        { id: 'low-tariff-shift', priority: 'medium', title: 'Use the low-tariff window', detail: 'Low tariff 22:00–06:00.', window: '22:00–06:00' }
      ]
    };
    await page.route('**/api/v1/ai/analysis*', (route) => route.fulfill({ json: analysis }));
    await page.route('**/api/v1/config/energy', async (route) => {
      energyBody = route.request().postDataJSON();
      await route.fulfill({ json: { energy: energyBody, hub: {} } });
    });
    await page.route('**/api/v1/export/xlsx*', (route) => route.fulfill({
      status: 200,
      headers: { 'content-type': 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet' },
      body: 'PK\x03\x04mock-xlsx'
    }));
    await page.goto(HUB_URL);
    await page.locator('[data-nav="history"]').click();
    await page.locator('#ai-analysis-btn').click();
    const result = page.locator('#ai-analysis-result');
    await expect(result).toContainText('18.50 kWh');
    await expect(result).toContainText('Shift boiler heating into the PV surplus window');
    await expect(result).toContainText('2.45 EUR');
    const downloadPromise = page.waitForEvent('download');
    await page.locator('#analysis-xlsx-btn').click();
    const download = await downloadPromise;
    expect(download.suggestedFilename()).toMatch(/solarhub-energy-24h\.xlsx$/);
    await page.locator('[data-nav="settings"]').click();
    await expect(page.locator('#settings-energy')).toBeVisible();
    await page.locator('#cfg-energy-currency').fill('EUR');
    await page.locator('#cfg-energy-import').fill('0.25');
    await page.locator('#cfg-energy-export').fill('0.1');
    await page.locator('#cfg-energy-low-enabled').check();
    await page.locator('#cfg-energy-low-import').fill('0.13');
    await page.locator('#cfg-energy-low-start').fill('22:00');
    await page.locator('#cfg-energy-low-end').fill('06:00');
    await page.locator('#cfg-energy-season').selectOption('winter');
    await page.locator('#save-energy').click();
    await expect(page.locator('#energy-status')).toContainText('Saved');
    expect(energyBody.import_price_per_kwh).toBe(0.25);
    expect(energyBody.export_price_per_kwh).toBe(0.1);
    expect(energyBody.low_tariff_enabled).toBe(true);
    expect(energyBody.low_tariff_start).toBe('22:00');
    expect(energyBody.season_mode).toBe('winter');
  });

test.describe('Cindy plugin panel', () => {
  test('renders the energy cards from the brain bridge', async ({ page }) => {
    await pluginPage(page, 'panel.html');
    await expect(page.locator('#pv')).toHaveText('3.20 kW');
    await expect(page.locator('#soc')).toHaveText('82%');
    await expect(page.locator('#battery')).toHaveText('-500 W');
    await expect(page.locator('#status')).not.toHaveClass(/error/);
  });

  test('shows settings and TOU schedule', async ({ page }) => {
    await pluginPage(page, 'panel.html');
    await expect(page.locator('#schedule-section')).toBeVisible();
    await expect(page.locator('#selected-device-icon svg')).toBeVisible();
    await expect(page.locator('#selected-device-icon')).toHaveAttribute('title', /deye_modbus/);
    await expect(page.locator('#settings-body')).toContainText('zero_export_to_ct');
    await expect(page.locator('#settings-body')).toContainText('15:00');
    await expect(page.locator('#settings-body')).toContainText('10000 W');
  });

  test('panel shows history charts with tooltip and localized errors/logs', async ({ page }) => {
    await pluginPage(page, 'panel.html');
    await expect(page.locator('#panel-charts .chart-card')).toHaveCount(2);
    const card = page.locator('#panel-charts .chart-card').first();
    await card.focus();
    await expect(card.locator('.chart-tooltip')).toBeVisible();
    await page.keyboard.press('ArrowLeft');
    await expect(card.locator('.chart-tooltip')).toBeVisible();
    await expect(page.locator('#panel-logs')).toContainText('[TUYA-1199]');
    await expect(page.locator('#panel-logs')).toContainText('Tuya rate limit reached');
  });

  test('shows AI optimization analysis in the plugin panel', async ({ page }) => {
    await pluginPage(page, 'panel.html');
    await page.locator('#analysis-btn').click();
    await expect(page.locator('#analysis-body')).toContainText('12.50 kWh');
    await expect(page.locator('#analysis-body')).toContainText('Shift boiler to PV surplus');
    await expect(page.locator('#analysis-body')).toContainText('12:00–15:00');
  });

  test('renders Tuya DP controls and sends a current setpoint through the panel', async ({ page }) => {
    await pluginPage(page, 'panel.html');
    await page.locator('#device-select').selectOption('demo-boiler');
    await expect(page.locator('#settings-body')).toContainText('Set32A');
    await expect(page.locator('[data-dp-row="Set32A"] input')).toHaveValue('16');
    await page.locator('[data-dp-row="Set32A"] input').fill('24');
    await page.locator('[data-panel-apply="Set32A"]').click();
    await expect(page.locator('#dp-hint')).toContainText('executed');
    const commands = await page.evaluate(() => window.__panelCommands);
    expect(commands).toEqual([{ deviceId: 'demo-boiler', command: 'Set32A', value: 24 }]);
    await page.locator('[data-panel-apply="switch_1"]').click();
  });

  test('manages polling, MQTT, roles and automation policies', async ({ page }) => {
    await pluginPage(page, 'settings.html');
    await expect(page.locator('#gen-poll')).toHaveValue('15');
    await page.locator('#gen-poll').fill('30');
    await page.locator('#save-general').click();
    await expect(page.locator('#general-status')).toContainText('Saved');
    await expect(page.locator('#mqtt-host')).toHaveValue('127.0.0.1');
    await page.locator('#mqtt-host').fill('192.168.1.10');
    await page.locator('#save-mqtt').click();
    await expect(page.locator('#mqtt-status')).toContainText('Saved');
    // device role
    await expect(page.locator('#roles-list')).toContainText('Demo boiler');
    await page.locator('#role-demo-boiler').selectOption('smart_plug');
    await page.locator('#roles-list .role-row button').last().click();
    await expect(page.locator('#roles-status')).toContainText('Saved role');
    // automation rule
    await expect(page.locator('#rules-list')).toContainText('Demo notify');
    await page.locator('#rule-id').fill('test-rule');
    await page.locator('#rule-name').fill('Test rule');
    await page.locator('#rule-when').fill('pv_power > 1500 AND battery_soc > 50');
    await page.locator('#rule-action-type').selectOption('command_role');
    await page.locator('#rule-role').selectOption('smart_plug');
    await page.locator('#rule-role-command').fill('switch_1');
    await page.locator('#rule-role-value').fill('true');
    await page.locator('#save-rule').click();
    await expect(page.locator('#rule-status')).toContainText('Saved policy test-rule');
    await expect(page.locator('#rules-list')).toContainText('Test rule');
    await page.screenshot({ path: path.join(ARTIFACTS, 'plugin-settings-policies.png'), fullPage: true });
  });

  test('has no horizontal overflow at 320/390px and in RTL', async ({ page }) => {
    for (const width of [320, 390]) {
      await page.setViewportSize({ width, height: 640 });
      await pluginPage(page, 'panel.html');
      await expect(page.locator('#pv')).toHaveText('3.20 kW');
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflow, `panel overflow at ${width}px`).toBeLessThanOrEqual(1);
      if (width === 320) await page.screenshot({ path: path.join(ARTIFACTS, 'panel-320.png'), fullPage: true });
    }
    await page.setViewportSize({ width: 390, height: 900 });
    await pluginPage(page, 'panel.html');
    await page.evaluate(() => { document.documentElement.dir = 'rtl'; });
    const rtlOverflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(rtlOverflow, 'panel overflow in RTL').toBeLessThanOrEqual(1);
  });

  test('passes WCAG 2.2 AA axe scan', async ({ page }) => {
    await pluginPage(page, 'panel.html');
    await expect(page.locator('#pv')).toHaveText('3.20 kW');
    const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    fs.writeFileSync(path.join(ARTIFACTS, 'axe-panel.json'), JSON.stringify(results.violations, null, 2));
    expect(results.violations.map((v) => `${v.id} (${v.nodes.length})`)).toEqual([]);
  });
});

test.describe('Cindy plugin settings', () => {
  test('loads, saves and tests the hub URL', async ({ page }) => {
    savedKv = null;
    await pluginPage(page, 'settings.html');
    await expect(page.locator('#hub')).toHaveValue(HUB_URL);
    // Only the origins declared in ghost.json network.hosts may be saved.
    await page.locator('#hub').fill('http://192.168.1.50:8787');
    await page.locator('#save').click();
    await expect(page.locator('#status')).toContainText('Only');
    expect(savedKv).toBeNull();

    await page.locator('#hub').fill('http://127.0.0.1:8787');
    await page.locator('#save').click();
    await expect(page.locator('#status')).toContainText('Saved');
    expect(JSON.parse(savedKv)).toEqual({ hub_url: 'http://127.0.0.1:8787' });

    await page.locator('#test').click();
    await expect(page.locator('#status')).toContainText('Hub reachable');
  });

  test('shows credentials, AI and safety settings and saves them', async ({ page }) => {
    await pluginPage(page, 'settings.html');
    await expect(page.locator('#ai-base-url')).toHaveValue('http://127.0.0.1:1234/v1');
    await expect(page.locator('#safety-allowlist')).toHaveValue('deye-main:*');
    await expect(page.locator('#tuya-key')).toHaveAttribute('placeholder', /set/);
    await expect(page.locator('#ai-model')).toHaveValue('local-model');
    await expect(page.locator('#ai-reasoning')).toHaveValue('none');
    await expect(page.locator('#ai-model-picker option')).toHaveCount(3);
    await page.locator('#ai-model-picker').selectOption('google/gemma-4-e4b');
    await expect(page.locator('#ai-model')).toHaveValue('google/gemma-4-e4b');
    await expect(page.locator('#openai-endpoint')).toContainText('/v1');
    await page.locator('#ai-model').fill('new-model');
    await page.locator('#save-ai').click();
    await expect(page.locator('#ai-status')).toContainText('Saved');
    await page.locator('#safety-rate').fill('5');
    await page.locator('#save-safety').click();
    await expect(page.locator('#safety-status')).toContainText('Saved');
    await page.screenshot({ path: path.join(ARTIFACTS, 'plugin-settings.png'), fullPage: true });
  });

  test('saves energy prices and season mode and monitors schedules', async ({ page }) => {
    await pluginPage(page, 'settings.html');
    await expect(page.locator('#energy-currency')).toHaveValue('EUR');
    await expect(page.locator('#energy-import')).toHaveValue('0.2');
    await expect(page.locator('#energy-season-winter')).toBeChecked();
    await expect(page.locator('#hero-season')).toHaveText('Winter');
    await expect(page.locator('#mon-pv')).toHaveText('3.20 kW');
    await expect(page.locator('#mon-soc')).toHaveText('82%');
    await expect(page.locator('#mon-sources')).toContainText('Demo inverter');
    await expect(page.locator('#mon-sources')).toContainText('online');
    await expect(page.locator('#mon-events')).toContainText('rule_notify');
    await expect(page.locator('#rules-list')).toContainText('Last activity');
    await expect(page.locator('#mon-tou')).toContainText('TOU enabled');
    await expect(page.locator('#mon-tou')).toContainText('15:00');
    await expect(page.locator('#mon-tou')).toContainText('10000 W');
    await page.locator('#energy-import').fill('0.31');
    await page.locator('label[for="energy-season-summer"]').click();
    await page.locator('#save-energy').click();
    await expect(page.locator('#energy-status')).toContainText('Saved');
    const saved = await page.evaluate(() => window.__hubConfig.energy);
    expect(saved.import_price_per_kwh).toBe(0.31);
    expect(saved.season_mode).toBe('summer');
    await expect(page.locator('#hero-season')).toHaveText('Summer');
    await page.screenshot({ path: path.join(ARTIFACTS, 'plugin-settings-energy.png'), fullPage: true });
  });

  test('has no horizontal overflow at 320/390px and in RTL', async ({ page }) => {
    for (const width of [320, 390]) {
      await page.setViewportSize({ width, height: 900 });
      await pluginPage(page, 'settings.html');
      await expect(page.locator('#save')).toBeVisible();
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflow, `settings overflow at ${width}px`).toBeLessThanOrEqual(1);
      await page.screenshot({ path: path.join(ARTIFACTS, `plugin-settings-${width}.png`), fullPage: true });
    }
    await page.evaluate(() => { document.documentElement.dir = 'rtl'; });
    const rtlOverflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(rtlOverflow, 'settings overflow in RTL').toBeLessThanOrEqual(1);
  });

  test('is keyboard operable', async ({ page }) => {
    await pluginPage(page, 'settings.html');
    await page.locator('#hub').focus();
    await page.keyboard.press('Tab');
    await expect(page.locator('#save')).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(page.locator('#test')).toBeFocused();
    const outline = await page.locator('#test').evaluate((element) => getComputedStyle(element).outlineStyle);
    expect(outline).not.toBe('none');
  });

  test('passes WCAG 2.2 AA axe scan', async ({ page }) => {
    await pluginPage(page, 'settings.html');
    const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
    fs.writeFileSync(path.join(ARTIFACTS, 'axe-settings.json'), JSON.stringify(results.violations, null, 2));
    expect(results.violations.map((v) => `${v.id} (${v.nodes.length})`)).toEqual([]);
  });
});
