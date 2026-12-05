/* The sample text of the terminal preview, shared by the font page, the
   in-app floating terminal and the separate terminal window: a prompt, a
   file listing whose columns only line up in a monospaced font, look-alike
   characters, and a table drawn with box characters. Returns HTML lines. */
window.terminalLines = function () {
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const p = (cmd) => `<span class="tg">user@host</span>:<span class="tb">~/projects/fonts</span>$ ${esc(cmd)}`;
  return [
    p('ls -la'),
    'drwxr-xr-x  6 user user  4096 Dec  4 10:12 <span class="tb">core</span>',
    '-rw-r--r--  1 user user 18342 Dec  4 09:57 Cargo.lock',
    '-rwxr-xr-x  1 user user   912 Dec  2 22:26 <span class="tg">build.sh</span>',
    p('git status -sb'),
    '## main...origin/main [<span class="tg">ahead 2</span>]',
    ' <span class="tr">M</span> ui/app.js',
    '<span class="tr">??</span> ROADMAP.md',
    p('echo "0O 1lI| {}[]() <=> != -> => ~ ` \' @#$%^&*"'),
    esc('0O 1lI| {}[]() <=> != -> => ~ ` \' @#$%^&*'),
    '┌──────────┬─────────┐',
    '│ step     │ result  │',
    '├──────────┼─────────┤',
    '│ scan     │ <span class="tg">✔ done</span>  │',
    '│ preview  │ <span class="ty">… 42 %</span>  │',
    '└──────────┴─────────┘',
    [0, 1, 2, 3, 4, 5, 6, 7].map((n) => `<span class="c${n}">██</span>`).join('') + '  ' + [8, 9, 10, 11, 12, 13, 14, 15].map((n) => `<span class="c${n}">██</span>`).join(''),
    p('') + '<span class="tcur"></span>',
  ];
};
