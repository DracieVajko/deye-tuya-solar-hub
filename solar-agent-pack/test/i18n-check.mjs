#!/usr/bin/env node
// Fails when a dashboard text has no translation in one of the required languages
// (docs/UI-STANDARD.md). Runs the translation tables of index.html in a sandbox, the
// same way the page merges them, and compares every language with English.
//   node solar-agent-pack/test/i18n-check.mjs
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const REQUIRED = ['en', 'sk', 'cs', 'de', 'pl', 'hu', 'uk', 'es', 'fr', 'it', 'pt'];
// Texts that are correctly the same as English in some languages: brand and product
// names, units, placeholders with code, and words that are spelled the same.
const SAME_AS_EN_OK = new Set([
  'season_auto', 'range_6h', 'range_24h', 'range_7d', 'range_30d', 'range_3h', 'range_12h', 'range_48h',
  'range_3d', 'range_14d', 'range_90d', 'range_365d', 'snapshot_range', 'zoom_reset', 'chat_mode', 'agent_mode',
  'source_cloud', 'source_mqtt', 'source_http', 'source_cache', 'online', 'offline', 'err_detail',
  'rule_id_ph', 'rule_when_ph', 'rule_command_ph', 'hot_reload', 'tuya_access_id', 'tuya_access_secret', 'tuya_uid',
  'deye_app_id', 'deye_app_secret', 'deye_email', 'deye_region_in', 'modbus_port', 'ai_model', 'mqtt_h3', 'port',
  'api_token', 'tou_title', 'tou_slot', 'tou_soc', 'chart_min', 'chart_max', 'rule_role', 'season_winter', 'solar',
  'system', 'preset_standard', 'preset_minimal', 'sort_name', 'live', 'role_sensor', 'rule_name', 'optional',
  'reasoning_minimal', 'deye_inverter', 'no', 'pv_no', 'sources', 'message', 'rule_action', 'rule_message',
  'sources_h3', 'tou_charge', 'tou_mode', 'activity_message', 'pv_lat', 'pv_lon', 'history_export',
]);

const file = fileURLToPath(new URL('../../solar-hub-rs/crates/solar-hub/src/web/index.html', import.meta.url));
const html = readFileSync(file, 'utf8');
const start = html.indexOf('const LANGS = [');
const end = html.indexOf('// I18N END');
if (start < 0 || end < 0) {
  console.error('i18n-check: markers "const LANGS = [" / "// I18N END" not found in index.html');
  process.exit(1);
}
const ctx = { state: {}, localStorage: { getItem: () => null, setItem() {} }, navigator: { language: 'en' } };
vm.createContext(ctx);
vm.runInContext(html.slice(start, end) + '\n;globalThis.__I18N = I18N; globalThis.__LANGS = LANGS;', ctx);
const I18N = ctx.__I18N;
const en = I18N.en;
const problems = [];
for (const lang of REQUIRED) {
  if (!ctx.__LANGS.some((l) => l.code === lang)) problems.push(`${lang}: not in the language picker`);
  const table = I18N[lang] || {};
  for (const key of Object.keys(en)) {
    const v = table[key];
    if (typeof v !== 'string' || v.trim() === '') problems.push(`${lang}.${key}: missing`);
    else if (lang !== 'en' && v === en[key] && !SAME_AS_EN_OK.has(key)) problems.push(`${lang}.${key}: still English ("${v}")`);
  }
}
for (const key of ['show_secret', 'hide_secret']) if (!(key in en)) problems.push(`en.${key}: missing`);
if (problems.length) {
  console.error(`i18n-check: ${problems.length} problem(s)\n  ` + problems.join('\n  '));
  process.exit(1);
}
console.log(`i18n-check: ${Object.keys(en).length} keys complete in ${REQUIRED.join(', ')}`);
