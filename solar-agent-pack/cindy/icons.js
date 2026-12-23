/* Shared device category icons for the Cindy plugin (SVG inline). */
(function (global) {
  function esc(text) {
    return String(text == null ? '' : text).replace(/[&<>"']/g, function (c) { return ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]); });
  }
const DEVICE_ICONS = {
  inverter: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  solar: '<path d="m4 14 2-8h12l2 8H4zM12 6v8M7 10h10M2 18h20M5 14v4M19 14v4"/>',
  battery: '<rect x="2" y="7" width="18" height="10" rx="2.5"/><path d="M22 10v4M6 10v4M10 10v4"/><path d="m14 8-2 4h4l-2 4"/>',
  meter: '<path d="M4 14a8 8 0 1 1 16 0"/><path d="m12 14 4-4M4 19h16"/>',
  sensor: '<path d="M4 12a8 8 0 0 1 8-8M4 16a12 12 0 0 1 12-12"/><circle cx="7" cy="19" r="1"/><path d="M12 20h.01M17 20h.01"/>',
  ev_charger: '<path d="M5 16h14M4 16v-4l2-5h12l2 5v4M7 16v2M17 16v2"/><circle cx="8" cy="13" r="1"/><circle cx="16" cy="13" r="1"/>',
  smart_plug: '<path d="M9 2v5M15 2v5M6 7h12v4a6 6 0 0 1-12 0V7zM12 17v5"/>',
  switch: '<rect x="2" y="7" width="20" height="10" rx="5"/><circle cx="8" cy="12" r="2.5"/><path d="M15 10h3"/>',
  boiler: '<path d="M7 3h10v13a5 5 0 0 1-10 0V3zM9 21h6"/><path d="M12 8c1.6 1.6 1.6 3.2 0 4.4-1.6-1.2-1.6-2.8 0-4.4z"/>',
  water_heater: '<path d="M7 4h10v12a5 5 0 0 1-10 0V4zM9 21h6"/><path d="M12 8c2 2 2 4 0 5-2-1-2-3 0-5z"/>',
  heat_pump: '<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="12" cy="12" r="2"/><path d="M12 7v2M12 15v2M7 12h2M15 12h2M8.5 8.5l1.4 1.4M14.1 14.1l1.4 1.4M15.5 8.5l-1.4 1.4M9.9 14.1l-1.4 1.4"/>',
  pool_pump: '<path d="M2 15c2 1.5 4 1.5 6 0s4-1.5 6 0 4 1.5 6 0M2 19c2 1.5 4 1.5 6 0s4-1.5 6 0 4 1.5 6 0"/><circle cx="12" cy="8" r="4"/><path d="M12 4V2"/>',
  irrigation: '<path d="M12 21V9M12 9c0-3 2-5 5-5M12 9c0-3-2-5-5-5M8 12l-3-2M16 12l3-2M9 16l-3 2M15 16l3 2"/><circle cx="12" cy="18" r="2"/>',
  lighting: '<path d="M9 18h6M10 21h4M8.5 14a6 6 0 1 1 7 0c-.8.7-1.5 1.5-1.5 2.5h-4c0-1-.7-1.8-1.5-2.5z"/>',
  air_conditioner: '<rect x="3" y="5" width="18" height="8" rx="2"/><path d="M7 9h10M7 17c1.5 1 3 1 4.5 0s3-1 4.5 0M7 21c1.5 1 3 1 4.5 0s3-1 4.5 0"/>',
  appliance: '<rect x="5" y="4" width="14" height="16" rx="2"/><path d="M8 8h8M8 12h8M8 16h5"/>',
  washing_machine: '<rect x="4" y="3" width="16" height="18" rx="2"/><circle cx="12" cy="14" r="4"/><path d="M7 7h2M12 7h.01M15 7h2"/>',
  dishwasher: '<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M4 9h16M8 13h8M8 17h8M8 6h.01M11 6h.01"/>',
  refrigerator: '<rect x="6" y="2" width="12" height="20" rx="2"/><path d="M6 10h12M9 6v2M9 14v3"/>',
  dehumidifier: '<rect x="4" y="6" width="16" height="15" rx="3"/><path d="M8 10h8M12 6V3M8 18h8"/><path d="M12 12c1.5 1.5 1.5 3 0 4-1.5-1-1.5-2.5 0-4z"/>',
  humidifier: '<path d="M12 3c3 4 5 6 5 9a5 5 0 0 1-10 0c0-3 2-5 5-9z"/><path d="M9 17c1 1 2 1.5 3 1.5s2-.5 3-1.5"/>',
  camera: '<path d="M4 8h3l1.5-2h7L17 8h3v11H4z"/><circle cx="12" cy="13" r="3.5"/>',
  gateway: '<rect x="3" y="14" width="18" height="6" rx="2"/><path d="M7 17h.01M11 17h.01"/><path d="M8 10a6 6 0 0 1 8 0M5.5 7.5a10 10 0 0 1 13 0"/>',
  thermostat: '<path d="M10 14V5a2 2 0 1 1 4 0v9a4 4 0 1 1-4 0z"/><path d="M12 9v6"/>',
  curtain: '<path d="M3 4h18M5 4v16c3 0 5-3 5-7V4M19 4v16c-3 0-5-3-5-7V4"/>',
  fan: '<circle cx="12" cy="12" r="2"/><path d="M12 10c0-4 2-6 4-6s2 4-2 6M14 12c4 0 6 2 6 4s-4 2-6-2M12 14c0 4-2 6-4 6s-2-4 2-6M10 12c-4 0-6-2-6-4s4-2 6 2"/>',
  lock: '<rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3M12 14v3"/>',
  tv: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>',
  speaker: '<rect x="6" y="2" width="12" height="20" rx="3"/><circle cx="12" cy="14" r="3"/><circle cx="12" cy="7" r="1"/>',
  vacuum: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3"/><path d="M4 9c2-1 4-1 6 0M14 15c2 1 4 1 6 0"/>',
  water_leak: '<path d="M12 3c3 4 5 6 5 9a5 5 0 0 1-10 0c0-3 2-5 5-9z"/><path d="M9 17c1 1 2 1.5 3 1.5s2-.5 3-1.5"/>',
  motion: '<path d="M4 12a8 8 0 0 1 8-8M7 12a5 5 0 0 1 5-5"/><circle cx="15" cy="12" r="2"/><path d="M17 12h4"/>',
  smoke: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2"/>',
  door: '<path d="M5 21V4a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v17M3 21h18"/><circle cx="15" cy="12" r="1"/>',
  other: '<path d="m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3zM4 7.5l8 4.5 8-4.5M12 12v9"/>'
};
const DEVICE_ICON_KEYS = ['inverter','solar','battery','meter','sensor','ev_charger','smart_plug','switch','boiler','water_heater','heat_pump','pool_pump','irrigation','lighting','air_conditioner','appliance','washing_machine','dishwasher','refrigerator','dehumidifier','humidifier','camera','gateway','thermostat','curtain','fan','lock','tv','speaker','vacuum','water_leak','motion','smoke','door','other'];
const ROLE_ICON_MAP = {
  inverter: 'inverter', battery: 'battery', meter: 'meter', sensor: 'sensor', ev_charger: 'ev_charger', smart_plug: 'smart_plug',
  boiler: 'boiler', heat_pump: 'heat_pump', pool_pump: 'pool_pump', irrigation: 'irrigation', lighting: 'lighting',
  air_conditioner: 'air_conditioner', appliance: 'appliance', water_heater: 'water_heater', washing_machine: 'washing_machine',
  dishwasher: 'dishwasher', refrigerator: 'refrigerator', dehumidifier: 'dehumidifier', camera: 'camera', gateway: 'gateway', other: 'other'
};
function inferDeviceIconKey(device) {
  const role = String(device && device.role || '').toLowerCase();
  if (role && ROLE_ICON_MAP[role]) return ROLE_ICON_MAP[role];
  if (role && DEVICE_ICONS[role]) return role;
  const text = ((device && (device.kind || '') + ' ' + (device.name || '') + ' ' + (device.model || '')) || '').toLowerCase();
  if (/inverter|deye|menic|menič/.test(text)) return 'inverter';
  if (/battery|akumul|bat[ée]ri|bateri/.test(text)) return 'battery';
  if (/ev|charger|nabij|auto|citroen|car/.test(text)) return 'ev_charger';
  if (/boiler|bojler|kotol|ohrievac/.test(text)) return 'boiler';
  if (/water heater|tepl[áa] voda/.test(text)) return 'water_heater';
  if (/heat pump|tepelne|tepelné/.test(text)) return 'heat_pump';
  if (/pool|baz[eé]n/.test(text)) return 'pool_pump';
  if (/pump|čerpadl|cerpadl|irrig|z[áa]vlah/.test(text)) return 'irrigation';
  if (/light|svetl|žiarov|ziarov|lamp|led/.test(text)) return 'lighting';
  if (/air|klima|ac |condition|hvac/.test(text)) return 'air_conditioner';
  if (/wash|pr[aá]čk|pracka/.test(text)) return 'washing_machine';
  if (/dish|um[yý]vačk|umyvacka/.test(text)) return 'dishwasher';
  if (/fridge|refriger|chladni|mrazni/.test(text)) return 'refrigerator';
  if (/dehumid|odvlh/.test(text)) return 'dehumidifier';
  if (/humid|zvlh/.test(text)) return 'humidifier';
  if (/camera|kamera|kamer/.test(text)) return 'camera';
  if (/gateway|router|wifi|network|br[áa]na/.test(text)) return 'gateway';
  if (/meter|merač|merac|energy meter/.test(text)) return 'meter';
  if (/thermostat|termostat/.test(text)) return 'thermostat';
  if (/curtain|blind|rol[ei]t|roleta|žalúz|zaluz/.test(text)) return 'curtain';
  if (/fan|ventil|f[áa]n/.test(text)) return 'fan';
  if (/lock|z[áa]mok|zamok/.test(text)) return 'lock';
  if (/tv|telev|screen|monitor/.test(text)) return 'tv';
  if (/speaker|audio|sound|repro/.test(text)) return 'speaker';
  if (/vacuum|vys[áa]vač|vysavac|robot/.test(text)) return 'vacuum';
  if (/leak|water sensor|z[áa]plav/.test(text)) return 'water_leak';
  if (/motion|pohyb/.test(text)) return 'motion';
  if (/smoke|dym/.test(text)) return 'smoke';
  if (/door|okno|window|dvere/.test(text)) return 'door';
  if (/plug|z[áa]suvk|zasuvk|socket/.test(text)) return 'smart_plug';
  if (/switch|relay|vyp[íi]nač|vypinac/.test(text)) return 'switch';
  if (/sensor|senzor/.test(text)) return 'sensor';
  return 'other';
}
function deviceIconInfo(device) {
  const raw = device && device.icon ? String(device.icon).trim() : '';
  if (raw && DEVICE_ICONS[raw]) return { key: raw, custom: false };
  if (raw) return { key: raw, custom: true };
  return { key: inferDeviceIconKey(device), custom: false };
}
function deviceIconInner(device) {
  const info = deviceIconInfo(device);
  if (info.custom) return esc(info.key);
  const body = DEVICE_ICONS[info.key] || DEVICE_ICONS.other;
  return '<svg viewBox="0 0 24 24" aria-hidden="true">' + body + '</svg>';
}
function deviceIconCustomClass(device) { return deviceIconInfo(device).custom ? ' custom-icon' : ''; }

  global.SolarHubIcons = {
    keys: DEVICE_ICON_KEYS,
    icons: DEVICE_ICONS,
    inferKey: inferDeviceIconKey,
    info: deviceIconInfo,
    inner: deviceIconInner,
    customClass: deviceIconCustomClass
  };
})(window);
