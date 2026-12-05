# Font Fumbler roadmap

Ideas that are parked, not promised. Roughly in the order they came up.

## Fixing badly named fonts

Some files (web-kit conversions, old fonts) carry wrong names: the style
glued into the family name, a symbol where the style name should be, every
weight reported as 400. The app already groups and labels these correctly
by itself. Three ways to go further, from safest to riskiest:

1. **Corrections stored in the app.** Edit a font's family, style and weight
   on its font page. Saved in the index on this PC; font files untouched.
   Covers the cases automatic grouping gets wrong.
2. **Export a corrected copy.** Write a fixed version of the file to a folder
   of your choice, leaving the original alone. Needed if the corrected names
   should show up in other programs.
3. **Overwrite the original file.** Parked on purpose: anything that uses the
   font by its current name loses it, a shared folder means that hits
   everyone, there is no undo without backups, and many font licences forbid
   modifying the files. Check the licence before doing 2 or 3.

## Fishy fonts

Done: a green / orange / red dot on every font in the list and on cards, a
three-dot colour filter in the toolbar, the reasons on the font page, and
"Mark as OK" plus a license note to green-light a font by hand.

Also done: fonts the preview cannot load are found by a background check
and have their own filter (the open dot).

Still open:

- Flag a family name shared by fonts of different origin as its own check.
- More checks: duplicate files of the same font, two different fonts
  claiming the same name, version older than another copy on the share.
- Optionally hide red fonts from the normal list.

## Sorting into family folders

Done: ticked fonts can be moved into one folder per family.

Still open:

- Take the files that belong with a font along (license texts, PDFs,
  read-me files in the same folder).
- Remove folders left empty by a move.
- Deal with duplicates: today an identical copy is reported and left where
  it is. Offer to gather duplicates in one place for review.
- A copy mode next to move, and an undo for the last sort.
- Sort everything listed (a collection, a category) without ticking.
- Sub-folders per collection or per category instead of only per family.

## The .fumble file

Done: collections, OK flags, license notes and hand-set categories are kept
in a `.fumble` file in each library folder.

Still open:

- Carry collection deletions and renames across PCs.
- Merge changes instead of "last save wins" when two people edit at once.
- Store the name corrections from "Fixing badly named fonts" here as well.

## Looking things up

Done: "Search the web" on the font page opens a search for the family, its
maker and "license"; the answer is typed into the License note and Link
fields by hand.

Still open:

- More fields to fill in by hand (maker, where it was bought, seats, expiry).
- A choice of search engine.
- Looking the font up automatically and suggesting what to fill in.

## Installed fonts

Done: a check mark on families installed on this PC.

Still open:

- Filter on installed / not installed.
- Tell an installed copy that differs from the one on the share (older
  version, different file).
- Mark per style, not only per family.

## Other

- More formats: other bitmap fonts (`.pcf`, `.fon`). Old Type 1 fonts are
  unlikely. (`.woff`, `.woff2` and `.bdf` are done.)
- A placeholder box (or blank) for characters a font does not have, instead
  of Windows quietly substituting another font.
- "Install for me": install a font for the current user from its page.
- Watch library folders for changes instead of scanning at start.
- A settings page (default sample text, preview colours, where the index
  lives).
- Remember a dropped font's original location. Windows does not hand it to
  the app today, so dropped files cannot offer "add its folder".
