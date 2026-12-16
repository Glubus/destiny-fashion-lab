'use strict';
// Does the D2FL requests for content.js: DIM's CSP blocks them from the page (and, in
// Firefox, from its content scripts).
const ORIGIN = 'https://d2fl.prism.am';
const api = globalThis.browser || globalThis.chrome;

function toDataUrl(blob) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result);
    r.onerror = () => reject(r.error);
    r.readAsDataURL(blob);
  });
}

async function load({ path, as }) {
  try {
    // What the account owns is read with the player's D2FL session cookie.
    const res = await fetch(ORIGIN + path, path.startsWith('/api/me/') ? { credentials: 'include' } : undefined);
    if (!res.ok) {
      // The API answers a missing outfit with a JSON error; a server without the route does not.
      const body = await res.json().catch(() => null);
      return { ok: false, status: res.status, body };
    }
    const body = as === 'dataurl' ? await toDataUrl(await res.blob()) : await res.json();
    return { ok: true, status: res.status, body };
  } catch (_) {
    return { network: true };
  }
}

// The D2FL pages the extension opens: a look to save into an in-game loadout, the player's loadouts.
const LOADOUT_PAGE = /^(\/o\/[A-Za-z0-9_-]+\?loadout=\d{1,2}|\/loadouts(\?slot=\d{1,2})?|\/auth\/bungie|\/editor\?import=any&loadout=\d{1,2}|\/editor\?dim=[A-Za-z0-9%._~-]{1,20000})$/;

api.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!msg) return false;
  if (typeof msg.open === 'string' && LOADOUT_PAGE.test(msg.open)) {
    api.tabs.create({ url: ORIGIN + msg.open }).then(() => sendResponse(true), () => sendResponse(false));
    return true;
  }
  // Only the public API, never another path on the server.
  if (typeof msg.path !== 'string' || !(msg.path.startsWith('/api/outfits') || msg.path === '/api/me/owned')) return false;
  load(msg).then(sendResponse);
  return true;
});
