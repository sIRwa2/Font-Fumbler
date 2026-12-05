/* Terminal colour themes, shared by the main window and the terminal window.
   Themes are Windows Terminal colour schemes read from the app's themes
   folder; the chosen one is remembered and applied as CSS variables. */
window.TermTheme = (function () {
  const BUILTIN = {
    name: 'Font Fumbler dark', background: '#0f1113', foreground: '#d7dbe0', cursorColor: '#d7dbe0',
    black: '#1a1d20', red: '#f08a8a', green: '#7fd88f', yellow: '#e6c46a', blue: '#7fb4f0', purple: '#c79bf0', cyan: '#6fd3d6', white: '#d7dbe0',
    brightBlack: '#5c636b', brightRed: '#ffa8a8', brightGreen: '#a3ecb0', brightYellow: '#f3d98e', brightBlue: '#a5cdf8', brightPurple: '#dcbcf8', brightCyan: '#98e4e6', brightWhite: '#ffffff',
  };
  const ANSI = ['black', 'red', 'green', 'yellow', 'blue', 'purple', 'cyan', 'white', 'brightBlack', 'brightRed', 'brightGreen', 'brightYellow', 'brightBlue', 'brightPurple', 'brightCyan', 'brightWhite'];
  const ok = (c) => typeof c === 'string' && /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(c);
  let themes = [BUILTIN];
  const KEY = 'ff-term-theme';
  return {
    ANSI,
    all: () => themes,
    /* Reads the themes folder. `invoke` must return parsed JSON for 'terminal_themes'. */
    async load(invoke) {
      try { const found = await invoke('terminal_themes'); themes = [BUILTIN].concat((found || []).filter((t) => t && t.name !== BUILTIN.name && ok(t.background) && ok(t.foreground))); } catch (e) { themes = [BUILTIN]; }
      return themes;
    },
    chosen: () => { let n = null; try { n = localStorage.getItem(KEY); } catch (e) {} return themes.find((t) => t.name === n) || BUILTIN; },
    choose(name) { try { localStorage.setItem(KEY, name); } catch (e) {} },
    /* Sets the theme's colours on an element; anything a theme leaves out falls back to the built-in. */
    apply(el, theme) {
      const t = theme || this.chosen(), pick = (k) => (ok(t[k]) ? t[k] : BUILTIN[k]);
      el.style.setProperty('--t-bg', pick('background'));
      el.style.setProperty('--t-fg', pick('foreground'));
      el.style.setProperty('--t-cursor', ok(t.cursorColor) ? t.cursorColor : pick('foreground'));
      ANSI.forEach((k, i) => el.style.setProperty('--t' + i, pick(k)));
    },
    options(selected) {
      const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
      return themes.map((t) => `<option value="${esc(t.name)}"${t.name === selected ? ' selected' : ''}>${esc(t.name)}</option>`).join('');
    },
    onChange(cb) { addEventListener('storage', (e) => { if (e.key === KEY) cb(); }); },
  };
})();
