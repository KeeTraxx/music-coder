//! Rhythm spelling, clefs and repeat detection for the score.
//!
//! [`layout`] turns a [`Timeline`] into a [`Score`]: per staff, per bar, a
//! list of written [`Item`]s (notes and rests with written durations, ties and
//! tuplet brackets), plus the repeat structure shared by all staves.

use crate::expand::{largest_power_of_two_below, odd_part};
use crate::syntax::{Meta, SoundKind};
use crate::timeline::{Content, Node, Time, Timeline};
use num_traits::{One, Zero};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clef {
    Treble,
    Bass,
    Percussion,
}

/// A written element of a bar.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A note, chord, drum hit or rest with a single written duration.
    /// `content` is never [`Content::Hold`]. Accents are only set on the
    /// piece where a sound starts.
    Event {
        dur: Time,
        content: Content,
        /// Tied to the next event.
        tie: bool,
    },
    /// A rest filling the whole bar.
    FullBarRest,
    /// `\tuplet num/den [span] { items }`
    Tuplet {
        num: u32,
        den: u32,
        /// Bracket length (in the enclosing written time) when the tuplet
        /// holds several groups.
        span: Option<Time>,
        items: Vec<Item>,
    },
}

/// How a staff prints the bars of one [`Block`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seg {
    Bar(usize),
    /// Bar `bar` written once, then repeated with bar-repeat signs so that it
    /// fills `count` bars in total.
    Percent {
        bar: usize,
        count: usize,
    },
}

/// System-wide structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Plain(Range<usize>),
    /// `bars` printed once between repeat signs, played `times` times.
    Volta {
        bars: Range<usize>,
        times: usize,
    },
}

impl Block {
    pub fn bars(&self) -> Range<usize> {
        match self {
            Block::Plain(r) | Block::Volta { bars: r, .. } => r.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Staff {
    pub name: String,
    pub clef: Clef,
    /// Written items for every song bar.
    pub bars: Vec<Vec<Item>>,
    /// One segment list per [`Score::blocks`] entry.
    pub segments: Vec<Vec<Seg>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    pub meta: Meta,
    pub bar_len: Time,
    pub staves: Vec<Staff>,
    pub blocks: Vec<Block>,
}

/// Lay out the whole score.
pub fn layout(tl: &Timeline) -> Score {
    let grid = MeterGrid::new(tl);
    let blocks = detect_blocks(tl);
    let staves = tl
        .tracks
        .iter()
        .enumerate()
        .map(|(ti, track)| Staff {
            name: track.name.clone(),
            clef: if track.is_drums() {
                Clef::Percussion
            } else {
                choose_clef(tl, ti)
            },
            bars: track
                .bars
                .iter()
                .map(|bar| spell_bar(&bar.tree, &grid))
                .collect(),
            segments: blocks
                .iter()
                .map(|b| percent_segments(tl, ti, b.bars()))
                .collect(),
        })
        .collect();
    Score {
        meta: tl.meta.clone(),
        bar_len: tl.bar_len,
        staves,
        blocks,
    }
}

// ---------------------------------------------------------------------------
// Note values
// ---------------------------------------------------------------------------

/// Durations that can be written as one note: plain or single-dotted, from a
/// dotted whole note down to a 128th.
fn writable_values() -> Vec<Time> {
    let mut v = Vec::new();
    for k in 0..=7 {
        v.push(Time::new(3, 1 << (k + 1)));
        v.push(Time::new(1, 1 << k));
    }
    v.sort_by(|a, b| b.cmp(a));
    v
}

pub fn is_writable(d: Time) -> bool {
    writable_values().contains(&d)
}

/// LilyPond-style duration: `4`, `8.`, `1.` ...
pub fn duration_str(d: Time) -> Option<String> {
    let (n, den) = (*d.numer(), *d.denom());
    match n {
        1 if (den as u64).is_power_of_two() && den <= 128 => Some(den.to_string()),
        3 if (den as u64).is_power_of_two() && (2..=256).contains(&den) => {
            Some(format!("{}.", den / 2))
        }
        _ => None,
    }
}

/// Split `d` into the largest writable values, longest first.
fn greedy(mut d: Time, out: &mut Vec<Time>) {
    let values = writable_values();
    while d > Time::zero() {
        let v = values
            .iter()
            .copied()
            .find(|v| *v <= d)
            .unwrap_or(*values.last().expect("values"));
        out.push(v);
        d -= v;
    }
}

/// The meter's beat structure, for splitting notes at beats.
struct MeterGrid {
    beat: Time,
    bar: Time,
    /// The bar's middle, when the meter has an even number (>= 4) of beats.
    mid: Option<Time>,
}

impl MeterGrid {
    fn new(tl: &Timeline) -> Self {
        let m = tl.meta.meter;
        let compound = m.num.is_multiple_of(3) && m.num > 3;
        let beat = if compound {
            Time::new(3, m.den as i64)
        } else {
            Time::new(1, m.den as i64)
        };
        let beats = (tl.bar_len / beat).to_integer();
        MeterGrid {
            beat,
            bar: tl.bar_len,
            mid: (beats >= 4 && beats % 2 == 0).then(|| tl.bar_len / 2),
        }
    }

    fn on_grid(&self, t: Time) -> bool {
        (t / self.beat).is_integer()
    }

    /// True if `[s, e)` crosses the bar's middle without starting the bar.
    fn hides_middle(&self, s: Time, e: Time) -> bool {
        self.mid
            .is_some_and(|mid| s < mid && mid < e && !s.is_zero())
    }

    /// Written pieces for a sound or rest from `s` to `e` (bar-relative).
    fn span(&self, s: Time, e: Time, out: &mut Vec<Time>) {
        if s >= e {
            return;
        }
        // A single note value is fine when it starts on a multiple of its own
        // length (`4. 4.` in 3/4 or 6/8) and doesn't hide the bar's middle.
        let d = e - s;
        if is_writable(d) && (s / d).is_integer() && !self.hides_middle(s, e) {
            out.push(d);
            return;
        }
        if !self.on_grid(s) {
            let next = ((s / self.beat).floor() + Time::one()) * self.beat;
            if e <= next {
                greedy(e - s, out);
            } else {
                greedy(next - s, out);
                self.span(next, e, out);
            }
            return;
        }
        if !self.on_grid(e) {
            let last = (e / self.beat).floor() * self.beat;
            if last > s {
                self.span(s, last, out);
                greedy(e - last, out);
            } else {
                greedy(e - s, out);
            }
            return;
        }
        // Both ends on beats. Don't hide the middle of the bar unless the
        // note starts the bar.
        if self.hides_middle(s, e) {
            let mid = self.mid.expect("hides_middle implies a middle");
            self.span(s, mid, out);
            self.span(mid, e, out);
            return;
        }
        if is_writable(e - s) {
            out.push(e - s);
            return;
        }
        let d = writable_values()
            .into_iter()
            .find(|d| *d < e - s && self.on_grid(s + d))
            .unwrap_or(self.beat);
        out.push(d);
        self.span(s + d, e, out);
    }
}

// ---------------------------------------------------------------------------
// Bar spelling
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Ev {
    start: Time,
    dur: Time,
    content: Content,
    tie_in: bool,
    tie_out: bool,
}

#[derive(Clone, Debug)]
enum Raw {
    Ev(Ev),
    Tup {
        num: u32,
        den: u32,
        span: Option<Time>,
        /// Written/actual factor inside this tuplet, relative to the bar.
        f: Time,
        items: Vec<Raw>,
    },
}

/// Flatten the bar tree into events, opening a tuplet wherever a split's
/// children can't be written as standard note values. `f` is the current
/// written/actual factor.
fn collect(node: &Node, f: Time, out: &mut Vec<Raw>) {
    match node {
        Node::Leaf(l) => out.push(Raw::Ev(Ev {
            start: l.start,
            dur: l.dur,
            content: l.content.clone(),
            tie_in: l.tie_in,
            tie_out: l.tie_out,
        })),
        Node::Split { dur, children, .. } => {
            let n = children.len();
            let child = *dur / n as i64;
            let written = child * f;
            let q = odd_part(*written.denom() as usize);
            if q > 1 {
                let m = largest_power_of_two_below(q);
                let inner = f * Time::new(q as i64, m as i64);
                let mut items = Vec::new();
                for c in children {
                    collect(c, inner, &mut items);
                }
                let span = (n > q && n % q == 0)
                    .then(|| child * q as i64 * f)
                    .filter(|s| is_writable(*s));
                out.push(Raw::Tup {
                    num: q as u32,
                    den: m as u32,
                    span,
                    f: inner,
                    items,
                });
            } else {
                for c in children {
                    collect(c, f, out);
                }
            }
        }
    }
}

/// Merge held continuations (and runs of rests) into single events.
fn merge(items: Vec<Raw>) -> Vec<Raw> {
    let mut out: Vec<Raw> = Vec::new();
    for item in items {
        match item {
            Raw::Tup {
                num,
                den,
                span,
                f,
                items,
            } => out.push(Raw::Tup {
                num,
                den,
                span,
                f,
                items: merge(items),
            }),
            Raw::Ev(ev) => {
                if let Some(Raw::Ev(prev)) = out.last_mut() {
                    let held = prev.tie_out && ev.tie_in;
                    let rests = matches!(prev.content, Content::Rest)
                        && matches!(ev.content, Content::Rest);
                    if (held || rests) && prev.start + prev.dur == ev.start {
                        prev.dur += ev.dur;
                        prev.tie_out = ev.tie_out;
                        continue;
                    }
                }
                out.push(Raw::Ev(ev));
            }
        }
    }
    out
}

fn without_accents(content: &Content) -> Content {
    match content {
        Content::Sounds(s) => Content::Sounds(
            s.iter()
                .map(|s| crate::timeline::Sound {
                    accent: false,
                    ..*s
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

fn push_pieces(ev: &Ev, pieces: Vec<Time>, out: &mut Vec<Item>) {
    let sounding = matches!(ev.content, Content::Sounds(_));
    let last = pieces.len().saturating_sub(1);
    for (i, dur) in pieces.into_iter().enumerate() {
        out.push(Item::Event {
            dur,
            content: if i == 0 {
                ev.content.clone()
            } else {
                without_accents(&ev.content)
            },
            tie: sounding && (i < last || ev.tie_out),
        });
    }
}

/// Spell events inside a tuplet: greedy note values in written time.
fn spell_tuplet(items: &[Raw], f: Time, out: &mut Vec<Item>) {
    for item in items {
        match item {
            Raw::Ev(ev) => {
                let mut pieces = Vec::new();
                greedy(ev.dur * f, &mut pieces);
                push_pieces(ev, pieces, out);
            }
            Raw::Tup {
                num,
                den,
                span,
                f: inner,
                items,
            } => {
                let mut nested = Vec::new();
                spell_tuplet(items, *inner, &mut nested);
                out.push(Item::Tuplet {
                    num: *num,
                    den: *den,
                    span: *span,
                    items: nested,
                });
            }
        }
    }
}

fn spell_bar(tree: &Node, grid: &MeterGrid) -> Vec<Item> {
    let mut raw = Vec::new();
    collect(tree, Time::one(), &mut raw);
    let raw = merge(raw);
    if let [Raw::Ev(ev)] = raw.as_slice()
        && matches!(ev.content, Content::Rest)
        && ev.dur == grid.bar
    {
        return vec![Item::FullBarRest];
    }
    let mut out = Vec::new();
    for item in &raw {
        match item {
            Raw::Ev(ev) => {
                let mut pieces = Vec::new();
                grid.span(ev.start, ev.start + ev.dur, &mut pieces);
                push_pieces(ev, pieces, &mut out);
            }
            Raw::Tup {
                num,
                den,
                span,
                f,
                items,
            } => {
                let mut nested = Vec::new();
                spell_tuplet(items, *f, &mut nested);
                out.push(Item::Tuplet {
                    num: *num,
                    den: *den,
                    span: *span,
                    items: nested,
                });
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Clefs
// ---------------------------------------------------------------------------

/// Bass clef when the track's median note is below middle C.
fn choose_clef(tl: &Timeline, track: usize) -> Clef {
    let mut notes: Vec<i32> = tl.tracks[track]
        .bars
        .iter()
        .flat_map(|b| b.tree.leaves())
        .filter(|l| !l.tie_in)
        .filter_map(|l| match &l.content {
            Content::Sounds(s) => Some(s.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|s| match s.kind {
            SoundKind::Note(p) => Some(p.midi()),
            SoundKind::Hit(_) => None,
        })
        .collect();
    if notes.is_empty() {
        return Clef::Treble;
    }
    notes.sort_unstable();
    if notes[notes.len() / 2] < 60 {
        Clef::Bass
    } else {
        Clef::Treble
    }
}

// ---------------------------------------------------------------------------
// Repeats
// ---------------------------------------------------------------------------

const MAX_REPEAT_BARS: usize = 16;

fn ties_in(tl: &Timeline, bar: usize) -> bool {
    tl.tracks
        .iter()
        .any(|t| t.bars[bar].tree.leaves().first().is_some_and(|l| l.tie_in))
}

fn ties_out(tl: &Timeline, bar: usize) -> bool {
    tl.tracks
        .iter()
        .any(|t| t.bars[bar].tree.leaves().last().is_some_and(|l| l.tie_out))
}

fn system_bars_equal(tl: &Timeline, a: usize, b: usize) -> bool {
    tl.tracks.iter().all(|t| t.bars[a] == t.bars[b])
}

/// Find runs of bars that every track repeats identically.
///
/// At each bar, every span length up to 16 is tried; the one covering the
/// most bars wins, preferring lengths of sections the song repeats with
/// `&name*N`, then shorter spans. Spans that a tie enters or leaves are
/// skipped so that no tie crosses a repeat sign.
fn detect_blocks(tl: &Timeline) -> Vec<Block> {
    let n = tl.num_bars;
    let mut blocks = Vec::new();
    let mut plain_start = 0;
    let mut i = 0;
    while i < n {
        let mut best: Option<(usize, bool, std::cmp::Reverse<usize>, usize)> = None;
        for len in 1..=MAX_REPEAT_BARS.min((n - i) / 2) {
            if ties_in(tl, i) || ties_out(tl, i + len - 1) {
                continue;
            }
            let mut times = 1;
            while i + (times + 1) * len <= n
                && (0..len).all(|o| system_bars_equal(tl, i + o, i + times * len + o))
            {
                times += 1;
            }
            if times < 2 {
                continue;
            }
            let key = (
                len * times,
                tl.repeat_hints.contains(&len),
                std::cmp::Reverse(len),
                times,
            );
            if best.is_none_or(|b| key > b) {
                best = Some(key);
            }
        }
        match best {
            Some((covered, _, std::cmp::Reverse(len), times)) => {
                if plain_start < i {
                    blocks.push(Block::Plain(plain_start..i));
                }
                blocks.push(Block::Volta {
                    bars: i..i + len,
                    times,
                });
                i += covered;
                plain_start = i;
            }
            None => i += 1,
        }
    }
    if plain_start < n {
        blocks.push(Block::Plain(plain_start..n));
    }
    blocks
}

/// Within `range`, runs of identical bars on one staff become bar repeats.
/// Silent bars and bars a tie enters or leaves are always written out.
fn percent_segments(tl: &Timeline, track: usize, range: Range<usize>) -> Vec<Seg> {
    let bars = &tl.tracks[track].bars;
    let eligible = |i: usize| {
        let leaves = bars[i].tree.leaves();
        !bars[i].is_silent()
            && !leaves.first().is_some_and(|l| l.tie_in)
            && !leaves.last().is_some_and(|l| l.tie_out)
    };
    let mut segs = Vec::new();
    let mut i = range.start;
    while i < range.end {
        let mut count = 1;
        if eligible(i) {
            while i + count < range.end && bars[i + count] == bars[i] {
                count += 1;
            }
        }
        if count >= 2 {
            segs.push(Seg::Percent { bar: i, count });
        } else {
            segs.push(Seg::Bar(i));
        }
        i += count;
    }
    segs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::build_source;

    fn score(src: &str) -> Score {
        layout(&build_source(src).unwrap_or_else(|e| panic!("{e}")).timeline)
    }

    /// Compact description of a bar: durations, `r` for rests, `~` for ties,
    /// `>` for accents, `3/2{...}` for tuplets, `R` for a full-bar rest.
    fn show(items: &[Item]) -> String {
        items
            .iter()
            .map(|i| match i {
                Item::Event { dur, content, tie } => {
                    let d = duration_str(*dur).unwrap_or_else(|| format!("?{dur}"));
                    let (r, acc) = match content {
                        Content::Rest => ("r", false),
                        Content::Sounds(s) => ("", s.iter().any(|s| s.accent)),
                        Content::Hold(_) => ("HOLD", false),
                    };
                    format!(
                        "{r}{d}{}{}",
                        if acc { ">" } else { "" },
                        if *tie { "~" } else { "" }
                    )
                }
                Item::FullBarRest => "R".to_string(),
                Item::Tuplet {
                    num,
                    den,
                    span,
                    items,
                } => format!(
                    "{num}/{den}{}{{{}}}",
                    span.map(|s| format!("@{}", duration_str(s).unwrap()))
                        .unwrap_or_default(),
                    show(items)
                ),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn bar(src: &str, track: usize, bar: usize) -> String {
        show(&score(src).staves[track].bars[bar])
    }

    #[test]
    fn dotted_half() {
        assert_eq!(bar("lead = piano | c4 . . e4", 0, 0), "2. 4");
    }

    #[test]
    fn syncopation_across_the_middle() {
        assert_eq!(
            bar("lead = piano | [~ c4] [. .] [. ~] ~", 0, 0),
            "r8 8~ 4~ 8 r8 r4"
        );
    }

    #[test]
    fn half_note_on_beat_two_is_split() {
        assert_eq!(bar("lead = piano | c4 e4 . g4", 0, 0), "4 4~ 4 4");
    }

    #[test]
    fn tie_across_barline() {
        let s = score("lead = piano | c4 e4 g4 c5 | . ~ ~ ~");
        assert_eq!(show(&s.staves[0].bars[0]), "4 4 4 4~");
        assert_eq!(show(&s.staves[0].bars[1]), "4 r4 r2");
    }

    #[test]
    fn rests_merge_by_beats() {
        assert_eq!(bar("lead = piano | c4 ~ ~ ~", 0, 0), "4 r4 r2");
        assert_eq!(bar("lead = piano | ~ ~ c4 ~", 0, 0), "r2 4 r4");
        assert_eq!(bar("lead = piano | ~ ~ ~ ~", 0, 0), "R");
    }

    #[test]
    fn half_note_triplet() {
        assert_eq!(bar("lead = piano | c4 e4 g4", 0, 0), "3/2{2 2 2}");
    }

    #[test]
    fn nested_eighth_triplet() {
        assert_eq!(
            bar("lead = piano | c4 [e4 f4 g4] ~ ~", 0, 0),
            "4 3/2{8 8 8} r2"
        );
    }

    #[test]
    fn septuplet() {
        assert_eq!(
            bar("drums = drums | ~ hh ~ hh ~ hh ~", 0, 0),
            "7/4{r4 4 r4 4 r4 4 r4}"
        );
    }

    #[test]
    fn six_steps_use_grouped_triplets() {
        assert_eq!(bar("lead = piano | c4*6", 0, 0), "3/2@2{4 4 4 4 4 4}");
    }

    #[test]
    fn nested_tuplets() {
        assert_eq!(
            bar("lead = piano | c4 [e4 f4 g4] g4", 0, 0),
            "3/2{2 3/2{4 4 4} 2}"
        );
    }

    #[test]
    fn three_four_needs_no_tuplet() {
        assert_eq!(bar("meter = 3/4\nlead = piano | c4 e4 g4", 0, 0), "4 4 4");
        assert_eq!(bar("meter = 3/4\nlead = piano | c4 e4", 0, 0), "4. 4.");
    }

    #[test]
    fn compound_meter() {
        assert_eq!(bar("meter = 6/8\nlead = piano | c4 e4", 0, 0), "4. 4.");
        assert_eq!(
            bar("meter = 6/8\nlead = piano | c4 e4 g4 c5 e5 g5", 0, 0),
            "8 8 8 8 8 8"
        );
    }

    #[test]
    fn accents_on_attack_only() {
        assert_eq!(bar("lead = piano | c4^ . . e4", 0, 0), "2.> 4");
        assert_eq!(bar("lead = piano | e4 . c4^ .", 0, 0), "2 2>");
    }

    #[test]
    fn bass_track() {
        let s = score("bass = acoustic_bass | c2 e2 g2 c3 | e3 g3 b3 c4");
        assert_eq!(s.staves[0].clef, Clef::Bass);
    }

    #[test]
    fn melody_track() {
        let s = score("lead = piano | a3 c4 e4 c6");
        assert_eq!(s.staves[0].clef, Clef::Treble);
        let s = score("drums = drums | bd");
        assert_eq!(s.staves[0].clef, Clef::Percussion);
    }

    #[test]
    fn whole_system_repeat() {
        let s = score(
            "&verse = c4 e4 g4 c5 | d4 f4 a4 d5\n\
             lead = piano | &verse*2 | c5 ~ ~ ~\n\
             bass = acoustic_bass | c3 | d3 | c3 | d3 | c3\n\
             drums = drums | bd sn bd sn",
        );
        assert_eq!(
            s.blocks,
            vec![
                Block::Volta {
                    bars: 0..2,
                    times: 2
                },
                Block::Plain(4..5)
            ]
        );
    }

    #[test]
    fn one_track_differs() {
        let s = score(
            "&verse = c4 e4 g4 c5 | d4 f4 a4 d5\n\
             lead = piano | &verse*2\n\
             bass = acoustic_bass | c3 | d3 | e3 | f3",
        );
        assert_eq!(s.blocks, vec![Block::Plain(0..4)]);
    }

    #[test]
    fn three_repetitions() {
        let s = score(
            "lead = piano | c4 e4 g4 c5 | d4 f4 a4 d5 | c4 e4 g4 c5 | d4 f4 a4 d5 | c4 e4 g4 c5 | d4 f4 a4 d5",
        );
        assert_eq!(
            s.blocks,
            vec![Block::Volta {
                bars: 0..2,
                times: 3
            }]
        );
    }

    #[test]
    fn drum_loop_uses_percent() {
        let s = score("lead = piano | c4 | d4 | e4 | f4\ndrums = drums | bd sn bd sn");
        assert_eq!(s.blocks, vec![Block::Plain(0..4)]);
        assert_eq!(s.staves[0].segments[0].len(), 4);
        assert_eq!(
            s.staves[1].segments[0],
            vec![Seg::Percent { bar: 0, count: 4 }]
        );
    }

    #[test]
    fn no_repeat_across_ties() {
        // Bars 1 and 2 are equal but bar 2 ties into bar 3.
        let s = score("lead = piano | c4 e4 g4 c5 | c4 e4 g4 c5 | . ~ ~ ~");
        assert!(matches!(s.blocks[0], Block::Plain(_)), "{:?}", s.blocks);
    }

    #[test]
    fn duration_strings() {
        assert_eq!(duration_str(Time::new(1, 4)).as_deref(), Some("4"));
        assert_eq!(duration_str(Time::new(3, 8)).as_deref(), Some("4."));
        assert_eq!(duration_str(Time::new(3, 2)).as_deref(), Some("1."));
        assert_eq!(duration_str(Time::new(5, 8)), None);
    }
}
