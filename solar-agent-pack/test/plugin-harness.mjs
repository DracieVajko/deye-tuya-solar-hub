/*
 * Runs cindy/main.js outside Cindy with a minimal host stub and a real
 * Solar Hub, so tool handlers can be tested end to end.
 *
 *   node test/plugin-harness.mjs            (hub on 127.0.0.1:18787)
 *   HUB=http://127.0.0.1:8787 node test/plugin-harness.mjs
 */
import fs from 'node:fs';
import vm from 'node:vm';

const HUB = process.env.HUB || 'http://127.0.0.1:18787';
const realFetch = globalThis.fetch;
const sent = [];
const handlers = [];

const channels = new Set();
class StubChannel {
  constructor(name) { this.name = name; this.onmessage = null; channels.add(this); }
  postMessage(data) {
    for (const other of channels) {
      if (other !== this && other.onmessage) other.onmessage({ data });
    }
  }
  addEventListener() {}
  removeEventListener() {}
  close() { channels.delete(this); }
}
globalThis.BroadcastChannel = StubChannel;

globalThis.cindy = {
  onHostMessage: (callback) => handlers.push(callback),
  send: (message) => sent.push(message),
  fetch: async (request) => {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), request.timeoutMs || 20000);
    try {
      const response = await realFetch(request.url, {
        method: request.method || 'GET',
        headers: request.headers,
        body: request.body,
        signal: controller.signal
      });
      const body = await response.text();
      return { ok: true, status: response.status, body, headers: {} };
    } catch (error) {
      return { ok: false, error: String(error) };
    } finally {
      clearTimeout(timer);
    }
  }
};

globalThis.fetch = async (url) => {
  if (String(url).startsWith('/kv')) {
    return { json: async () => ({ hub_url: HUB }) };
  }
  throw new Error('unexpected sandbox fetch: ' + url);
};

const source = fs.readFileSync(new URL('../cindy/main.js', import.meta.url), 'utf8');
vm.runInThisContext(source, { filename: 'cindy/main.js' });
const handler = handlers[0];

async function call(tool, args) {
  const before = sent.length;
  await handler({ type: 'tool-call', tool, args, callId: 'call-' + before });
  for (let i = 0; i < 200 && sent.length === before; i++) {
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  return sent[sent.length - 1];
}

let failures = 0;
function report(name, ok, detail) {
  if (!ok) failures++;
  console.log((ok ? 'PASS ' : 'FAIL ') + name + (detail ? ' :: ' + detail : ''));
}

for (const [tool, args] of [
  ['energy_status', {}],
  ['list_devices', {}],
  ['get_device', { device_id: 'demo-inverter' }],
  ['get_energy_history', { metric: 'pv_power', hours: 1 }],
  ['get_source_health', {}],
  ['get_energy_report', { hours: 1, metrics: 'pv_power' }],
  ['get_recent_logs', { limit: 5 }],
  ['get_ai_skills', {}],
  ['get_ai_analysis', { hours: 1 }]
]) {
  const reply = await call(tool, args);
  report(tool, reply && reply.ok === true, reply && reply.result ? (reply.result.summary || '').split('\n')[0] : JSON.stringify(reply));
}

const confirmed = await call('set_device_property', {
  device_id: 'demo-boiler', command: 'switch', value: true, confirm: true
});
report('set_device_property confirmed', confirmed && confirmed.ok === true, confirmed && confirmed.result ? confirmed.result.summary : JSON.stringify(confirmed));

const refused = await call('set_device_property', {
  device_id: 'demo-boiler', command: 'switch', value: true
});
report('set_device_property without confirm is refused',
  refused && refused.ok === false && refused.errorCode === 'CONFIRM_REQUIRED',
  JSON.stringify(refused));

const badChat = await call('chat_energy_agent', {});
report('chat_energy_agent validates message', badChat && badChat.ok === false && badChat.errorCode === 'INVALID_ARGS', JSON.stringify(badChat));

process.exit(failures === 0 ? 0 : 1);
