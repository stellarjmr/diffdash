# diffdash

A read-only terminal dashboard for **how many lines changed** in a git repository: per file, per commit, per branch, per day, per directory and per author. Built for watching a coding agent edit a local repo — the working tree view refreshes every 2 seconds.

diffdash never stages, commits, or writes to the repository. It shells out to your installed `git`.

## Views

| Tab | Shows |
|---|---|
| **1 Changes** | Staged, unstaged and untracked files, each with `+added -deleted` and a bar scaled to the largest change, plus section subtotals. The title shows the total since HEAD (`git diff HEAD` plus untracked files), so a file that is both staged and unstaged is counted once. Untracked files are counted too (plain `git diff --stat` leaves them out). Refreshes every 2 s. |
| **2 Log** | Commit graph, one row per commit, with files changed and `+/-` per commit; the lower pane lists the selected commit's files, largest change first. |
| **3 Stats** | A GitHub-style heatmap of the lines changed per day over the last year. Below it, commits and `+/-` totals for the last 7 / 30 / 90 days or all history, broken down by day, top-level directory and author. |
| **4 Branches** | Every local branch, most recently committed first, with the commits it is ahead of and behind the current branch and the files and `+/-` lines it changed since the two forked (the range a pull request shows). The lower pane lists the selected branch's files, largest change first. Updates by itself when any branch moves, for example when an agent commits in its own worktree. |

## Requirements

- macOS on Apple Silicon for the prebuilt Homebrew package.
- `git` on your `PATH`. diffdash runs it for every view.

## Install with Homebrew

```bash
brew tap stellarjmr/tool
brew install stellarjmr/tool/diffdash
```

The formula installs a prebuilt macOS Apple Silicon binary from GitHub Releases. It does not build from source and does not require Rust.

## Build from source

```bash
cargo install --path .
```

## Run

```bash
diffdash              # current repository
diffdash ~/path/repo  # another repository
diffdash --once       # print all four views as plain text and exit (Log capped at 30 commits)
```

Options:

```
-n, --limit N     commits loaded in the Log tab (default 300)
-r, --range R     initial Stats range: 7d, 30d, 90d, all (default 30d)
    --graph G     symbols of the commit graph: auto, classic, detailed
                  (default auto: detailed in Ghostty and kitty, which draw
                  them themselves, and classic everywhere else)
    --once        print all four views as plain text and exit
                  (the Log section shows at most 30 commits)
-h, --help        show help
-V, --version     show version
```

Keys:

```
1 2 3 4 / Tab     switch tab
j k / arrows      move              g G   top / bottom
Ctrl-d Ctrl-u     page down / up
Enter             open in less: the selected file's diff (Changes), the commit (Log),
                  or everything the branch changed since its merge base (Branches)
t                 cycle Stats range
r                 refresh now
q / Esc           quit
```

Mouse:

```
click             switch tab, select a row, a Stats range or a heatmap day
double-click      open the row in less, like Enter
wheel             move, like j k
```

A day on the heatmap selects its row in By day, so a day with no commits in the range does nothing. diffdash asks the terminal for clicks and the wheel only, not for pointer motion. While it runs, the terminal selects text only with a modifier held as you drag, Shift in Ghostty. less gets the mouse back while it shows a diff, so the wheel scrolls it as before.

## Diffs

git paints a whole changed line red or green, so a changed comment looks just like changed code. diffdash asks git for plain text and colors the diff behind Enter itself: git's default colors, with comments faint. On a changed line a comment keeps the line's red or green, only dimmed, so the change still shows; on an unchanged line it is the plain text color, dimmed. A Python docstring counts as a comment, unless it began above the hunk: then the part in the hunk reads as code, because the quotes that close it cannot be told from quotes that open one.

diffdash knows the comments of about 70 languages and file types, by file name and extension: Rust, C, C++, Go, Java, Kotlin, Swift, C#, JavaScript, TypeScript, Python, shell, Ruby, Lua, SQL, Haskell, Fortran, TeX, CSS, HTML, Markdown, YAML, TOML, JSON, Makefile, Dockerfile, Nix and others. Other files look as git colors them. It also knows the strings of these languages, so that `"http://…"` or `"#"` does not read as a comment. Each hunk is read on its own, so one that starts inside a long block comment or string can be colored wrong until that ends. In C-style languages other than Rust and CSS, a hunk that starts with ` * ` lines is taken to be inside a `/** … */` block.

## How numbers are counted

- Line counts come from `git diff --numstat` and `git log --numstat`. Binary files show `bin` and add nothing to totals.
- Untracked files count every line as added; the count is cached per file and redone only when the file's size or mtime changes.
- Merge commits show `merge` in the Log tab. git reports no per-file stats for them, and Stats leaves them out.
- Stats group commits by commit date, the date `--since` filters on, so a rebased commit lands on the day it was rewritten. The Log tab shows the author date, like `git log`.
- The Stats heatmap shows the last 53 weeks whatever the range, or as many as the pane has room for: one column per week, Sunday on top, the current week on the right. It counts what the rest of Stats counts: every author's commits on HEAD, without merges, by commit date. `·` is a day with no commits. `░ ▒ ▓ █` each hold a quarter of the days with commits, by lines added plus deleted, the busiest being `█`, so one huge commit does not leave the other days looking empty. The shade is in the glyph because the UI uses only the terminal's palette colors. The day selected in By day is marked on the map, and its row there has the numbers.
- Log and Stats follow HEAD only. Other branches appear in the Branches tab, which compares each one with HEAD from their merge base, the same range as `git diff HEAD...branch`: `ahead` / `behind` come from `git rev-list --left-right --count HEAD...branch`, lines from `git diff --numstat <merge-base> branch`. Commits HEAD gained after the fork do not count against the branch.
- Branches counts committed work only. A branch checked out in another worktree is tagged `worktree`; its uncommitted changes are not included (run `diffdash <that worktree>` to see them). A branch that shares no history with HEAD shows `no common history`. Only local branches are listed, not remote-tracking ones.
- The 2 s poll also reads the branch tips (one `git for-each-ref`). Branches reloads when a tip or HEAD moves, and only branches whose tip or HEAD changed are recomputed.
- All git calls pass `--no-optional-locks` and `-c diff.autoRefreshIndex=false`, so the 2 s polling never rewrites `.git/index` or holds `.git/index.lock`, and cannot make a `git commit` running at the same time fail. The second setting is needed because `git diff` otherwise refreshes the index when a tracked file was rewritten with unchanged content, `--no-optional-locks` or not. That refresh is left to your own next git command.
- Diffs open in `less -R -+F`, colored by diffdash (see [Diffs](#diffs)). `-+F` overrides a `LESS=-F` setting, which would otherwise close short diffs at once.
- Colors come from the terminal's ANSI palette and the selection uses reverse video, so the UI follows light and dark themes.
- Panels have rounded corners, and the tab bar at the top and the key hints at the bottom sit in rounded boxes of their own. The active tab and Stats range are drawn as rounded pills using the Powerline half circles U+E0B6 and U+E0B4. Ghostty and kitty draw these glyphs themselves; other terminals need a Nerd Font or Powerline-patched font.
- The Log tab draws its own commit graph, one row per commit, with its lanes laid out the way lazygit lays out its graph. As in lazygit, the hash comes before the graph, so the hashes line up and each subject starts right after its own graph. A line keeps one color, blue, magenta or cyan, from the commit it leaves to the parent it reaches. In Ghostty and kitty (0.36.2 or later) the graph uses the git branch drawing symbols U+F5D0 to U+F60D, which those terminals draw themselves, without a font: a commit's circle joins its lines, and a merge is a filled circle. Elsewhere the graph is box drawing with `○` for a commit and `◎` for a merge. diffdash recognizes Ghostty and kitty by `TERM_PROGRAM`, and inside tmux, screen or zellij by `TERM` and the variables those terminals set in their shells. `--graph classic` or `--graph detailed` settles it, for example in a tmux session attached from another terminal, or in an older kitty. Output that is not a terminal, such as `--once` into a file, gets the classic symbols.
- In a narrow pane, the file lists make room in this order: the padding of the number columns, then the bar, then the path. A path that still does not fit loses whole directories from the left, so the file name stays visible (`…/auth/login.rs`); only a file name wider than the column is itself cut (`…ogin.rs`). A rename that does not fit shows just its new path after an arrow (`→ …/auth/login.rs`). The diff behind Enter and `--once` always show full paths.
- In a narrow pane, the Log tab's commit list gives up the padding of its columns, then the author, the date and the hash, in that order, to keep 24 cells of subject. The pane below still shows all three for the selected commit. The 24 cells are counted beside the widest graph, so every row keeps them.
- The Branches list favors branch names. In a narrow pane it gives up the padding of its columns, then the bar, then the words in `1 ahead 0 behind` (shown as `↑1 ↓0`), then the date. A name that still does not fit loses its tags (`worktree`, `no common history`) and then its start (`…/feature`). Below about 40 columns the ahead, behind and file counts go too, so that a name stays readable; `+` and `-` always stay. The pane below still shows the full name and counts for the selected branch, as far as its title fits.
- In a narrow pane, each Stats table gives up the padding of its number columns, then its bar, then the commit count, so that days and names stay readable; `+` and `-` are never cut. A day that still does not fit loses its year (`11-01`), and a name loses its end (`Christop…`). The box on top gives up the words `· range`, then the note, then the net count, each one whole, so the range pills stay visible and no total is cut in half.
- A day on the heatmap is always two cells wide, which makes about a square in a terminal, and a whole year takes 114 columns. In a narrower pane the oldest weeks go (50 weeks are left at 108 columns, 26 at 60), and the title says how many it shows and counts its totals for those only. In a wider pane the extra columns go between the months, so the map still reaches the edge. `--once` has no width to fit, so it prints the year at one cell per day. A terminal under 29 rows leaves the map out and keeps the tables.
- In a narrow pane, the tab bar keeps all four tabs. It gives up the `diffdash` badge, then the tab names, which leaves their numbers (the panel below names the current tab), and then shortens the repo and branch names. With too little room for both, only the branch name stays.
- A message that stands in for a list, such as the note on a merge commit or the error of a failed tab, wraps in a narrow pane, so its end stays readable.
- Panel titles give up whole pieces in a narrow pane, so a count is never cut in half. The Changes title loses `since HEAD`, then the file count. The title over a commit's files loses its counts, then shortens the author to keep the date. The title over a branch's files loses the merge base, then files and lines, then ahead and behind. A worktree path loses its start (`…/demo2-wt`).
- In a narrow pane, the bottom bar gives up key hints, whole and from the end, so that `loading…` and errors stay visible. An error starts with git's own words: `fatal: bad object HEAD (git diff --cached …)`.
