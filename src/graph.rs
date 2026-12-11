//! The commit graph of the Log tab: one row per commit, with lines from each commit
//! to its parents laid out in lanes.
//!
//! The lanes follow the rules of lazygit's commit graph: a commit sits in the lane of
//! the first line that leads to it, a merge sends each other parent to the first free
//! lane, and a line that passes a commit moves left into lanes that came free. A line
//! keeps one color from start to end. The line to a first parent carries on the color
//! of its commit, and the line to another parent takes the color of the lane it goes
//! down in.
//!
//! Two sets of symbols draw the graph. `Detailed` is the git branch drawing symbols
//! U+F5D0 to U+F60D that kitty introduced, which kitty and Ghostty draw themselves:
//! they show where a line meets a commit's circle and where lines fork and join.
//! The terminal draws them, so they need no font. `Classic` is box drawing with
//! `○` for a commit and `◎` for a merge, as lazygit draws its graph in other
//! terminals.

use std::cmp::Ordering;
use std::io::IsTerminal;

use crate::git::Commit;

/// Lane colors. A cell's colors are indexes below this, which the caller maps to
/// palette colors.
pub const COLORS: usize = 3;

/// How a line runs through the top or bottom edge of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edge {
    #[default]
    None,
    /// On to the opposite edge, or into the commit.
    Straight,
    /// Bends towards the left edge.
    Left,
    /// Bends towards the right edge.
    Right,
}

impl Edge {
    /// The course through an edge of the cell in `lane` of a line whose other end
    /// is in lane `other`.
    fn toward(lane: usize, other: usize) -> Edge {
        match other.cmp(&lane) {
            Ordering::Less => Edge::Left,
            Ordering::Equal => Edge::Straight,
            Ordering::Greater => Edge::Right,
        }
    }
}

/// One lane of one row. On screen it takes two cells: the lane, and the gap to its
/// right, which only a horizontal line fills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub up: Edge,
    pub down: Edge,
    /// A line touches the left edge.
    pub left: bool,
    /// A line leaves through the right edge, across the gap.
    pub right: bool,
    /// A line passes from the left edge to the right edge.
    pub across: bool,
    /// The row's commit is in this lane: `Some(true)` for a merge.
    pub commit: Option<bool>,
    /// Lane colors, below [`COLORS`]: of the cell, and of its gap.
    pub color: usize,
    pub gap_color: usize,
}

/// The cells of one row, lane 0 first.
pub type Row = Vec<Cell>;

/// Cells a row takes on screen: two a lane, less the gap after the last lane, which
/// no line ever crosses.
pub fn width(row: &[Cell]) -> usize {
    (row.len() * 2).saturating_sub(1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Comes from above and ends at the row's commit.
    Ends,
    /// Starts at the row's commit and goes on below.
    Starts,
    /// Comes from above and goes on below.
    Passes,
}

/// A line within one row: in lane `from` at the top edge and in lane `to` at the
/// bottom. A line that ends at the commit has the commit's lane as `to`, and one that
/// starts there has it as `from`.
#[derive(Clone, Copy, Debug)]
struct Track<'a> {
    kind: Kind,
    from: usize,
    to: usize,
    /// The commit the line is going to.
    target: &'a str,
    color: usize,
}

/// A line leaving the bottom of a row: its lane, the commit it is going to, and its
/// color.
type Open<'a> = (usize, &'a str, usize);

/// The rows of `commits`, which must come children first, as `git log` lists them.
/// A parent that is not in the list gets a line that runs off the bottom.
pub fn layout(commits: &[Commit]) -> Vec<Row> {
    let mut open: Vec<Open> = Vec::new();
    let mut rows = Vec::with_capacity(commits.len());
    for c in commits {
        let (pos, color, tracks) = place(&open, c);
        rows.push(draw(&tracks, pos, color, c.parents.len() > 1));
        open = tracks.iter().filter(|t| t.kind != Kind::Ends).map(|t| (t.to, t.target, t.color)).collect();
        open.sort_unstable_by_key(|o| o.0);
        debug_assert!(open.windows(2).all(|w| w[0].0 < w[1].0), "two lines in one lane: {open:?}");
    }
    rows
}

/// Lanes of one row that lines have used, as they are placed.
#[derive(Default)]
struct Used(Vec<bool>);

impl Used {
    fn has(&self, lane: usize) -> bool {
        self.0.get(lane).copied().unwrap_or(false)
    }
    fn add(&mut self, lane: usize) {
        if lane >= self.0.len() {
            self.0.resize(lane + 1, false);
        }
        self.0[lane] = true;
    }
}

/// Places the row of `c` under the lines in `open`, which are sorted by lane: the
/// lane and color of the commit, and every line through the row.
fn place<'a>(open: &[Open<'a>], c: &'a Commit) -> (usize, usize, Vec<Track<'a>>) {
    let here = open.iter().find(|o| o.1 == c.hash);
    // A commit no line leads to, such as the first one, gets a lane on the right.
    let pos = here.map_or_else(|| open.last().map_or(0, |o| o.0 + 1), |o| o.0);
    let color = here.map_or(pos % COLORS, |o| o.2);
    // Lanes where a line reaches the bottom of the row, and lanes a line runs
    // through. The commit's own lane is both, for the line to its first parent.
    let (mut taken, mut crossed) = (Used::default(), Used::default());
    taken.add(pos);
    crossed.add(pos);
    let run = |from: usize, to: usize, taken: &mut Used, crossed: &mut Used| {
        (from.min(to)..=from.max(to)).for_each(|l| crossed.add(l));
        taken.add(to);
    };

    let mut tracks = Vec::with_capacity(open.len() + c.parents.len());
    if let Some(first) = c.parents.first() {
        tracks.push(Track { kind: Kind::Starts, from: pos, to: pos, target: first, color });
    }
    // In lane order: lines to the commit end at it, and lines left of it move left
    // into the first lane that no line runs through yet.
    for &(lane, target, color) in open {
        if target == c.hash {
            tracks.push(Track { kind: Kind::Ends, from: lane, to: pos, target, color });
            run(lane, pos, &mut taken, &mut crossed);
        } else if lane < pos {
            let to = (0..).find(|&l| !crossed.has(l)).unwrap_or(lane);
            tracks.push(Track { kind: Kind::Passes, from: lane, to, target, color });
            run(lane, to, &mut taken, &mut crossed);
        }
    }
    // A merge sends each other parent to the first lane where no line reaches the
    // bottom and no passing line comes down from above.
    let passing = |l: usize| open.iter().any(|o| o.0 == l && o.1 != c.hash);
    for p in c.parents.iter().skip(1) {
        let to = (0..).find(|&l| !taken.has(l) && !passing(l)).unwrap_or(pos);
        tracks.push(Track { kind: Kind::Starts, from: pos, to, target: p, color: to % COLORS });
        taken.add(to);
    }
    // Lines right of the commit go on, moving left as long as their own lane and
    // the next one are free.
    for &(lane, target, color) in open.iter().filter(|o| o.0 > pos && o.1 != c.hash) {
        let free = |l: usize| !taken.has(l) && !crossed.has(l);
        let mut to = lane;
        if free(lane) {
            while to - 1 > pos && free(to - 1) {
                to -= 1;
            }
        }
        tracks.push(Track { kind: Kind::Passes, from: lane, to, target, color });
        run(lane, to, &mut taken, &mut crossed);
    }
    (pos, color, tracks)
}

/// The cells of a row whose commit is in lane `pos`, with the color `color`.
fn draw(tracks: &[Track], pos: usize, color: usize, merge: bool) -> Row {
    let lanes = tracks.iter().map(|t| t.from.max(t.to) + 1).fold(pos + 1, usize::max);
    let mut cells = vec![Cell::default(); lanes];
    // Colors as lines claim them, the first claim winning: of the vertical part of a
    // cell, of a horizontal line through it, and of its gap. A vertical line comes
    // before one that crosses it, so the crossing shows only in the gaps beside it.
    let (mut vertical, mut horizontal, mut gap) = (vec![None; lanes], vec![None; lanes], vec![None; lanes]);
    // The commit's own lines go first, so the gap beside a merge takes the color of
    // the line it sends to its other parent.
    let ordered = tracks.iter().filter(|t| t.kind == Kind::Starts).chain(tracks.iter().filter(|t| t.kind != Kind::Starts));
    for t in ordered {
        if t.kind != Kind::Starts {
            cells[t.from].up = Edge::toward(t.from, t.to);
            if t.from != pos {
                vertical[t.from].get_or_insert(t.color);
            }
        }
        if t.kind != Kind::Ends {
            cells[t.to].down = Edge::toward(t.to, t.from);
            if t.to != pos {
                vertical[t.to].get_or_insert(t.color);
            }
        }
        let (l, r) = (t.from.min(t.to), t.from.max(t.to));
        if l < r {
            cells[l].right = true;
            gap[l].get_or_insert(t.color);
            for k in l + 1..r {
                let cell = &mut cells[k];
                (cell.left, cell.right, cell.across) = (true, true, true);
                horizontal[k].get_or_insert(t.color);
                gap[k].get_or_insert(t.color);
            }
            cells[r].left = true;
            horizontal[r].get_or_insert(t.color);
        }
    }
    for (k, cell) in cells.iter_mut().enumerate() {
        cell.color = vertical[k].or(horizontal[k]).unwrap_or(color);
        cell.gap_color = gap[k].unwrap_or(color);
    }
    cells[pos].commit = Some(merge);
    cells[pos].color = color;
    cells
}

/// Which glyphs draw the graph. See the module documentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbols {
    Classic,
    Detailed,
}

/// The horizontal line of the branch drawing symbols.
const ACROSS: char = '\u{f5d0}';

/// The edges a commit's lines leave by (up, down, left, right), in the order of the
/// branch drawing symbols for commits. Entry `i` is the merge symbol (a filled
/// circle) U+F5EE + 2i, and the symbol of any other commit (a hollow circle) is the
/// one after it.
const COMMIT_EDGES: [(bool, bool, bool, bool); 16] = [
    (false, false, false, false),
    (false, false, false, true),
    (false, false, true, false),
    (false, false, true, true),
    (false, true, false, false),
    (true, false, false, false),
    (true, true, false, false),
    (false, true, false, true),
    (false, true, true, false),
    (true, false, false, true),
    (true, false, true, false),
    (true, true, false, true),
    (true, true, true, false),
    (false, true, true, true),
    (true, false, true, true),
    (true, true, true, true),
];

/// Branch drawing symbols for a cell without the commit, by the course of its lines
/// through the top and bottom edges and whether a line passes from side to side.
/// A line that passes behind a vertical one shows only in the gaps beside it.
const LINES: [(Edge, Edge, bool, char); 18] = {
    use Edge::{Left as L, None as N, Right as R, Straight as S};
    [
        (N, N, false, ' '),
        (N, N, true, ACROSS),
        (S, S, false, '\u{f5d1}'),       // │
        (S, S, true, '\u{f5d1}'),        // │
        (L, N, false, '\u{f5d9}'),       // ╯
        (R, N, false, '\u{f5d8}'),       // ╰
        (N, L, false, '\u{f5d7}'),       // ╮
        (N, R, false, '\u{f5d6}'),       // ╭
        (L, N, true, '\u{f5e3}'),        // ╯ on ─
        (R, N, true, '\u{f5e4}'),        // ╰ on ─
        (N, L, true, '\u{f5e0}'),        // ╮ on ─
        (N, R, true, '\u{f5e1}'),        // ╭ on ─
        (L, L, false, '\u{f5df}'),       // ╯ and ╮
        (R, R, false, '\u{f5dc}'),       // ╰ and ╭
        (L, L, true, '\u{f5e8}'),        // ╯ and ╮ on ─
        (R, R, true, '\u{f5e9}'),        // ╰ and ╭ on ─
        (L, R, true, '\u{f5ec}'),        // ╯ and ╭ on ─
        (R, L, true, '\u{f5ed}'),        // ╰ and ╮ on ─
    ]
};

impl Cell {
    /// The glyphs of the lane and of the gap to its right.
    pub fn glyphs(&self, symbols: Symbols) -> (char, char) {
        let gap = match (self.right, symbols) {
            (false, _) => ' ',
            (true, Symbols::Classic) => '─',
            (true, Symbols::Detailed) => ACROSS,
        };
        let (up, down) = (self.up != Edge::None, self.down != Edge::None);
        let lane = match (self.commit, symbols) {
            (Some(merge), Symbols::Classic) => {
                if merge {
                    '◎'
                } else {
                    '○'
                }
            }
            (Some(merge), Symbols::Detailed) => {
                let i = COMMIT_EDGES.iter().position(|e| *e == (up, down, self.left, self.right)).unwrap_or(0);
                char::from_u32(0xf5ee + 2 * i as u32 + u32::from(!merge)).unwrap_or('○')
            }
            // The layout makes no cell that the table leaves out; box drawing is
            // only a fallback.
            (None, Symbols::Detailed) => LINES
                .iter()
                .find(|l| (l.0, l.1, l.2) == (self.up, self.down, self.across))
                .map_or_else(|| box_char(up, down, self.left, self.right), |l| l.3),
            (None, Symbols::Classic) => box_char(up, down, self.left, self.right),
        };
        (lane, gap)
    }
}

/// The box drawing character for lines that reach the top, bottom, left and right
/// edges. A vertical line hides one that crosses it.
fn box_char(up: bool, down: bool, left: bool, right: bool) -> char {
    match (up, down, left, right) {
        (true, true, _, _) => '│',
        (true, false, true, true) => '┴',
        (true, false, true, false) => '╯',
        (true, false, false, true) => '╰',
        (true, false, false, false) => '╵',
        (false, true, true, true) => '┬',
        (false, true, true, false) => '╮',
        (false, true, false, true) => '╭',
        (false, true, false, false) => '╷',
        (false, false, true, _) => '─',
        (false, false, false, true) => '╶',
        (false, false, false, false) => ' ',
    }
}

/// The row as text in `symbols`.
pub fn text(row: &[Cell], symbols: Symbols) -> String {
    let mut s = String::new();
    for (i, cell) in row.iter().enumerate() {
        let (lane, gap) = cell.glyphs(symbols);
        s.push(lane);
        if i + 1 < row.len() {
            s.push(gap);
        }
    }
    s
}

/// Whether the terminal draws the git branch drawing symbols itself, going by its
/// environment (`var` looks a variable up): kitty and Ghostty do (lazygit counts on
/// kitty 0.36.2 and Ghostty 1.0). TERM_PROGRAM names the terminal, unless a
/// multiplexer such as tmux has put its own name there. Then TERM and the variables
/// those two terminals set in their shells are left, which tmux passes on to its
/// panes. Another terminal in TERM_PROGRAM wins over those, since a program started
/// from a Ghostty shell, such as VS Code, hands Ghostty's variables on to its own.
pub fn draws_branch_symbols(var: impl Fn(&str) -> Option<String>) -> bool {
    match var("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase().as_str() {
        "ghostty" | "kitty" => true,
        "" | "tmux" | "screen" | "zellij" => {
            matches!(var("TERM").as_deref(), Some("xterm-ghostty" | "xterm-kitty"))
                || var("GHOSTTY_RESOURCES_DIR").is_some()
                || var("KITTY_WINDOW_ID").is_some()
        }
        _ => false,
    }
}

/// The symbols for `--graph auto`: detailed when standard output is a terminal that
/// draws them, and classic otherwise, as in a pipe.
pub fn detect() -> Symbols {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    if std::io::stdout().is_terminal() && draws_branch_symbols(var) {
        Symbols::Detailed
    } else {
        Symbols::Classic
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(hash: &str, parents: &[&str]) -> Commit {
        Commit {
            hash: hash.into(),
            short: hash.into(),
            author: "A".into(),
            rel_date: "now".into(),
            date: "2026-12-11".into(),
            merge: parents.len() > 1,
            parents: parents.iter().map(|p| p.to_string()).collect(),
            subject: hash.into(),
            files: Vec::new(),
        }
    }

    /// A small history, newest first: main, with a branch merged from each side
    /// of a fork.
    fn demo() -> Vec<Commit> {
        vec![
            commit("a", &["b"]),
            commit("b", &["c"]),
            commit("c", &["e", "d"]),
            commit("d", &["i"]),
            commit("e", &["f"]),
            commit("f", &["i", "g"]),
            commit("g", &["h"]),
            commit("h", &["j"]),
            commit("i", &["j"]),
            commit("j", &["k"]),
            commit("k", &["l"]),
            commit("l", &[]),
        ]
    }

    fn texts(rows: &[Row], symbols: Symbols) -> Vec<String> {
        rows.iter().map(|r| text(r, symbols)).collect()
    }

    /// The colors of the glyphs of a row as digits, with a blank where none shows.
    fn colors(row: &[Cell]) -> String {
        let mut s = String::new();
        for (i, cell) in row.iter().enumerate() {
            let (lane, gap) = cell.glyphs(Symbols::Classic);
            s.push(if lane == ' ' { ' ' } else { char::from(b'0' + cell.color as u8) });
            if i + 1 < row.len() {
                s.push(if gap == ' ' { ' ' } else { char::from(b'0' + cell.gap_color as u8) });
            }
        }
        s
    }

    #[test]
    fn a_small_history_is_drawn_in_both_sets() {
        let rows = layout(&demo());
        let classic = [
            "○", "○", "◎─╮", "│ ○", "○ │", "◎─│─╮", "│ │ ○", "│ │ ○", "○─╯ │", "○───╯", "○", "○",
        ];
        assert_eq!(texts(&rows, Symbols::Classic), classic);
        let detailed = [
            "\u{f5f7}",
            "\u{f5fb}",
            "\u{f604}\u{f5d0}\u{f5d7}",
            "\u{f5d1} \u{f5fb}",
            "\u{f5fb} \u{f5d1}",
            "\u{f604}\u{f5d0}\u{f5d1}\u{f5d0}\u{f5d7}",
            "\u{f5d1} \u{f5d1} \u{f5fb}",
            "\u{f5d1} \u{f5d1} \u{f5fb}",
            "\u{f605}\u{f5d0}\u{f5d9} \u{f5d1}",
            "\u{f605}\u{f5d0}\u{f5d0}\u{f5d0}\u{f5d9}",
            "\u{f5fb}",
            "\u{f5f9}",
        ];
        assert_eq!(texts(&rows, Symbols::Detailed), detailed);
        // Main stays in the first color; each merged branch keeps the color of the
        // lane it came down in, and so do the lines that join and leave it.
        let want = ["0", "0", "011", "0 1", "0 1", "02122", "0 1 2", "0 1 2", "011 2", "02222", "0", "0"];
        assert_eq!(rows.iter().map(|r| colors(r)).collect::<Vec<_>>(), want);
        assert_eq!(rows.iter().map(|r| width(r)).max(), Some(5));
    }

    #[test]
    fn a_commit_without_parents_ends_its_line() {
        let rows = layout(&[commit("a", &["b"]), commit("b", &[])]);
        assert_eq!(rows[1][0].down, Edge::None);
        assert_eq!(texts(&rows, Symbols::Detailed), ["\u{f5f7}", "\u{f5f9}"]);
        // A lone commit has no line at all.
        assert_eq!(texts(&layout(&[commit("a", &[])]), Symbols::Detailed), ["\u{f5ef}"]);
    }

    #[test]
    fn lines_to_parents_beyond_the_list_run_off_the_bottom() {
        let rows = layout(&[commit("a", &["b", "x"]), commit("b", &["y"])]);
        assert_eq!(texts(&rows, Symbols::Classic), ["◎─╮", "○ │"]);
        assert_eq!((rows[1][0].down, rows[1][1].down), (Edge::Straight, Edge::Straight));
    }

    #[test]
    fn an_octopus_merge_sends_each_parent_to_its_own_lane() {
        let rows = layout(&[
            commit("m", &["a", "b", "c"]),
            commit("c", &["a"]),
            commit("b", &["a"]),
            commit("a", &[]),
        ]);
        assert_eq!(texts(&rows, Symbols::Classic), ["◎─┬─╮", "│ │ ○", "│ ○ │", "○─┴─╯"]);
    }

    #[test]
    fn a_first_commit_that_merges_keeps_its_lane_to_itself() {
        let rows = layout(&[commit("m", &["a", "b"]), commit("b", &["a"]), commit("a", &[])]);
        assert_eq!(texts(&rows, Symbols::Classic), ["◎─╮", "│ ○", "○─╯"]);
    }

    #[test]
    fn a_line_moves_left_into_a_lane_that_came_free() {
        // b's line to d goes down in the third lane. The second lane comes free at
        // e, but the line that ends there runs through it, so the move waits a row.
        let rows = layout(&[
            commit("a", &["e", "b"]),
            commit("b", &["e", "d"]),
            commit("e", &["g"]),
            commit("g", &["f"]),
            commit("d", &["f"]),
            commit("f", &[]),
        ]);
        assert_eq!(texts(&rows, Symbols::Classic), ["◎─╮", "│ ◎─╮", "○─╯ │", "○ ╭─╯", "│ ○", "○─╯"]);
        // The line keeps its color as it moves, and d takes it.
        assert_eq!(colors(&rows[3]), "0 222");
        assert_eq!(colors(&rows[4]), "0 2");
    }

    /// A made-up history of `n` commits, newest first, with branches that fork from
    /// any commit, merges of two or three of them, and now and then a new root.
    fn history(seed: u64, n: usize) -> Vec<Commit> {
        let mut state = seed.max(1);
        let mut next = |m: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % m as u64) as usize
        };
        let mut parents: Vec<Vec<usize>> = Vec::new();
        let mut tips: Vec<usize> = Vec::new();
        for i in 0..n {
            let pick = next(20);
            let p = if i == 0 || pick == 0 {
                tips.push(i);
                vec![]
            } else if pick < 12 {
                let t = next(tips.len());
                let p = vec![tips[t]];
                tips[t] = i;
                p
            } else if pick < 16 {
                tips.push(i);
                vec![next(i)]
            } else {
                // A merge of two or three branch tips, or a plain commit when
                // there is only one.
                let mut p = Vec::new();
                for _ in 0..2 + usize::from(pick == 19) {
                    if !tips.is_empty() {
                        p.push(tips.swap_remove(next(tips.len())));
                    }
                }
                tips.push(i);
                p
            };
            parents.push(p);
        }
        let hash = |i: usize| format!("c{i}");
        (0..n)
            .rev()
            .map(|i| {
                let p: Vec<String> = parents[i].iter().map(|&j| hash(j)).collect();
                commit(&hash(i), &p.iter().map(String::as_str).collect::<Vec<_>>())
            })
            .collect()
    }

    /// Lines join up: what leaves the bottom of a row enters the top of the next in
    /// the same lane, and a line that leaves a cell on the right enters the next one.
    fn check_joins(rows: &[Row], id: &str) {
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row.iter().filter(|c| c.commit.is_some()).count(), 1, "{id} row {i}");
            assert!(!row[0].left && !row[row.len() - 1].right, "{id} row {i}");
            for (k, pair) in row.windows(2).enumerate() {
                assert_eq!(pair[0].right, pair[1].left, "{id} row {i} lane {k}");
            }
            for (k, cell) in row.iter().enumerate() {
                assert!(!cell.across || (cell.left && cell.right), "{id} row {i} lane {k}");
                assert!(cell.color < COLORS && cell.gap_color < COLORS, "{id} row {i} lane {k}");
            }
        }
        for (i, pair) in rows.windows(2).enumerate() {
            for k in 0..pair[0].len().max(pair[1].len()) {
                let down = pair[0].get(k).is_some_and(|c| c.down != Edge::None);
                let up = pair[1].get(k).is_some_and(|c| c.up != Edge::None);
                assert_eq!(down, up, "{id} rows {i} and {} lane {k}", i + 1);
            }
        }
    }

    #[test]
    fn lines_join_up_in_any_history() {
        for seed in 1..=300 {
            let commits = history(seed, 60);
            check_joins(&layout(&commits), &format!("seed {seed}"));
            // A list cut short, as `--limit` does.
            check_joins(&layout(&commits[..25]), &format!("seed {seed}, first 25"));
        }
    }

    #[test]
    fn the_branch_drawing_symbols_cover_every_cell_the_layout_makes() {
        for seed in 1..=300 {
            for (i, row) in layout(&history(seed, 60)).iter().enumerate() {
                for (k, cell) in row.iter().enumerate().filter(|(_, c)| c.commit.is_none()) {
                    let known = LINES.iter().any(|l| (l.0, l.1, l.2) == (cell.up, cell.down, cell.across));
                    assert!(known, "seed {seed} row {i} lane {k}: {cell:?}");
                }
            }
        }
    }

    #[test]
    fn branch_drawing_symbols_stay_in_their_block() {
        let flags = |n: usize, bit: usize| (n >> bit) & 1 == 1;
        for n in 0..32 {
            let (up, down, left, right, merge) = (flags(n, 0), flags(n, 1), flags(n, 2), flags(n, 3), flags(n, 4));
            let cell = Cell {
                up: if up { Edge::Straight } else { Edge::None },
                down: if down { Edge::Straight } else { Edge::None },
                left,
                right,
                commit: Some(merge),
                ..Cell::default()
            };
            let (lane, _) = cell.glyphs(Symbols::Detailed);
            assert!(('\u{f5ee}'..='\u{f60d}').contains(&lane), "{cell:?}: {lane:?}");
            // Filled for a merge, hollow for any other commit.
            assert_eq!((lane as u32 - 0xf5ee) % 2, u32::from(!merge), "{cell:?}");
        }
        for l in LINES {
            assert!(l.3 == ' ' || ('\u{f5d0}'..='\u{f5ed}').contains(&l.3), "{l:?}");
        }
    }

    /// An environment with just these variables.
    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn ghostty_and_kitty_are_told_apart_from_the_rest() {
        assert!(draws_branch_symbols(env(&[("TERM_PROGRAM", "ghostty"), ("TERM", "xterm-ghostty")])));
        assert!(draws_branch_symbols(env(&[("TERM", "xterm-kitty"), ("KITTY_WINDOW_ID", "1")])));
        // tmux in Ghostty: TERM_PROGRAM names tmux.
        assert!(draws_branch_symbols(env(&[("TERM_PROGRAM", "tmux"), ("TERM", "xterm-ghostty")])));
        let tmux = env(&[("TERM_PROGRAM", "tmux"), ("TERM", "tmux-256color"), ("GHOSTTY_RESOURCES_DIR", "/g")]);
        assert!(draws_branch_symbols(tmux));
        // VS Code started from a Ghostty shell inherits Ghostty's variables.
        let vscode = env(&[("TERM_PROGRAM", "vscode"), ("TERM", "xterm-256color"), ("GHOSTTY_RESOURCES_DIR", "/g")]);
        assert!(!draws_branch_symbols(vscode));
        assert!(!draws_branch_symbols(env(&[("TERM_PROGRAM", "Apple_Terminal"), ("TERM", "xterm-256color")])));
        assert!(!draws_branch_symbols(env(&[("TERM_PROGRAM", "tmux"), ("TERM", "tmux-256color")])));
        assert!(!draws_branch_symbols(env(&[])));
    }
}
