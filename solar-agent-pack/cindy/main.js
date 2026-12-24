/*
 * Solar Energy Hub — Cindy plugin brain (main.js).
 *
 * Thin client: all device logic, normalization, source fallback and safety
 * live in the local Solar Hub REST API. This file only calls that API and
 * formats the answer. No credentials are stored here.
 */

const CHANNEL = 'solar-energy-hub';
const DEFAULT_HUB = 'http://127.0.0.1:8787';
const channel = new BroadcastChannel(CHANNEL);

class HubError extends Error {
  constructor(code, message, hint) {
    super(message);
    this.name = 'HubError';
    this.code = code || 'HUB_ERROR';
    this.hint = hint || '';
  }
}

async function hubBase() {
  try {
    const response = await fetch('/kv');
    const config = await response.json();
    const url = (config && config.hub_url) || DEFAULT_HUB;
    return String(url).replace(/\/+$/, '');
  } catch (_) {
    return DEFAULT_HUB;
  }
}

async function api(path, options, callId) {
  const base = await hubBase();
  const request = Object.assign(
    { url: base + path, method: 'GET', timeoutMs: 20000 },
    options || {}
  );
  if (callId) request.callId = callId;
  const response = await cindy.fetch(request);
  if (!response || response.ok !== true) {
    const reason = response && response.errorCode
      ? response.message || response.errorCode
      : null;
    throw new HubError(
      (response && response.errorCode) || 'HUB_OFFLINE',
      reason
        ? 'Solar Hub request failed at ' + base + ': ' + reason
        : 'Solar Hub is not reachable at ' + base + '.',
      'Start it on the hub machine: solarhub serve'
    );
  }
  let body = null;
  if (response.body) {
    try {
      body = JSON.parse(response.body);
    } catch (_) {
      throw new HubError('BAD_RESPONSE', 'Solar Hub returned a non-JSON response.');
    }
  }
  if (response.status >= 400) {
    throw new HubError(
      'HUB_ERROR',
      (body && body.error) || 'Solar Hub returned HTTP ' + response.status
    );
  }
  return body;
}

function watts(value) {
  if (value == null || isNaN(value)) return '?';
  const number = Number(value);
  if (Math.abs(number) >= 1000) return (number / 1000).toFixed(2) + ' kW';
  return Math.round(number) + ' W';
}

function metric(overview, name) {
  const entry = overview && overview.values ? overview.values[name] : null;
  return entry ? entry.value : null;
}

async function toolEnergyStatus(args, callId) {
  const overview = await api('/api/v1/energy/overview', null, callId);
  const parts = [
    'PV ' + watts(metric(overview, 'pv_power')),
    'Grid ' + watts(metric(overview, 'grid_power')),
    'Load ' + watts(metric(overview, 'load_power')),
    'Battery ' +
      (metric(overview, 'battery_soc') == null ? '?' : metric(overview, 'battery_soc') + '%') +
      ' (' + watts(metric(overview, 'battery_power')) + ')'
  ];
  const stale = (overview && overview.stale_metrics) || [];
  return {
    ok: true,
    summary: parts.join(' | ') + (stale.length ? ' | stale: ' + stale.join(', ') : ''),
    overview: overview
  };
}

async function toolListDevices(args, callId) {
  const devices = await api('/api/v1/devices', null, callId);
  const list = Array.isArray(devices) ? devices : [];
  return {
    ok: true,
    summary: list.length
      ? list
          .map((d) => {
            const controls = Array.isArray(d.controls) ? d.controls.filter((c) => c.writable) : [];
            const controlText = controls.length
              ? ' · controls: ' + controls.slice(0, 6).map((c) => c.code).join(', ') +
                (controls.length > 6 ? ', …' : '')
              : '';
            return d.name + ' (' + (d.manufacturer || d.kind) + ') — ' +
              (d.online ? 'online' : 'offline') + controlText;
          })
          .join('\n')
      : 'No devices configured in the hub.',
    devices: list
  };
}

async function toolGetDevice(args, callId) {
  if (!args.device_id) throw new HubError('INVALID_ARGS', 'device_id is required');
  const data = await api(
    '/api/v1/devices/' + encodeURIComponent(args.device_id),
    null,
    callId
  );
  return { ok: true, summary: 'Device ' + args.device_id, device: data };
}

async function toolEnergyHistory(args, callId) {
  if (!args.metric) throw new HubError('INVALID_ARGS', 'metric is required');
  const query = ['metric=' + encodeURIComponent(args.metric)];
  if (args.device_id) query.push('device_id=' + encodeURIComponent(args.device_id));
  query.push('hours=' + (args.hours || 24));
  const data = await api('/api/v1/energy/history?' + query.join('&'), null, callId);
  const points = (data && data.points) || [];
  return {
    ok: true,
    summary: 'History for ' + args.metric + ': ' + points.length + ' points',
    history: data
  };
}

async function toolSourceHealth(args, callId) {
  const data = await api('/api/v1/sources/health', null, callId);
  const sources = (data && data.sources) || [];
  const lines = sources.map((source) => {
    const state = source.health ? source.health.state : 'unknown';
    const message = source.health ? source.health.message : '';
    return source.id + ' (' + source.kind + '): ' + state + (message ? ' — ' + message : '');
  });
  return {
    ok: true,
    summary: lines.length ? lines.join('\n') : 'No sources configured.',
    sources: sources
  };
}

async function toolRecentLogs(args, callId) {
  const limit = Math.min(200, Math.max(1, Number(args.limit || 50)));
  const params = new URLSearchParams({ limit: String(limit) });
  if (args.level) params.set('level', String(args.level));
  if (args.query) params.set('q', String(args.query));
  const requests = [api('/api/v1/logs?' + params.toString(), null, callId)];
  requests.push(args.include_events === false ? Promise.resolve([]) : api('/api/v1/events?limit=20', null, callId));
  requests.push(args.include_audit === false ? Promise.resolve([]) : api('/api/v1/audit/commands?limit=20', null, callId));
  const [logsData, eventsData, auditData] = await Promise.all(requests);
  const entries = (logsData && Array.isArray(logsData.entries)) ? logsData.entries : [];
  const events = Array.isArray(eventsData) ? eventsData : [];
  const audit = Array.isArray(auditData) ? auditData : [];
  const problems = entries.filter((e) => ['warn', 'error'].includes(String(e.level || '').toLowerCase()));
  const failures = audit.filter((a) => ['failed', 'rejected', 'unsupported', 'unknown'].includes(String(a.outcome || '').toLowerCase()));
  const lines = [];
  if (problems.length) lines.push('Recent warnings/errors: ' + problems.slice(0, 5).map((e) => '[' + e.level + '] ' + e.message).join(' | '));
  if (failures.length) lines.push('Failed/rejected commands: ' + failures.slice(0, 5).map((c) => c.device_id + ':' + c.command + ' ' + c.outcome).join(' | '));
  const summary = entries.length + ' log entries (' + problems.length + ' warnings/errors), ' + events.length + ' events, ' + audit.length + ' audited commands' + (lines.length ? ' — ' + lines.join(' — ') : '');
  return { ok: true, summary, logs: entries, events, commands: audit };
}

async function toolGetDeviceSettings(args, callId) {
  if (!args.device_id) throw new HubError('INVALID_ARGS', 'device_id is required');
  const data = await api('/api/v1/devices/' + encodeURIComponent(args.device_id) + '/settings', null, callId);
  const parts = [];
  if (data && data.settings) parts.push(Object.keys(data.settings).length + ' settings');
  if (data && data.schedule && data.schedule.tou) parts.push('TOU ' + (data.schedule.tou.enabled ? 'enabled' : 'disabled') + ' (' + (data.schedule.tou.programs || []).length + ' slots)');
  if (data && Array.isArray(data.dps)) {
    const writable = data.dps.filter((dp) => dp.writable).map((dp) => dp.code);
    parts.push(data.dps.length + ' data points (' + writable.length + ' writable' + (writable.length ? ': ' + writable.slice(0, 8).join(', ') : '') + ')');
  }
  return { ok: true, summary: 'Settings for ' + args.device_id + ': ' + (parts.join(', ') || 'available'), settings: data };
}

async function toolSetDeviceSetting(args, callId) {
  if (!args.device_id || !args.setting) throw new HubError('INVALID_ARGS', 'device_id and setting are required');
  if (args.confirm !== true) {
    throw new HubError('CONFIRM_REQUIRED', 'Changing a device setting requires explicit confirmation: call again with confirm=true after the user agrees.');
  }
  const params = args.tuya_code
    ? { device_id: args.device_id, code: args.tuya_code, value: args.value }
    : { value: args.value };
  const result = await api('/api/v1/devices/' + encodeURIComponent(args.device_id) + '/command', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ command: args.setting, params, confirm: true, requested_by: 'cindy' })
  }, callId);
  return { ok: true, summary: result.message || 'Setting updated', result };
}

async function toolListRules(args, callId) {
  const rules = await api('/api/v1/rules', null, callId);
  return { ok: true, summary: (rules || []).length + ' policy(ies)', rules };
}

async function toolSaveRule(args, callId) {
  if (!args.rule) throw new HubError('INVALID_ARGS', 'rule object is required');
  const data = await api('/api/v1/rules', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(args.rule)
  }, callId);
  return { ok: true, summary: 'Rule saved', rules: data.rules };
}

async function toolDeleteRule(args, callId) {
  if (!args.rule_id) throw new HubError('INVALID_ARGS', 'rule_id is required');
  const data = await api('/api/v1/rules/' + encodeURIComponent(args.rule_id), { method: 'DELETE' }, callId);
  return { ok: true, summary: 'Rule deleted: ' + args.rule_id, rules: data.rules };
}

async function toolAskEnergyAi(args, callId) {
  const body = { question: args.question || null };
  if (args.include_devices !== undefined) body.include_devices = args.include_devices;
  const data = await api('/api/v1/ai/ask', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
    timeoutMs: 58000
  }, callId);
  return {
    ok: true,
    summary: data.answer || '(no answer)',
    model: data.model,
    answer: data.answer
  };
}

async function toolDeviceStatistics(args, callId) {
  if (!args.device_id) throw new HubError('INVALID_ARGS', 'device_id is required');
  const body = args.code
    ? {
        action: 'statistics',
        params: {
          code: args.code,
          hours: args.hours || 24,
          statistic_type: args.statistic_type || 'SUM'
        }
      }
    : { action: 'statistics_config' };
  const data = await api(
    '/api/v1/devices/' + encodeURIComponent(args.device_id) + '/query',
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body)
    },
    callId
  );
  const result = (data && data.result) || [];
  return {
    ok: true,
    summary: args.code
      ? 'Statistics ' + args.code + ': ' + (Array.isArray(result) ? result.length : 0) + ' points'
      : 'Statistic-enabled codes: ' + (Array.isArray(result) ? result.length : 0),
    result: result
  };
}

async function toolScanNetwork(args, callId) {
  const body = {};
  if (args.subnet) body.subnet = args.subnet;
  const report = await api('/api/v1/scan', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body)
  }, callId);
  const hosts = (report && report.hosts) || [];
  const tuya = (report && report.tuya) || [];
  return {
    ok: true,
    summary:
      hosts.length +
      ' host(s) with open ports, ' +
      tuya.length +
      ' Tuya broadcast(s) on ' +
      ((report && report.subnet) || '?'),
    report: report
  };
}

async function toolSetDeviceProperty(args, callId) {
  if (!args.device_id || !args.command) {
    throw new HubError('INVALID_ARGS', 'device_id and command are required');
  }
  if (args.confirm !== true) {
    throw new HubError(
      'CONFIRM_REQUIRED',
      'Changing a device requires explicit confirmation: call again with confirm=true after the user agrees.'
    );
  }
  const result = await api(
    '/api/v1/devices/' + encodeURIComponent(args.device_id) + '/command',
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        command: args.command,
        params: { value: args.value },
        confirm: true,
        requested_by: 'cindy'
      })
    },
    callId
  );
  return { ok: true, summary: result.message || 'Command accepted', result: result };
}

async function toolGetEnergyReport(args, callId) {
  const hours = Math.min(8760, Math.max(1, Number(args.hours || 24)));
  const metrics = args.metrics || 'pv_power,load_power,grid_power,battery_soc,battery_power,energy_production_today,energy_consumption_today,energy_grid_import_today,energy_grid_export_today';
  const data = await api('/api/v1/energy/report?hours=' + encodeURIComponent(hours) + '&metrics=' + encodeURIComponent(metrics), null, callId);
  const stats = (data && data.stats) || {};
  const parts = Object.keys(stats).map((m) => m + ': latest ' + (stats[m].latest != null ? Math.round(stats[m].latest * 100) / 100 : '–') + ', min ' + stats[m].min + ', max ' + stats[m].max + ', ' + stats[m].count + ' pts');
  return { ok: true, summary: 'Energy report (' + hours + ' h): ' + (parts.join(' | ') || 'no data'), report: data };
}

async function toolChatEnergyAgent(args, callId) {
  const text = String(args.message || args.question || '').trim();
  if (!text) throw new HubError('INVALID_ARGS', 'message is required');
  const messages = Array.isArray(args.history) ? args.history.slice(-20) : [];
  if (!messages.length || messages[messages.length - 1].content !== text) messages.push({ role: 'user', content: text });
  const body = JSON.stringify({
    messages: messages.map((m) => ({ role: m.role === 'assistant' ? 'assistant' : 'user', content: String(m.content || '') })),
    mode: args.mode === 'agent' ? 'agent' : 'chat',
    confirm: args.confirm === true,
    client_errors: Array.isArray(args.client_errors) ? args.client_errors : []
  });
  const data = await api('/api/v1/ai/chat', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body,
    timeoutMs: 65000
  }, callId);
  const actions = Array.isArray(data.actions) ? data.actions : [];
  const actionText = actions.map((a) => a.type + ':' + (a.status || '')).join(', ');
  return {
    ok: true,
    summary: (data.answer || '') + (actionText ? ' [actions: ' + actionText + ']' : '') + (data.needs_confirmation ? ' [confirmation required]' : ''),
    answer: data.answer || '', actions, needs_confirmation: !!data.needs_confirmation, mode: data.mode, model: data.model
  };
}

async function toolGetAiAnalysis(args, callId) {
  const hours = Math.min(8760, Math.max(1, Number(args.hours || 72)));
  const data = await api('/api/v1/ai/analysis?hours=' + hours, null, callId);
  const totals = (data && data.totals) || {};
  const currency = (data && data.prices && data.prices.currency) || 'EUR';
  const recs = (data && Array.isArray(data.recommendations)) ? data.recommendations : [];
  const fmt = (v, d) => (Number.isFinite(Number(v)) ? Number(v).toFixed(d == null ? 2 : d) : '0');
  const summary = 'Analysis ' + hours + ' h: PV ' + fmt(totals.pv_kwh) + ' kWh, load ' + fmt(totals.load_kwh) +
    ' kWh, import ' + fmt(totals.grid_import_kwh) + ' kWh, export ' + fmt(totals.grid_export_kwh) +
    ' kWh, net cost ' + fmt(totals.net_cost) + ' ' + currency +
    ', savings ' + fmt(totals.savings_vs_grid) + ' ' + currency +
    ', self-sufficiency ' + fmt(totals.self_sufficiency_rate, 1) + '% — ' + recs.length + ' recommendation(s)' +
    (recs.length ? ': ' + recs.slice(0, 3).map((r) => r.title).join(' | ') : '');
  return { ok: true, summary, analysis: data };
}

async function toolGetAiSkills(args, callId) {
  const data = await api('/api/v1/ai/skills', null, callId);
  return { ok: true, summary: 'Agent skill + ' + ((data.rules || []).length) + ' rules, ' + ((data.templates || []).length) + ' templates', skill: data.skill, rules: data.rules, templates: data.templates };
}

const TOOLS = {
  energy_status: { handler: toolEnergyStatus },
  list_devices: { handler: toolListDevices },
  get_device: { handler: toolGetDevice },
  get_energy_history: { handler: toolEnergyHistory },
  get_source_health: { handler: toolSourceHealth },
  get_recent_logs: { handler: toolRecentLogs },
  get_energy_report: { handler: toolGetEnergyReport },
  chat_energy_agent: { handler: toolChatEnergyAgent },
  get_ai_skills: { handler: toolGetAiSkills },
  get_ai_analysis: { handler: toolGetAiAnalysis },
  get_device_statistics: { handler: toolDeviceStatistics },
  get_device_settings: { handler: toolGetDeviceSettings },
  set_device_setting: { handler: toolSetDeviceSetting },
  list_rules: { handler: toolListRules },
  save_rule: { handler: toolSaveRule },
  delete_rule: { handler: toolDeleteRule },
  ask_energy_ai: { handler: toolAskEnergyAi },
  scan_network: { handler: toolScanNetwork },
  set_device_property: { handler: toolSetDeviceProperty }
};

cindy.onHostMessage(async function (msg) {
  if (!msg || msg.type !== 'tool-call') return;
  const entry = TOOLS[msg.tool];
  if (!entry) {
    cindy.send({
      type: 'tool-result',
      callId: msg.callId,
      ok: false,
      errorCode: 'UNKNOWN_TOOL',
      message: 'Unknown tool: ' + msg.tool
    });
    return;
  }
  try {
    const result = await entry.handler(msg.args || {}, msg.callId);
    cindy.send({ type: 'tool-result', callId: msg.callId, ok: true, result: result });
  } catch (error) {
    cindy.send({
      type: 'tool-result',
      callId: msg.callId,
      ok: false,
      errorCode: error.code || 'INTERNAL',
      message: error.message,
      hint: error.hint || ''
    });
  }
});

/*
 * Panel bridge: panel.html cannot call the hub directly, so it asks the brain
 * over BroadcastChannel and the brain answers with the same request id.
 */
channel.onmessage = async function (event) {
  const msg = event.data || {};
  if (!msg.reqId) return;
  try {
    if (msg.type === 'panel-refresh') {
      const overview = await api('/api/v1/energy/overview');
      channel.postMessage({ type: 'panel-data', reqId: msg.reqId, ok: true, data: overview });
    } else if (msg.type === 'panel-report') {
      const hours = Math.min(8760, Math.max(1, Number(msg.hours || 24)));
      const metrics = msg.metrics || 'pv_power,battery_soc,grid_power,load_power';
      const report = await api('/api/v1/energy/report?hours=' + encodeURIComponent(hours) + '&metrics=' + encodeURIComponent(metrics));
      channel.postMessage({ type: 'panel-data', reqId: msg.reqId, ok: true, data: report });
    } else if (msg.type === 'panel-analysis') {
      const hours = Math.min(8760, Math.max(1, Number(msg.hours || 24)));
      const analysis = await api('/api/v1/ai/analysis?hours=' + encodeURIComponent(hours));
      channel.postMessage({ type: 'panel-data', reqId: msg.reqId, ok: true, data: analysis });
    } else if (msg.type === 'panel-logs') {
      const limit = Math.min(100, Math.max(1, Number(msg.limit || 12)));
      const logs = await api('/api/v1/logs?limit=' + limit + '&level=' + encodeURIComponent(msg.level || ''));
      const events = await api('/api/v1/events?limit=8');
      channel.postMessage({ type: 'panel-data', reqId: msg.reqId, ok: true, data: { logs: (logs && logs.entries) || [], events: Array.isArray(events) ? events : [] } });
    } else if (msg.type === 'panel-devices') {
      const devices = await api('/api/v1/devices');
      channel.postMessage({ type: 'panel-data', reqId: msg.reqId, ok: true, data: devices });
    } else if (msg.type === 'panel-settings') {
      const settings = await api('/api/v1/devices/' + encodeURIComponent(msg.deviceId) + '/settings');
      channel.postMessage({ type: 'panel-data', reqId: msg.reqId, ok: true, data: settings });
    } else if (msg.type === 'panel-command') {
      const result = await api('/api/v1/devices/' + encodeURIComponent(msg.deviceId) + '/command', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          command: msg.command,
          params: { value: msg.value },
          confirm: msg.confirm !== false,
          requested_by: 'cindy-panel'
        })
      });
      channel.postMessage({ type: 'panel-data', reqId: msg.reqId, ok: true, data: result });
    } else if (msg.type === 'settings-load') {
      const data = await api('/api/v1/config');
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-models') {
      const data = await api('/api/v1/ai/models');
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-meta') {
      const data = await api('/api/v1/meta');
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-rules') {
      const data = await api('/api/v1/rules');
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-overview') {
      const data = await api('/api/v1/energy/overview');
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-health') {
      const data = await api('/api/v1/sources/health');
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-events') {
      const limit = Math.min(200, Math.max(1, Number(msg.limit || 80)));
      const data = await api('/api/v1/events?limit=' + limit);
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-device-settings') {
      const data = await api('/api/v1/devices/' + encodeURIComponent(msg.deviceId) + '/settings');
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-save') {
      const paths = {
        general: '/api/v1/config/hub',
        mqtt: '/api/v1/config/mqtt',
        ai: '/api/v1/config/ai',
        safety: '/api/v1/config/safety',
        energy: '/api/v1/config/energy',
        credentials: '/api/v1/config/credentials'
      };
      const path = paths[msg.section];
      if (!path) throw new HubError('INVALID_ARGS', 'Unknown settings section: ' + msg.section);
      const data = await api(path, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(msg.payload || {})
      });
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-save-rule') {
      const data = await api('/api/v1/rules', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(msg.rule || {})
      });
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-delete-rule') {
      const data = await api('/api/v1/rules/' + encodeURIComponent(msg.ruleId), { method: 'DELETE' });
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-toggle-rule') {
      const data = await api('/api/v1/rules/' + encodeURIComponent(msg.ruleId) + '/enable', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled: !!msg.enabled })
      });
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    } else if (msg.type === 'settings-set-role') {
      const data = await api('/api/v1/devices/' + encodeURIComponent(msg.deviceId) + '/role', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ role: msg.role || null })
      });
      channel.postMessage({ type: 'settings-data', reqId: msg.reqId, ok: true, data: data });
    }
  } catch (error) {
    channel.postMessage({
      type: 'panel-data',
      reqId: msg.reqId,
      ok: false,
      error: error.message,
      hint: error.hint || ''
    });
  }
};
