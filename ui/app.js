'use strict';
/* Font Fumbler front end. Talks to the Rust side through `invoke`.
   Without Tauri (plain browser + core dev server) it falls back to HTTP. */

const TAURI = window.__TAURI__;
const invoke = TAURI ? TAURI.core.invoke : async (cmd, args) => {
  const r = await fetch('/invoke/' + cmd, { method: 'POST', body: args instanceof Uint8Array ? args : JSON.stringify(args || {}) });
  if (!r.ok) throw await r.text();
  return cmd === 'font_bytes' || cmd === 'placeholder_font' ? r.arrayBuffer() : r.json();
};
const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

const DEFAULT_TEXT = 'The quick brown fox jumps over the lazy dog';
const CATS = ['sans serif', 'serif', 'monospace', 'display', 'handwriting', 'symbol', 'uncategorized'];
// A category set by hand can be several at once, kept as "monospace, serif".
const catsOf = (fam) => String(fam.category || '').split(',').map((c) => c.trim()).filter(Boolean);
const WN = { 100: 'Thin', 200: 'ExtraLight', 300: 'Light', 400: 'Regular', 500: 'Medium', 600: 'SemiBold', 700: 'Bold', 800: 'ExtraBold', 900: 'Black', 1000: 'ExtraBlack' };
const wname = (w) => WN[clamp(Math.round(w / 100) * 100, 100, 1000)];

/* Set in a popped-out window: the font it was opened for. Such a window is
   the whole app again, starting on that font with the left pane folded away. */
const POP = window.__FF_POP__ || null;
let saved = {};
try { saved = JSON.parse(localStorage.getItem('ff') || '{}'); } catch (e) {}
const S = {
  folders: [], collections: [], families: [], byKey: new Map(), scanning: new Set(), progress: {},
  rows: [], q: '', sample: saved.sample || '', size: saved.size || 45,
  show: saved.show || { t: false, r: true, b: true, i: false }, cs: saved.cs || 'none',
  view: saved.view || 'list', theme: saved.theme || 'dark',
  checked: new Set(), hideOthers: false, colls: new Set(), collMode: ['one', 'or', 'and'].includes(saved.collMode) ? saved.collMode : 'one', collSort: saved.collSort === 'az' ? 'az' : 'custom', dragColl: null, sideHidden: !!POP || !!saved.sideHidden, lastColl: null, paraSize: clamp(+saved.paraSize || 16, 8, 64), cat: null, ftype: null, script: null, allScripts: false, block: null, folder: null, health: new Set(), sortDest: saved.sortDest || '', collapsed: saved.collapsed || {}, tray: !!saved.tray, updates: saved.updates !== false, sideZoom: clamp(+saved.sideZoom || 100, 85, 150),
  open: null, addingColl: false,
  // The scripts the user works in (codes, see scripts.js), and whether a
  // family is listed under every script it covers or only its main one.
  myScripts: Array.isArray(saved.myScripts) ? saved.myScripts.filter((c) => window.SCRIPTS[c]) : systemScripts(),
  scriptMode: saved.scriptMode === 'main' ? 'main' : 'each',
};
/* A first guess at "my scripts", from the languages the system is set to. */
function systemScripts() {
  const BY_LANG = { ja: 'Jpan', ko: 'Hang', hi: 'Deva', mr: 'Deva', ne: 'Deva', bn: 'Beng', kn: 'Knda', ar: 'Arab', fa: 'Arab', ur: 'Urdu', he: 'Hebr', ru: 'Cyrl', uk: 'Cyrl', bg: 'Cyrl', sr: 'Cyrl', el: 'Grek', th: 'Thai', ta: 'Taml', te: 'Telu', ml: 'Mlym', gu: 'Gujr', pa: 'Guru', hy: 'Armn', ka: 'Geor', am: 'Ethi', km: 'Khmr', lo: 'Laoo', my: 'Mymr', si: 'Sinh' };
  const out = [];
  for (const l of navigator.languages || []) {
    const c = /^zh/i.test(l) ? (/-(tw|hk|mo|hant)/i.test(l) ? 'Hant' : 'Hans') : BY_LANG[l.slice(0, 2).toLowerCase()];
    if (c && !out.includes(c)) out.push(c);
  }
  return out;
}
/* The Unicode block the list is narrowed to, as blocks.js has it: [first, last, name]. */
const blockOf = (start) => window.UNICODE_BLOCKS.find((b) => b[0] === start);
/* A line of a block's own characters, to show it in. */
const blockSamples = new Map();
function blockSample(start) {
  if (!blockSamples.has(start)) {
    const b = blockOf(start), out = [];
    // Not the positions that are empty, invisible, or marks that need a letter to sit on.
    for (let cp = b ? b[0] : 1; b && cp <= b[1] && out.length < 24; cp++) {
      const ch = String.fromCodePoint(cp);
      if (!/[\p{Cn}\p{Cc}\p{Cf}\p{Cs}\p{Z}\p{M}]/u.test(ch)) out.push(ch);
    }
    blockSamples.set(start, out.join(' '));
  }
  return blockSamples.get(start);
}
const scriptName = (c) => (window.SCRIPTS[c] || [c])[0];
/* Tags that belong together: a font mainly made for one of them still counts
   under the others when "main script only" is chosen. */
const SCRIPT_GROUP = { Hani: 'cjk', Jpan: 'cjk', Hans: 'cjk', Hant: 'cjk', Hrkt: 'cjk', Hang: 'cjk', Urdu: 'Arab' };
const scriptGroup = (c) => SCRIPT_GROUP[c] || c;
function inScript(fam, c) {
  const list = fam.scripts || [];
  return list.includes(c) && (S.scriptMode === 'each' || scriptGroup(c) === scriptGroup(list[0]));
}
function save() {
  try { localStorage.setItem('ff', JSON.stringify({ sample: S.sample, size: S.size, show: S.show, cs: S.cs, view: S.view, theme: S.theme, sortDest: S.sortDest, collapsed: S.collapsed, tray: S.tray, updates: S.updates, sideZoom: S.sideZoom, collMode: S.collMode, collSort: S.collSort, myScripts: S.myScripts, scriptMode: S.scriptMode, sideHidden: POP ? !!saved.sideHidden : S.sideHidden, paraSize: S.paraSize, termSize: T.size })); } catch (e) {}
}
// The size of the text in the left pane, as a percentage; the pane grows with it.
const applySideZoom = () => document.documentElement.style.setProperty('--sidezoom', S.sideZoom / 100);
applySideZoom();
// Your own sample text if you typed one; else, while the list is narrowed to
// a Unicode block or a script, a line of that block or in that script.
const sampleText = () => S.sample.trim() || (S.block != null && blockSample(S.block)) || (S.script && (window.SCRIPTS[S.script] || [])[1]) || DEFAULT_TEXT;
const tt = () => (S.cs === 'upper' ? 'uppercase' : S.cs === 'lower' ? 'lowercase' : 'none');

/* ---------- font health: green / orange / red ---------- */
const LEVEL_TEXT = { ok: 'Looks fine', warn: 'Worth a check', bad: 'Has problems', unknown: 'Not checked yet', dead: 'Cannot be previewed' };
/* True when the preview engine could not load one of the family's files, even after repair. */
const isDead = (fam) => fam.faces.some((f) => f.loads === 3);
const LICENSE_BIT = 128, BAD_BITS = 1 | 2 | 2048; // meta::health::BAD
/* A family's verdict from the checks stored in the index. Marking it OK
   makes it green; a license note settles the "no license text" check. */
function levelOf(fam) {
  if (isDead(fam)) return 'dead';
  if (fam.loose) return 'unknown';
  if (fam.approved) return 'ok';
  if (fam.health < 0) return 'unknown';
  const m = fam.health & ~(fam.license ? LICENSE_BIT : 0);
  // A file the preview could only show after repair has structural errors: a problem too.
  return m & BAD_BITS || fam.faces.some((f) => f.loads === 2) ? 'bad' : m ? 'warn' : 'ok';
}
function dot(fam) {
  const l = levelOf(fam), t = l !== 'dead' && fam.approved ? 'Marked as OK by you' : LEVEL_TEXT[l];
  return `<span class="hd ${l}" title="${t}" role="img" aria-label="${t}"></span>`;
}

/* ---------- which face draws each of the T / R / B / I lines ---------- */
function picks(fam) {
  if (fam._p) return fam._p;
  // Of a family's widths, the lines show the one nearest to normal.
  const normal = (a) => {
    const d = Math.min(...a.map((f) => Math.abs((f.width || 5) - 5)));
    return a.filter((f) => Math.abs((f.width || 5) - 5) === d);
  };
  const up = normal(fam.faces.filter((f) => !f.italic));
  const it = normal(fam.faces.filter((f) => f.italic));
  const base = up.length ? up : it;
  const near = (arr) => arr.reduce((best, f) => {
    const w = clamp(400, f.wght_min, f.wght_max), d = Math.abs(w - 400);
    return !best || d < best.d ? { f, w, d } : best;
  }, null);
  const lo = base.reduce((a, f) => (f.wght_min < a.wght_min ? f : a));
  const hi = base.reduce((a, f) => (f.wght_max > a.wght_max ? f : a));
  const reg = near(base);
  const label = (f, w) => (f.variable ? wname(w) : f.subfamily || wname(w)) + ' ' + w;
  let ital = null;
  if (it.length) {
    const n = up.length ? near(it) : reg;
    ital = { face: n.f, w: n.w, axis: '', label: (n.f.variable ? 'Italic' : n.f.subfamily || 'Italic') + ' ' + n.w };
  } else {
    const ax = base.find((f) => f.ital_axis) || base.find((f) => f.slnt_min < 0);
    if (ax) {
      const w = clamp(400, ax.wght_min, ax.wght_max);
      ital = { face: ax, w, axis: ax.ital_axis ? "'ital' 1" : "'slnt' " + ax.slnt_min, label: 'Italic ' + w };
    }
  }
  fam._p = {
    t: { face: lo, w: lo.wght_min, axis: '', label: label(lo, lo.wght_min) },
    r: { face: reg.f, w: reg.w, axis: '', label: label(reg.f, reg.w) },
    b: { face: hi, w: hi.wght_max, axis: '', label: label(hi, hi.wght_max) },
    i: ital,
  };
  return fam._p;
}
/* A character the font lacks must not be filled in by some system font: it
   would look like part of the chosen font. 'ffmiss' draws a dash for it.
   It is built for the common alphabets plus whatever the sample text holds. */
const MISS = { ff: null, text: null, timer: 0 };
function loadMissing() {
  const text = sampleText();
  if (text === MISS.text) return;
  MISS.text = text;
  invoke('placeholder_font', { text }).then((buf) => new FontFace('ffmiss', buf).load()).then((ff) => {
    if (text !== MISS.text) return; // a newer sample is on its way
    document.fonts.add(ff);
    if (MISS.ff) document.fonts.delete(MISS.ff);
    MISS.ff = ff;
  }).catch(() => {}); // without it, previews fall back as they used to
}
const missingSoon = () => { clearTimeout(MISS.timer); MISS.timer = setTimeout(loadMissing, 250); };
/* `plain` leaves the dashes out, for text that has to stay readable (names). */
function fontCss(face, w, axis, plain) {
  const vs = [];
  if (face.variable && face.wght_min !== face.wght_max) vs.push("'wght' " + w);
  if (axis) vs.push(axis);
  return `font-family:'ff${face.id}'${plain ? '' : ",'ffmiss'"}` + (vs.length ? `;font-variation-settings:${vs.join(',')}` : '');
}

/* ---------- font loading: only what is on screen, a few at a time ---------- */
const F = { loaded: new Map(), failed: new Set(), pending: new Set(), queue: [], active: 0, MAX: 6, KEEP: 350, fit: new Map(), repaired: new Set() };

/* Some fonts draw far outside (or far inside) the size they claim, so a line
   set to 45px comes out 150px tall. Once a font is loaded, measure a few
   letters; if they are way off, remember a scale and a vertical nudge so the
   preview fits its line like every other font. */
const probe = document.createElement('canvas').getContext('2d');
function measureFit(face) {
  probe.font = `100px 'ff${face.id}'`;
  const m = probe.measureText('HxgjpdQy');
  const a = m.actualBoundingBoxAscent / 100, d = m.actualBoundingBoxDescent / 100;
  const A = m.fontBoundingBoxAscent / 100, D = m.fontBoundingBoxDescent / 100, h = a + d;
  if (!(h > 0) || ![a, d, A, D].every(Number.isFinite)) return false;
  const s = h > 1.25 ? 1 / h : h < 0.4 ? Math.min(3, 0.9 / h) : 1;
  const off = a > A + 0.1 || d > D + 0.1;
  if (s === 1 && !off) return false;
  F.fit.set(face.id, { s, y: ((a - d) - (A - D)) / 2 });
  return true;
}
/* Font size and position for a preview that should be `px` tall. */
function fitCss(face, px) {
  const f = F.fit.get(face.id);
  if (!f) return `font-size:${px}px`;
  const size = Math.round(px * f.s * 10) / 10;
  return `font-size:${size}px;position:relative;top:${Math.round(f.y * size)}px`;
}
/* The same for the font page, where nothing else sets the line height: the
   line keeps the height of the size asked for, not of the shrunken font. */
const fitBox = (face, px, lines) => `${fitCss(face, px)};line-height:${Math.round(px * lines)}px`;
function scaledNote(face) {
  const f = F.fit.get(face.id);
  const rep = F.repaired.has(face.id) ? '<span class="meta" title="The file has errors that make the preview engine refuse it. The preview uses a repaired copy; the file itself is untouched.">· repaired for preview</span>' : '';
  return rep + (f && Math.abs(f.s - 1) > 0.02 ? `<span class="meta" title="This font draws much ${f.s < 1 ? 'larger' : 'smaller'} than its stated size, so the preview is scaled to fit.">· shown at ${Math.round(f.s * 100)}%</span>` : '');
}
let refitRaf = 0;
/* Whether a face could be loaded is remembered in the index (1 loads,
   2 only after repair, 3 not at all), so the "cannot be previewed" filter
   knows without loading everything again. */
const LOADS = { batch: [], timer: 0 };
let softT = 0;
function softRefresh() { clearTimeout(softT); softT = setTimeout(() => { if (S.open) return; refilter(); renderStatus(); renderAlpha(); renderRows(true); }, 400); }
function noteLoad(face, state) {
  if (face.loads === state) return;
  const was = face.loads; face.loads = state;
  if (face.id > 0) {
    LOADS.batch.push([face.id, state]);
    clearTimeout(LOADS.timer);
    LOADS.timer = setTimeout(() => { const items = LOADS.batch.splice(0); invoke('set_load_states', { items }).catch(() => {}); }, 1500);
  }
  if (state === 3 || was === 3) softRefresh();
}
function want(face) {
  if (face.loads === 3) F.failed.add(face.id);
  if (F.loaded.has(face.id)) { const v = F.loaded.get(face.id); F.loaded.delete(face.id); F.loaded.set(face.id, v); return; }
  if (F.failed.has(face.id) || F.pending.has(face.id) || F.queue.includes(face)) return;
  F.queue.push(face);
}
/* Loads one face under the given font name. Resolves to the FontFace and
   how it went (1 as is, 2 after repair). Rejects with { dead: true } when
   the preview engine refuses the file even after repair, and with
   { dead: false } when the file could not be read at all (share offline),
   which says nothing about the font. */
async function loadFace(face, name) {
  const args = { path: face.path, index: face.index };
  let read = false;
  if (face.loads !== 2) {
    let buf;
    try { buf = await invoke('font_bytes', args); } catch (e) { throw { dead: false }; }
    read = true;
    try { return { ff: await new FontFace(name, buf).load(), state: 1 }; } catch (e) { /* refused: try a repaired copy */ }
  }
  // The preview engine is stricter than Windows. Ask for a copy with a
  // rewritten character map and try once more.
  let fixed;
  try { fixed = await invoke('font_bytes', { ...args, repair: true }); } catch (e) { throw { dead: read }; }
  try { return { ff: await new FontFace(name, fixed).load(), state: 2 }; } catch (e) { throw { dead: true }; }
}
function pump() {
  while (F.active < F.MAX && F.queue.length) {
    const face = F.queue.shift();
    F.active++; F.pending.add(face.id);
    loadFace(face, 'ff' + face.id)
      .then(({ ff, state }) => {
        if (state === 2) F.repaired.add(face.id);
        document.fonts.add(ff); F.loaded.set(face.id, ff);
        if (D.face && D.face.id === face.id) { $('#detail').classList.remove('fontwait'); renderInspector(); }
        if (T.open && T.face && T.face.id === face.id) renderTermPop(); // now with its measured scale
        noteLoad(face, state);
        const fitted = measureFit(face);
        if ((fitted | (state === 2)) && !S.open && !refitRaf) refitRaf = requestAnimationFrame(() => { refitRaf = 0; renderRows(true); });
        if (fitted && S.open && D.face && D.face.id === face.id) renderDetail(); // redraw the font page at the fitted size
        $$(`[data-face="${face.id}"]`).forEach((el) => el.classList.remove('pending'));
        if (F.loaded.size > F.KEEP) {
          for (const [id, old] of F.loaded) {
            if (F.loaded.size <= F.KEEP - 50) break;
            if (!$(`[data-face="${id}"]`)) { document.fonts.delete(old); F.loaded.delete(id); }
          }
        }
      })
      .catch((why) => {
        F.failed.add(face.id);
        if (why && why.dead) noteLoad(face, 3);
        const msg = why && why.dead ? 'The preview cannot load this font' : 'Could not read this font file';
        $$(`[data-face="${face.id}"]`).forEach((el) => { el.classList.remove('pending'); el.classList.add('failed'); el.textContent = msg; });
      })
      .finally(() => { F.pending.delete(face.id); F.active--; pump(); });
  }
}
const faceState = (face) => (F.loaded.has(face.id) ? '' : F.failed.has(face.id) ? ' failed' : ' pending');

/* Quietly tries every face that has never been loaded, two at a time, so
   the filter is complete without scrolling past every font. Each result is
   stored, so a file is only tried again when it changes. */
const SW = { queue: [], running: 0, total: 0, run: 0 };
function startSweep() {
  SW.run++;
  SW.queue = [];
  for (const fam of S.families) for (const f of fam.faces) if (f.loads == null) SW.queue.push(f);
  SW.total = SW.queue.length;
  renderStatus();
  stepSweep(SW.run); stepSweep(SW.run);
}
function stepSweep(run) {
  if (run !== SW.run || S.scanning.size) return;
  const face = SW.queue.shift();
  if (!face) { renderStatus(); return; }
  if (face.loads != null || F.pending.has(face.id)) return void setTimeout(() => stepSweep(run), 0);
  loadFace(face, 'probe').then((r) => r.state, (why) => (why && why.dead ? 3 : 0)).then((state) => {
    if (run !== SW.run) return;
    if (state) noteLoad(face, state); // 0: file unreadable right now, try again another time
    if (SW.queue.length % 20 === 0) renderStatus();
    setTimeout(() => stepSweep(run), F.active ? 150 : 0);
  });
}

/* ---------- A-Z strip beside the scroll bar ---------- */
const letterOf = (fam) => { const c = fam.key[0] || '#'; return c >= 'a' && c <= 'z' ? c : '#'; };
function renderAlpha() {
  // On the font page the strip belongs to the list of names in the sidebar.
  const el = $('#alpha'), side = $('#alphaN'), few = S.rows.length < 20;
  el.hidden = !!S.open || few; side.hidden = !S.open || !!S.sideFull || few || S.sideHidden;
  if (el.hidden && side.hidden) return;
  if (!el.hidden) el.style.top = $('#scroll').offsetTop + 8 + 'px';
  const have = new Set(S.rows.map(letterOf));
  (el.hidden ? side : el).innerHTML = ['#', ...'abcdefghijklmnopqrstuvwxyz'].map((l) => `<button data-letter="${l}" ${have.has(l) ? '' : 'disabled'} aria-label="Jump to ${l === '#' ? 'numbers and symbols' : l.toUpperCase()}">${l.toUpperCase()}</button>`).join('');
}
$('#alpha').addEventListener('click', (e) => {
  const b = e.target.closest('[data-letter]'); if (!b) return;
  const i = S.rows.findIndex((f) => letterOf(f) === b.dataset.letter);
  if (i >= 0) { $('#scroll').scrollTop = Math.floor(i / V.per) * V.h; renderRows(false); }
});

$('#alphaN').addEventListener('click', (e) => {
  const b = e.target.closest('[data-letter]'); if (!b) return;
  const f = S.rows.find((x) => letterOf(x) === b.dataset.letter);
  const nm = f && [...$('#namesList').children].find((x) => x.dataset.open === f.key);
  if (nm) nm.scrollIntoView({ block: 'start' });
});

/* ---------- data ---------- */
async function reload() {
  const d = await invoke('get_library');
  S.folders = d.folders; S.collections = d.collections; S.families = d.families;
  S.scanning = new Set(d.scanning || []);
  S.byKey = new Map(d.families.map((f) => [f.key, f]));
  if (S.loose) S.byKey.set(S.loose.key, S.loose);
  for (const k of [...S.checked]) if (!S.byKey.has(k)) S.checked.delete(k);
  for (const id of [...S.colls]) if (id !== 0 && !S.collections.some((c) => c.id === id)) S.colls.delete(id);
  if (S.folder && !S.folders.some((f) => f.id === S.folder)) S.folder = null;
  if (S.open && !S.byKey.has(S.open)) S.open = null;
  renderAll();
  if (!S.scanning.size && !POP) startSweep(); // the main window does the checking
}
let reloadT = 0;
function reloadSoon(ms) { clearTimeout(reloadT); reloadT = setTimeout(() => reload().catch(showError), ms); }
function showError(err) { toast(typeof err === 'string' ? err : (err && err.message) || 'Something went wrong'); }

/* Several collections can be selected. OR: in any of them. AND: in all. */
/* Picks a collection. One-at-a-time mode: it replaces the selection (click it
   again to clear). OR / AND modes: it is added or removed. Ctrl+click adds
   in any mode, switching one-at-a-time to OR. */
function pickCollection(id, add) {
  if (add && S.collMode === 'one') { S.collMode = 'or'; save(); }
  if (S.collMode === 'one') { const only = S.colls.has(id) && S.colls.size === 1; S.colls.clear(); if (!only) S.colls.add(id); }
  else if (!S.colls.delete(id)) S.colls.add(id);
  S.lastColl = S.colls.has(id) ? id : [...S.colls].pop() ?? null;
}
/* Collections in the order they are shown: your own (as stored), or A to Z. */
function shownCollections() {
  return S.collSort === 'az' ? S.collections.slice().sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' })) : S.collections;
}
/* Puts a collection just before or after another one, in your own order. */
async function moveCollection(id, targetId, after) {
  const list = S.collections.filter((c) => c.id !== id), it = S.collections.find((c) => c.id === id);
  const to = list.findIndex((c) => c.id === targetId);
  if (!it || to < 0) return;
  list.splice(to + (after ? 1 : 0), 0, it);
  if (list.every((c, i) => c === S.collections[i])) return;
  S.collections = list; renderSide(); if (S.open) renderDetail();
  try { await invoke('reorder_collections', { ids: list.map((c) => c.id) }); } catch (err) { showError(err); await reload(); }
}
function inSelectedCollections(fam) {
  if (!S.colls.size) return true;
  // 0 is the built-in "No collection": fonts not tagged at all.
  const has = (id) => (id === 0 ? !fam.collections.length : fam.collections.includes(id));
  return S.collMode === 'and' ? [...S.colls].every(has) : [...S.colls].some(has);
}
/* The file types a family comes in, from the extensions of its files. */
const FTYPES = ['ttf', 'otf', 'ttc', 'otc', 'woff', 'woff2', 'bdf'];
const typesMemo = new WeakMap();
function typesOf(fam) {
  let t = typesMemo.get(fam);
  if (!t) { t = new Set(fam.faces.map((x) => (/\.([^.\\/]+)$/.exec(x.path) || ['', ''])[1].toLowerCase())); typesMemo.set(fam, t); }
  return t;
}
function refilter() {
  const q = S.q.trim().toLowerCase();
  S.rows = S.families.filter((f) =>
    (!q || f.key.includes(q)) &&
    inSelectedCollections(f) &&
    (!S.cat || catsOf(f).includes(S.cat)) &&
    (!S.ftype || typesOf(f).has(S.ftype)) &&
    (!S.script || inScript(f, S.script)) &&
    (S.block == null || (f.blocks || []).includes(S.block)) &&
    (!S.folder || f.faces.some((x) => x.folder_id === S.folder)) &&
    (!S.health.size || S.health.has(levelOf(f))) &&
    (!S.hideOthers || S.checked.has(f.key)));
}

/* ---------- font page: the sidebar becomes a plain list of names ---------- */
let namesSig = null;
function renderNames() {
  const el = $('#names'), on = !!S.open && !S.sideFull;
  $('#side').classList.toggle('listing', on); el.hidden = !on;
  if (!on) return;
  const list = $('#namesList');
  if (namesSig !== S.rows) {
    namesSig = S.rows;
    list.innerHTML = S.rows.map((f) => `<button class="nm" data-open="${esc(f.key)}">${esc(f.name)}</button>`).join('');
  }
  const was = list.querySelector('.on'); if (was) was.classList.remove('on');
  const now = [...list.children].find((b) => b.dataset.open === S.open);
  if (now) { now.classList.add('on'); now.scrollIntoView({ block: 'nearest' }); }
}
$('#names').addEventListener('click', (e) => { if (e.target.closest('[data-back]')) { S.sideFull = true; renderSide(); return renderAlpha(); } const b = e.target.closest('[data-open]'); if (b && b.dataset.open !== S.open) openFamily(b.dataset.open).catch(showError); });
/* Arrow keys on the font page: left / right step through the styles, up /
   down through the fonts of the list. */
function pageFaces(fam) { return fam.faces.slice().sort((a, b) => a.italic - b.italic || a.width - b.width || a.weight - b.weight); }
document.addEventListener('keydown', (e) => {
  if (!S.open || !$('#modal').hidden || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
  if (e.target.matches && e.target.matches('input,select,textarea,[contenteditable]')) return;
  const fam = S.byKey.get(S.open); if (!fam) return;
  const step = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: 1, ArrowUp: -1 }[e.key]; if (!step) return;
  e.preventDefault();
  if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
    const faces = pageFaces(fam); if (faces.length < 2) return;
    const cur = wantedFace || D.face, at = faces.findIndex((x) => cur && x.id === cur.id);
    selectFace(faces[(at + step + faces.length) % faces.length]).catch(showError);
  } else {
    const at = S.rows.findIndex((f) => f.key === S.open);
    const next = S.rows[at < 0 ? 0 : at + step];
    if (next) openFamily(next.key).catch(showError);
  }
});

// What the file manager is called here.
const BIN_LABEL = /Win/i.test(navigator.platform) ? 'Recycle Bin' : 'Trash';
const REVEAL_LABEL = /Mac/i.test(navigator.platform) ? 'Show in Finder' : /Win/i.test(navigator.platform) ? 'Show in Explorer' : 'Show in folder';

/* ---------- sidebar ---------- */
function renderSide() {
  // The whole left pane can be folded away with the button in the top bar.
  // Its button sits in the pane while that is open, and in the top bar while it is not.
  $('#side').hidden = S.sideHidden; $('#sideToggle').hidden = !S.sideHidden;
  renderNames();
  // Don't rebuild the sidebar under someone typing a collection name.
  const typing = document.activeElement;
  if (S.addingColl && typing && typing.classList.contains('inline')) return;
  $$('#side section[data-sec]').forEach((sec) => {
    const shut = !!S.collapsed[sec.dataset.sec];
    sec.classList.toggle('collapsed', shut);
    $('.stog', sec).setAttribute('aria-expanded', !shut);
  });
  const all = !S.colls.size && !S.cat && !S.ftype && !S.script && S.block == null && !S.folder;
  $('#collBar').hidden = S.collections.length < 2;
  $$('[data-collmode]').forEach((b) => b.setAttribute('aria-pressed', S.collMode === b.dataset.collmode));
  $$('[data-collsort]').forEach((b) => b.setAttribute('aria-pressed', S.collSort === b.dataset.collsort));
  let h = `<div class="item${all ? ' on' : ''}" data-all role="button" tabindex="0"><svg viewBox="0 0 24 24"><path d="M4 7V4h16v3M9 20h6M12 4v16"/></svg><span class="n">All fonts</span><span class="c">${S.families.length}</span>${S.folders.length ? '<span class="acts"><button data-rescanall title="Check all folders for new, changed and removed fonts" aria-label="Rescan all folders">↻</button></span>' : ''}</div>`;
  for (const fo of S.folders) {
    const busy = S.scanning.has(fo.id), p = S.progress[fo.id];
    const st = busy ? (p ? (p.phase === 'listing' ? `Listing… ${p.done} files` : `Reading ${p.done} / ${p.total}`) : 'Scanning…') : (fo.note || 'Indexed');
    const nm = fo.path.split(/[\\/]/).filter(Boolean).pop() || fo.path;
    h += `<div class="item folder${S.folder === fo.id ? ' on' : ''}" data-folder="${fo.id}" role="button" tabindex="0" title="${esc(fo.path)}&#10;${esc(st)}">
      <svg viewBox="0 0 24 24"><path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9v8.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z"/></svg>
      <span class="n">${esc(nm)}</span>${busy ? `<span class="c busy">${esc(p && p.phase === 'reading' ? `${p.done} / ${p.total}` : p ? `${p.done} files…` : 'scanning…')}</span>` : `<span class="c">${fo.families}</span>`}
      <span class="acts"><button data-rescan="${fo.id}" title="Rescan this folder" aria-label="Rescan">↻</button><button data-rmfolder="${fo.id}" title="Remove from library (files are not touched)" aria-label="Remove folder">✕</button></span></div>`;
  }
  $('#folders').innerHTML = h;

  h = '';
  if (S.collections.length) {
    const n = S.families.filter((f) => !f.collections.length).length;
    h += `<div class="item coll none${S.colls.has(0) ? ' on' : ''}" aria-pressed="${S.colls.has(0)}" data-nocoll role="button" tabindex="0" title="Fonts that are in no collection yet"><span class="dot"></span><span class="n">No collection</span><span class="c">${n}</span></div>`;
  }
  const canDrag = S.collSort === 'custom' && S.collections.length > 1;
  for (const c of shownCollections()) {
    const n = S.families.filter((f) => f.collections.includes(c.id)).length;
    h += `<div class="item coll${S.colls.has(c.id) ? ' on' : ''}"${hueAttr(c)} aria-pressed="${S.colls.has(c.id)}" data-coll="${c.id}" role="button" tabindex="0"${canDrag ? ' draggable="true"' : ''}><span class="dot"></span><span class="n"${labelStyle(c)}>${esc(c.name)}</span><span class="c">${n}</span>
      <span class="acts"><button data-editcoll="${c.id}" title="Name, colour and label font" aria-label="Edit collection">✎</button><button data-rmcoll="${c.id}" title="Delete collection" aria-label="Delete collection">✕</button></span></div>`;
  }
  if (S.addingColl) h += `<input class="inline" id="newColl" placeholder="Name, then Enter" aria-label="New collection name">`;
  else if (!S.collections.length) h += `<div class="empty-side">No collections yet. Use + to make one.</div>`;
  // Rebuilding the list would cut off a collection that is being dragged.
  if (!S.dragColl) $('#colls').innerHTML = h;
  const inp = $('#newColl');
  if (inp) { inp.focus(); inp.select(); }

  const counts = {};
  for (const f of S.families) for (const c of catsOf(f)) counts[c] = (counts[c] || 0) + 1;
  h = '';
  for (const c of CATS) if (counts[c]) h += `<button class="item${S.cat === c ? ' on' : ''}" data-cat="${c}"><span class="dot"></span><span class="n">${c}</span><span class="c">${counts[c]}</span></button>`;
  $('#cats').innerHTML = h || `<div class="empty-side">Categories appear once fonts are indexed.</div>`;

  // A family with both a TTF and an OTF file counts under each.
  const tcounts = {};
  for (const f of S.families) for (const t of typesOf(f)) tcounts[t] = (tcounts[t] || 0) + 1;
  h = '';
  for (const t of [...FTYPES, ...Object.keys(tcounts).filter((x) => !FTYPES.includes(x)).sort()]) if (tcounts[t]) h += `<button class="item${S.ftype === t ? ' on' : ''}" data-ftype="${esc(t)}"><span class="dot"></span><span class="n">${esc(t.toUpperCase())}</span><span class="c">${tcounts[t]}</span></button>`;
  $('#ftypes').innerHTML = h || `<div class="empty-side">File types appear once fonts are indexed.</div>`;

  // Scripts: your own first, then the rest with the most fonts on top. A
  // library can hold a hundred of them, so only the first few show at once.
  const sc = {};
  for (const f of S.families) for (const c of f.scripts || []) if (inScript(f, c)) sc[c] = (sc[c] || 0) + 1;
  const mine = S.myScripts.filter((c) => sc[c]);
  const order = [...mine, ...Object.keys(sc).filter((c) => !mine.includes(c)).sort((a, b) => sc[b] - sc[a] || scriptName(a).localeCompare(scriptName(b)))];
  const few = Math.max(8, mine.length);
  h = '';
  order.forEach((c, i) => {
    if (!S.allScripts && i >= few && c !== S.script) return;
    h += `<button class="item${S.script === c ? ' on' : ''}${mine.includes(c) ? ' mine' : ''}" data-script="${c}" title="${esc(scriptName(c))}${mine.includes(c) ? ' · one of your scripts' : ''}"><span class="dot"></span><span class="n">${esc(scriptName(c))}</span><span class="c">${sc[c]}</span></button>`;
  });
  if (order.length > few) h += `<button class="item more" data-morescripts>${S.allScripts ? 'Show fewer' : `Show all ${order.length} scripts`}</button>`;
  $('#scripts').innerHTML = h || `<div class="empty-side">Scripts appear once fonts are indexed.</div>`;

  // Unicode blocks: there are hundreds, so they are picked from a list in
  // the toolbar, in the order of the character table.
  const bc = new Map();
  for (const f of S.families) for (const b of f.blocks || []) bc.set(b, (bc.get(b) || 0) + 1);
  h = bc.size ? `<select id="blockPick"${S.block != null ? ' class="on"' : ''} aria-label="Show only fonts that cover this Unicode block" title="Show only fonts that cover this Unicode block"><option value="">Unicode blocks</option>${window.UNICODE_BLOCKS.filter((b) => bc.has(b[0])).map((b) => `<option value="${b[0]}"${S.block === b[0] ? ' selected' : ''}>${esc(b[2])} · ${bc.get(b[0])}</option>`).join('')}</select>` : '';
  // Rebuilding the list would close it under someone choosing from it.
  if ($('#blocks').dataset.sig !== h) { $('#blocks').dataset.sig = h; $('#blocks').innerHTML = h; }
  fitBar();
}
/* The top bar never wraps while it can help it. When the window gets too
   narrow, its groups fold up one at a time, from right to left: the view
   switch becomes one icon, the Unicode block list just its arrow, the health
   dots one dot, then letter case, styles and the size slider. A folded group
   opens as a small drop-down when clicked. Only when everything is folded
   and it still does not fit does the bar go to a second row. */
const BAR_FOLDS = ['.seg.round', '#blocks', '.hfilter', '.seg:not(.round)', '.styles', '.sizer'];
function closeFold(g) {
  if (!g) return false;
  g.classList.remove('open');
  if (g._ph) { g._ph.replaceWith(g); g._ph = null; }
  return true;
}
/* The open drop-down hangs from a stand-in that keeps the group's place in the bar. */
function openFold(g) {
  const r = g.getBoundingClientRect();
  const ph = document.createElement('span'); ph.className = 'foldph'; ph.style.cssText = `width:${r.width}px;height:${r.height}px`;
  g.replaceWith(ph); ph.append(g); g._ph = ph;
  g.classList.add('open');
}
function fitBar(resized) {
  const bar = $('#bar'); if (!bar || !bar.clientWidth) return;
  // A click in an open drop-down redraws the bar: leave it open.
  if (!resized && $('#bar .fold.open')) return;
  closeFold($('#bar .fold.open'));
  const groups = BAR_FOLDS.map((q) => $('#bar > ' + q));
  bar.classList.remove('wrap'); groups.forEach((g) => g && g.classList.remove('fold'));
  for (const g of groups) {
    if (bar.scrollWidth <= bar.clientWidth) return;
    if (g) g.classList.add('fold');
  }
  if (bar.scrollWidth > bar.clientWidth) bar.classList.add('wrap');
}
new ResizeObserver(() => fitBar(true)).observe($('#bar'));
document.addEventListener('click', (e) => {
  const g = e.target.closest('#bar .fold'), open = $('#bar .fold.open');
  if (open && open !== g) closeFold(open);
  if (!g || g.id === 'blocks') return; // the block list is a drop-down already
  if (!g.classList.contains('open')) { e.stopPropagation(); e.preventDefault(); return openFold(g); }
  // One choice out of several: made, so close. Switches that add up stay open.
  if (g.matches('.seg') && e.target.closest('button')) setTimeout(() => closeFold(g));
}, true);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && closeFold($('#bar .fold.open'))) { e.stopImmediatePropagation(); e.preventDefault(); } }, true);

/* ---------- toolbar ---------- */
function renderBar() {
  $('#size').value = S.size; $('#sizeVal').textContent = S.size;
  $$('[data-style]').forEach((b) => b.setAttribute('aria-pressed', !!S.show[b.dataset.style]));
  $$('[data-case]').forEach((b) => b.setAttribute('aria-pressed', S.cs === b.dataset.case));
  $$('[data-view]').forEach((b) => b.setAttribute('aria-pressed', S.view === b.dataset.view));
  $$('[data-health]').forEach((b) => b.setAttribute('aria-pressed', S.health.has(b.dataset.health)));
  $('#themeLight').setAttribute('aria-pressed', S.theme === 'light');
  $('#themeDark').setAttribute('aria-pressed', S.theme === 'dark');
  document.body.dataset.theme = S.theme;
  fitBar();
  const n = S.checked.size;
  // The strip is always there above the list: empty it is a handle to move
  // the window by, and ticking a font does not push the list down.
  $('#compare').hidden = !!S.open; $('#compare').classList.toggle('idle', !n);
  $('#cmpCount').textContent = n + (n === 1 ? ' font checked' : ' fonts checked');
  $('#cmpHint').textContent = S.hideOthers ? 'Showing checked fonts only' : 'Check more, then hide the rest to compare';
  $('#cmpMarry').hidden = n < 2;
  $('#cmpAll').hidden = S.rows.every((f) => S.checked.has(f.key));
  $('#cmpHide').textContent = S.hideOthers ? 'Show all' : 'Hide others';
  $('#cmpHide').classList.toggle('off', S.hideOthers);
}
function renderStatus() {
  const faces = S.rows.reduce((a, f) => a + f.faces.length, 0);
  $('#statusLeft').textContent = `${S.rows.length} of ${S.families.length} families · ${faces} styles`;
  const busy = S.folders.filter((f) => S.scanning.has(f.id)).length;
  $('#statusRight').textContent = busy ? `Scanning ${busy} folder${busy > 1 ? 's' : ''}…` : SW.queue.length ? `Checking previews ${SW.total - SW.queue.length} / ${SW.total}` : '';
}

/* ---------- list + cards (only the visible rows exist in the page) ---------- */
const V = { first: -1, last: -1, h: 0, per: 1 };
const CARD = { w: 232, h: 196, gap: 12, pad: 20 };
function lineKeys() { const k = ['t', 'r', 'b', 'i'].filter((x) => S.show[x]); return k.length ? k : ['r']; }
function metrics() {
  const sc = $('#scroll');
  if (S.view === 'list') { V.lineH = Math.round(S.size * 1.32) + 4; V.h = 12 + 24 + 6 + lineKeys().length * V.lineH + 12; V.per = 1; }
  else {
    V.per = Math.max(1, Math.floor((sc.clientWidth - 2 * CARD.pad + CARD.gap) / (CARD.w + CARD.gap)));
    V.cw = Math.floor((sc.clientWidth - 2 * CARD.pad - (V.per - 1) * CARD.gap) / V.per);
    V.h = CARD.h + CARD.gap;
  }
}
function tagsHtml(fam, removable) {
  return fam.collections.map((id) => {
    const c = S.collections.find((x) => x.id === id);
    if (!c) return '';
    return removable
      ? `<span class="tag${isHue(c.color) ? ' hue' : ''}"${hueAttr(c)}>${esc(c.name)}<button data-untag="${id}" aria-label="Remove from ${esc(c.name)}" title="Remove from ${esc(c.name)}">×</button></span>`
      : `<span class="tag plain${isHue(c.color) ? ' hue' : ''}"${hueAttr(c)}>${esc(c.name)}</span>`;
  }).join('');
}
const instMark = (fam) => (fam.installed ? '<svg class="inst" viewBox="0 0 24 24" role="img" aria-label="Installed on this PC"><title>Installed on this PC</title><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>' : '');
function stylesLabel(fam) {
  const n = fam.faces.length, v = fam.faces.some((f) => f.variable);
  return (n === 1 ? '1 style' : n + ' styles') + (v ? ' · variable' : '');
}
function rowHtml(fam, i) {
  const p = picks(fam), chk = S.checked.has(fam.key);
  let h = `<div class="row${T.open && T.key === fam.key ? ' cur' : ''}" draggable="true" data-key="${esc(fam.key)}" style="top:${i * V.h}px;height:${V.h}px">
    <div class="rhead"><span class="grip"></span><input type="checkbox" ${chk ? 'checked' : ''} aria-label="Compare ${esc(fam.name)}">
    ${dot(fam)}<button class="name" data-open>${esc(fam.name)}</button>${instMark(fam)}<span class="meta">· ${stylesLabel(fam)}</span>${catsOf(fam).map((c) => `<span class="cat">${esc(c)}</span>`).join('')}${tagsHtml(fam, true)}${scaledNote(p.r.face)}</div>`;
  for (const k of lineKeys()) {
    const x = p[k];
    if (!x) { h += `<div class="line" style="height:${V.lineH}px"><span class="lab">Italic</span><div class="none">No italic in this family</div></div>`; continue; }
    want(x.face);
    h += `<div class="line" style="height:${V.lineH}px"><span class="lab" title="${esc(x.label)}">${esc(x.label)}</span><div class="txt${faceState(x.face)}" data-face="${x.face.id}" style="${fontCss(x.face, x.w, x.axis)};${fitCss(x.face, S.size)};line-height:${V.lineH}px;text-transform:${tt()}">${F.failed.has(x.face.id) ? (x.face.loads === 3 ? 'The preview cannot load this font' : 'Could not read this font file') : esc(sampleText())}</div></div>`;
  }
  return h + '</div>';
}
function cardLetters() {
  const first = Array.from(S.sample.trim())[0] || 'A';
  const up = first.toUpperCase(), lo = first.toLowerCase();
  return up === lo ? first : up + lo;
}
function cardHtml(fam, i) {
  const x = picks(fam).r, chk = S.checked.has(fam.key);
  const col = i % V.per, row = Math.floor(i / V.per);
  want(x.face);
  return `<div class="card${chk ? ' sel' : ''}${T.open && T.key === fam.key ? ' cur' : ''}" draggable="true" data-key="${esc(fam.key)}" style="left:${CARD.pad + col * (V.cw + CARD.gap)}px;top:${CARD.pad + row * V.h}px;width:${V.cw}px;height:${CARD.h}px">
    <div class="top"><input type="checkbox" ${chk ? 'checked' : ''} aria-label="Compare ${esc(fam.name)}"><span class="spacer"></span><span class="meta">${esc(catsOf(fam).join(', '))}</span>${dot(fam)}</div>
    <div class="big${faceState(x.face)}" data-face="${x.face.id}" style="${fontCss(x.face, x.w, x.axis)};${fitCss(x.face, 72)}">${esc(cardLetters())}</div>
    <div class="nrow"><button class="name" data-open>${esc(fam.name)}</button>${instMark(fam)}</div>
    <div class="tags"><span class="meta">${stylesLabel(fam)}</span>${tagsHtml(fam, false)}</div></div>`;
}
function renderRows(force) {
  if (S.open) return;
  const sc = $('#scroll'), sp = $('#spacer'), n = S.rows.length;
  if (!n) {
    V.first = V.last = -1; sp.style.height = '100%';
    sp.innerHTML = !S.folders.length
      ? `<div class="blank"><h3>Point Font Fumbler at your fonts</h3><p>Add the network folder that holds your font files. It is scanned once, then only changes are picked up.</p><button class="btn pri" data-addfolder>Add font folder</button></div>`
      : S.families.length ? `<div class="blank"><h3>No fonts match</h3><p>Clear the search, or pick another collection, category or file type.</p></div>`
      : `<div class="blank"><h3>${S.scanning.size ? 'Scanning…' : 'No fonts found'}</h3><p>${S.scanning.size ? 'Fonts show up here as they are read.' : 'No font files were found in the library folders.'}</p></div>`;
    return;
  }
  const lines = Math.ceil(n / V.per);
  const first = Math.max(0, Math.floor(sc.scrollTop / V.h) - 3);
  const last = Math.min(lines, Math.ceil((sc.scrollTop + sc.clientHeight) / V.h) + 3);
  if (!force && first === V.first && last === V.last) return;
  V.first = first; V.last = last;
  sp.style.height = lines * V.h + (S.view === 'grid' ? 2 * CARD.pad : 40) + 'px';
  F.queue.length = 0;
  let h = '';
  for (let i = first * V.per; i < Math.min(n, last * V.per); i++) h += S.view === 'list' ? rowHtml(S.rows[i], i) : cardHtml(S.rows[i], i);
  sp.innerHTML = h;
  pump();
}
function relayout(keepPlace) {
  const sc = $('#scroll');
  const at = keepPlace && V.h ? sc.scrollTop / V.h : 0;
  metrics();
  sc.scrollTop = keepPlace ? at * V.h : 0;
  renderRows(true);
}
function renderAll() {
  refilter(); renderSide(); renderBar(); renderStatus(); renderAlpha();
  $('#scroll').hidden = !!S.open; $('#detail').hidden = !S.open;
  if (S.open) renderDetail(); else { metrics(); renderRows(true); }
}
function setFilter(patch) { Object.assign(S, patch, { open: null }); loadMissing(); refilter(); renderSide(); renderBar(); renderStatus(); renderAlpha(); $('#scroll').hidden = false; $('#detail').hidden = true; relayout(false); }

let toastT = 0;
function toast(msg) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toastT); toastT = setTimeout(() => (t.hidden = true), 2600); }

/* ---------- move ticked fonts into one folder per family ---------- */
const M = { keys: [], ticked: true, dest: '', busy: false, result: null, error: '' };
// Without keys: the ticked families. With keys: those families (the font page passes its own).
function sortDialog(keys) { Object.assign(M, { keys: keys || [...S.checked], ticked: !keys, dest: S.sortDest, busy: false, result: null, error: '', binned: 0 }); renderModal(); }
function closeModal() {
  $('#modal').hidden = true; $('#modal').innerHTML = '';
  // Leaving the collection dialog: names, colours and fonts may have changed everywhere.
  if (LBL.id != null) { LBL.id = null; LBL.hist = []; pruneLabels(); renderAll(); }
}
function renderModal() {
  const fams = M.keys.map((k) => S.byKey.get(k)).filter(Boolean);
  const files = new Set(); fams.forEach((f) => f.faces.forEach((x) => files.add(x.path)));
  const el = $('#modal'); el.hidden = false;
  if (M.result) {
    const r = M.result;
    // Identical duplicates are counted in one line; a failed bin attempt moves a file to the other list.
    const dups = r.skipped.filter((x) => x.kept && !x.tried), rest = r.skipped.filter((x) => !x.kept || x.tried);
    el.innerHTML = `<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dlgT"><h2 id="dlgT">Sorting finished</h2>
      <p>Moved ${r.moved} file${r.moved === 1 ? '' : 's'} into family folders under <span class="mono">${esc(M.dest)}</span>.${r.in_place ? ` ${r.in_place} already in the right place.` : ''}</p>
      ${M.binned ? `<p>Moved ${M.binned} duplicate${M.binned === 1 ? '' : 's'} to the ${BIN_LABEL}.</p>` : ''}
      ${dups.length ? `<p><b>${dups.length} identical duplicate${dups.length === 1 ? '' : 's'} left where ${dups.length === 1 ? 'it was' : 'they were'}.</b> ${dups.length === 1 ? 'The same file is' : 'The same files are'} already in the family folders.</p>
        <details class="dups"><summary>Show ${dups.length === 1 ? 'it' : 'them'}</summary><ul class="skips">${dups.map((x) => `<li><span class="mono">${esc(x.path)}</span><br>same as <span class="mono">${esc(x.kept)}</span></li>`).join('')}</ul></details>` : ''}
      ${rest.length ? `<p><b>${rest.length} left where ${rest.length === 1 ? 'it was' : 'they were'}:</b></p><ul class="skips">${rest.map((x) => `<li><span class="mono">${esc(x.path)}</span><br>${esc(x.reason)}</li>`).join('')}</ul>` : ''}
      ${M.error ? `<p class="errbox">${esc(M.error)}</p>` : ''}
      <div class="dbtns">${dups.length && TAURI ? `<button class="btn" data-bindups ${M.busy ? 'disabled' : ''} title="Each file is compared with the copy in the family folder once more before it goes. You can get them back from the ${BIN_LABEL}.">${M.busy ? 'Moving…' : `Move ${dups.length} duplicate${dups.length === 1 ? '' : 's'} to the ${BIN_LABEL}`}</button>` : ''}<button class="btn pri" data-close ${M.busy ? 'disabled' : ''}>Close</button></div></div>`;
    return;
  }
  const tail = fams[0] ? `\\${fams[0].name}\\${fams[0].faces[0].path.split(/[\\/]/).pop()}` : '';
  const sample = (M.dest.trim() || 'Destination') + tail;
  el.innerHTML = `<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dlgT"><h2 id="dlgT">${M.ticked ? 'Move to family folders' : 'Move to family folder'}</h2>
    <p>${M.ticked ? `${fams.length} ticked famil${fams.length === 1 ? 'y' : 'ies'}` : esc(fams[0] ? fams[0].name : '')}, ${files.size} font file${files.size === 1 ? '' : 's'}. ${M.ticked ? 'Each family gets its own folder' : 'The family gets its own folder'} inside the destination:</p>
    <p class="mono ex" data-tail="${esc(tail)}">${esc(sample)}</p>
    <label class="destrow"><span>Destination folder</span><input id="sortDest" value="${esc(M.dest)}" placeholder="e.g. D:\\Fonts\\Sorted" spellcheck="false"><button class="btn" data-browse type="button">Browse…</button></label>
    <p class="warnbox">This moves the files on disk. Anything that points at their current location will no longer find them, and on a shared folder that affects everyone. Nothing is overwritten: if a file name is already taken in its family folder, that file stays where it is. Other files next to the fonts (license texts, PDFs) are not moved.</p>
    ${M.error ? `<p class="errbox">${esc(M.error)}</p>` : ''}
    <div class="dbtns"><button class="btn" data-close ${M.busy ? 'disabled' : ''}>Cancel</button><button class="btn pri" data-run ${M.busy || !files.size ? 'disabled' : ''}>${M.busy ? 'Moving…' : `Move ${files.size} file${files.size === 1 ? '' : 's'}`}</button></div></div>`;
}
/* ---------- marry: join the ticked families into one ---------- */
const W = { name: '', busy: false, error: '' };
function marryFams() { return [...S.checked].map((k) => S.byKey.get(k)).filter((f) => f && !f.loose); }
function marryDialog() {
  const fams = marryFams(); if (fams.length < 2) return;
  // Suggest the name of the biggest family; on a tie the shortest name.
  const best = fams.slice().sort((a, b) => b.faces.length - a.faces.length || a.name.length - b.name.length)[0];
  Object.assign(W, { name: best.name, busy: false, error: '' }); renderMarry();
}
function renderMarry() {
  const fams = marryFams(), el = $('#modal'); el.hidden = false;
  const styles = fams.reduce((n, f) => n + f.faces.length, 0);
  el.innerHTML = `<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dlgT"><h2 id="dlgT">Marry families</h2>
    <p>These ${fams.length} families become one family with ${styles} styles:</p>
    <ul class="skips">${fams.map((f) => `<li><button class="link" data-usename="${esc(f.name)}" title="Use this name">${esc(f.name)}</button> <span class="meta">· ${f.faces.length} style${f.faces.length === 1 ? '' : 's'}</span></li>`).join('')}</ul>
    <label class="destrow"><span>Family name</span><input id="marryName" value="${esc(W.name)}" spellcheck="false"></label>
    <p class="meta">Click a name above to use it, or type a new one. Fonts with these family names that are added later join the family too. Collections, OK marks and notes come along. Nothing changes in the font files; the font page's "Back to automatic" undoes it per font.</p>
    ${W.error ? `<p class="errbox">${esc(W.error)}</p>` : ''}
    <div class="dbtns"><button class="btn" data-close ${W.busy ? 'disabled' : ''}>Cancel</button><button class="btn pri" data-marry ${W.busy ? 'disabled' : ''}>${W.busy ? 'Marrying…' : 'Marry'}</button></div></div>`;
}
$('#modal').addEventListener('input', (e) => {
  if (e.target.id === 'marryName') W.name = e.target.value;
  if (e.target.id !== 'sortDest') return;
  M.dest = e.target.value;
  const ex = $('#modal .ex'); if (ex) ex.textContent = (M.dest.trim() || 'Destination') + ex.dataset.tail;
});
$('#modal').addEventListener('click', async (e) => {
  if (e.target.closest('[data-close]') || (e.target.id === 'modal' && !M.busy)) return closeModal();
  if (e.target.closest('[data-browse]')) {
    const p = TAURI ? await invoke('pick_folder').catch(() => null) : prompt('Destination folder', M.dest);
    if (p) { M.dest = p; renderModal(); }
    return;
  }
  let u;
  if ((u = e.target.closest('[data-usename]'))) { W.name = u.dataset.usename; return renderMarry(); }
  if (e.target.closest('[data-marry]')) {
    W.name = W.name.trim();
    if (!W.name) { W.error = 'Give the family a name.'; return renderMarry(); }
    W.busy = true; W.error = ''; renderMarry();
    try {
      const n = marryFams().length;
      const key = await invoke('marry_families', { keys: marryFams().map((f) => f.key), name: W.name });
      S.checked.clear(); S.hideOthers = false;
      await reload();
      closeModal(); toast(`Married ${n} families into ${S.byKey.get(key) ? S.byKey.get(key).name : W.name}`);
    } catch (err) { W.busy = false; W.error = typeof err === 'string' ? err : (err && err.message) || 'Could not marry these families'; renderMarry(); }
    return;
  }
  if (e.target.closest('[data-bindups]')) {
    const items = M.result.skipped.filter((x) => x.kept && !x.tried).map((x) => ({ path: x.path, kept: x.kept }));
    M.busy = true; M.error = ''; renderModal();
    try {
      const out = await invoke('bin_duplicates', { items });
      const gone = new Set(out.binned), why = new Map(out.failed.map((x) => [x.path, x.reason]));
      M.binned = (M.binned || 0) + out.binned.length;
      M.result.skipped = M.result.skipped.filter((x) => !gone.has(x.path)).map((x) => (why.has(x.path) ? { ...x, reason: why.get(x.path), tried: true } : x));
      await reload();
    } catch (err) { M.error = typeof err === 'string' ? err : (err && err.message) || 'Could not move the duplicates'; }
    M.busy = false; renderModal();
    return;
  }
  if (e.target.closest('[data-run]')) {
    M.dest = M.dest.trim();
    if (!M.dest) { M.error = 'Choose a destination folder first.'; return renderModal(); }
    M.busy = true; M.error = ''; renderModal();
    try {
      M.result = await invoke('sort_families', { keys: M.keys, dest: M.dest });
      S.sortDest = M.dest; save();
      await reload();
    } catch (err) { M.error = typeof err === 'string' ? err : (err && err.message) || 'Sorting failed'; }
    M.busy = false; renderModal();
  }
});

/* ---------- a collection's own look: label font and colour ---------- */
/* The label fonts are loaded apart from the previews, so they stay loaded
   however far the list is scrolled. */
const LBL = { ready: new Map(), asked: new Set(), loads: new Map(), queue: [], active: 0, io: null, id: null, q: '', coll: '', hist: [], timers: {} };
/* Loads a face for use in a label, a few at a time. Resolves to whether it worked. */
function loadLabelFace(face) {
  if (LBL.ready.has(face.id)) return Promise.resolve(true);
  if (!LBL.loads.has(face.id)) LBL.loads.set(face.id, new Promise((done) => { LBL.queue.push({ face, done }); pumpLabels(); }));
  return LBL.loads.get(face.id);
}
function pumpLabels() {
  while (LBL.active < 4 && LBL.queue.length) {
    const { face, done } = LBL.queue.pop(); // newest first: what was scrolled to last
    LBL.active++;
    loadFace(face, 'fflbl' + face.id)
      .then(({ ff }) => { document.fonts.add(ff); LBL.ready.set(face.id, ff); done(true); }, () => done(false))
      .finally(() => { LBL.active--; pumpLabels(); });
  }
}
const HUES = ['#e5534b', '#e8833a', '#e0a64e', '#cdbb3a', '#7fb857', '#3fb5a3', '#4a9fe0', '#6b7de8', '#a56be0', '#d966b0', '#9aa3ad'];
const isHue = (v) => /^#[0-9a-f]{6}$/i.test(v || '');
/* A style attribute carrying a collection's colour, for its dot and its tags. */
const hueAttr = (c) => (c && isHue(c.color) ? ` style="--cc:${c.color}"` : '');
/* Which of the family's T / R / B / I picks draws the label: the one chosen, or Regular. */
function labelPick(c) {
  const fam = c.font && S.byKey.get(c.font), p = fam && (picks(fam)[c.style || 'r'] || picks(fam).r);
  return p && p.face.loads !== 3 ? p : null;
}
function labelFace(c) { const p = labelPick(c); return p ? p.face : null; }
function labelCss(c) {
  const p = labelPick(c), face = p && p.face; if (!face) return '';
  if (LBL.ready.has(face.id)) return `${fontCss(face, p.w, p.axis, true).replace("'ff", "'fflbl")};font-weight:400;letter-spacing:0`;
  if (!LBL.asked.has(face.id)) {
    LBL.asked.add(face.id);
    loadLabelFace(face).then((ok) => { if (ok) { renderSide(); refreshCollDialog(); } });
  }
  return '';
}
const labelStyle = (c) => { const s = labelCss(c); return s ? ` style="${s}"` : ''; };
/* Lets go of the fonts that were only tried out in the dialog. */
function pruneLabels() {
  const used = new Set(S.collections.map(labelFace).filter(Boolean).map((f) => f.id));
  for (const [id, ff] of LBL.ready) if (!used.has(id)) { document.fonts.delete(ff); LBL.ready.delete(id); LBL.asked.delete(id); LBL.loads.delete(id); }
  for (const x of LBL.queue.splice(0)) { LBL.loads.delete(x.face.id); LBL.asked.delete(x.face.id); x.done(false); }
  if (LBL.io) { LBL.io.disconnect(); LBL.io = null; }
}
/* Shows the names in the dialog's list each in its own font, in the style
   picked with T / R / B / I. Only the entries scrolled into view are loaded. */
function paintLabelList() {
  const list = $('#lblList'), c = dlgColl(); if (!list || !c) return;
  if (LBL.io) LBL.io.disconnect();
  const style = c.style || 'r';
  LBL.io = new IntersectionObserver((seen) => {
    for (const e of seen) {
      if (!e.isIntersecting) continue;
      const b = e.target; LBL.io.unobserve(b);
      const fam = S.byKey.get(b.dataset.lblfont), pk = fam && (picks(fam)[style] || picks(fam).r);
      if (!pk || pk.face.loads === 3) continue;
      loadLabelFace(pk.face).then((ok) => { if (ok && b.isConnected) b.style.cssText = `${fontCss(pk.face, pk.w, pk.axis, true).replace("'ff", "'fflbl")};font-weight:400;font-size:16px`; });
    }
  }, { root: list, rootMargin: '60px 0px' });
  for (const b of list.querySelectorAll('[data-lblfont]')) { b.style.cssText = ''; if (b.dataset.lblfont) LBL.io.observe(b); }
}

/* The dialog: name, colour and label font of one collection. Everything is
   applied as it is picked, so the left pane shows the result right away. */
const dlgColl = () => S.collections.find((x) => x.id === LBL.id);
function collDialog(id) { LBL.id = id; LBL.q = ''; LBL.coll = ''; LBL.hist = []; renderCollDialog(); }
/* The mouse's Back button in the dialog: the font picked before this one,
   step by step down to the one the dialog opened with. */
function labelBack() {
  const c = dlgColl(); if (!c || !LBL.hist.length) return;
  setCollLook(c, 'font', LBL.hist.pop(), true);
  const cur = $('#lblList [aria-pressed=true]'); if (cur) cur.scrollIntoView({ block: 'nearest' });
}
function labelPickList() {
  const c = dlgColl(), q = LBL.q.trim().toLowerCase(), MAX = 300; if (!c) return '';
  // The list can be narrowed to the fonts of one collection ('0': those in none).
  const inColl = (f) => LBL.coll === '' || (LBL.coll === '0' ? !f.collections.length : f.collections.includes(+LBL.coll));
  const fams = S.families.filter((f) => !f.loose && inColl(f) && (!q || f.key.includes(q)));
  return (q || LBL.coll !== '' ? '' : `<button data-lblfont="" aria-pressed="false"><i>The app's own font</i></button>`)
    + fams.slice(0, MAX).map((f) => `<button data-lblfont="${esc(f.key)}" aria-pressed="${c.font === f.key}">${esc(f.name)}</button>`).join('')
    + (fams.length > MAX ? `<span class="meta">${fams.length - MAX} more. Type to narrow the list.</span>` : fams.length ? '' : '<span class="meta">No font matches.</span>');
}
function renderCollDialog() {
  const c = dlgColl(), el = $('#modal'); if (!c) return closeModal();
  el.hidden = false;
  el.innerHTML = `<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dlgT"><h2 id="dlgT">Edit collection</h2>
    <div class="lblprev" id="lblPrev"></div>
    <label class="destrow"><span>Name</span><input id="collName" value="${esc(c.name)}" spellcheck="false"></label>
    <p class="errbox" id="collErr" hidden></p>
    <div class="huerow" role="group" aria-label="Colour"><span>Colour</span><button class="nohue" data-hue="" title="The app's own colour" aria-label="The app's own colour"></button>${HUES.map((h) => `<button data-hue="${h}" style="--cc:${h}" title="${h}" aria-label="Colour ${h}"></button>`).join('')}<input type="color" id="huePick" value="${isHue(c.color) ? c.color : '#e0a64e'}" title="Any other colour" aria-label="Any other colour"></div>
    <div class="destrow"><span>Font for the name, from your library</span><input id="lblQ" value="${esc(LBL.q)}" placeholder="type part of a font's name" aria-label="Find a font" spellcheck="false">
      <select id="lblColl" title="Show only the fonts of one collection" aria-label="Show only the fonts of one collection"><option value="">All fonts</option>${shownCollections().map((x) => `<option value="${x.id}"${LBL.coll === String(x.id) ? ' selected' : ''}>${esc(x.name)}</option>`).join('')}<option value="0"${LBL.coll === '0' ? ' selected' : ''}>No collection</option></select></div>
    <div class="lblstyle"><span>Style</span><div class="styles" role="group" aria-label="Style of the font"><button data-lblstyle="t" title="Thin: the family's lightest weight" style="font-weight:200">T</button><button data-lblstyle="r" title="Regular" style="font-weight:400">R</button><button data-lblstyle="b" title="Bold: the family's heaviest weight" style="font-weight:800">B</button><button data-lblstyle="i" title="Italic" style="font-style:italic">I</button></div></div>
    <div class="picklist" id="lblList">${labelPickList()}</div>
    <p class="meta">↑ and ↓ step through the fonts. The name at the top, and in the left pane, shows each one as you go.</p>
    <div class="dbtns"><button class="btn pri" data-close>Done</button></div></div>`;
  refreshCollDialog(); paintLabelList();
  $('#lblQ').focus();
  const cur = $('#lblList [aria-pressed=true]'); if (cur) cur.scrollIntoView({ block: 'nearest' });
}
function refreshCollDialog() {
  const c = dlgColl(), prev = $('#lblPrev'); if (!c || !prev) return;
  prev.style.cssText = isHue(c.color) ? `--cc:${c.color}` : '';
  prev.innerHTML = `<span class="dot"></span><span class="n" style="${labelCss(c)}">${esc(c.name)}</span><span class="meta">tag on fonts:</span><span class="tag plain${isHue(c.color) ? ' hue' : ''}">${esc(c.name)}</span>`;
  const fam = c.font && S.byKey.get(c.font), on = fam && picks(fam)[c.style || 'r'] ? c.style || 'r' : 'r';
  [...$$('#modal [data-lblstyle]')].forEach((b) => { b.disabled = !fam || !picks(fam)[b.dataset.lblstyle]; b.setAttribute('aria-pressed', !!fam && b.dataset.lblstyle === on); });
  [...$$('#lblList [data-lblfont]')].forEach((b) => b.setAttribute('aria-pressed', !!c.font && b.dataset.lblfont === c.font));
  [...$$('#modal [data-hue]')].forEach((b) => b.setAttribute('aria-pressed', !!c.color && b.dataset.hue === c.color));
}
/* Applies a font or colour at once and stores it a moment later, so holding
   an arrow key down does not write for every font passed. */
function setCollLook(c, what, value, back) {
  if (what === 'font' && !back && value !== c.font) LBL.hist.push(c.font);
  c[what] = value; renderSide(); refreshCollDialog(); if (what === 'style') paintLabelList();
  const hue = what === 'color', k = (hue ? 'color' : 'font') + c.id;
  clearTimeout(LBL.timers[k]);
  LBL.timers[k] = setTimeout(() => (hue ? invoke('set_collection_color', { id: c.id, color: c.color }) : invoke('set_collection_font', { id: c.id, font: c.font, style: c.style || '' })).catch(showError), 200);
}
$('#modal').addEventListener('input', (e) => {
  const c = dlgColl(); if (!c) return;
  if (e.target.id === 'lblQ' || e.target.id === 'lblColl') { LBL.q = $('#lblQ').value; LBL.coll = $('#lblColl').value; $('#lblList').innerHTML = labelPickList(); paintLabelList(); }
  if (e.target.id === 'huePick') setCollLook(c, 'color', e.target.value);
});
$('#modal').addEventListener('click', (e) => {
  const c = dlgColl(); if (!c) return;
  let b;
  if ((b = e.target.closest('[data-lblfont]'))) setCollLook(c, 'font', b.dataset.lblfont);
  else if ((b = e.target.closest('[data-hue]'))) setCollLook(c, 'color', b.dataset.hue);
  else if ((b = e.target.closest('[data-lblstyle]'))) setCollLook(c, 'style', b.dataset.lblstyle);
});
$('#modal').addEventListener('change', async (e) => {
  if (e.target.id !== 'collName') return;
  const c = dlgColl(), name = e.target.value.trim(); if (!c) return;
  if (!name || name === c.name) { e.target.value = c.name; return; }
  try {
    await invoke('rename_collection', { id: c.id, name }); c.name = name;
    if ($('#modal').hidden) return renderAll();
    $('#collErr').hidden = true; renderSide(); refreshCollDialog();
  } catch (err) {
    const msg = String(err).includes('UNIQUE') ? 'A collection with that name already exists' : (typeof err === 'string' ? err : (err && err.message) || 'Could not rename the collection');
    const box = $('#collErr'); if (box) { box.textContent = msg; box.hidden = false; } else showError(msg);
  }
});
$('#modal').addEventListener('keydown', (e) => {
  const c = dlgColl(); if (!c) return;
  if (e.key === 'Enter' && e.target.id === 'collName') return e.target.blur();
  if ((e.key !== 'ArrowDown' && e.key !== 'ArrowUp') || ['collName', 'huePick', 'lblColl'].includes(e.target.id)) return;
  const list = [...$$('#lblList [data-lblfont]')]; if (!list.length) return;
  e.preventDefault();
  const at = list.findIndex((b) => b.dataset.lblfont === c.font);
  const next = list[clamp(at + (e.key === 'ArrowDown' ? 1 : -1), 0, list.length - 1)];
  setCollLook(c, 'font', next.dataset.lblfont); next.scrollIntoView({ block: 'nearest' });
});

/* ---------- collections ---------- */
async function tagFamilies(collId, key) {
  const keys = S.checked.has(key) ? [...S.checked] : [key];
  const c = S.collections.find((x) => x.id === collId);
  const added = await invoke('tag', { collectionId: collId, keys });
  for (const k of keys) { const f = S.byKey.get(k); if (f && !f.collections.includes(collId)) f.collections.push(collId); }
  if (S.colls.has(0)) { refilter(); renderStatus(); }
  toast(added === 0 ? `Already in ${c.name}` : added === 1 && keys.length === 1 ? `Added ${S.byKey.get(key).name} to ${c.name}` : `Added ${added} font${added > 1 ? 's' : ''} to ${c.name}`);
  renderSide(); renderRows(true);
}
async function untagFamily(collId, key) {
  await invoke('untag', { collectionId: collId, key });
  const f = S.byKey.get(key); f.collections = f.collections.filter((x) => x !== collId);
  if (S.colls.has(collId) || S.colls.has(0)) refilter();
  renderSide(); renderStatus(); if (S.open) renderDetail(); else renderRows(true);
}
async function addFolder() {
  const path = TAURI ? await invoke('pick_folder') : prompt('Folder path');
  if (!path) return;
  const id = await invoke('add_folder', { path });
  S.scanning.add(id);
  await reload();
}

/* Copies text; falls back to the old selection trick where the clipboard
   API is not allowed. Resolves to whether it worked. */
async function copyText(text) {
  try { await navigator.clipboard.writeText(text); return true; } catch (e) { /* try the fallback */ }
  const ta = document.createElement('textarea');
  ta.value = text; ta.style.cssText = 'position:fixed;left:-999px;top:0;opacity:0';
  document.body.appendChild(ta); ta.select();
  let ok = false;
  try { ok = document.execCommand('copy'); } catch (e) {}
  ta.remove();
  return ok;
}
const openUrl = (url) => (TAURI ? invoke('open_url', { url }) : Promise.resolve(void window.open(url, '_blank', 'noopener')));

/* ---------- font overview page ---------- */
const D = { key: null, face: null, info: null, axes: {}, block: 0, cp: 65, glyph: null, blocks: [], sel: new Set(), anchor: null };
function fmtBytes(n) { return n > 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB'; }
function dFont() {
  const f = D.face, vs = Object.entries(D.axes).map(([t, v]) => `'${t}' ${v}`);
  return `font-family:'ff${f.id}','ffmiss'` + (vs.length ? `;font-variation-settings:${vs.join(',')}` : '');
}
function blocksFor(ranges) {
  const out = [], other = { name: 'Other', cps: [] };
  const B = window.UNICODE_BLOCKS; const map = new Map();
  for (const [a, b] of ranges) {
    for (let cp = a; cp <= b; cp++) {
      if (cp < 0x21 || (cp >= 0x7f && cp <= 0xa0)) continue;
      let lo = 0, hi = B.length - 1, hit = null;
      while (lo <= hi) { const m = (lo + hi) >> 1; if (cp < B[m][0]) hi = m - 1; else if (cp > B[m][1]) lo = m + 1; else { hit = m; break; } }
      if (hit === null) { other.cps.push(cp); continue; }
      if (!map.has(hit)) { const e = { name: B[hit][2], cps: [], size: B[hit][1] - B[hit][0] + 1 }; map.set(hit, e); }
      map.get(hit).cps.push(cp);
    }
  }
  [...map.keys()].sort((a, b) => a - b).forEach((k) => out.push(map.get(k)));
  if (other.cps.length) out.push(other);
  return out;
}
async function openFamily(key, face) {
  const fam = S.byKey.get(key); if (!fam) return;
  if (!S.open) S.sideFull = false; // arriving from the list: the sidebar shows the font names
  // Going from one font page to the next (arrow keys, the names list): the
  // page stays as it is, scroll position and glyph tab included, until the
  // new font is ready. Arriving from the list starts at the top.
  const staying = !!S.open && S.open !== key && !$('#detail').hidden && !!D.info;
  if (staying) { D.keepBlock = D.block < 0 ? -1 : (D.blocks[D.block] || {}).name; S.open = key; D.key = key; }
  else { D.keepBlock = null; S.open = key; D.key = key; D.info = null; D.glyph = null; D.block = 0; D.cp = 65; }
  await selectFace(face || picks(fam).r.face);
}
/* A font file opened directly: "Open with", or dropped on the window. If it
   is already in the library its family page opens; otherwise it gets a page
   of its own that is not part of the library. */
let looseId = 0;
async function openLoose(path, dropped) {
  const r = await invoke('open_loose', { path });
  if (r.key && S.byKey.has(r.key)) {
    const fam = S.byKey.get(r.key);
    return openFamily(r.key, fam.faces.find((f) => f.path === path));
  }
  const fam = {
    key: 'loose:' + path, name: r.name, category: r.category, category_manual: false, collections: [],
    faces: r.faces.map((f) => ({ ...f, id: --looseId })), loose: true, dropped: !!dropped, dir: r.dir,
  };
  if (S.loose) S.byKey.delete(S.loose.key);
  S.loose = fam; S.byKey.set(fam.key, fam);
  await openFamily(fam.key);
}
async function openDropped(file) {
  const name = new TextEncoder().encode(file.name.replace(/[^A-Za-z0-9._ -]/g, '_').slice(-120));
  const data = new Uint8Array(await file.arrayBuffer());
  const body = new Uint8Array(1 + name.length + data.length);
  body[0] = name.length; body.set(name, 1); body.set(data, 1 + name.length);
  await openLoose(await invoke('open_dropped', body), true);
}
/* Resolves once a face can be drawn (or has failed, or after a few seconds). */
function whenLoaded(face) {
  return new Promise((done) => {
    const t0 = Date.now();
    (function tick() { if (F.loaded.has(face.id) || F.failed.has(face.id) || Date.now() - t0 > 6000) done(); else setTimeout(tick, 30); })();
  });
}
/* Fonts differ in how tall each part of the page is (number of styles, size
   of the samples, number of glyph tabs), so a plain scroll position lands
   somewhere else after a switch. Instead, the part of the page that lies on
   the middle of the view (waterfall, paragraph, terminal, glyphs ...) is put
   back exactly where it was. Returns the function that does that after the
   page is drawn again, or null at the top of the page. */
function pageAnchor() {
  const det = $('#detail'); if (det.hidden) return null;
  const v = det.getBoundingClientRect(), mid = v.top + v.height / 2;
  const parts = () => [...$$('#detail .dmain > *'), $('#glyphs')].filter(Boolean);
  const at = parts().findIndex((el) => { const r = el.getBoundingClientRect(); return r.top <= mid && r.bottom > mid; });
  if (at < 0) return null;
  // In the glyph section: the table itself once it has reached the middle, else the heading.
  const grid = $('#glyphs .gwrap'), useGrid = parts()[at].id === 'glyphs' && grid && grid.getBoundingClientRect().top <= mid;
  const pick = () => (useGrid && $('#glyphs .gwrap')) || parts()[at];
  const was = pick().getBoundingClientRect().top;
  return () => { const el = pick(); if (el) det.scrollTop += el.getBoundingClientRect().top - was; };
}
let wantedFace = null;
async function selectFace(face) {
  wantedFace = face;
  want(face); pump();
  // Switching style on a page that is already showing: keep the current
  // style on screen until the new one is ready, so nothing flashes in a
  // stand-in font. Arriving from the list: show the page straight away.
  const switching = !!D.info && !!D.face && D.face !== face && D.key === S.open && !$('#detail').hidden;
  if (switching) {
    $$('#detail [data-faceid]').forEach((b) => b.setAttribute('aria-pressed', +b.dataset.faceid === face.id));
    renderNames();
  } else {
    D.face = face; D.info = null; D.axes = {}; D.glyph = null;
    renderAll(); $('#detail').scrollTop = 0;
  }
  try {
    const [info] = await Promise.all([invoke('face_details', { path: face.path, index: face.index }), switching ? whenLoaded(face) : null]);
    if (wantedFace !== face || !S.open) return;
    D.face = face; D.axes = {}; D.glyph = null;
    D.info = info; D.blocks = blocksFor(info.ranges);
    for (const a of info.axes) D.axes[a.tag] = a.def;
    if (D.keepBlock != null) {
      // Another font: the same glyph tab if it has one, else its first.
      D.block = D.keepBlock === -1 ? -1 : Math.max(0, D.blocks.findIndex((b) => b.name === D.keepBlock));
      D.keepBlock = null;
    }
    D.block = clamp(D.block, -1, Math.max(0, D.blocks.length - 1));
    const cps = glyphCps();
    if (!cps.includes(D.cp)) D.cp = cps.includes(65) ? 65 : cps[0];
    const hold = pageAnchor();
    renderDetail(); loadGlyph();
    if (hold) hold();
  } catch (err) { showError(err); }
}
async function loadGlyph() {
  const face = D.face, cp = D.cp; if (cp == null) return;
  try { const g = await invoke('glyph_info', { path: face.path, index: face.index, cp }); if (D.face === face && D.cp === cp) { D.glyph = g; renderInspector(); } } catch (e) {}
}
/* Which characters of the sample text the font really has. The preview engine
   swaps between "é" and "e + combining accent" when the font holds only one of
   the two forms, so those count as drawn by the font and are marked as such.
   This reads the character map only: it cannot tell whether an accent lands
   in the right place, which is what the preview below it is for. */
function coverageHtml(info) {
  const has = (cp) => info.ranges.some(([a, b]) => cp >= a && cp <= b);
  const hex = (cp) => 'U+' + cp.toString(16).toUpperCase().padStart(4, '0');
  const isMark = (ch) => /\p{M}/u.test(ch);
  const show = (ch) => (isMark(ch) ? '\u25cc' + ch : ch);
  const rank = { own: 0, swap: 1, miss: 2 };
  const seen = new Map(); let base = '';
  for (const ch of sampleText()) {
    if (/[\s\p{Cc}]/u.test(ch)) { base = ''; continue; }
    const cp = ch.codePointAt(0);
    let state = 'miss', note = 'Not in this font. The preview shows a dash.';
    if (has(cp)) { state = 'own'; note = 'In this font.'; }
    else if (isMark(ch) && base) {
      const whole = Array.from((base + ch).normalize('NFC'));
      if (whole.length === 1 && has(whole[0].codePointAt(0))) { state = 'swap'; note = `Not in this font by itself, but after "${base}" the font's own ${whole[0]} (${hex(whole[0].codePointAt(0))}) is drawn.`; }
    } else {
      const parts = Array.from(ch.normalize('NFD'));
      if (parts.length > 1 && parts.every((p) => has(p.codePointAt(0)))) { state = 'swap'; note = `Not in this font as one character, but built from its ${parts.map((p) => show(p) + ' (' + hex(p.codePointAt(0)) + ')').join(' + ')}.`; }
    }
    if (!isMark(ch)) base = ch;
    const old = seen.get(cp);
    if (!old || rank[state] > rank[old.state]) seen.set(cp, { ch, cp, state, note });
  }
  const all = [...seen.values()]; if (!all.length) return '';
  const miss = all.filter((x) => x.state === 'miss'), swap = all.filter((x) => x.state === 'swap');
  const got = all.length - miss.length;
  const sum = miss.length ? `${got} of ${all.length} characters from the sample text are available in this font` : all.length === 1 ? 'The 1 character from the sample text is available in this font' : `All ${all.length} characters from the sample text are available in this font`;
  return `<div><h3 class="sec">Sample coverage <span class="covsum${miss.length ? ' miss' : ''}" title="This counts only the characters in the sample text above, not the whole language or script. Type other text to test other characters.">${sum}${swap.length ? ` · ${swap.length} drawn another way` : ''}</span></h3>
    <div class="cov">${all.map((x) => `<span class="${x.state}" title="${esc(x.note)} Click to select the character or its code."><b data-ch="${esc(x.ch)}">${esc(show(x.ch))}</b><code>${hex(x.cp)}</code></span>`).join('')}</div>
    ${miss.length || swap.length ? `<ul class="covnotes">${miss.length ? `<li class="miss">Missing characters are shown as a dash -</li>` : ''}${swap.map((x) => `<li><b>${esc(show(x.ch))}</b> ${hex(x.cp)}: ${esc(x.note)}</li>`).join('')}</ul>` : ''}</div>`;
}
/* A coverage tile grows under the mouse. A click keeps it large and selects
   what was clicked, the character or its code, ready for Ctrl+C. Escape or a
   click elsewhere lets it go. */
const covUnpin = () => { const p = $('.cov > span.pin'); if (p) { p.classList.remove('pin'); getSelection().removeAllRanges(); } return !!p; };
document.addEventListener('click', (e) => {
  const tile = e.target.closest('.cov > span');
  if (!tile || !tile.classList.contains('pin')) covUnpin();
  if (!tile) return;
  tile.classList.add('pin');
  const part = e.target.closest('b,code') || tile.querySelector('b');
  const r = document.createRange(); r.selectNodeContents(part);
  const sel = getSelection(); sel.removeAllRanges(); sel.addRange(r);
});
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && covUnpin()) { e.stopImmediatePropagation(); e.preventDefault(); } }, true);
/* A combining mark is shown on a dotted circle; copying gives the mark alone. */
document.addEventListener('copy', (e) => {
  const sel = getSelection(), b = sel.anchorNode && sel.anchorNode.parentElement && sel.anchorNode.parentElement.closest('.cov b[data-ch]') || (sel.anchorNode && sel.anchorNode.nodeType === 1 && sel.anchorNode.closest('.cov b[data-ch]'));
  if (b && String(sel) === b.textContent) { e.clipboardData.setData('text/plain', b.dataset.ch); e.preventDefault(); }
});
/* The characters of the selected tab; tab -1 is "All". */
const glyphCps = () => (D.block < 0 ? D.blocks.flatMap((b) => b.cps) : D.blocks[D.block] ? D.blocks[D.block].cps : []);
const blockNameOf = (cp) => { const b = D.blocks.find((x) => x.cps.includes(cp)); return b ? b.name : ''; };
function renderInspector() {
  const el = $('#insp'); if (!el || !D.info) return;
  const i = D.info, cp = D.cp;
  if (cp == null) { el.innerHTML = '<p class="note">This font maps no characters.</p>'; return; }
  // Accents and swashes often reach beyond the font's stated ascender and
  // descender, and some glyphs are very wide. Measure this one and make
  // room: shrink it if needed, and grow the box above and below.
  const pad = 22, W = 340, ch = String.fromCodePoint(cp);
  let size = 170, over = 0, under = 0;
  if (F.loaded.has(D.face.id)) {
    probe.font = `${size}px 'ff${D.face.id}'`;
    const m = probe.measureText(ch), wide = Math.max(m.width, m.actualBoundingBoxLeft + m.actualBoundingBoxRight);
    const fit = Math.min(1, (W - 40) / (wide || 1), 300 / ((m.actualBoundingBoxAscent + m.actualBoundingBoxDescent) || 1));
    size = Math.max(24, Math.floor(size * fit));
    over = m.actualBoundingBoxAscent * fit; under = m.actualBoundingBoxDescent * fit;
  }
  const k = size / i.units_per_em;
  const top = Math.max(i.ascender * k, over), base = pad + top, H = Math.round(base + Math.max(-i.descender * k, under) + pad);
  const ln = (y, label, color, dash) => `<line x1="0" x2="${W}" y1="${y}" y2="${y}" stroke="${color}" stroke-width="1" ${dash ? 'stroke-dasharray="4 4"' : ''}/><text x="8" y="${y - 4}" font-size="10" fill="${color}" font-family="Segoe UI,sans-serif">${label}</text>`;
  let svg = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Glyph with metric lines">` + ln(base - i.ascender * k, 'ascender ' + i.ascender, 'var(--faint)', 1);
  if (i.cap_height) svg += ln(base - i.cap_height * k, 'cap height ' + i.cap_height, '#7f9fd0', 1);
  if (i.x_height) svg += ln(base - i.x_height * k, 'x-height ' + i.x_height, 'var(--ok)', 1);
  svg += ln(base, 'baseline', 'var(--accent)', 0) + ln(base - i.descender * k, 'descender ' + i.descender, 'var(--faint)', 1);
  svg += `<text x="${W / 2}" y="${base}" text-anchor="middle" font-size="${size}" fill="var(--strong)" style="${dFont()};font-synthesis:none">${esc(ch)}</text></svg>`;
  const hex = cp.toString(16).toUpperCase().padStart(4, '0'), g = D.glyph;
  el.innerHTML = svg + `<div class="code"><button class="copycode" data-copycode="U+${hex}" title="Copy U+${hex} to the clipboard"><b>U+${hex}</b></button><span class="meta">${esc(blockNameOf(cp))}</span></div>
    <dl><dt>Glyph name</dt><dd class="mono">${g && g.name ? esc(g.name) : '—'}</dd><dt>Glyph ID</dt><dd>${g ? g.glyph_id : '—'}</dd>
    <dt>Advance width</dt><dd>${g && g.advance != null ? g.advance + ' units' : '—'}</dd><dt>Decimal</dt><dd>${cp}</dd><dt>HTML</dt><dd class="mono">&amp;#x${hex};</dd></dl>`;
}
document.addEventListener('click', (e) => {
  const b = e.target.closest('[data-copycode]'); if (!b) return;
  const text = b.dataset.copycode;
  copyText(text).then((ok) => toast(ok ? `Copied ${text} to the clipboard` : 'Could not copy to the clipboard'));
});
/* Selecting in the glyph table, the way file lists and spreadsheets do it:
   click selects one, Shift+click the range from the last plain or Ctrl
   click, Ctrl+click adds or removes one, Ctrl+Shift+click adds a range. */
function gridCps() { return $$('.ggrid [data-cp]').map((b) => +b.dataset.cp); }
function selectedText() { return gridCps().filter((cp) => D.sel.has(cp)).map((cp) => String.fromCodePoint(cp)).join(''); }
function paintGlyphSel() {
  for (const b of $$('.ggrid [data-cp]')) {
    const cp = +b.dataset.cp;
    b.setAttribute('aria-pressed', D.sel.has(cp)); b.classList.toggle('cur', cp === D.cp);
  }
  const g = $('#gsel');
  if (g) g.innerHTML = D.sel.size > 1 ? `${D.sel.size} selected <button class="btn sm" data-gcopy title="Copy the selected characters (Ctrl+C)">Copy</button><button class="btn sm" data-gclear title="Back to one glyph (Esc)">Clear</button>` : '';
}
function copyGlyphs() {
  const text = selectedText(), n = D.sel.size; if (!text) return;
  copyText(text).then((ok) => toast(!ok ? 'Could not copy to the clipboard' : n === 1 ? `Copied ${text} to the clipboard` : `Copied ${n} characters to the clipboard`));
}
function pickGlyph(cp, ctrl, shift) {
  const order = gridCps();
  const range = () => { const a = order.indexOf(D.anchor), z = order.indexOf(cp); return a < 0 ? [cp] : order.slice(Math.min(a, z), Math.max(a, z) + 1); };
  if (shift) { if (!ctrl) D.sel.clear(); range().forEach((x) => D.sel.add(x)); }
  else if (ctrl) { if (D.sel.has(cp) && D.sel.size > 1) D.sel.delete(cp); else D.sel.add(cp); D.anchor = cp; }
  else { D.sel = new Set([cp]); D.anchor = cp; }
  D.cp = cp; D.glyph = null;
  paintGlyphSel(); renderInspector(); copyGlyphs();
}
document.addEventListener('keydown', (e) => {
  if (!S.open || !$('#modal').hidden || !e.target.closest || !e.target.closest('.ggrid')) return;
  const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
  if (mod && k === 'a') { e.preventDefault(); D.sel = new Set(gridCps()); paintGlyphSel(); }
  else if (mod && k === 'c') { e.preventDefault(); copyGlyphs(); }
  else if (e.key === 'Escape' && D.sel.size > 1) { e.stopImmediatePropagation(); D.sel = new Set([D.cp]); D.anchor = D.cp; paintGlyphSel(); }
}, true);
function renderGlyphs() {
  const el = $('#glyphs'); if (!el) return;
  const i = D.info;
  if (!i) { el.innerHTML = '<p class="note">Reading the font file…</p>'; return; }
  const LIMIT = D.block < 0 ? 3000 : 1500, cps = glyphCps();
  // The selection lives in what is shown: other tabs and styles keep only
  // the selected characters they have.
  const shown = new Set(cps.slice(0, LIMIT));
  D.sel = new Set([...D.sel].filter((cp) => shown.has(cp)));
  if (!D.sel.size && shown.has(D.cp)) D.sel.add(D.cp);
  if (!shown.has(D.anchor)) D.anchor = D.cp;
  el.innerHTML = `<div class="ghead"><h2>Glyphs</h2><span class="meta">${i.glyphs.toLocaleString()} glyphs · ${i.codepoints.toLocaleString()} characters in ${D.blocks.length} Unicode block${D.blocks.length === 1 ? '' : 's'}</span><span class="spacer"></span><span class="gsel" id="gsel"></span></div>
    <div class="tabs" role="tablist"><button role="tab" aria-selected="${D.block < 0}" data-block="-1">All <small>${i.codepoints.toLocaleString()}</small></button>${D.blocks.map((x, n) => `<button role="tab" aria-selected="${n === D.block}" data-block="${n}">${esc(x.name)} <small>${x.cps.length}${x.size ? '/' + x.size : ''}</small></button>`).join('')}</div>
    <div class="gwrap"><div style="flex:999 1 480px;min-width:0"><div class="ggrid sample" style="${dFont()};font-size:${Math.round(24 * (F.fit.get(D.face.id) || { s: 1 }).s)}px">${cps.slice(0, LIMIT).map((cp) => `<button data-cp="${cp}" aria-pressed="${D.sel.has(cp)}"${cp === D.cp ? ' class="cur"' : ''} aria-label="U+${cp.toString(16).toUpperCase()}">${esc(String.fromCodePoint(cp))}</button>`).join('')}</div>
    ${cps.length > LIMIT ? `<p class="note">Showing the first ${LIMIT} of ${cps.length.toLocaleString()} characters${D.block < 0 ? '' : ' in this block'}.</p>` : ''}</div>
    <div class="box insp" id="insp"></div></div>`;
  renderInspector();
  paintGlyphSel();
  glyphRoom();
}
/* Below the top of the glyph table there is always a full page view of room. A font
   with only a few glyphs then still leaves room to scroll, so the table can
   stay where it was when coming from a font with many. */
function glyphRoom() {
  const el = $('#glyphs'), det = $('#detail'), grid = $('#glyphs .gwrap'); if (!el || det.hidden) return;
  // Counted from the table, which sits below the heading and the tabs.
  const above = grid ? grid.getBoundingClientRect().top - el.getBoundingClientRect().top : 0;
  el.style.minHeight = det.clientHeight + above + 'px';
}
new ResizeObserver(glyphRoom).observe($('#detail'));
/* What the font looks like in a terminal: a prompt, a file listing whose
   columns only line up in a monospaced font, look-alike characters, and a
   table drawn with box characters. Characters the font lacks fall back to
   the system's monospace font, as a terminal would do. */
function terminalPreview(face, axes, px, popped) {
  const lines = terminalLines();
  const vs = Object.entries(axes || {}).map(([t, v]) => `'${t}' ${v}`);
  const font = `font-family:'ff${face.id}','Cascadia Mono',Consolas,monospace` + (vs.length ? `;font-variation-settings:${vs.join(',')}` : '');
  const pre = `<pre class="sample${popped ? faceState(face) : ''}" data-face="${face.id}" style="${font};${fitBox(face, px, 1.25)}">${lines.join('\n')}</pre>`;
  if (popped) return pre;
  return `<div class="term themed"><div class="tbar"><i></i><i></i><i></i><span class="spacer"></span><select class="tpop" data-termtheme aria-label="Colour theme" title="Colour theme. Theme files go in the themes folder, which the popped-out terminal window can open.">${TermTheme.options(TermTheme.chosen().name)}</select><button class="tpop" data-popterm title="Open this terminal in its own window, which stays on top while you browse other fonts">Pop out</button></div>${pre}</div>`;
}

/* ---------- floating terminal: stays open while you browse ---------- */
/* It is a real, separate window where the app can make one (so it can sit
   anywhere on any screen), and a panel inside this window otherwise. */
const T = { open: false, windowed: false, key: null, face: null, axes: {}, size: clamp(+saved.termSize || 15, 9, 32) };
const termChannel = TAURI ? null : new BroadcastChannel('ff-terminal');
function sendToTerminalWindow() {
  const fam = T.key && S.byKey.get(T.key);
  if (!T.windowed || !fam || !T.face) return;
  const f = T.face, fit = F.fit.get(f.id);
  const msg = { name: `${fam.name} · ${f.variable ? 'Variable' : f.subfamily}`, path: f.path, index: f.index, loads: f.loads, axes: T.axes, scale: fit ? fit.s : 1 };
  if (TAURI) TAURI.event.emit('terminal-show', msg); else termChannel.postMessage({ type: 'show', msg });
}
async function popOutTerminal() {
  T.open = true;
  try {
    if (TAURI) await invoke('open_terminal_window');
    else if (!window.open('terminal.html', 'ff-terminal', 'width=680,height=440')) throw new Error('blocked');
    T.windowed = true;
  } catch (err) { T.windowed = false; toast('Could not open a separate window, so the terminal floats inside the app.'); }
}
function terminalWindowClosed() { T.windowed = false; closeTermPop(); }
if (TAURI) {
  TAURI.event.listen('terminal-ready', () => sendToTerminalWindow());
  TAURI.event.listen('terminal-closed', () => terminalWindowClosed());
} else {
  termChannel.onmessage = (e) => { if (e.data.type === 'ready') sendToTerminalWindow(); if (e.data.type === 'closed') terminalWindowClosed(); };
}
function showInTerminal(fam, face, axes) {
  T.key = fam.key; T.face = face; T.axes = axes || {};
  want(face); pump();
  renderTermPop();
}
/* The style a family shows in the terminal when picked from the list: its regular. */
function terminalPick(fam) {
  const x = picks(fam).r;
  return [x.face, x.face.variable && x.face.wght_min !== x.face.wght_max ? { wght: x.w } : {}];
}
function renderTermPop() {
  const el = $('#termPop');
  el.hidden = !T.open || T.windowed;
  if (!T.open) return;
  $$('#spacer .cur').forEach((r) => r.classList.remove('cur'));
  if (T.key) $$('#spacer [data-key]').forEach((r) => r.classList.toggle('cur', r.dataset.key === T.key));
  if (T.windowed) return sendToTerminalWindow();
  const fam = T.key && S.byKey.get(T.key);
  $('#termName').textContent = fam && T.face ? `${fam.name} · ${T.face.variable ? 'Variable' : T.face.subfamily}` : 'No font picked yet';
  $('#termSize').value = T.size;
  $('#termBody').innerHTML = fam && T.face ? terminalPreview(T.face, T.axes, T.size, true) : '<p class="tnote">Click a font in the list to try it here.</p>';
}
/* Colours every terminal preview in this window with the chosen theme. */
function applyTermTheme() { $$('.term').forEach((el) => TermTheme.apply(el)); $$('[data-termtheme]').forEach((el) => (el.value = TermTheme.chosen().name)); }
TermTheme.load(invoke).then(applyTermTheme);
TermTheme.onChange(applyTermTheme);
document.addEventListener('change', (e) => { if (e.target.matches('[data-termtheme]')) { TermTheme.choose(e.target.value); applyTermTheme(); } });
function closeTermPop() { T.open = false; renderTermPop(); $$('#spacer .cur').forEach((r) => r.classList.remove('cur')); }
$('#termPop').addEventListener('click', (e) => {
  if (e.target.closest('[data-termclose]')) return closeTermPop();
  if (e.target.closest('[data-termpage]') && T.key && S.byKey.has(T.key)) return openFamily(T.key, T.face).catch(showError);
});
document.addEventListener('change', (e) => { if (e.target.id === 'blockPick') setFilter({ block: e.target.value === '' ? null : +e.target.value }); });
$('#termSize').addEventListener('input', (e) => { T.size = +e.target.value; save(); renderTermPop(); });
/* Drag the floating terminal by its title bar. */
$('#termHead').addEventListener('pointerdown', (e) => {
  if (e.target.closest('button,input')) return;
  const el = $('#termPop'), r = el.getBoundingClientRect(), dx = e.clientX - r.left, dy = e.clientY - r.top;
  const move = (ev) => {
    el.style.left = clamp(ev.clientX - dx, 0, innerWidth - 80) + 'px';
    el.style.top = clamp(ev.clientY - dy, 0, innerHeight - 40) + 'px';
    el.style.right = 'auto'; el.style.bottom = 'auto';
  };
  const up = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', up); };
  addEventListener('pointermove', move); addEventListener('pointerup', up);
  e.preventDefault();
});
function renderDetail() {
  const fam = S.byKey.get(S.open); if (!fam) return;
  const el = $('#detail'), f = D.face, i = D.info, st = `style="${dFont()};text-transform:${tt()}"`, pend = faceState(f);
  el.classList.toggle('fontwait', !F.loaded.has(f.id) && !F.failed.has(f.id)); // hide text until its font is in
  const dir = f.path.replace(/[\\/][^\\/]*$/, ''), file = f.path.slice(dir.length + 1);
  const faces = pageFaces(fam);
  const linkify = (v) => (/^https?:\/\/\S+$/i.test(String(v).trim()) ? `<a href="#" data-url="${esc(String(v).trim())}">${esc(v)}</a>` : esc(v));
  const dl = (rows) => '<dl>' + rows.filter((r) => r[1] !== '' && r[1] != null).map((r) => `<dt>${esc(r[0])}</dt><dd>${linkify(r[1])}</dd>`).join('') + '</dl>';
  const WIDTHS = ['', 'Ultra-condensed', 'Extra-condensed', 'Condensed', 'Semi-condensed', 'Normal', 'Semi-expanded', 'Expanded', 'Extra-expanded', 'Ultra-expanded'];
  let info = '<p class="note">Reading the font file…</p>';
  if (i) {
    const checks = i.checks.slice();
    const fit = F.fit.get(f.id);
    if (fit && Math.abs(fit.s - 1) > 0.02) checks.push({ level: 'info', text: `Draws much ${fit.s < 1 ? 'larger' : 'smaller'} than its stated size (list previews show it at ${Math.round(fit.s * 100)}%).` });
    if (f.loads === 2 && !checks.some((c) => c.bit === 1)) checks.push({ level: 'bad', text: 'The file has structural errors that make the preview engine refuse it, so the preview uses a repaired copy. Windows itself is more forgiving.' });
    if (F.failed.has(f.id)) checks.push({ level: 'bad', text: f.loads === 3 ? 'The preview engine refuses this file, even after repair.' : 'The file could not be read just now.' });
    const covered = (c) => c.bit === LICENSE_BIT && !!fam.license;
    const open = checks.filter((c) => !covered(c));
    // The verdict is the family's, the same one the list shows, so the two
    // dots always agree. The reasons listed are this file's.
    const own = open.filter((c) => c.level !== 'info');
    const ownLevel = f.loads === 3 ? 'dead' : own.some((c) => c.level === 'bad') ? 'bad' : own.length ? 'warn' : 'ok';
    const level = fam.loose ? ownLevel : levelOf(fam);
    const rank = { ok: 0, unknown: 0, warn: 1, bad: 2, dead: 3 };
    if (!fam.loose && !fam.approved && rank[level] > rank[ownLevel]) checks.push({ level: 'info', text: 'This file is fine, but another file in the family is not. Look at the other styles.' });
    const verdict = level !== 'dead' && fam.approved ? 'Marked as OK by you' : LEVEL_TEXT[level];
    const manual = fam.loose ? '' : `<label class="lic"><span>License note</span><input id="licNote" value="${esc(fam.license || '')}" placeholder="e.g. Desktop license, 5 seats, order 12345" spellcheck="false"></label>
        <label class="lic"><span>Link (license or source page)</span><span class="linkrow"><input id="linkNote" value="${esc(fam.link || '')}" placeholder="https://…" spellcheck="false">${/^https?:\/\//i.test(fam.link || '') ? `<button class="btn" data-url="${esc(fam.link)}" type="button">Open</button>` : ''}</span></label>
        <div class="hbtns"><button class="btn" data-approve aria-pressed="${!!fam.approved}">${fam.approved ? 'Remove my OK' : 'Mark as OK'}</button>
        <button class="btn" data-websearch title="Search the web for this font's maker and license, to fill in the fields above"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>Search the web</button></div>`;
    info = `<section><h3 class="sec">Names</h3>
      <div class="health ${level}"><span class="hd ${level}"></span><b>${verdict}</b>${checks.length ? `<ul${fam.approved ? ' class="muted"' : ''}>${checks.map((c) => `<li class="${c.level === 'info' ? 'fyi' : c.level}${covered(c) ? ' covered' : ''}">${esc(c.text)}${covered(c) ? ' Covered by your license note.' : ''}</li>`).join('')}</ul>` : '<span class="meta">No naming, license or structure problems found in this file.</span>'}${manual}</div>
      ${dl(i.names)}</section>
      <section><h3 class="sec">Classification</h3>${dl([['Category', catsOf(fam).join(', ') + (fam.category_manual ? ' (set by you)' : '')], ['Weight class', i.weight + ' · ' + wname(i.weight)], ['Width class', i.width + ' · ' + WIDTHS[i.width]], ['Italic', i.italic ? 'Yes' : 'No'], ['Monospaced', i.mono_text], ['Scripts', (i.scripts || []).map((s) => (s.total ? `${s.name} · ${s.count.toLocaleString()} of ${s.total.toLocaleString()}` : s.name)).join('\n')], ['PANOSE', i.panose], ['Vendor ID', i.vendor], ['Variable axes', i.axes.map((a) => `${a.tag} ${a.min}–${a.max}`).join('\n')]])}</section>
      <section><h3 class="sec">Metrics</h3>${dl([['Units per em', i.units_per_em], ['Ascender', i.ascender], ['Descender', i.descender], ['Cap height', i.cap_height], ['x-height', i.x_height], ['Glyphs', i.glyphs.toLocaleString()], ['Characters', i.codepoints.toLocaleString()]])}</section>
      <section><h3 class="sec">File</h3>${dl([['Format', i.format], ['File', file], ['Size', fmtBytes(i.file_size)], ['Folder', fam.dropped ? '' : dir]])}</section>
      <section><h3 class="sec">OpenType features</h3><div class="feats">${i.features.length ? i.features.map((x) => `<code>${esc(x)}</code>`).join('') : '<span class="meta">None</span>'}</div></section>`;
  }
  el.innerHTML = `<div class="dhead" data-tauri-drag-region><button class="btn" data-back><svg viewBox="0 0 24 24"><path d="m15 18-6-6 6-6"/></svg>Library</button><span class="crumb" data-tauri-drag-region>${esc(fam.name)} / ${esc(f.variable ? (f.italic ? 'Variable Italic' : 'Variable') : f.subfamily)}</span><span class="spacer" data-tauri-drag-region></span>
      <button class="btn" data-popout title="Open this font in a window of its own"${!TAURI || fam.loose ? ' hidden' : ''}><svg viewBox="0 0 24 24"><path d="M14 4h6v6M20 4l-9 9M18 14v4.5A1.5 1.5 0 0 1 16.5 20h-11A1.5 1.5 0 0 1 4 18.5v-11A1.5 1.5 0 0 1 5.5 6H10"/></svg>Pop out</button>
      <button class="btn" data-reveal${fam.dropped ? ' hidden' : ''}><svg viewBox="0 0 24 24"><path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9v8.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z"/></svg>${REVEAL_LABEL}</button></div>
    <div class="hero"><h1 class="sample${pend}" data-face="${f.id}" ${st.replace('style="', `style="${fitBox(f, 64, 1.15)};`)}>${esc(fam.name)}</h1>
      <div class="hrow"><span class="k">Style</span>${faces.map((x) => `<button class="pill" data-faceid="${x.id}" aria-pressed="${x.id === f.id}">${esc(x.variable ? (x.italic ? 'Variable Italic' : 'Variable') : x.subfamily || wname(x.weight))}</button>`).join('')}</div>
      ${i && i.axes.length ? `<div class="hrow"><span class="k">Axes</span>${i.axes.map((a) => `<label class="axis"><code>${esc(a.tag)}</code><input type="range" data-axis="${esc(a.tag)}" min="${a.min}" max="${a.max}" step="${a.max - a.min > 20 ? 1 : 0.01}" value="${D.axes[a.tag]}"><output>${D.axes[a.tag]}</output></label>`).join('')}</div>` : ''}
      ${fam.loose ? '' : `<div class="hrow"><span class="k">Family</span><input id="famName" list="famList" value="${esc(fam.name)}" aria-label="Family this font belongs to" spellcheck="false"><datalist id="famList">${S.families.map((x) => `<option value="${esc(x.name)}">`).join('')}</datalist>
        <select id="famScope" aria-label="Which styles to move">${fam.faces.length > 1 ? `<option value="one">this style only</option><option value="all">all ${fam.faces.length} styles here</option>` : '<option value="all">this font</option>'}</select>
        <button class="btn" data-setfam title="Put it in the family named on the left. An existing name joins that family; a new name makes a family of its own.">Move</button>
        ${fam.faces.some((x) => x.manual) ? '<button class="btn" data-autofam title="Undo the moves made by hand for the styles shown here">Back to automatic</button><span class="meta">grouped by hand</span>' : ''}
        <button class="btn" data-sortfam title="Move this family's font files on disk into a folder named after the family">Move to family folder…</button></div>`}
      ${fam.loose ? `<div class="hrow"><span class="k">Library</span><span class="meta">${fam.dropped ? 'Dropped file, not in your library.' : 'Not in your library.'}</span>${fam.dropped ? '' : '<button class="btn" data-addloose>Add its folder to the library</button>'}</div>` : `
      <div class="hrow"><span class="k">Category</span><button class="chip" data-setcat="" aria-pressed="${!fam.category_manual}" title="Use the category read from the font">auto</button>${CATS.map((c) => `<button class="chip" data-setcat="${c}" aria-pressed="${catsOf(fam).includes(c)}" title="A font can be in more than one category: click to add or remove this one">${c}</button>`).join('')}<span class="meta">${fam.category_manual ? 'set by you' : 'read from the font'}</span></div>
      <div class="hrow"><span class="k">Collections</span>${shownCollections().map((c) => `<button class="chip${isHue(c.color) ? ' hue' : ''}"${hueAttr(c)} data-toggle="${c.id}" aria-pressed="${fam.collections.includes(c.id)}">${esc(c.name)}</button>`).join('') || '<span class="meta">No collections yet</span>'}</div>`}</div>
    <div class="dbody"><div class="dmain">
      <div class="box spec sample${pend}" data-face="${f.id}" style="${dFont()}"><div class="aa" style="${fitBox(f, 150, 1)}">Aa</div><div class="abc" style="${fitBox(f, 32, 1.6)}"><div>ABCDEFGHIJKLMNOPQRSTUVWXYZ</div><div>abcdefghijklmnopqrstuvwxyz</div><div>0123456789 !?&amp;@#%(){}[]</div></div></div>
      ${i ? coverageHtml(i) : ''}
      <div><h3 class="sec">Waterfall${scaledNote(f) ? ' <span style="text-transform:none;letter-spacing:0">' + scaledNote(f) + ', so the sizes on the left are nominal</span>' : ''}</h3>${[12, 16, 20, 24, 32, 48, 72, 96].map((n) => `<div class="wf"><span>${n}</span><div class="sample" ${st.replace('style="', `style="${fitBox(f, n, 1.3)};`)}>${esc(sampleText())}</div></div>`).join('')}</div>
      <div><div class="sechead"><h3 class="sec">Paragraph</h3><label class="sizer small"><span class="a1">A</span><input id="paraSize" type="range" min="8" max="64" value="${S.paraSize}" aria-label="Paragraph size"><span class="a2">A</span><output>${S.paraSize}</output></label></div><p class="para sample" id="para" style="${dFont()};${fitBox(f, S.paraSize, 1.55)}">Rack 3 holds the core switch, two patch panels and the DSP. Label every cable at both ends, keep 300 mm of service loop behind the display wall, and log serial numbers before the panels close. Checked by: _____ · Date: __/__/____ · Room 2.14 — 48 ports, 12 spare.</p></div>
      <div><h3 class="sec">Terminal</h3>${terminalPreview(f, D.axes, 15, false)}</div>
    </div><aside class="box info">${info}</aside></div>
    <div class="glyphs" id="glyphs"></div>`;
  renderGlyphs();
  applyTermTheme();
  if (T.open && !fam.loose) showInTerminal(fam, f, D.axes); // the floating terminal follows the page
}
function applyAxes() {
  const vs = Object.entries(D.axes).map(([t, v]) => `'${t}' ${v}`).join(',');
  $$('#detail .sample').forEach((el) => (el.style.fontVariationSettings = vs));
  renderInspector();
  if (T.open && T.face === D.face) { T.axes = D.axes; renderTermPop(); }
}

/* ---------- events ---------- */
const sc = $('#scroll');
let raf = 0;
sc.addEventListener('scroll', () => { if (!raf) raf = requestAnimationFrame(() => { raf = 0; renderRows(false); }); });
// The top bar wrapping onto a second line moves the list down; the A-Z strip follows it.
new ResizeObserver(() => { if (!S.open) { metrics(); renderRows(true); $('#alpha').style.top = sc.offsetTop + 8 + 'px'; } }).observe(sc);

sc.addEventListener('click', (e) => {
  if (e.target.closest('[data-addfolder]')) return addFolder().catch(showError);
  const row = e.target.closest('[data-key]'); if (!row) return;
  const key = row.dataset.key, un = e.target.closest('[data-untag]');
  if (un) return untagFamily(+un.dataset.untag, key).catch(showError);
  if (e.target.type === 'checkbox') return;
  // With the floating terminal open, clicking a font tries it there; its name still opens its page.
  if (T.open && !e.target.closest('[data-open]')) { const fam = S.byKey.get(key); if (fam) showInTerminal(fam, ...terminalPick(fam)); return; }
  return openFamily(key).catch(showError);
});
sc.addEventListener('change', (e) => {
  const row = e.target.closest('[data-key]'); if (!row || e.target.type !== 'checkbox') return;
  if (e.target.checked) S.checked.add(row.dataset.key); else S.checked.delete(row.dataset.key);
  if (!S.checked.size) S.hideOthers = false;
  if (S.hideOthers) { refilter(); renderStatus(); }
  renderBar(); metrics(); renderRows(true);
});
let dragKey = null;
sc.addEventListener('dragstart', (e) => {
  const row = e.target.closest('[data-key]'); if (!row) return;
  dragKey = row.dataset.key; e.dataTransfer.setData('text/plain', dragKey); e.dataTransfer.effectAllowed = 'copy';
  row.classList.add('drag'); document.body.classList.add('dragging');
  const n = S.checked.has(dragKey) ? S.checked.size : 1;
  $('#dropHint').textContent = n > 1 ? `Drop to tag ${n} checked fonts` : 'Drop on a collection to tag it';
});
document.addEventListener('dragend', () => {
  const moved = S.dragColl;
  dragKey = null; S.dragColl = null; document.body.classList.remove('dragging'); $$('.drag').forEach((x) => x.classList.remove('drag')); $$('.over').forEach((x) => x.classList.remove('over')); clearDropMark();
  $('#dropHint').textContent = 'Drag fonts onto a collection to tag them.';
  if (moved) renderSide();
});
const colls = $('#colls');
function clearDropMark() { $$('.above,.below', colls).forEach((x) => x.classList.remove('above', 'below')); }
/* Dragging a collection itself (own order only) moves it in the list. */
colls.addEventListener('dragstart', (e) => {
  const c = e.target.closest('[data-coll]'); if (!c || S.collSort !== 'custom') return;
  S.dragColl = +c.dataset.coll; e.dataTransfer.setData('text/plain', c.dataset.coll); e.dataTransfer.effectAllowed = 'move';
  c.classList.add('drag');
});
colls.addEventListener('dragover', (e) => {
  const c = e.target.closest('[data-coll]'); if (!c) return;
  if (S.dragColl) {
    e.preventDefault(); e.dataTransfer.dropEffect = 'move'; clearDropMark();
    if (+c.dataset.coll === S.dragColl) return;
    const r = c.getBoundingClientRect();
    c.classList.add(e.clientY > r.top + r.height / 2 ? 'below' : 'above');
    return;
  }
  if (!dragKey) return;
  e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; $$('.over').forEach((x) => x !== c && x.classList.remove('over')); c.classList.add('over');
});
colls.addEventListener('dragleave', (e) => { const c = e.target.closest('[data-coll]'); if (c && !c.contains(e.relatedTarget)) c.classList.remove('over', 'above', 'below'); });
colls.addEventListener('drop', (e) => {
  const c = e.target.closest('[data-coll]'); if (!c) return;
  if (S.dragColl) {
    e.preventDefault();
    const id = S.dragColl, after = c.classList.contains('below');
    S.dragColl = null; clearDropMark();
    if (+c.dataset.coll !== id) moveCollection(id, +c.dataset.coll, after).catch(showError);
    return;
  }
  if (!dragKey) return;
  e.preventDefault(); tagFamilies(+c.dataset.coll, dragKey).catch(showError);
});

$('#side').addEventListener('click', async (e) => {
  try {
    const t = e.target;
    let b;
    if ((b = t.closest('[data-toggle-sec]'))) { const k = b.dataset.toggleSec; S.collapsed[k] = !S.collapsed[k]; save(); return renderSide(); }
    if (t.closest('[data-rescanall]')) { S.folders.forEach((f) => S.scanning.add(f.id)); renderSide(); renderStatus(); await invoke('rescan', { folderId: null }); if (!TAURI) await reload(); return; }
    if ((b = t.closest('[data-rescan]'))) { const id = +b.dataset.rescan; S.scanning.add(id); renderSide(); renderStatus(); await invoke('rescan', { folderId: id }); if (!TAURI) await reload(); return; }
    if ((b = t.closest('[data-rmfolder]')) || (b = t.closest('[data-rmcoll]'))) {
      if (!b.classList.contains('sure')) { b.classList.add('sure'); b.textContent = 'remove?'; setTimeout(() => { if (b.isConnected) { b.classList.remove('sure'); b.textContent = '✕'; } }, 2500); return; }
      if (b.dataset.rmfolder) await invoke('remove_folder', { id: +b.dataset.rmfolder }); else await invoke('delete_collection', { id: +b.dataset.rmcoll });
      return reload();
    }
    if ((b = t.closest('[data-editcoll]'))) return collDialog(+b.dataset.editcoll);
    if (t.closest('[data-all]')) { S.colls.clear(); return setFilter({ cat: null, ftype: null, script: null, block: null, folder: null }); }
    if ((b = t.closest('[data-collmode]'))) {
      S.collMode = b.dataset.collmode; save();
      if (S.collMode === 'one' && S.colls.size > 1) { const keep = S.colls.has(S.lastColl) ? S.lastColl : [...S.colls][0]; S.colls.clear(); S.colls.add(keep); }
      return setFilter({});
    }
    if ((b = t.closest('[data-collsort]'))) { S.collSort = b.dataset.collsort; save(); renderSide(); if (S.open) renderDetail(); return; }
    if ((b = t.closest('[data-folder]'))) { const id = +b.dataset.folder; return setFilter({ folder: S.folder === id ? null : id }); }
    if (t.closest('[data-nocoll]')) { pickCollection(0, e.ctrlKey || e.metaKey); return setFilter({}); }
    if ((b = t.closest('[data-coll]'))) { pickCollection(+b.dataset.coll, e.ctrlKey || e.metaKey); return setFilter({}); }
    if ((b = t.closest('[data-cat]'))) return setFilter({ cat: S.cat === b.dataset.cat ? null : b.dataset.cat });
    if ((b = t.closest('[data-ftype]'))) return setFilter({ ftype: S.ftype === b.dataset.ftype ? null : b.dataset.ftype });
    if ((b = t.closest('[data-script]'))) return setFilter({ script: S.script === b.dataset.script ? null : b.dataset.script });
    if (t.closest('[data-morescripts]')) { S.allScripts = !S.allScripts; return renderSide(); }
  } catch (err) { showError(err); }
});
$('#side').addEventListener('keydown', async (e) => {
  const t = e.target;
  if (t.id === 'newColl') {
    if (e.key === 'Escape') { S.addingColl = false; return renderSide(); }
    if (e.key === 'Enter') t.blur();
  } else if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown') && t.matches('[data-coll]') && S.collSort === 'custom') {
    // Alt+arrow moves the focused collection, for those not using a mouse.
    e.preventDefault();
    const id = +t.dataset.coll, down = e.key === 'ArrowDown', other = S.collections[S.collections.findIndex((c) => c.id === id) + (down ? 1 : -1)];
    if (!other) return;
    const done = moveCollection(id, other.id, down);
    const el = $(`#colls [data-coll="${id}"]`); if (el) el.focus();
    await done.catch(showError);
  } else if ((e.key === 'Enter' || e.key === ' ') && t.matches('[role=button]')) { e.preventDefault(); t.click(); }
});
$('#side').addEventListener('focusout', async (e) => {
  const t = e.target, name = (t.value || '').trim();
  try {
    if (t.id === 'newColl' && S.addingColl) { S.addingColl = false; if (name) await invoke('create_collection', { name }); await reload(); }
  } catch (err) { showError(String(err).includes('UNIQUE') ? 'A collection with that name already exists' : err); renderSide(); }
});
$('#addColl').onclick = () => { S.collapsed.collections = false; S.addingColl = true; renderSide(); };
$('#addFolder').onclick = () => addFolder().catch(showError);
$('#sideToggle').onclick = $('#sideHide').onclick = () => { S.sideHidden = !S.sideHidden; save(); renderSide(); renderAlpha(); if (!S.open) relayout(true); };
$('#themeLight').onclick = () => { S.theme = 'light'; save(); renderBar(); };
$('#themeDark').onclick = () => { S.theme = 'dark'; save(); renderBar(); };

$('#q').addEventListener('input', (e) => { S.q = e.target.value; $('#qClear').hidden = !S.q; setFilter({}); });
function clearSearch() { S.q = ''; $('#q').value = ''; $('#qClear').hidden = true; setFilter({}); $('#q').focus(); }
$('#qClear').addEventListener('click', (e) => { e.preventDefault(); clearSearch(); });
$('#q').addEventListener('keydown', (e) => { if (e.key === 'Escape' && S.q) { e.stopPropagation(); clearSearch(); } });
$('#sample').value = S.sample;
loadMissing();
$('#sample').addEventListener('input', (e) => { S.sample = e.target.value; save(); missingSoon(); if (S.open) renderDetail(); else renderRows(true); });
$('#size').addEventListener('input', (e) => { S.size = +e.target.value; save(); $('#sizeVal').textContent = S.size; if (!S.open) relayout(true); });
$('#bar').addEventListener('click', (e) => {
  let b;
  if ((b = e.target.closest('[data-style]'))) { S.show[b.dataset.style] = !S.show[b.dataset.style]; save(); renderBar(); if (!S.open) relayout(true); }
  else if ((b = e.target.closest('[data-case]'))) { S.cs = b.dataset.case; save(); renderBar(); if (S.open) renderDetail(); else renderRows(true); }
  else if ((b = e.target.closest('[data-view]'))) { S.view = b.dataset.view; save(); setFilter({}); }
  else if ((b = e.target.closest('[data-health]'))) { const l = b.dataset.health; if (!S.health.delete(l)) S.health.add(l); setFilter({}); }
});
$('#cmpHide').onclick = () => { S.hideOthers = !S.hideOthers; refilter(); renderBar(); renderStatus(); relayout(false); };
$('#cmpSort').onclick = () => sortDialog();
$('#cmpMarry').onclick = () => marryDialog();
$('#cmpAll').onclick = () => { for (const f of S.rows) S.checked.add(f.key); renderBar(); renderStatus(); relayout(true); };
$('#cmpClear').onclick = () => { S.checked.clear(); S.hideOthers = false; refilter(); renderBar(); renderStatus(); relayout(true); };

const det = $('#detail');
det.addEventListener('click', async (e) => {
  try {
    let b;
    if (e.target.closest('[data-back]')) { S.open = null; return renderAll(); }
    if (e.target.closest('[data-popterm]')) { TermTheme.load(invoke).then(applyTermTheme); await popOutTerminal(); return showInTerminal(S.byKey.get(S.open), D.face, D.axes); }
    if (e.target.closest('[data-popout]')) return await invoke('popout', { key: S.open, face: D.face ? D.face.id : null });
    if (e.target.closest('[data-reveal]')) return await invoke('reveal', { path: D.face.path });
    if ((b = e.target.closest('[data-url]'))) { e.preventDefault(); return await openUrl(b.dataset.url); }
    if (e.target.closest('[data-websearch]')) {
      const fam = S.byKey.get(S.open), names = Object.fromEntries((D.info ? D.info.names : []).map((n) => [n[0], n[1]]));
      const who = (names.Manufacturer || names.Designer || '').split(/[,;(\n]/)[0].trim().slice(0, 60);
      const q = [`"${fam.name}"`, 'font', who && !/^https?:/i.test(who) ? `"${who}"` : '', 'license'].filter(Boolean).join(' ');
      return await openUrl('https://www.google.com/search?q=' + encodeURIComponent(q));
    }
    if (e.target.closest('[data-sortfam]')) return sortDialog([D.key]);
    if (e.target.closest('[data-setfam]') || e.target.closest('[data-autofam]')) {
      const fam = S.byKey.get(S.open), auto = !!e.target.closest('[data-autofam]');
      const name = auto ? null : $('#famName').value.trim();
      if (!auto && !name) return toast('Type the name of the family it belongs to');
      if (!auto && name === fam.name) return toast('It is already in that family');
      const ids = auto ? fam.faces.filter((x) => x.manual).map((x) => x.id) : $('#famScope').value === 'all' ? fam.faces.map((x) => x.id) : [D.face.id];
      const faceId = D.face.id;
      const key = await invoke('set_face_family', { ids, name });
      await reload();
      const now = S.families.find((x) => x.faces.some((y) => y.id === faceId)) || S.byKey.get(key);
      if (now) { toast(auto ? 'Back under automatic grouping' : `Moved to ${now.name}`); return openFamily(now.key, now.faces.find((y) => y.id === faceId)); }
      S.open = null; return renderAll();
    }
    if (e.target.closest('[data-approve]')) {
      const fam = S.byKey.get(S.open), approved = !fam.approved;
      await invoke('set_approved', { key: fam.key, approved }); fam.approved = approved;
      refilter(); renderStatus(); return renderDetail();
    }
    if (e.target.closest('[data-addloose]')) {
      const fam = S.byKey.get(S.open), id = await invoke('add_folder', { path: fam.dir });
      S.scanning.add(id); toast('Folder added to the library. Scanning…'); return await reload();
    }
    if ((b = e.target.closest('[data-faceid]'))) { const f = S.byKey.get(S.open).faces.find((x) => x.id === +b.dataset.faceid); return await selectFace(f); }
    if ((b = e.target.closest('[data-toggle]'))) {
      const id = +b.dataset.toggle, fam = S.byKey.get(S.open);
      if (fam.collections.includes(id)) return await untagFamily(id, fam.key);
      await invoke('tag', { collectionId: id, keys: [fam.key] }); fam.collections.push(id); renderSide(); return renderDetail();
    }
    if (e.target.closest('[data-gcopy]')) return copyGlyphs();
    if (e.target.closest('[data-gclear]')) { D.sel = new Set([D.cp]); D.anchor = D.cp; return paintGlyphSel(); }
    if ((b = e.target.closest('[data-block]'))) { D.block = +b.dataset.block; const cps = glyphCps(); if (!cps.includes(D.cp)) D.cp = cps[0]; D.glyph = null; renderGlyphs(); return loadGlyph(); }
    if ((b = e.target.closest('[data-cp]'))) {
      pickGlyph(+b.dataset.cp, e.ctrlKey || e.metaKey, e.shiftKey);
      return loadGlyph();
    }
  } catch (err) { showError(err); }
});
det.addEventListener('input', (e) => {
  if (e.target.id === 'paraSize') {
    S.paraSize = +e.target.value; save();
    e.target.parentElement.querySelector('output').textContent = S.paraSize;
    $('#para').style.cssText = `${dFont()};${fitBox(D.face, S.paraSize, 1.55)}`;
    return;
  }
  const a = e.target.dataset.axis; if (!a) return; D.axes[a] = +e.target.value; e.target.nextElementSibling.textContent = e.target.value; applyAxes(); });
det.addEventListener('change', async (e) => {
  if (e.target.id === 'linkNote') {
    const fam = S.byKey.get(S.open), link = e.target.value.trim();
    try { await invoke('set_link', { key: fam.key, link }); fam.link = link; renderDetail(); } catch (err) { showError(err); }
    return;
  }
  if (e.target.id === 'licNote') {
    const fam = S.byKey.get(S.open), license = e.target.value.trim();
    try { await invoke('set_license', { key: fam.key, license }); fam.license = license; refilter(); renderStatus(); renderDetail(); } catch (err) { showError(err); }
    return;
  }
});
/* Category chips on the font page: each click adds or removes one; "auto"
   goes back to what the font says. */
$('#detail').addEventListener('click', async (e) => {
  const b = e.target.closest('[data-setcat]'); if (!b) return;
  const fam = S.byKey.get(S.open); if (!fam) return;
  const c = b.dataset.setcat;
  let set = [];
  if (c === 'uncategorized') set = catsOf(fam).includes(c) && fam.category_manual ? [] : [c];
  else if (c) { set = catsOf(fam).filter((x) => x !== 'uncategorized'); set = set.includes(c) ? set.filter((x) => x !== c) : [...set, c]; }
  set = CATS.filter((x) => set.includes(x)); // none left: back to automatic
  try { await invoke('set_category', { key: fam.key, category: set.join(', ') || null }); await reload(); } catch (err) { showError(err); }
});
/* Font files dragged in from Explorer. */
const isFileDrag = (e) => !dragKey && e.dataTransfer && [...e.dataTransfer.types].includes('Files');
document.addEventListener('dragover', (e) => { if (isFileDrag(e)) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } });
document.addEventListener('drop', (e) => {
  if (!isFileDrag(e)) return;
  e.preventDefault();
  const file = [...e.dataTransfer.files].find((f) => /\.(ttf|otf|ttc|otc|woff2?|bdf)$/i.test(f.name));
  if (!file) return toast('Drop a font file: .ttf, .otf, .ttc, .otc, .woff, .woff2 or .bdf');
  openDropped(file).catch(showError);
});
/* The mouse's Back button returns from a font page to the library. */
document.addEventListener('mouseup', (e) => { if (e.button === 3) { e.preventDefault(); if (LBL.id != null) return labelBack(); if (S.open) { S.open = null; renderAll(); } } });
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !$('#modal').hidden) { if (!M.busy) closeModal(); return; } if (e.key === 'Escape' && S.open && !e.target.matches('input,select')) { S.open = null; renderAll(); } });

if (TAURI) {
  const win = TAURI.window.getCurrentWindow();
  // With "minimize to tray" on, the window goes to the tray instead of the taskbar.
  $('#winMin').onclick = () => (S.tray && !POP ? invoke('to_tray').catch(() => win.minimize()) : win.minimize());
  if (!POP) {
    const TRAY_NAME = /Mac/i.test(navigator.platform) ? 'menu bar' : 'system tray';
    if (S.tray) invoke('set_tray', { on: true }).catch(() => {});
    $('#settingsBtn').hidden = false;
    $('#settingsBtn').onclick = () => {
      const el = $('#modal'); el.hidden = false;
      el.innerHTML = `<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dlgT"><h2 id="dlgT">Settings</h2>
        <div class="setting"><span class="fplace"><b>Join the Discord</b><small>Ask questions, share what you made and follow what is coming next.</small><button class="btn" data-url="https://discord.gg/MPUnFzcdE7" style="margin-top:8px">Open Discord</button></span></div>
        <label class="setting"><input type="checkbox" id="setTray" ${S.tray ? 'checked' : ''}><span><b>Minimize to the ${TRAY_NAME}</b><small>Minimizing hides the window and leaves an icon in the ${TRAY_NAME}. Click the icon, or use its menu, to bring Font Fumbler back. Closing the window still quits.</small></span></label>
        <label class="setting"><input type="checkbox" id="setUpdates" ${S.updates ? 'checked' : ''}><span><b>Look for updates when Font Fumbler starts</b><small>Asks GitHub for the newest version number and offers the update in the left pane. Turn it off if a package manager (winget, AppManager and the like) keeps Font Fumbler up to date for you.</small></span></label>
        <div class="setting"><span class="fplace"><b>Text size in the left pane</b><small>Makes the folders, collections, categories and font names in the left pane smaller or larger. The pane grows with it.</small>
          <label class="sizer small"><span class="a1">A</span><input id="setSideZoom" type="range" min="85" max="150" step="5" value="${S.sideZoom}" aria-label="Text size in the left pane"><span class="a2">A</span><output>${S.sideZoom}%</output><button class="link" data-sidezoom-reset>Reset</button></label></span></div>
        <div class="setting"><span class="fplace"><b>My scripts</b><small>The writing systems you work in. They come first under Scripts in the left pane.</small><span class="chips" id="setScripts"></span></span></div>
        <div class="setting"><span class="fplace"><b>Fonts that cover several scripts</b><small>Many fonts cover more than one script: Latin with Greek and Cyrillic, or Kannada with basic Latin.</small>
          <label><input type="radio" name="scriptMode" value="each" ${S.scriptMode === 'each' ? 'checked' : ''}><span>List them under every script they cover</span></label>
          <label><input type="radio" name="scriptMode" value="main" ${S.scriptMode === 'main' ? 'checked' : ''}><span>List them under their main script only<small>The script the font is mainly made for. A Japanese font still counts under Kana and Han.</small></span></label></span></div>
        <div class="setting" id="setFumble"></div>
        <div class="dbtns"><button class="btn pri" data-close>Done</button></div></div>`;
      drawMyScripts();
      invoke('fumble_place').then(drawFumble).catch(showError);
    };
    /* A chip for every script in the library, and for those picked before. */
    const drawMyScripts = () => {
      const el = $('#setScripts'); if (!el) return;
      const have = new Set(S.myScripts);
      for (const f of S.families) for (const c of f.scripts || []) have.add(c);
      const list = [...have].sort((a, b) => scriptName(a).localeCompare(scriptName(b)));
      el.innerHTML = list.map((c) => `<button class="chip" data-myscript="${c}" aria-pressed="${S.myScripts.includes(c)}">${esc(scriptName(c))}</button>`).join('') || '<small>Scripts appear here once fonts are indexed.</small>';
    };
    /* Where the .fumble files are kept: next to the fonts, all in one folder, or nowhere. */
    let fplace = null;
    const drawFumble = (r) => {
      fplace = r;
      const el = $('#setFumble'); if (!el) return;
      const opt = (v, name, note) => `<label><input type="radio" name="fplace" value="${v}" ${r.kind === v ? 'checked' : ''}><span>${name}${note ? `<small>${note}</small>` : ''}</span></label>`;
      el.innerHTML = `<span class="fplace"><b>Where .fumble files are kept</b><small>They hold your collections, OK marks, license notes and hand-set categories. You are asked before they are taken out of the font folders.</small>
        ${opt('folders', 'In each font folder', 'They travel with the fonts and reach others who open the folder.')}
        ${opt('app', "In Font Fumbler's own folder", esc(r.app_dir))}
        ${opt('dir', 'In a folder of your choice', (r.dir ? esc(r.dir) + ' · ' : '') + `<button class="link" data-fdir>${r.dir ? 'Change…' : 'Choose…'}</button>`)}
        ${opt('off', 'Nowhere', 'No .fumble files are kept. Everything stays on this PC only.')}</span>`;
    };
    const setFumble = async (kind, pick) => {
      const was = fplace; if (!was) return;
      let dir = was.dir;
      if (kind === 'dir' && (pick || !dir)) {
        dir = await invoke('pick_folder').catch(() => null);
        if (!dir) return drawFumble(was);
      }
      try {
        const r = await invoke('set_fumble_place', { kind, dir });
        drawFumble(r);
        if (r.kind === was.kind && r.dir === was.dir) return; // cancelled in the warning
        const n = `${r.removed} .fumble file${r.removed === 1 ? '' : 's'}`;
        const msg = r.kind === 'off' ? `Removed ${n}` : r.kind === 'folders' ? '.fumble files are kept in the font folders again' : `.fumble files are now kept in ${r.kind === 'app' ? r.app_dir : r.dir}`;
        toast(msg + (r.failed.length ? `. The old file could not be removed for: ${r.failed.join(', ')}` : ''));
      } catch (err) { drawFumble(was); showError(err); }
    };
    const setSideZoom = (v) => {
      S.sideZoom = clamp(+v || 100, 85, 150); save(); applySideZoom();
      const r = $('#setSideZoom'); if (r) { r.value = S.sideZoom; r.parentElement.querySelector('output').textContent = S.sideZoom + '%'; }
    };
    $('#modal').addEventListener('input', (e) => { if (e.target.id === 'setSideZoom') setSideZoom(e.target.value); });
    $('#modal').addEventListener('click', (e) => { if (e.target.closest('[data-sidezoom-reset]')) { e.preventDefault(); setSideZoom(100); } });
    $('#modal').addEventListener('click', (e) => { const b = e.target.closest('[data-url]'); if (b) { e.preventDefault(); openUrl(b.dataset.url).catch(showError); } });
    $('#modal').addEventListener('click', (e) => { if (e.target.closest('[data-fdir]')) { e.preventDefault(); setFumble('dir', true); } });
    $('#modal').addEventListener('click', (e) => {
      const b = e.target.closest('[data-myscript]'); if (!b) return;
      e.preventDefault();
      const c = b.dataset.myscript, at = S.myScripts.indexOf(c);
      if (at < 0) S.myScripts.push(c); else S.myScripts.splice(at, 1);
      save(); drawMyScripts(); renderSide();
    });
    $('#modal').addEventListener('change', (e) => {
      if (e.target.name === 'scriptMode') { S.scriptMode = e.target.value; save(); refilter(); return renderAll(); }
      if (e.target.name === 'fplace') return setFumble(e.target.value, false);
      if (e.target.id === 'setUpdates') { S.updates = e.target.checked; save(); if (!S.updates) { $('#updBtn').hidden = true; verNote = 'Looking for updates is turned off'; showVer(); } else lookForUpdate(); return; }
      if (e.target.id !== 'setTray') return;
      const on = e.target.checked;
      invoke('set_tray', { on }).then(() => { S.tray = on; save(); }).catch((err) => { e.target.checked = S.tray; showError(err); });
    });
  }
  let appVer = '', verNote = '', lookForUpdate = () => {};
  // The version opens the list of changes; hovering it tells whether it is the newest.
  const showVer = () => { const b = $('#appVer'); b.hidden = !appVer; b.textContent = 'v' + appVer; b.title = (verNote ? verNote + '. ' : '') + 'Click to see what is new.'; };
  $('#appVer').onclick = () => {
    const el = $('#modal'); el.hidden = false;
    el.innerHTML = `<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="dlgT"><h2 id="dlgT">What's new</h2>
      ${(window.CHANGELOG || []).map((r) => `<section class="clog"><h3>Version ${esc(r.v)}${r.v === appVer ? '<small>· the one you have</small>' : ''}<small>${esc(r.date)}</small></h3><ul>${r.notes.map((n) => `<li>${esc(n)}</li>`).join('')}</ul></section>`).join('')}
      <div class="dbtns"><button class="btn pri" data-close>Close</button></div></div>`;
  };
  TAURI.app.getVersion().then((v) => { appVer = v; showVer(); }).catch(() => {});
  $('#winMax').onclick = () => win.toggleMaximize();
  $('#winClose').onclick = () => win.close();
  let lastReload = 0;
  TAURI.event.listen('open-file', (e) => openLoose(e.payload).catch(showError));
  TAURI.event.listen('fumble-error', (e) => toast(e.payload));
  /* Updates: a quiet look at startup; a button beside the version in the sidebar when there is one.
     The portable copy cannot install an update, so its button opens the download page. */
  if (!POP) {
    const upd = $('#updBtn');
    let updVer = '', portable = false;
    lookForUpdate = () => {
      if (!S.updates) { verNote = 'Looking for updates is turned off'; return showVer(); }
      Promise.all([invoke('check_update'), invoke('is_portable').catch(() => false)]).then(([v, p]) => {
        portable = p;
        if (!v) { verNote = "You're up to date"; return showVer(); }
        verNote = 'Version ' + v + ' is available'; showVer();
        updVer = v; upd.disabled = false; upd.hidden = !S.updates;
        upd.textContent = portable ? 'Get version ' + v : 'Update to ' + v;
        upd.title = portable ? 'Open the download page for version ' + v + '. Unpack the new portable zip over this folder.' : 'Download version ' + v + ', install it and restart Font Fumbler';
      }).catch(() => {}); // offline, or no release yet: say nothing
    };
    lookForUpdate();
    TAURI.event.listen('update-progress', (e) => { if (upd.disabled) upd.textContent = 'Downloading ' + e.payload + '%'; });
    upd.onclick = () => {
      if (portable) return openUrl('https://github.com/sIRwa2/Font-Fumbler/releases/latest');
      upd.disabled = true; upd.textContent = 'Downloading…';
      invoke('install_update').catch((err) => { upd.disabled = false; upd.textContent = 'Update to ' + updVer; showError(err); });
    };
  }
  TAURI.event.listen('scan-progress', (e) => {
    const p = e.payload; S.progress[p.folder_id] = p; S.scanning.add(p.folder_id);
    if (Date.now() - lastReload > 4000 && p.phase === 'reading' && p.done) { lastReload = Date.now(); reloadSoon(0); } else { renderSide(); renderStatus(); }
  });
  TAURI.event.listen('scan-done', (e) => {
    const p = e.payload; S.scanning.delete(p.folder_id); delete S.progress[p.folder_id];
    if (p.error) toast('Scan failed: ' + p.error);
    else if (p.summary.incomplete) toast('Folder could not be read completely: ' + p.summary.incomplete);
    else if (p.summary.read || p.summary.removed) toast(`Scan done: ${p.summary.read} read, ${p.summary.removed} removed` + (p.summary.failed ? `, ${p.summary.failed} unreadable` : ''));
    reloadSoon(50);
  });
} else {
  $('#winctl').hidden = true;
}
reload().then(async () => {
  if (POP) { const fam = S.byKey.get(POP.key); if (fam) await openFamily(POP.key, fam.faces.find((x) => x.id === POP.face)); return; }
  const p = TAURI && (await invoke('take_opened')); if (p) await openLoose(p); }).catch(showError);
