/* What changed in each version, newest first. Shown when the version number
   in the left pane is clicked. Keep it short and in plain words: a few lines
   per release, about what someone using the app will notice. */
window.CHANGELOG = [
  { v: '0.2.5', date: '2026-12-25', notes: [
    'Scripts: the left pane lists the writing systems your fonts cover (Kannada, Japanese, Hangul, Chinese, Devanagari, Arabic, Cyrillic, Greek and every other script) and filters on one. The sample line follows the script.',
    'Unicode blocks: pick a block such as Dingbats or Enclosed Alphanumerics in the top bar to see only the fonts that cover it.',
    'Settings: choose your own scripts, how fonts that cover several scripts are listed, the text size of the left pane, minimizing to the tray, and where .fumble files are kept. There is a link to the Discord too.',
    'File types in the left pane, and a font can be in more than one category.',
    'Fonts with structural errors or broken composite glyphs now get the red "Has problems" dot.',
    'Every font is read once more after this update, so the first start takes a little longer.',
  ] },
  { v: '0.2.4', date: '2026-12-06', notes: [
    'Characters a font does not have now show as a dash, instead of being filled in by another font.',
    'Click the version number to see what is new. Hover it to see whether you are up to date.',
  ] },
  { v: '0.2.3', date: '2026-12-06', notes: [
    'Moving fonts to family folders: identical duplicates are summed up in one line and can be sent to the bin.',
    'Rescan everything from the "All fonts" row: hover it for the button.',
    'Folders with broken shortcuts in them no longer give a "could not be read completely" warning.',
  ] },
  { v: '0.2.2', date: '2026-12-06', notes: [
    'The bottom of the left pane stays in place while the rest scrolls, and shows the version.',
  ] },
  { v: '0.2.1', date: '2026-12-06', notes: [
    'Font Fumbler can update itself: when a new version is out, an update button appears at the bottom right.',
  ] },
  { v: '0.2.0', date: '2026-12-05', notes: [
    'Collections: drag them into your own order or sort A to Z, and give each its own colour and name font.',
    'Pop a font out into its own window.',
    'The left pane can be hidden, and "Select all" joins the compare bar.',
    'Builds for macOS and Linux.',
  ] },
  { v: '0.1.0', date: '2026-12-05', notes: [
    'First version: browse font folders, tag families into collections, compare fonts and inspect every detail.',
  ] },
];
