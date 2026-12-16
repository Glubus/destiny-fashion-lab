(() => {
  'use strict';
  const ORIGIN = 'https://d2fl.prism.am';
  const PAGE_SIZE = 24;
  const CLASS_KEY = 'd2fl-dim-class';
  const CLASSES = [['', 'All'], ['titan', 'Titan'], ['hunter', 'Hunter'], ['warlock', 'Warlock']];

  if (document.getElementById('d2fl-dim-host')) return;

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
  header.appendChild(el('h2', null, 'Set fashion'));
  const close = el('button', 'close', '×');
  close.type = 'button';
  close.setAttribute('aria-label', 'Close');
  header.appendChild(close);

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
  panel.append(header, seg, scroll);
  root.append(fab, panel);
  shadow.append(style, root);

  let cls = '';
  try { cls = localStorage.getItem(CLASS_KEY) || ''; } catch (_) {}
  if (!CLASSES.some(([v]) => v === cls)) cls = '';

  let page = 0, totalPages = 1, loading = false, gen = 0, loaded = false;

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
    grid.replaceChildren();
    showError('');
    loadMore();
  }

  async function loadMore() {
    if (loading || page >= totalPages) return;
    loading = true;
    const my = gen;
    more.disabled = true;
    status.textContent = 'Loading…';
    try {
      const q = new URLSearchParams({ page: String(page + 1), page_size: String(PAGE_SIZE) });
      if (cls) q.set('class', cls);
      const res = await fetch(`${ORIGIN}/api/outfits?${q}`);
      if (!res.ok) throw new Error(`D2FL returned HTTP ${res.status}.`);
      const data = await res.json();
      if (my !== gen) return;
      page = data.page || page + 1;
      totalPages = data.total_pages || 1;
      (data.items || []).forEach((o) => grid.appendChild(card(o)));
      status.textContent = grid.children.length ? '' : 'No looks yet.';
    } catch (e) {
      if (my !== gen) return;
      status.textContent = '';
      showError(e instanceof TypeError ? 'Could not reach D2FL. Check your connection.' : `Could not load looks. ${e.message || ''}`.trim());
    } finally {
      if (my === gen) {
        loading = false;
        more.disabled = false;
        more.hidden = page >= totalPages;
      }
    }
  }

  function card(o) {
    const b = el('button', 'card');
    b.type = 'button';
    b.title = `Apply "${o.name}" fashion in DIM`;
    if (o.image) {
      const img = el('img', 'thumb');
      img.alt = '';
      b.appendChild(img);
      // DIM's CSP blocks cross-origin <img src>, but allows blob: URLs.
      const url = ORIGIN + o.image;
      const io = new IntersectionObserver((entries) => {
        if (!entries.some((en) => en.isIntersecting)) return;
        io.disconnect();
        fetch(url).then((r) => (r.ok ? r.blob() : Promise.reject())).then((blob) => {
          img.onload = () => URL.revokeObjectURL(img.src);
          img.src = URL.createObjectURL(blob);
        }).catch(() => {});
      }, { root: scroll, rootMargin: '300px' });
      io.observe(b);
    } else {
      b.appendChild(el('div', 'thumb'));
    }
    const meta = el('div', 'meta');
    meta.appendChild(el('div', 'name', o.name || o.code));
    if (o.author) meta.appendChild(el('div', 'author', o.author));
    b.appendChild(meta);
    b.addEventListener('click', () => apply(o, b));
    return b;
  }

  async function apply(o, b) {
    if (b.disabled) return;
    showError('');
    b.disabled = true;
    b.classList.add('busy');
    try {
      let res;
      try {
        res = await fetch(`${ORIGIN}/api/outfits/${encodeURIComponent(o.code)}/dim`);
      } catch (_) {
        throw new Error('Could not reach D2FL. Check your connection.');
      }
      if (res.status === 404) throw new Error('This look is no longer on D2FL.');
      if (!res.ok) throw new Error(`D2FL returned HTTP ${res.status}.`);
      const data = await res.json();
      let u;
      try { u = new URL(data.url); } catch (_) { throw new Error('D2FL returned an invalid DIM link.'); }
      if (u.protocol !== 'https:' || !/(^|\.)destinyitemmanager\.com$/.test(u.hostname)) {
        throw new Error('D2FL returned an unexpected link.');
      }
      // Stay on the DIM the player uses (app or beta): the import page is the same path on both.
      location.href = location.origin + u.pathname + u.search;
    } catch (e) {
      showError(e.message || 'Could not apply this look.');
      scroll.scrollTop = 0;
      b.disabled = false;
      b.classList.remove('busy');
    }
  }

  function open() {
    panel.classList.add('open');
    if (!loaded) { loaded = true; reset(); }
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
  fab.addEventListener('click', () => (panel.classList.contains('open') ? shut() : open()));
  close.addEventListener('click', shut);
  more.addEventListener('click', loadMore);
  scroll.addEventListener('scroll', () => {
    if (scroll.scrollTop + scroll.clientHeight > scroll.scrollHeight - 200) loadMore();
  });

  document.documentElement.appendChild(host);
})();
