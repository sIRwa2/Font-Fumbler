'use strict';
/* The terminal preview in a window of its own. The main window tells it
   which font to show; this page fetches that font and draws the sample. */
const TAURI = window.__TAURI__;
const invoke = TAURI ? TAURI.core.invoke : async (cmd, args) => {
  const r = await fetch('/invoke/' + cmd, { method: 'POST', body: JSON.stringify(args || {}) });
  if (!r.ok) throw await r.text();
  return cmd === 'font_bytes' ? r.arrayBuffer() : r.json();
};
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
let size = Math.min(48, Math.max(9, +localStorage.getItem('ff-term-size') || 15));
let current = null, serial = 0;
const loaded = new Map(); // "path|index" -> font family name, or null when it cannot be loaded

async function fontFor(msg) {
  const key = msg.path + '|' + msg.index;
  if (loaded.has(key)) return loaded.get(key);
  const name = 'tf' + loaded.size;
  const args = { path: msg.path, index: msg.index };
  let face = null;
  // Same order as the main window: the file as it is, then a repaired copy.
  for (const repair of msg.loads === 2 ? [true] : [false, true]) {
    try { face = await new FontFace(name, await invoke('font_bytes', repair ? { ...args, repair: true } : args)).load(); break; } catch (e) { /* try the next way */ }
  }
  if (face) document.fonts.add(face);
  loaded.set(key, face ? name : null);
  return face ? name : null;
}
function draw(family) {
  const msg = current; if (!msg) return;
  const px = Math.round(size * (msg.scale || 1) * 10) / 10;
  const vs = Object.entries(msg.axes || {}).map(([t, v]) => `'${t}' ${v}`).join(',');
  const stack = (family ? `'${family}',` : '') + `'Cascadia Mono',Consolas,monospace`;
  $('#body').innerHTML = `<pre class="${family === undefined ? 'pending' : ''}" style="font-family:${stack};font-size:${px}px;line-height:${Math.round(size * 1.25)}px${vs ? ';font-variation-settings:' + vs : ''}">${terminalLines().join('\n')}</pre>`;
  $('#name').textContent = msg.name + (family === null ? ' (could not be loaded; system font shown)' : '');
}
async function show(msg) {
  current = msg;
  const mine = ++serial;
  $('#name').textContent = msg.name;
  document.title = msg.name + ' · terminal';
  if (TAURI) TAURI.window.getCurrentWindow().setTitle(document.title).catch(() => {});
  const key = msg.path + '|' + msg.index;
  if (!loaded.has(key)) draw(undefined); // dimmed, in the fallback font, while the real one loads
  const family = await fontFor(msg);
  if (mine === serial) draw(family);
}
/* ---------- colour themes ---------- */
async function loadThemes() {
  await TermTheme.load(invoke);
  $('#theme').innerHTML = TermTheme.options(TermTheme.chosen().name);
  TermTheme.apply(document.documentElement);
}
$('#theme').addEventListener('change', (e) => { TermTheme.choose(e.target.value); TermTheme.apply(document.documentElement); });
$('#themeDir').addEventListener('click', () => invoke('open_themes_folder').catch(() => {}));
$('#themeReload').addEventListener('click', () => loadThemes());
TermTheme.onChange(() => { $('#theme').value = TermTheme.chosen().name; TermTheme.apply(document.documentElement); });
addEventListener('focus', () => loadThemes()); // pick up files dropped in the folder meanwhile
loadThemes();

/* The window has no Windows title bar; this is its close button. */
$('#close').addEventListener('click', () => { if (TAURI) TAURI.window.getCurrentWindow().close(); else window.close(); });

$('#size').value = size;
$('#size').addEventListener('input', (e) => { size = +e.target.value; localStorage.setItem('ff-term-size', size); if (current) draw(loaded.get(current.path + '|' + current.index)); });

if (TAURI) {
  TAURI.event.listen('terminal-show', (e) => show(e.payload));
  TAURI.event.emit('terminal-ready');
} else {
  const ch = new BroadcastChannel('ff-terminal');
  ch.onmessage = (e) => { if (e.data.type === 'show') show(e.data.msg); };
  ch.postMessage({ type: 'ready' });
  addEventListener('pagehide', () => ch.postMessage({ type: 'closed' }));
}
