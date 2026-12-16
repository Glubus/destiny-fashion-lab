// Runs in DIM's own page (not the extension's isolated world), so that it can do what DIM's own code does: call
// DIM's sync API as the signed-in player, with the key DIM itself sends. The extension's content script asks
// through two events, with JSON strings as details.
(() => {
  const HOST = 'https://api.destinyitemmanager.com';
  const TOKEN_KEY = 'dimApiToken';

  // DIM sends its API key and version with each call: take them from there, so the extension holds no key.
  let key = null;
  let version = '';
  const realFetch = window.fetch;
  window.fetch = function (input, init) {
    try {
      const req = input instanceof Request ? input : null;
      const url = req ? req.url : String(input);
      if (url.startsWith(HOST)) {
        const headers = new Headers((init && init.headers) || (req && req.headers) || undefined);
        if (headers.get('X-API-Key')) {
          key = headers.get('X-API-Key');
          version = headers.get('X-DIM-Version') || '';
        }
      }
    } catch (_) { /* never in DIM's way */ }
    return realFetch.apply(this, arguments);
  };

  function credentials() {
    const raw = localStorage.getItem(TOKEN_KEY);
    if (!raw) throw new Error('DIM has no sync session yet: let DIM finish loading, then try again.');
    const token = JSON.parse(raw);
    if (Date.now() > token.inception + token.expiresInSeconds * 1000) {
      throw new Error("DIM's sync session has expired: reload DIM, then try again.");
    }
    if (!key) throw new Error('Reload DIM first: the extension has not seen its sync key yet.');
    return { Authorization: `Bearer ${token.accessToken}`, 'X-API-Key': key, 'X-DIM-Version': version };
  }

  async function call(method, path, body) {
    const headers = credentials();
    if (body) headers['Content-Type'] = 'application/json';
    // `no-store`: a read must see what was written a moment ago, not a cached answer.
    const res = await realFetch.call(window, `${HOST}${path}`, { method, headers, cache: 'no-store', body: body && JSON.stringify(body) });
    let data = null;
    try { data = await res.json(); } catch (_) { /* no body */ }
    if (!res.ok) throw new Error((data && (data.message || data.error)) || `DIM's sync answered HTTP ${res.status}.`);
    return data;
  }

  // The saved loadout called `name`, as DIM's sync has it now.
  async function findLoadout(membershipId, name) {
    // The API answers a read with `max-age=60`, shared by address: a unique parameter gets the loadout as it is now,
    // not as it was a minute ago (a write based on that would undo a recent edit).
    const profile = await call('GET', `/profile?${new URLSearchParams({
      platformMembershipId: membershipId,
      destinyVersion: '2',
      components: 'loadouts',
      d2fl: String(Date.now()),
    })}`);
    const found = (profile.loadouts || []).filter((l) => l.name === name);
    if (!found.length) throw new Error(`DIM's sync has no loadout called "${name}": save it first.`);
    if (found.length > 1) throw new Error(`${found.length} loadouts are called "${name}": rename one, then try again.`);
    return found[0];
  }

  // Replaces the fashion of the saved loadout called `name`; nothing else of it changes.
  async function setFashion({ membershipId, name, classType, modsByBucket }) {
    const loadout = await findLoadout(membershipId, name);
    if (loadout.classType !== 3 && classType !== 3 && loadout.classType !== classType) {
      throw new Error('This look is for another class than that loadout.');
    }
    const payload = {
      ...loadout,
      parameters: { ...(loadout.parameters || {}), modsByBucket },
      lastUpdatedAt: Date.now(),
    };
    const done = await call('POST', '/profile', {
      platformMembershipId: membershipId,
      destinyVersion: 2,
      updates: [{ action: 'loadout', payload }],
    });
    const result = done && done.results && done.results[0];
    if (result && result.status && result.status !== 'Success') {
      throw new Error(`DIM's sync refused it: ${result.status}${result.message ? ` (${result.message})` : ''}.`);
    }
  }

  window.addEventListener('d2fl-dim-req', async (event) => {
    const request = JSON.parse(event.detail);
    let answer = {};
    try {
      if (request.op === 'setFashion') await setFashion(request);
      else if (request.op === 'getLoadout') answer = { loadout: await findLoadout(request.membershipId, request.name) };
      else throw new Error('Unknown request.');
    } catch (e) {
      answer = { error: e.message || String(e) };
    }
    window.dispatchEvent(new CustomEvent('d2fl-dim-res', { detail: JSON.stringify({ id: request.id, ...answer }) }));
  });
})();
