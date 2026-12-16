(() => {
  'use strict';
  const PAGE_SIZE = 24;
  const api = globalThis.browser || globalThis.chrome;
  const CLASS_KEY = 'd2fl-dim-class';
  const CLASSES = [['', 'All'], ['titan', 'Titan'], ['hunter', 'Hunter'], ['warlock', 'Warlock']];

  if (document.getElementById('d2fl-dim-host')) return;

  // DIM's CSP only allows a few origins in connect-src, and Firefox applies it to a content
  // script's fetch too. The background script (background.js) does the requests for us.
  async function d2fl(path, as) {
    let r;
    try { r = await api.runtime.sendMessage({ path, as }); } catch (_) { r = null; }
    if (!r || r.network) throw new Error('Could not reach D2FL. Check your connection.');
    return r;
  }

  const CSS = `
:host { all: initial; }
* { box-sizing: border-box; }
.root { font: 400 13px/1.4 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; color: #eceef3; }
button { font: inherit; color: inherit; cursor: pointer; }
button:focus-visible { outline: 2px solid #6aa8ff; outline-offset: 2px; }
.fab { position: fixed; left: 16px; bottom: 16px; width: 44px; height: 44px; border-radius: 999px;
  border: 1px solid rgb(255 255 255 / .08); background: rgb(21 23 28 / .94); z-index: 2147483000;
  display: grid; place-items: center; padding: 0; font-weight: 600; font-size: 12px; letter-spacing: .02em;
  box-shadow: 0 16px 36px rgb(0 0 0 / .46); }
.fab:hover { background: rgb(38 42 50 / .97); }
.fab[hidden] { display: none; }
.search { display: block; width: calc(100% - 32px); margin: 0 16px 10px; padding: 7px 12px; border-radius: 999px;
  border: 1px solid rgb(255 255 255 / .08); background: #0b0c0f; color: #eceef3; font: inherit; font-size: 13px; }
.search::placeholder { color: #8c93a0; }
.hint { margin: 0 16px 10px; padding: 8px 12px; border-radius: 10px; background: rgb(28 31 37 / .96);
  border: 1px solid rgb(255 255 255 / .08); color: #a8aeba; font-size: 12px; }
.hint[hidden] { display: none; }
.toast { position: fixed; left: 50%; bottom: 24px; transform: translateX(-50%); max-width: min(560px, 92vw); padding: 10px 16px; border-radius: 12px;
  background: rgb(21 23 28 / .97); border: 1px solid rgb(255 255 255 / .12); color: #e8eaee; font-size: 14px; z-index: 2147483002; box-shadow: 0 8px 28px rgb(0 0 0 / .5); }
.toast[hidden] { display: none; }
.toast.bad { border-color: #ff6b6b; }
.hint button { margin-left: 8px; padding: 3px 10px; border-radius: 999px; border: 1px solid rgb(255 255 255 / .12); background: rgb(38 42 50 / .97); font-size: 12px; }
.look { display: flex; gap: 8px; margin: 6px 0 2px; padding: 0; list-style: none; }
.piece { position: relative; width: 34px; height: 34px; }
.piece .i { display: block; width: 100%; height: 100%; box-sizing: border-box; border: 1px solid rgb(255 255 255 / .16); border-radius: 6px; background: #1a1d24; object-fit: cover; }
.piece .s { position: absolute; right: -4px; bottom: -4px; width: 15px; height: 15px; box-sizing: border-box; border: 1px solid rgb(255 255 255 / .3); border-radius: 50%; background: #1a1d24; object-fit: cover; }
.piece.miss .i { border-color: #ff6b6b; box-shadow: 0 0 0 1px #ff6b6b; filter: grayscale(1) brightness(.5); }
.piece.smiss .s { border-color: #ff6b6b; box-shadow: 0 0 0 1px #ff6b6b; }
.own { font-size: 11px; font-weight: 600; margin-top: 2px; }
.own.ok { color: #7fd99a; }
.own.miss { color: #ffcf7a; }
.search:focus-visible { outline: 2px solid #6aa8ff; outline-offset: 2px; }
.fab .mark { width: 22px; height: 22px; border-radius: 6px; background: #6aa8ff; display: grid; place-items: center; }
.fab .mark i { width: 11px; height: 11px; background: #0b0c0f; border-radius: 1px; display: block; }
.panel { position: fixed; top: 0; right: 0; bottom: 0; width: 380px; max-width: 100vw; z-index: 2147483001;
  background: rgb(21 23 28 / .94); border-left: 1px solid rgb(255 255 255 / .08);
  box-shadow: 0 16px 36px rgb(0 0 0 / .46); display: flex; flex-direction: column;
  transform: translateX(100%); visibility: hidden; transition: transform 160ms ease-out, visibility 0s 160ms; }
.panel.open { transform: none; visibility: visible; transition: transform 160ms ease-out; }
header { display: flex; align-items: center; justify-content: space-between; padding: 14px 16px 10px; }
h2 { margin: 0; font-size: 16px; font-weight: 600; }
.close { width: 28px; height: 28px; border-radius: 6px; border: 0; background: transparent; color: #a8aeba; font-size: 18px; line-height: 1; }
.close:hover { background: rgb(38 42 50 / .97); color: #eceef3; }
.seg { display: flex; gap: 2px; margin: 0 16px 12px; padding: 2px; border-radius: 999px; background: #0b0c0f; border: 1px solid rgb(255 255 255 / .08); }
.seg button { flex: 1; border: 0; border-radius: 999px; padding: 5px 8px; background: transparent; color: #a8aeba; font-size: 12px; font-weight: 500; }
.seg button:hover { color: #eceef3; }
.seg button[aria-pressed=true] { background: rgb(38 42 50 / .97); color: #eceef3; font-weight: 600; }
.scroll { flex: 1; overflow-y: auto; padding: 0 16px 16px; }
.grid { display: grid; gap: 10px; }
.card { display: block; width: 100%; padding: 0; text-align: left; border-radius: 10px; overflow: hidden;
  background: rgb(28 31 37 / .96); border: 1px solid rgb(255 255 255 / .08); position: relative; }
.card:hover { background: rgb(38 42 50 / .97); }
.card[disabled] { cursor: progress; }
.thumb { aspect-ratio: 1200 / 630; width: 100%; background: #0b0c0f; display: block; object-fit: cover; }
.meta { padding: 8px 12px 10px; }
.name { font-size: 14px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.author { font-size: 12px; color: #8c93a0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.busy::after { content: "Applying…"; position: absolute; inset: 0; display: grid; place-items: center;
  background: rgb(11 12 15 / .72); font-weight: 600; font-size: 13px; }
.msg { color: #a8aeba; padding: 24px 4px; text-align: center; }
.err { color: #ffb4a8; background: rgb(28 31 37 / .96); border: 1px solid rgb(255 255 255 / .08); border-radius: 10px; padding: 10px 12px; margin-bottom: 10px; }
.more { display: block; margin: 12px auto 0; padding: 7px 18px; border-radius: 999px; border: 1px solid rgb(255 255 255 / .08);
  background: rgb(28 31 37 / .96); font-weight: 500; }
.more:hover { background: rgb(38 42 50 / .97); }
.more[disabled] { opacity: .6; cursor: progress; }
.more[hidden] { display: none; }
@media (prefers-reduced-motion: reduce) { .panel, .panel.open { transition: none; } }
`;

  const host = document.createElement('div');
  host.id = 'd2fl-dim-host';
  const shadow = host.attachShadow({ mode: 'open' });
  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };

  const style = el('style', null, CSS);
  const root = el('div', 'root');

  const fab = el('button', 'fab');
  fab.type = 'button';
  fab.title = 'D2FL: set fashion';
  fab.setAttribute('aria-label', 'Open D2FL fashion panel');
  const mark = el('span', 'mark');
  mark.appendChild(el('i'));
  fab.appendChild(mark);

  const panel = el('aside', 'panel');
  panel.setAttribute('role', 'dialog');
  panel.setAttribute('aria-label', 'Set fashion');
  const header = el('header');
  const title = el('h2', null, 'Set fashion');
  header.appendChild(title);
  const close = el('button', 'close', '×');
  close.type = 'button';
  close.setAttribute('aria-label', 'Close');
  header.appendChild(close);

  const search = el('input', 'search');
  search.type = 'search';
  search.placeholder = 'Search looks, items, shaders…';
  search.setAttribute('aria-label', 'Search looks');
  search.autocomplete = 'off';
  // DIM's hotkeys listen on the document: keep what is typed here out of them.
  ['keydown', 'keyup', 'keypress'].forEach((t) => search.addEventListener(t, (e) => e.stopPropagation()));

  const toast = el('div', 'toast');
  toast.hidden = true;
  let toastTimer = 0;
  function say(text, { bad = false, keep = false } = {}) {
    clearTimeout(toastTimer);
    toast.textContent = text;
    toast.className = bad ? 'toast bad' : 'toast';
    toast.hidden = false;
    if (!keep) toastTimer = setTimeout(() => { toast.hidden = true; }, bad ? 12000 : 6000);
  }

  // Whether the player owns what a look wears: known once D2FL says what the account holds.
  const ownNote = el('div', 'hint', 'Sign in on D2FL to see which looks you own.');
  const ownSignIn = el('button', null, 'Sign in');
  ownSignIn.type = 'button';
  ownSignIn.addEventListener('click', () => api.runtime.sendMessage({ open: '/auth/bungie' }));
  ownNote.appendChild(ownSignIn);
  ownNote.hidden = true;

  const seg = el('div', 'seg');
  seg.setAttribute('role', 'group');
  seg.setAttribute('aria-label', 'Class');
  const scroll = el('div', 'scroll');
  const errBox = el('div');
  const grid = el('div', 'grid');
  const status = el('div', 'msg');
  const more = el('button', 'more', 'Load more');
  more.type = 'button';
  more.hidden = true;
  scroll.append(errBox, grid, status, more);
  panel.append(header, ownNote, search, seg, scroll);
  root.append(fab, panel, toast);
  shadow.append(style, root);

  let cls = '';
  try { cls = localStorage.getItem(CLASS_KEY) || ''; } catch (_) {}
  if (!CLASSES.some(([v]) => v === cls)) cls = '';

  let page = 0, totalPages = 1, loading = false, gen = 0, loaded = false;
  // Where the panel was opened from: an in-game loadout's menu ({ slot }: a look goes into that
  // loadout), a DIM loadout ({ fashion, edit }: its fashion is filled in), or nowhere (a new loadout).
  let target = null;
  let owned = null;
  let all = [], query = '';
  const thumbs = new Map();

  const haystack = (o) => [o.name, o.author, o.class,
    ...(o.look || []).flatMap((l) => [l.name, l.ornament && l.ornament.name, l.shader && l.shader.name])]
    .filter(Boolean).join(' ').toLowerCase();

  async function loadOwned() {
    if (owned) return;
    try {
      const res = await d2fl('/api/me/owned', 'json');
      if (res.status === 401) {
        ownNote.hidden = false;
      } else if (res.ok && res.body && res.body.status === 'ready') {
        owned = new Set(res.body.hashes);
        ownNote.hidden = true;
        render();
      }
    } catch (_) { /* not signed in, or D2FL out of reach: no badges */ }
  }

  const BUNGIE = 'https://www.bungie.net';

  // The pieces of a look as small icons, shader on the corner; what the player does not have is outlined in red.
  function pieces(o) {
    const row = el('ul', 'look');
    for (const l of o.look || []) {
      const shaderMissing = !!(l.shader && !owned.has(l.shader.hash));
      const li = el('li', 'piece' + (owned.has(l.hash) ? '' : ' miss') + (shaderMissing ? ' smiss' : ''));
      const lines = [l.name + (owned.has(l.hash) ? '' : ' (not owned)')];
      if (l.shader) lines.push(l.shader.name + (shaderMissing ? ' (not owned)' : ''));
      li.title = lines.join('\n');
      if (l.icon) {
        const img = el('img', 'i');
        img.src = BUNGIE + l.icon;
        img.alt = l.name;
        img.loading = 'lazy';
        li.appendChild(img);
      }
      if (l.shader && l.shader.icon) {
        const sw = el('img', 's');
        sw.src = BUNGIE + l.shader.icon;
        sw.alt = '';
        sw.loading = 'lazy';
        li.appendChild(sw);
      }
      row.appendChild(li);
    }
    return row;
  }

  // How many pieces of a look the player does not have; null while that is unknown.
  function missing(o) {
    if (!owned) return null;
    return (o.look || []).reduce((n, l) => n + (owned.has(l.hash) ? 0 : 1) + (l.shader && !owned.has(l.shader.hash) ? 1 : 0), 0);
  }

  // Search runs over every look: the gallery API has no search, so it loads the rest of the pages.
  function render() {
    const terms = query.split(/\s+/).filter(Boolean);
    const shown = all.filter((o) => { const h = haystack(o); return terms.every((t) => h.includes(t)); });
    grid.replaceChildren(...shown.map(card));
    const pending = query && page < totalPages;
    status.textContent = shown.length ? '' : pending ? 'Searching…' : query ? 'No look matches.' : 'No looks yet.';
  }
  search.addEventListener('input', () => {
    query = search.value.trim().toLowerCase();
    render();
    if (query) loadMore();
  });

  const segButtons = CLASSES.map(([v, label]) => {
    const b = el('button', null, label);
    b.type = 'button';
    b.addEventListener('click', () => {
      if (v === cls) return;
      cls = v;
      try { localStorage.setItem(CLASS_KEY, v); } catch (_) {}
      syncSeg();
      reset();
    });
    seg.appendChild(b);
    return [v, b];
  });
  const syncSeg = () => segButtons.forEach(([v, b]) => b.setAttribute('aria-pressed', String(v === cls)));
  syncSeg();

  function showError(msg) {
    errBox.replaceChildren();
    if (msg) errBox.appendChild(el('div', 'err', msg));
  }

  function reset() {
    gen++;
    page = 0; totalPages = 1; loading = false;
    all = [];
    grid.replaceChildren();
    showError('');
    loadMore();
  }

  async function loadMore() {
    if (loading || page >= totalPages) return;
    loading = true;
    const my = gen;
    let failed = false;
    more.disabled = true;
    status.textContent = 'Loading…';
    try {
      const q = new URLSearchParams({ page: String(page + 1), page_size: String(PAGE_SIZE) });
      if (cls) q.set('class', cls);
      const res = await d2fl(`/api/outfits?${q}`, 'json');
      if (!res.ok) throw new Error(`D2FL returned HTTP ${res.status}.`);
      const data = res.body;
      if (my !== gen) return;
      page = data.page || page + 1;
      totalPages = data.total_pages || 1;
      all.push(...(data.items || []));
      render();
    } catch (e) {
      if (my !== gen) return;
      status.textContent = '';
      failed = true;
      showError(e.message || 'Could not load looks.');
    } finally {
      if (my === gen) {
        loading = false;
        more.disabled = false;
        more.hidden = page >= totalPages;
      }
    }
    if (my === gen && query && !failed && page < totalPages) loadMore();
  }

  function card(o) {
    const b = el('button', 'card');
    b.type = 'button';
    b.title = `Apply "${o.name}" fashion in DIM`;
    if (o.image) {
      const img = el('img', 'thumb');
      img.alt = '';
      b.appendChild(img);
      // DIM's CSP blocks cross-origin <img src>, but allows data: URLs.
      const cached = thumbs.get(o.code);
      if (cached) {
        img.src = cached;
      } else {
        const io = new IntersectionObserver((entries) => {
          if (!entries.some((en) => en.isIntersecting)) return;
          io.disconnect();
          d2fl(o.image, 'dataurl').then((r) => {
            if (!r.ok) return;
            thumbs.set(o.code, r.body);
            img.src = r.body;
          }).catch(() => {});
        }, { root: scroll, rootMargin: '300px' });
        io.observe(b);
      }
    } else {
      b.appendChild(el('div', 'thumb'));
    }
    const meta = el('div', 'meta');
    meta.appendChild(el('div', 'name', o.name || o.code));
    if (o.author) meta.appendChild(el('div', 'author', o.author));
    const lacking = missing(o);
    if (lacking !== null) {
      meta.appendChild(lacking === 0
        ? el('div', 'own ok', 'You own everything')
        : el('div', 'own miss', `Missing ${lacking} piece${lacking > 1 ? 's' : ''}`));
      if ((o.look || []).length) meta.appendChild(pieces(o));
    }
    b.appendChild(meta);
    b.addEventListener('click', () => apply(o, b));
    return b;
  }

  // DIM's fashion editor, filled in the way the player would: a look into the loadout being edited,
  // so that loadout is changed rather than a new one made. DIM's classes are hashed in releases, so
  // its parts are found by role, text and place.
  const BUCKETS = [3448274439, 3551918588, 14239492, 20886954, 1585787867]; // helmet, gauntlets, chest, legs, class item
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  async function until(fn, ms = 4000) {
    const end = Date.now() + ms;
    for (;;) {
      const v = fn();
      if (v) return v;
      if (Date.now() > end) return null;
      await sleep(50);
    }
  }
  const dialogs = () => [...document.querySelectorAll('[role="dialog"]')];
  const buttonByText = (root, text) => [...root.querySelectorAll('button')].find((b) => b.textContent.trim() === text);

  // The shader and ornament tiles of each armor column of the fashion editor, in order.
  function fashionColumns(dlg) {
    const tiles = [...dlg.querySelectorAll('[role="button"].item')];
    if (!tiles.length) return [];
    let box = tiles[0].parentElement;
    while (box && !tiles.every((t) => box.contains(t))) box = box.parentElement;
    if (!box) return [];
    const cols = new Map();
    for (const t of tiles) {
      let c = t;
      while (c.parentElement !== box) c = c.parentElement;
      if (!cols.has(c)) cols.set(c, []);
      cols.get(c).push(t);
    }
    return [...cols.values()];
  }

  async function closeDialog(dlg, count) {
    const x = dlg.querySelector('[aria-label="Close"]');
    if (x) x.click();
    await until(() => dialogs().length < count, 1500);
  }

  // Picks `name` in the socket picker that `tile` opens. Returns 'ok' or why not.
  async function pickPlug(tile, name) {
    const count = dialogs().length;
    tile.click();
    const picker = await until(() => dialogs().length > count && dialogs().at(-1));
    if (!picker) return 'DIM did not open its picker';
    const want = name.trim().toLowerCase();
    const mod = await until(() => [...picker.querySelectorAll('[role="button"][title]')]
      .find((t) => t.title.split('\n')[0].trim().toLowerCase() === want), 2000);
    if (!mod) { await closeDialog(picker, count + 1); return 'not available in DIM'; }
    mod.click();
    // DIM names the selected plug in the panel at the bottom (the one in place is selected at first), with its
    // button after it.
    const confirm = await until(() => {
      const chosen = picker.querySelector('h3');
      const bs = picker.querySelectorAll('button');
      return chosen && chosen.textContent.trim().toLowerCase() === want && bs.length > 1 && bs[bs.length - 1];
    });
    if (!confirm) { await closeDialog(picker, count + 1); return 'DIM did not offer to select it'; }
    confirm.click();
    await until(() => dialogs().length <= count);
    return 'ok';
  }

  // The look as DIM takes it: the plugs for each armor bucket, and what each is called.
  async function readLook(o) {
    const res = await d2fl(`/api/outfits/${encodeURIComponent(o.code)}/dim`, 'json');
    if (!res.ok) throw new Error(`D2FL returned HTTP ${res.status}.`);
    const loadout = JSON.parse(new URL(res.body.url).searchParams.get('loadout'));
    const names = new Map();
    for (const l of o.look || []) {
      names.set(l.hash, { name: l.name, kind: 'ornament' });
      if (l.shader) names.set(l.shader.hash, { name: l.shader.name, kind: 'shader' });
    }
    return { mods: loadout.parameters.modsByBucket, classType: loadout.classType, names };
  }

  // Asks main.js, which runs in DIM's page, to call DIM's sync as the signed-in player.
  function dimSync(request) {
    return new Promise((resolve) => {
      const id = Math.random().toString(36).slice(2);
      const done = (answer) => { window.removeEventListener('d2fl-dim-res', on); clearTimeout(timer); resolve(answer); };
      const on = (event) => {
        const answer = JSON.parse(event.detail);
        if (answer.id === id) done(answer);
      };
      const timer = setTimeout(() => done({ error: 'DIM did not answer.' }), 20000);
      window.addEventListener('d2fl-dim-res', on);
      window.dispatchEvent(new CustomEvent('d2fl-dim-req', { detail: JSON.stringify({ id, ...request }) }));
    });
  }

  // A look into a saved DIM loadout, by its sync record: no editor opened, nothing clicked.
  async function applyFashionSaved(o, name) {
    say('Reading the look…', { keep: true });
    const { mods, classType } = await readLook(o);
    const membership = /^\/(\d+)\/d2\//.exec(location.pathname);
    if (!membership) throw new Error('Open DIM on a Destiny 2 page first.');
    // What the player does not own is left out, as DIM's own fashion editor offers only what is unlocked.
    const left = [];
    const modsByBucket = {};
    for (const [bucket, hashes] of Object.entries(mods)) {
      const keep = hashes.filter((h) => !owned || owned.has(h));
      left.push(...hashes.filter((h) => owned && !owned.has(h)));
      if (keep.length) modsByBucket[bucket] = keep;
    }
    say(`Setting it in "${name}"…`, { keep: true });
    const answer = await dimSync({ op: 'setFashion', membershipId: membership[1], name, classType, modsByBucket });
    if (answer.error) throw new Error(answer.error);
    // DIM picks the change up when it next reads its sync: ask for that now.
    const refresh = [...document.querySelectorAll('[title],[aria-label]')]
      .find((n) => /^refresh/i.test(n.getAttribute('title') || n.getAttribute('aria-label') || ''));
    if (refresh) refresh.click();
    say(left.length
      ? `Fashion set in "${name}" without ${left.length} piece${left.length > 1 ? 's' : ''} you do not own.`
      : `Fashion set in "${name}".`, { bad: left.length > 0 });
  }

  async function applyFashion(o) {
    say('Reading the look…', { keep: true });
    const { mods, names } = await readLook(o);
    const choose = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Choose fashion');
    if (!choose) throw new Error('Open a loadout in DIM (Edit Loadout) first.');
    const count = dialogs().length;
    choose.click();
    const dlg = await until(() => {
      const d = dialogs();
      return d.length > count && /shaders and ornaments/i.test(d.at(-1).textContent) && d.at(-1);
    });
    if (!dlg) throw new Error('DIM did not open its fashion editor.');
    const clear = buttonByText(dlg, 'Clear fashion');
    if (clear) clear.click();
    await sleep(150);
    if (fashionColumns(dlg).length !== BUCKETS.length) throw new Error("Could not read DIM's fashion editor.");
    const problems = [];
    for (let i = 0; i < BUCKETS.length; i++) {
      for (const hash of mods[BUCKETS[i]] || []) {
        const info = names.get(hash);
        if (!info) continue;
        say(`${info.name}…`, { keep: true });
        const tiles = fashionColumns(dlg)[i] || [];
        const tile = tiles.at(info.kind === 'shader' ? -2 : -1);
        const result = tile && tiles.length >= 2 ? await pickPlug(tile, info.name) : 'cannot be applied on this armor';
        if (result !== 'ok') problems.push(`${info.name} (${result})`);
      }
    }
    const save = buttonByText(dlg, 'Save fashion');
    if (save) save.click();
    await until(() => !dlg.isConnected, 1500);
    say(problems.length
      ? `Fashion set, except: ${problems.join(', ')}. Save the loadout to keep it.`
      : 'Fashion set. Save the loadout to keep it.', { bad: problems.length > 0 });
  }

  async function apply(o, b) {
    if (b.disabled) return;
    showError('');
    b.disabled = true;
    b.classList.add('busy');
    try {
      if (target && target.fashion) {
        const saved = target.saved;
        shut();
        try {
          if (saved) await applyFashionSaved(o, saved);
          else await applyFashion(o);
        } catch (e) {
          say(e.message || 'Could not set this look.', { bad: true });
        }
        b.disabled = false;
        b.classList.remove('busy');
        return;
      }
      if (target) {
        // The loadout is changed through the player's Bungie account, which D2FL signs in:
        // its page does it, and asks to sign in first if need be.
        await api.runtime.sendMessage({
          open: `/o/${encodeURIComponent(o.code)}?loadout=${target.slot}`,
        });
        shut();
        b.disabled = false;
        b.classList.remove('busy');
        return;
      }
      const res = await d2fl(`/api/outfits/${encodeURIComponent(o.code)}/dim`, 'json');
      if (res.status === 404) {
        throw new Error(res.body && res.body.error === 'not_found'
          ? 'This look is no longer on D2FL.'
          : 'The D2FL server does not support DIM links yet.');
      }
      if (!res.ok) throw new Error(`D2FL returned HTTP ${res.status}.`);
      let u;
      try { u = new URL(res.body.url); } catch (_) { throw new Error('D2FL returned an invalid DIM link.'); }
      if (u.protocol !== 'https:' || !/(^|\.)destinyitemmanager\.com$/.test(u.hostname)) {
        throw new Error('D2FL returned an unexpected link.');
      }
      // Stay on the DIM the player uses (app or beta): the import page is the same path on both.
      const next = u.pathname + u.search;
      // DIM is a single-page app that reads this address as it changes: go there without reloading.
      history.pushState(null, '', next);
      window.dispatchEvent(new PopStateEvent('popstate', { state: null }));
      shut();
      // DIM drops the `loadout` parameter once it has read it. Still there: it did not notice, so load the page.
      setTimeout(() => {
        if (new URLSearchParams(location.search).has('loadout')) location.href = location.origin + next;
      }, 1500);
      b.disabled = false;
      b.classList.remove('busy');
    } catch (e) {
      showError(e.message || 'Could not apply this look.');
      scroll.scrollTop = 0;
      b.disabled = false;
      b.classList.remove('busy');
    }
  }

  // `slot` (from 0) when the panel is opened for an in-game loadout; `fashion` for a DIM loadout: the one being
  // edited, or, with `saved` (its name), one of the saved loadouts.
  function open(slot, fashion, saved) {
    target = fashion ? { fashion: true, saved } : slot == null ? null : { slot };
    title.textContent = fashion ? 'Set fashion in this loadout' : target ? `Set fashion · loadout ${slot + 1}` : 'Set fashion';
    panel.classList.add('open');
    if (!loaded) { loaded = true; reset(); }
    loadOwned();
    document.addEventListener('keydown', onKey, true);
  }
  function shut() {
    panel.classList.remove('open');
    document.removeEventListener('keydown', onKey, true);
    fab.focus();
  }
  function onKey(e) {
    if (e.key === 'Escape') { e.stopPropagation(); shut(); }
  }
  const toggle = () => (panel.classList.contains('open') ? shut() : open(null));
  fab.addEventListener('click', toggle);
  close.addEventListener('click', shut);
  more.addEventListener('click', loadMore);
  scroll.addEventListener('scroll', () => {
    if (scroll.scrollTop + scroll.clientHeight > scroll.scrollHeight - 200) loadMore();
  });

  // A saved loadout seen in D2FL's editor: its items and fashion go there as the DIM link D2FL already
  // reads, so it can be looked at, edited and saved on D2FL.
  async function visualize(name) {
    try {
      if (!name) throw new Error('Could not read that loadout name.');
      const membership = /^\/(\d+)\/d2\//.exec(location.pathname);
      if (!membership) throw new Error('Open DIM on a Destiny 2 page first.');
      say('Reading the loadout…', { keep: true });
      const answer = await dimSync({ op: 'getLoadout', membershipId: membership[1], name });
      if (answer.error) throw new Error(answer.error);
      const l = answer.loadout;
      if (l.classType === 3) throw new Error('This loadout is for any class: pick a class for it in DIM first.');
      const slim = {
        name: l.name,
        classType: l.classType,
        equipped: (l.equipped || []).map((i) => ({ hash: i.hash, socketOverrides: i.socketOverrides })),
        parameters: { modsByBucket: (l.parameters && l.parameters.modsByBucket) || {} },
      };
      const link = `https://app.destinyitemmanager.com/loadouts?loadout=${encodeURIComponent(JSON.stringify(slim))}`;
      await api.runtime.sendMessage({ open: `/editor?dim=${encodeURIComponent(link)}` });
      say('Opened in D2FL.');
    } catch (e) {
      say(e.message || 'Could not open it in D2FL.', { bad: true });
    }
  }

  // The window the D2FL button opens: what can be done with this loadout.
  let actions = null;
  function closeActions() {
    if (!actions) return;
    actions.remove();
    actions = null;
    document.removeEventListener('pointerdown', onActionsOutside, true);
    document.removeEventListener('keydown', onActionsKey, true);
  }
  function onActionsOutside(e) { if (actions && !actions.contains(e.target)) closeActions(); }
  function onActionsKey(e) { if (e.key === 'Escape') { e.stopPropagation(); closeActions(); } }
  function showActions(anchor, entries) {
    closeActions();
    const box = document.createElement('div');
    box.id = 'd2fl-dim-actions';
    box.setAttribute('role', 'menu');
    box.style.cssText = 'position:fixed;z-index:2147483000;min-width:240px;padding:6px;border-radius:10px;'
      + 'background:#15171c;border:1px solid rgb(255 255 255 / .14);box-shadow:0 10px 30px rgb(0 0 0 / .55);'
      + 'display:flex;flex-direction:column;gap:2px;font:14px system-ui,sans-serif;color:#e8eaee';
    for (const [label, hint, run] of entries) {
      const item = document.createElement('button');
      item.type = 'button';
      item.setAttribute('role', 'menuitem');
      item.style.cssText = 'all:unset;box-sizing:border-box;cursor:pointer;padding:8px 10px;border-radius:7px;display:flex;flex-direction:column;gap:2px';
      const title = document.createElement('span');
      title.textContent = label;
      title.style.fontWeight = '600';
      const sub = document.createElement('span');
      sub.textContent = hint;
      sub.style.cssText = 'font-size:12px;color:#a8aeba';
      item.append(title, sub);
      item.addEventListener('mouseenter', () => { item.style.background = 'rgb(255 255 255 / .08)'; });
      item.addEventListener('mouseleave', () => { item.style.background = ''; });
      item.addEventListener('focus', () => { item.style.background = 'rgb(255 255 255 / .08)'; });
      item.addEventListener('blur', () => { item.style.background = ''; });
      item.addEventListener('click', () => { closeActions(); run(); });
      box.appendChild(item);
    }
    document.body.appendChild(box);
    const r = anchor.getBoundingClientRect();
    const w = box.offsetWidth;
    const h = box.offsetHeight;
    box.style.left = `${Math.max(8, Math.min(r.left, window.innerWidth - w - 8))}px`;
    box.style.top = `${r.bottom + h + 8 < window.innerHeight ? r.bottom + 4 : Math.max(8, r.top - h - 4)}px`;
    actions = box;
    box.firstElementChild.focus();
    setTimeout(() => {
      document.addEventListener('pointerdown', onActionsOutside, true);
      document.addEventListener('keydown', onActionsKey, true);
    }, 0);
  }
  const loadoutActions = (name, set) => [
    ['Set from D2FL', 'Put a D2FL look on this loadout', set],
    ['Visualize in D2FL', 'Open this loadout in the D2FL editor', () => visualize(name())],
  ];

  // The entry points sit in DIM's own buttons, styled by copying one of them: one "D2FL" button with
  // Choose fashion and on each saved loadout. DIM is a React app that re-renders, so they are put
  // back when they go. The floating button makes a new loadout from a look.
  const inFashion = document.createElement('button');
  inFashion.type = 'button';
  inFashion.id = 'd2fl-dim-fashion';
  inFashion.textContent = 'D2FL ▾';
  inFashion.title = 'Destiny Fashion Lab: set a look, or open this loadout there';
  inFashion.addEventListener('click', () => {
    // The loadout being edited: its name is the first field of its editor.
    const dialog = inFashion.closest('[role="dialog"]');
    const field = dialog && dialog.querySelector('input');
    showActions(inFashion, loadoutActions(() => field && field.value.trim(), () => open(null, true)));
  });
  function placeFashion() {
    const choose = [...document.querySelectorAll('button')]
      .find((b) => b !== inFashion && b.textContent.trim() === 'Choose fashion');
    if (!choose) { inFashion.remove(); return; }
    if (inFashion.previousElementSibling !== choose) {
      inFashion.className = choose.className;
      choose.after(inFashion);
    }
  }
  // On each saved loadout of the Loadouts page (Apply, Edit, Edit Copy, Share, delete).
  function placeRows() {
    for (const edit of document.querySelectorAll('button')) {
      if (edit.textContent.trim() !== 'Edit') continue;
      const row = edit.parentElement;
      const named = (text) => [...row.children].find((c) => c.textContent.trim() === text);
      if (!named('Edit Copy') || row.querySelector('[data-d2fl-row]')) continue;
      const b = document.createElement('button');
      b.type = 'button';
      b.className = edit.className;
      b.setAttribute('data-d2fl-row', '');
      b.textContent = 'D2FL ▾';
      b.title = 'Destiny Fashion Lab: set a look, or open this loadout there';
      // The loadout's name is the first line of its block.
      const name = () => {
        const block = row.parentElement;
        return block && block.innerText.split('\n').map((l) => l.trim()).find(Boolean);
      };
      b.addEventListener('click', () => showActions(b, loadoutActions(name, () => {
        const n = name();
        if (!n) { say('Could not read that loadout name.', { bad: true }); return; }
        open(null, true, n);
      })));
      row.insertBefore(b, edit);
    }
  }
  function place() {
    placeFashion();
    placeRows();
  }
  // Also two entries in the kebab menu of each in-game loadout (Loadout Details, Equip, ... Share):
  // one to set a look from D2FL into it, one to open it in D2FL. DIM renders that menu's items
  // only while it is open and removes them when it closes, so they are added when the menu is
  // there and dropped when it has been emptied.
  const MENU_MARK = 'data-d2fl-menu';
  function menuItem(menu, ref, label, onClick) {
    const item = document.createElement('div');
    item.className = ref.className;
    item.setAttribute('role', 'option');
    item.setAttribute('aria-selected', 'false');
    item.setAttribute(MENU_MARK, '');
    item.textContent = label;
    // DIM highlights its own items by state (downshift), not :hover: do the same with its
    // theme colors, and take the highlight off the item it was on.
    let dimmed = null;
    item.addEventListener('mouseenter', () => {
      dimmed = menu.querySelector('[aria-selected="true"]:not([' + MENU_MARK + '])');
      if (dimmed) { dimmed.style.background = 'transparent'; dimmed.style.color = 'var(--theme-text)'; }
      item.style.background = 'var(--theme-accent-primary, #f5a623)';
      item.style.color = 'var(--theme-text-invert, #000)';
    });
    item.addEventListener('mouseleave', () => {
      item.style.background = '';
      item.style.color = '';
      if (dimmed) { dimmed.style.background = ''; dimmed.style.color = ''; dimmed = null; }
    });
    item.addEventListener('click', () => {
      // Escape closes DIM's menu.
      menu.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      onClick();
    });
    return item;
  }

  function placeMenuItem() {
    for (const menu of document.querySelectorAll('[role="listbox"]')) {
      const mine = menu.querySelectorAll(`[${MENU_MARK}]`);
      const opts = [...menu.children].filter((n) => !n.hasAttribute(MENU_MARK));
      const texts = opts.map((n) => n.textContent.trim());
      if (!(texts.includes('Loadout Details') && texts.includes('Save as DIM Loadout'))) {
        mine.forEach((n) => n.remove());
        continue;
      }
      if (mine.length) continue;
      const ref = opts.find((n) => n.getAttribute('aria-selected') !== 'true') || opts[0];
      // Which loadout the menu belongs to: the number DIM draws on its tile (from 1), else the
      // "Clear Slot N" entry.
      const wrapper = menu.parentElement && menu.parentElement.parentElement;
      const tile = wrapper && wrapper.firstElementChild;
      const digits = (tile && tile.textContent.match(/\d+/)) ||
        opts.map((n) => n.textContent.match(/\d+/)).find(Boolean);
      const slot = digits && Number(digits[0]) >= 1 ? Number(digits[0]) - 1 : null;
      const last = opts[opts.length - 1];
      menu.insertBefore(menuItem(menu, ref, 'Set from D2FL', () => open(slot)), last);
      menu.insertBefore(menuItem(menu, ref, 'Open in D2FL', () => {
        // The look the loadout wears, in the editor.
        api.runtime.sendMessage({ open: slot == null ? '/loadouts' : `/editor?import=any&loadout=${slot}` });
      }), last);
    }
  }

  let queued = false;
  new MutationObserver(() => {
    placeMenuItem();
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => { queued = false; place(); });
  }).observe(document.body, { childList: true, subtree: true });

  document.documentElement.appendChild(host);
  place();
  placeMenuItem();
})();
