# Font Fumbler

A font viewer for Windows: point it at a (network) folder full of fonts, tag
families into collections, compare them, and inspect every detail of a font.

![Font Fumbler showing a list of fonts, each previewed with the same sample sentence](docs/GithubScreen_00.png)

## Download

Get the newest version from the
[releases page](https://github.com/sIRwa2/Font-Fumbler/releases/latest).
Under **Assets**, pick one file:

| You have | Download |
|---|---|
| **Windows** | `Font Fumbler_x.y.z_x64-setup.exe` |
| **Windows**, portable (no install) | `Font Fumbler_x.y.z_x64-portable.zip` |
| **macOS** (Apple Silicon or Intel) | `Font Fumbler_x.y.z_universal.dmg` |
| **Linux**, any distribution | `Font Fumbler_x.y.z_amd64.AppImage` |
| **Linux**, Debian / Ubuntu / Mint | `Font Fumbler_x.y.z_amd64.deb` |
| **Linux**, Fedora / openSUSE | `Font Fumbler-x.y.z-1.x86_64.rpm` |

After that the app keeps itself up to date: when a newer version is out, an
**Update to x.y.z** button appears at the bottom right. On Linux only the
AppImage can do this; with the `.deb` or `.rpm`, download the new file here.

The other files in the list are not for downloading by hand:

- **`.sig`**: a signature for the file of the same name. The app checks it
  before installing an update, so only genuine builds are accepted.
- **`.app.tar.gz`**: the macOS update package the app downloads itself.
- **`.zsync`**: lets AppImage update tools fetch only the changed parts.
- **`SHA256SUMS.txt`**: checksums of the downloads, to verify a file.
- **`latest.json`**: tells installed copies which version is the newest and
  where its files are.
- **Source code (zip / tar.gz)**: added by GitHub automatically; only useful
  for building the app yourself.

## The three commands

Run these in a terminal opened in the project folder (the one this file is
in).

### 1. `npm install`: once

Downloads the Tauri command-line tool into `node_modules\`. Only needed the
first time, or after deleting `node_modules`.

### 2. `npm run dev`: run it while working on it

Compiles the app in debug mode and opens it. The first run compiles
everything and takes a few minutes; later runs take seconds.

- Changes to the interface (`ui\`) show up after closing and reopening the
  app. No compile needed.
- Changes to the Rust code (`core\`, `src-tauri\`) are recompiled
  automatically and the app restarts.
- Stop it with Ctrl+C in the terminal, or just close the window.

### 3. `npm run build`: make the .exe

Builds the optimised, standalone program:

    target\release\font-fumbler.exe

That one file is the whole app. Copy it anywhere, pin it to the taskbar, or
put it on another PC. The interface is baked into the .exe at build time, so
rebuild after any change, including changes in `ui\`.

There is also `npm run installer`, which builds a setup program with a Start
menu entry and an uninstaller into `target\release\bundle\nsis\`.

### What you need installed

- **Rust** with the Microsoft C++ build tools (the usual `rustup` install).
- **Node.js**, only for the Tauri command-line tool.
- **WebView2 runtime**, which ships with Windows 10 and 11.

## Using the app

- **Add a font folder:** the + next to Library. The folder is scanned once;
  after that only new, changed and removed files are picked up, at every
  start and whenever you press rescan. Hover a folder for rescan and remove.
  Removing a folder only takes it out of the index; files are never touched.
- **Preview:** type your own sample text and set the size with the slider.
  The T R B I buttons each add a line per font: T is the family's lightest
  weight, R the regular, B always the heaviest, I the italic. The Aa / AA / aa
  switch sets the case.
- **Collections:** the + next to Collections makes one. Drag a font onto a
  collection to tag it; a font can be in any number of collections. Dragging
  a ticked font tags all ticked fonts at once. Hover a collection to rename
  or delete it. Deleting a collection never deletes fonts.
- **Compare:** hover a font and tick its checkbox, tick a few more, then
  press Hide others.
- **Card view:** the grid button top right. Cards show the first character of
  your sample text in upper and lower case.
- **Font page:** click a font. It shows every style in the family, sliders
  for variable-font axes, all name, classification, metric and file details,
  the OpenType features, and every glyph grouped by Unicode block. Click a
  glyph for its code, name and measurements. Esc goes back.
- **Open a single font file:** drag a font file from Explorer onto the
  window, or right-click a font file, choose Open with, and pick
  `font-fumbler.exe`. Its font page opens even if the file is not in a
  library folder. If the app is already running, the file opens in that
  window. The installer registers Font Fumbler in the Open with list for
  all supported font types.
- **Families:** fonts are grouped in two steps.
  - By name. Older fonts put the weight in the family name ("Foo Light",
    "Foo Black"); trailing weight and italic words are ignored, so those land
    in one family. Width words in the family name are kept, so "Foo
    Condensed" stays separate.
  - Then by who made them. Unrelated fonts sometimes share a family name.
    Within one name, fonts are compared on the telling words of their
    copyright, maker and designer texts. Same name and same origin: one
    family, whatever the styles are called ("Jungle" Bold, Clean and Ruff).
    A font from someone else becomes a family of its own under its full name
    ("Jungle LIFE"). A font with no such text has nothing to compare and
    stays with the main group.
- **Putting it right by hand:** the Family row on a font page. Type or pick
  a family name and press Move: an existing name joins that family, a new
  name makes a family of its own. Choose whether to move just the style you
  are looking at or all styles shown. "Back to automatic" undoes it. Moves
  are saved in the `.fumble` file, by the font's PostScript name, so they
  survive rescans and file moves and are shared with others.
- **Terminal preview:** the font page shows the font in a mock terminal: a
  file listing, look-alike characters and a box-drawn table. "Pop out" opens
  it in a window of its own that stays on top and can be moved anywhere,
  also to another screen. While it is open, clicking a font in the list
  shows that font in the terminal instead of opening its page (click the
  font's name to open the page). Closing the terminal window puts clicks
  back to normal.
- **Terminal colour themes:** the terminal has a theme list. Themes are
  Windows Terminal colour scheme files (`.json`): the ones in the
  `windowsterminal` folder of the iTerm2-Color-Schemes collection work as
  they are. Press "Themes folder" in the terminal window and drop the files
  there (`%APPDATA%\com.sirwa2.fontfumbler\themes`); they show up in the
  list when you return to the terminal window, or after its reload button.
  A file may hold one scheme, a list of schemes, or a Windows Terminal
  settings file with a `schemes` list. Colours a scheme leaves out fall back
  to the built-in theme.
- **Categories** are read from data inside each font, which is often missing
  or wrong. Set a family's category by hand on its font page.
- **Scripts:** the Scripts section in the left pane lists the writing
  systems your fonts cover (Kannada, Japanese, Hangul, Chinese Simplified
  and Traditional, Devanagari, Arabic, Urdu, Cyrillic, Greek and every
  other script in Unicode) and filters the list on one. While it does, the
  sample line is in that script, unless you typed your own. A script only
  counts when the font covers enough of it to set text; a stray π does not
  make a font Greek. In Settings, "My scripts" puts the ones you work in on
  top, and you choose whether a font that covers several scripts is listed
  under each or only under the one it is mainly made for.
- **Unicode blocks:** in the toolbar, right of the health dots, pick a block (Dingbats, Enclosed
  Alphanumerics, Mathematical Alphanumeric Symbols, ...) to see only the
  fonts that cover it; the sample line then shows that block's characters.
  A font covers a block when it has a quarter of its characters (200 is
  enough for the very large blocks).
- `ui/scripts.js` and `ui/blocks.js` are written from `core/src/scripts.rs`
  and `core/src/blocks.rs` by `cargo run -p ff-core --example scripts --
  ui`.
- **Font health:** every font gets a green, orange or red dot. Green: looks
  fine. Orange: worth a check (misleading names, no license text, web-kit
  conversion, incomplete alphabet). Red: has problems (structural errors
  that need a repaired copy to preview, characters that point at missing
  glyphs, composite glyphs with missing or broken parts). The three dots
  in the toolbar filter the list by colour; pick one or more. The top of the
  Names card on a font page gives the reasons. A font the preview engine
  refuses is shown from a repaired copy and marked "repaired for preview";
  the file itself is never changed. `cargo run -p ff-core --release
  --example check -- <file>` prints the checks in a terminal.
- **Fonts the preview cannot load:** the fourth, open dot in the toolbar
  filters on these. Whether a font loads is only known by trying, so after a
  scan the app quietly tries every font it has not tried before (the status
  bar shows "Checking previews") and remembers the result.
- **Installed fonts:** a white check mark after a family's name means a font
  with that family name is installed on this PC. The Windows font folders
  are read at every scan and rescan.
- **Jump by letter:** move the mouse to the right edge of the list, next to
  the scroll bar, and an A-Z strip appears. Click a letter to jump there.
- **Sidebar sections:** click Library, Collections or Categories to fold a
  section away.
- **Widths are one family:** a width word on the end of a family name
  ("Aspira XNar", "Arial Narrow", "Foo Extra Condensed") counts as a style,
  so all widths of a design share one row. The T/R/B/I lines show the width
  nearest to normal; the font page lists every width. Use the Family row on
  the font page to split one off again.
- **Marry families:** tick two or more families in the list and choose
  "Marry families…" to join them into one. Pick one of their names or type
  a new one. The app remembers the family *names*, so fonts with those
  names that are added later join too. It is stored in `.fumble` under
  `married`; "Back to automatic" on the font page undoes it.
- **Monospaced is measured:** fonts can claim to be monospaced without
  being so, or be monospaced without saying it. The app compares the widths
  of the glyphs instead: the printable basic Latin characters must share one
  width, and nearly all other glyphs that width or exactly double it. The
  monospace category follows the measurement, the font page shows the
  counts, and a mismatch between claim and measurement is a health check.
- **Collections filter:** the S / OR / AND switch under the Collections
  heading. S: one collection at a time. OR: fonts in any of the selected
  collections. AND: fonts in all of them. Ctrl+click adds a collection in
  any mode.
- **Green-lighting a font yourself:** on the font page, "Mark as OK" turns
  the family green whatever the checks say (the reasons stay listed). The
  License note field is for what you know about the license (seats, order
  number); filling it in settles the "no license text" check. The Link field
  holds the license or source page. "Search the web" opens a Google search
  for the family name, its maker and "license" in your browser, to find what
  to fill in. Web addresses in the Names card are clickable too.
- **Move to family folders:** tick fonts, then press "Move to family
  folders…" in the bar that appears. Pick a destination; each ticked family's
  files are moved into `Destination\Family name\`. Nothing is overwritten:
  a file whose name is already taken in its family folder stays where it is
  and is listed afterwards, with a note when it is an identical duplicate.
  Files that hold several families (.ttc collections) are skipped. Other
  files next to the fonts, such as license texts, are not moved, and emptied
  folders are left behind. If the destination is not inside a library
  folder, it is added to the library.
- **Odd-sized fonts:** a font that draws far larger or smaller than the size
  it claims is scaled to fit its line, and the row says "shown at 35%".

## Where things are kept

**The `.fumble` file.** Each library folder gets a `.fumble` file in its
root. It holds, for the fonts in that folder: your collections, the fonts
you marked as OK, license notes, links, categories set by hand and fonts
put in a family by hand. It is plain,
readable JSON. Because it sits with the fonts, it travels with the folder
and anyone who opens the folder in Font Fumbler gets the same collections
and approvals.

- It is read when the app starts and on every rescan, and what it says
  replaces what this PC had for the fonts in that folder.
- It is written right after every change you make.
- A collection only appears in the file while it has fonts in that folder.
  Deleting a collection on one PC does not delete it on another; there it is
  left empty and can be deleted by hand.
- If two people change things at the same moment, the last save wins.

**The index.** The scan results, plus a working copy of what is in the
`.fumble` files, live in one SQLite file on this PC:

    %APPDATA%\com.sirwa2.fontfumbler\font-index.db

Delete it to start over; collections and approvals come back from the
`.fumble` files at the next scan. Collections are stored by family name, so
they survive fonts being moved, renamed on disk or rescanned.

**What the app writes to the font folders:** the `.fumble` file, and the
files you move with "Move to family folders". Nothing else.

Preview settings (sample text, size, toggles, theme) are remembered
separately by the app window.

Supported files: `.ttf`, `.otf`, `.ttc`, `.otc`, `.woff`, `.woff2` and
`.bdf`. Not supported: old Type 1 fonts and other bitmap formats (`.fon`,
`.pcf`).

- `.woff` and `.woff2` are web fonts: a normal font in a compressed
  wrapper. They are unpacked in memory and then treated like any other font.
- `.bdf` is a bitmap font, made of pixels at one fixed size. For preview it
  is converted in memory to an outline font in which each pixel is a small
  square, so it stays blocky at every size. Its style name carries the pixel
  size ("Regular 16px"). Characters are assumed to be numbered in Unicode.

The files on disk are never converted or changed.

## How it is put together

| Folder       | What it is |
|--------------|------------|
| `core\`      | Rust library with no UI: reads font files, keeps the index, scans folders, reads and writes `.fumble`, sorts files. |
| `src-tauri\` | The Windows app shell: thin commands that call into `core`, window settings, icons. |
| `ui\`        | The interface: plain HTML, CSS and JavaScript, no build step. |
| `target\`    | Build output. Safe to delete; it is recreated by the next build. |

A scan lists the folder, then reads only files that are new or whose size or
modified time changed. Fonts removed from the share drop out of the index,
unless the folder could not be listed completely (share offline), in which
case nothing is removed.

## Trying parts on their own

Scanner only, against a real folder (prints a summary, writes a test index
in the current folder):

    cargo run -p ff-core --release --example scan -- "\\server\share\Fonts"

The interface in a normal browser, without building the app:

    cargo run -p ff-core --release --example devserver
    # then open http://localhost:1430

## What's next

Parked ideas are in `ROADMAP.md`.

## Releases for Windows, macOS and Linux

`.github/workflows/release.yml` lets GitHub build the app for all three
systems, so no download has to come from a private PC.

1. Set the new version number in `src-tauri/tauri.conf.json` (and, to keep
   them the same, in `src-tauri/Cargo.toml` and `package.json`) and commit.
2. Tag that commit with the same number and push the tag:

       git tag v0.2.0
       git push origin v0.2.0

   (Or start it by hand: Actions tab, "release", "Run workflow".)
3. After about 15 minutes a **draft** release holds the downloads: a Windows
   installer, a macOS disk image for Apple Silicon and Intel, and Linux
   `.deb`, `.rpm` and AppImage files. Check it and press "Publish release".

The macOS build is signed ad hoc, not with a paid Apple developer
certificate, so macOS asks its user to allow the app once under Privacy &
Security. Opening a font file with the app ("Open with") works on Windows
and Linux only for now.

## License

Font Fumbler is free software, © 2026 sIRwa2, released under the
[GNU General Public License, version 3](LICENSE). You may use, study, share
and change it; if you pass on a changed version, it has to be under the same
license, with its source code.

The name "Font Fumbler" and its logo are not part of that license. A changed
version that you distribute needs a name and logo of its own.
