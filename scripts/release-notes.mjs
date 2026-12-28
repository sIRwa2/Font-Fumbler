// Prints the text for a GitHub release: what changed in that version (from
// ui/changelog.js) and which download is for which system.
//   node scripts/release-notes.mjs 0.2.5
import { readFileSync } from 'node:fs';

const version = process.argv[2];
const window = {};
new Function('window', readFileSync(new URL('../ui/changelog.js', import.meta.url), 'utf8'))(window);
const entry = (window.CHANGELOG || []).find((r) => r.v === version);

const out = [];
if (entry) out.push("## What's new", '', ...entry.notes.map((n) => '- ' + n), '');
out.push(
  '## Downloads',
  '',
  '| System | File |',
  '|---|---|',
  `| Windows | \`Font.Fumbler_${version}_x64-setup.exe\` |`,
  `| Windows, portable (no install) | \`Font.Fumbler_${version}_x64-portable.zip\` |`,
  `| macOS (Apple Silicon and Intel) | \`Font.Fumbler_${version}_universal.dmg\` |`,
  `| Linux, any distribution | \`Font.Fumbler_${version}_amd64.AppImage\` |`,
  `| Debian, Ubuntu, Mint | \`Font.Fumbler_${version}_amd64.deb\` |`,
  `| Fedora, openSUSE | \`Font.Fumbler-${version}-1.x86_64.rpm\` |`,
  '',
  'The other files are for the built-in updater and for AppImage update tools. `SHA256SUMS.txt` lists the checksums of the downloads.',
);
console.log(out.join('\n'));
