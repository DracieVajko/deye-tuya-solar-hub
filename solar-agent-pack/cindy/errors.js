/* Localized, code-prefixed error presentation for the Cindy plugin UI.
 * Raw original error text stays available via title / data-raw / console. */
(function (global) {
  var EN = {
    err_tuya_rate: 'Tuya rate limit reached — too many requests. Wait a moment or issue a new sk- API key.',
    err_tuya_auth: 'Tuya API key is invalid or expired. Issue a new sk- key or configure IoT access ID/secret.',
    err_tuya: 'Tuya cloud rejected the request (code {n}).',
    err_deye: 'Deye rejected the request. Check the device state or try again.',
    err_cloud_disabled: 'Cloud control is disabled in Safety settings (allow_cloud_control).',
    err_allowlist: 'This device/command is not in the safety allowlist.',
    err_confirmation: 'Explicit confirmation is required. Confirm the action to continue.',
    err_denied: 'This command is permanently blocked by the safety policy.',
    err_rate_limit: 'Too many commands in a short time. Wait a minute and try again.',
    err_dp_readonly: 'This data point is read-only and cannot be changed.',
    err_dp_missing: 'This control/data point does not exist on the device.',
    err_dp_range: 'Value is outside the allowed range for this data point.',
    err_dp_type: 'Value has an invalid type or format for this data point.',
    err_ai_disabled: 'AI advisor is disabled in hub settings.',
    err_ai_upstream: 'The AI endpoint did not respond correctly.',
    err_unauthorized: 'Authentication failed — check the hub API token.',
    err_forbidden: 'Access denied.',
    err_not_found: 'Requested resource or device was not found.',
    err_bad_request: 'The hub rejected the request (validation error).',
    err_internal: 'Internal hub error. Check the logs for details.',
    err_http: 'Hub returned HTTP {code}.',
    err_timeout: 'The request timed out. Check connectivity and try again.',
    err_network: 'Cannot reach the hub or network endpoint.',
    err_settings_unavailable: 'Settings are not available for this device (connector may be offline or rate-limited).',
    err_unknown: 'Unexpected error: {detail}',
    err_brain: 'The plugin brain did not answer.',
    err_refresh: 'Refreshing…',
    err_copied: 'Error detail copied'
  };
  var SK = {
    err_tuya_rate: 'Tuya dosiahlo rate limit — príliš veľa požiadaviek. Chvíľu počkajte alebo vygenerujte nový sk- API kľúč.',
    err_tuya_auth: 'Tuya API kľúč je neplatný alebo expirovaný. Vygenerujte nový sk- kľúč alebo nastavte IoT access ID/secret.',
    err_tuya: 'Tuya cloud odmietol požiadavku (kód {n}).',
    err_deye: 'Deye odmietol požiadavku. Skontrolujte stav zariadenia alebo to skúste znova.',
    err_cloud_disabled: 'Cloudové ovládanie je vypnuté v nastaveniach Safety (allow_cloud_control).',
    err_allowlist: 'Toto zariadenie/príkaz nie je v bezpečnostnom allowliste.',
    err_confirmation: 'Vyžaduje sa výslovné potvrdenie. Potvrďte akciu pre pokračovanie.',
    err_denied: 'Tento príkaz je trvalo zakázaný bezpečnostnou politikou.',
    err_rate_limit: 'Príliš veľa príkazov za krátky čas. Počkajte minútu a skúste znova.',
    err_dp_readonly: 'Tento dátový bod je len na čítanie a nedá sa zmeniť.',
    err_dp_missing: 'Tento ovládací prvok/dátový bod na zariadení neexistuje.',
    err_dp_range: 'Hodnota je mimo povoleného rozsahu pre tento dátový bod.',
    err_dp_type: 'Hodnota má neplatný typ alebo formát pre tento dátový bod.',
    err_ai_disabled: 'AI poradca je vypnutý v nastaveniach hubu.',
    err_ai_upstream: 'AI endpoint neodpovedal správne.',
    err_unauthorized: 'Overenie zlyhalo — skontrolujte API token hubu.',
    err_forbidden: 'Prístup zamietnutý.',
    err_not_found: 'Požadovaný zdroj alebo zariadenie sa nenašlo.',
    err_bad_request: 'Hub odmietol požiadavku (chyba validácie).',
    err_internal: 'Interná chyba hubu. Detaily nájdete v logoch.',
    err_http: 'Hub vrátil HTTP {code}.',
    err_timeout: 'Požiadavka vypršala. Skontrolujte pripojenie a skúste znova.',
    err_network: 'Nepodarilo sa spojiť s hubom alebo sieťovým endpointom.',
    err_settings_unavailable: 'Nastavenia pre toto zariadenie nie sú dostupné (konektor môže byť offline alebo rate-limitovaný).',
    err_unknown: 'Neočakávaná chyba: {detail}',
    err_brain: 'Mozog pluginu neodpovedal.',
    err_refresh: 'Obnovuje sa…',
    err_copied: 'Detail chyby skopírovaný'
  };
  function lang() {
    try {
      var saved = localStorage.getItem('solarhub-lang');
      if (saved === 'sk' || saved === 'en') return saved;
      return String(navigator.language || 'en').toLowerCase().indexOf('sk') === 0 ? 'sk' : 'en';
    } catch (_) { return 'en'; }
  }
  function table() { return lang() === 'sk' ? SK : EN; }
  function tf(key, vars) {
    var template = table()[key] || EN[key] || key;
    return template.replace(/\{(\w+)\}/g, function (_, name) { return vars && vars[name] != null ? String(vars[name]) : ''; });
  }
  function extractCode(errorOrText) {
    var text = typeof errorOrText === 'string' ? errorOrText : ((errorOrText && (errorOrText.raw || errorOrText.message)) || String(errorOrText || ''));
    var m = text.match(/Tuya auth error (\d+)/i); if (m) return 'TUYA-AUTH-' + m[1];
    m = text.match(/Tuya error (\d+)/i); if (m) return 'TUYA-' + m[1];
    m = text.match(/Deye[^\d]{0,30}(\d{3,})/i); if (m) return 'DEYE-' + m[1];
    if (/cloud control is disabled/i.test(text)) return 'SAFETY-CLOUD';
    if (/not in the safety allowlist/i.test(text)) return 'SAFETY-ALLOWLIST';
    if (/explicit confirmation is required/i.test(text)) return 'SAFETY-CONFIRM';
    if (/permanently denied/i.test(text)) return 'SAFETY-DENIED';
    if (/rate limit reached/i.test(text)) return 'SAFETY-RATE';
    if (/read-only/i.test(text)) return 'DP-READONLY';
    if (/does not exist on/i.test(text)) return 'DP-MISSING';
    if (/above maximum|below minimum/i.test(text)) return 'DP-RANGE';
    if (/expects (?:a number|true\/false|a string|one of)/i.test(text)) return 'DP-TYPE';
    if (/AI advisor is disabled/i.test(text)) return 'AI-DISABLED';
    if (/cannot reach AI endpoint|AI endpoint returned|AI response failed/i.test(text)) return 'AI-UPSTREAM';
    m = text.match(/HTTP (\d{3})/i); if (m) return 'HTTP-' + m[1];
    if (/unauthorized/i.test(text)) return 'AUTH-401';
    if (/timed out|timeout/i.test(text)) return 'TIMEOUT';
    if (/failed to fetch|error sending request|cannot reach|connection refused|networkerror/i.test(text)) return 'NETWORK';
    if (/plugin brain did not answer/i.test(text)) return 'PLUGIN-BRAIN';
    return 'ERROR';
  }
  function localize(errorOrText) {
    var raw = typeof errorOrText === 'string' ? errorOrText : ((errorOrText && (errorOrText.raw || errorOrText.message)) || String(errorOrText || ''));
    var text = raw, code = extractCode(text), key = 'err_unknown', vars = {};
    if (/Tuya error 1199|too frequent|rate limit cooldown/i.test(text)) key = 'err_tuya_rate';
    else if (/Tuya auth error|1010|1004|1108|1013/i.test(text)) key = 'err_tuya_auth';
    else if (/Tuya error (\d+)/i.test(text)) { key = 'err_tuya'; vars = { n: (text.match(/Tuya error (\d+)/i) || [])[1] || '' }; }
    else if (/Deye/i.test(text) && /error|\d{3}/i.test(text)) key = 'err_deye';
    else if (/cloud control is disabled/i.test(text)) key = 'err_cloud_disabled';
    else if (/not in the safety allowlist/i.test(text)) key = 'err_allowlist';
    else if (/explicit confirmation is required/i.test(text)) key = 'err_confirmation';
    else if (/permanently denied/i.test(text)) key = 'err_denied';
    else if (/rate limit reached/i.test(text)) key = 'err_rate_limit';
    else if (/read-only/i.test(text)) key = 'err_dp_readonly';
    else if (/does not exist on/i.test(text)) key = 'err_dp_missing';
    else if (/above maximum|below minimum/i.test(text)) key = 'err_dp_range';
    else if (/expects (?:a number|true\/false|a string|one of)/i.test(text)) key = 'err_dp_type';
    else if (/AI advisor is disabled/i.test(text)) key = 'err_ai_disabled';
    else if (/cannot reach AI endpoint|AI endpoint returned|AI response failed|cannot load models|model list unavailable/i.test(text)) key = 'err_ai_upstream';
    else if (/HTTP 401|unauthorized/i.test(text)) key = 'err_unauthorized';
    else if (/HTTP 403/i.test(text)) key = 'err_forbidden';
    else if (/HTTP 404|not found/i.test(text)) key = 'err_not_found';
    else if (/HTTP 400/i.test(text)) key = 'err_bad_request';
    else if (/HTTP 500/i.test(text)) key = 'err_internal';
    else if (/HTTP (\d+)/i.test(text)) { key = 'err_http'; vars = { code: (text.match(/HTTP (\d+)/i) || [])[1] || '' }; }
    else if (/timed out|timeout/i.test(text)) key = 'err_timeout';
    else if (/failed to fetch|error sending request|cannot reach|connection refused|networkerror/i.test(text)) key = 'err_network';
    else if (/settings (?:view )?(?:is not supported|unavailable)/i.test(text)) key = 'err_settings_unavailable';
    else if (/plugin brain did not answer/i.test(text)) key = 'err_brain';
    var message = tf(key, vars);
    if (key === 'err_unknown') message = tf('err_unknown', { detail: text.split('\n')[0].slice(0, 110) });
    return { code: code, message: '[' + code + '] ' + message, raw: raw };
  }
  function format(errorOrText) {
    return localize(errorOrText).message;
  }
  global.SHErrors = { localize: localize, format: format, extractCode: extractCode, tf: tf, lang: lang };
})(window);
