//! Expansion of a parsed song into the exact-time timeline.
//!
//! Resolves section references, cycles shorter tracks to the song's length,
//! divides time evenly through groups and repeats, picks alternations by song
//! bar, links holds into ties, and reports unusual tuplets as warnings.

use crate::gm::Instrument;
use crate::syntax::{self, BarItem, Error, Pos, Result, SectionDef, SoundKind, Step, Warning};
use crate::timeline::{Bar, Content, Leaf, Node, Sound, Time, Timeline, Track};
use std::collections::{HashMap, HashSet};

/// A built timeline plus any warnings raised on the way.
#[derive(Debug)]
pub struct Built {
    pub timeline: Timeline,
    pub warnings: Vec<Warning>,
}

/// Parse and expand a song source in one go.
pub fn build_source(source: &str) -> Result<Built> {
    build(&syntax::parse(source)?)
}

/// Expand a parsed song.
pub fn build(song: &syntax::Song) -> Result<Built> {
    if song.tracks.is_empty() {
        return Err(Error::new(
            "the song has no tracks; add one like `lead = piano | c4 e4 g4 c5`",
        ));
    }
    let sections: HashMap<&str, &SectionDef> =
        song.sections.iter().map(|s| (s.name.as_str(), s)).collect();

    // Expand every track into its list of source bars.
    let mut expanded: Vec<Vec<(&syntax::Bar, Instrument)>> = Vec::new();
    let mut repeat_hints = Vec::new();
    for track in &song.tracks {
        let mut bars = Vec::new();
        let mut stack = Vec::new();
        let mut ctx = ExpandCtx {
            sections: &sections,
            repeat_hints: &mut repeat_hints,
        };
        ctx.expand_items(&track.items, track.instrument, &mut stack, &mut bars)?;
        for (bar, inst) in &bars {
            if inst.is_drums() != track.instrument.is_drums() {
                let what = if track.instrument.is_drums() {
                    "a drums track can't play a section on a pitched instrument"
                } else {
                    "a pitched track can't play a drums section"
                };
                return Err(Error::at(
                    bar.pos,
                    format!("track `{}`: {what}", track.name),
                ));
            }
        }
        expanded.push(bars);
    }
    repeat_hints.sort_unstable();
    repeat_hints.dedup();

    let num_bars = expanded.iter().map(Vec::len).max().unwrap_or(0);
    let meter = song.meta.meter;
    let bar_len = Time::new(meter.num as i64, meter.den as i64);

    let mut warnings = Vec::new();
    let mut warned: HashSet<(usize, Pos)> = HashSet::new();
    let mut tracks = Vec::new();
    for (ti, (track, source_bars)) in song.tracks.iter().zip(&expanded).enumerate() {
        let mut bars = Vec::with_capacity(num_bars);
        for bar_index in 0..num_bars {
            let (source, instrument) = source_bars[bar_index % source_bars.len()];
            let mut eval = Eval {
                track: &track.name,
                drums: instrument.is_drums(),
                instrument,
                bar_index,
                warnings: &mut warnings,
                warned: &mut warned,
                track_index: ti,
            };
            let tree = eval.split(&source.steps, Time::from_integer(0), bar_len, source.pos)?;
            bars.push(Bar { instrument, tree });
        }
        resolve_holds(&track.name, &mut bars)?;
        tracks.push(Track {
            name: track.name.clone(),
            instrument: track.instrument,
            bars,
        });
    }

    Ok(Built {
        timeline: Timeline {
            meta: song.meta.clone(),
            bar_len,
            num_bars,
            tracks,
            repeat_hints,
        },
        warnings,
    })
}

struct ExpandCtx<'s, 'h> {
    sections: &'s HashMap<&'s str, &'s SectionDef>,
    repeat_hints: &'h mut Vec<usize>,
}

impl<'s> ExpandCtx<'s, '_> {
    fn expand_items(
        &mut self,
        items: &'s [BarItem],
        current: Instrument,
        stack: &mut Vec<&'s str>,
        out: &mut Vec<(&'s syntax::Bar, Instrument)>,
    ) -> Result<()> {
        for item in items {
            match item {
                BarItem::Bar(bar) => out.push((bar, current)),
                BarItem::Ref { name, times, pos } => {
                    let Some(section) = self.sections.get(name.as_str()).copied() else {
                        return Err(Error::at(*pos, format!("undefined section `&{name}`")));
                    };
                    if stack.contains(&name.as_str()) {
                        let mut chain: Vec<String> =
                            stack.iter().map(|n| format!("&{n}")).collect();
                        chain.push(format!("&{name}"));
                        return Err(Error::at(
                            *pos,
                            format!("circular section reference: {}", chain.join(" -> ")),
                        ));
                    }
                    let inst = section.instrument.unwrap_or(current);
                    stack.push(&section.name);
                    let mut once = Vec::new();
                    self.expand_items(&section.items, inst, stack, &mut once)?;
                    stack.pop();
                    if *times >= 2 {
                        self.repeat_hints.push(once.len());
                    }
                    for _ in 0..*times {
                        out.extend(once.iter().copied());
                    }
                }
            }
        }
        Ok(())
    }
}

struct Eval<'a> {
    track: &'a str,
    track_index: usize,
    drums: bool,
    instrument: Instrument,
    bar_index: usize,
    warnings: &'a mut Vec<Warning>,
    warned: &'a mut HashSet<(usize, Pos)>,
}

impl Eval<'_> {
    /// Divide `[start, start + dur)` evenly among `steps`.
    fn split(&mut self, steps: &[Step], start: Time, dur: Time, pos: Pos) -> Result<Node> {
        let n = steps.len();
        self.check_tuplet(n, pos);
        let slice = dur / n as i64;
        let children = steps
            .iter()
            .enumerate()
            .map(|(i, s)| self.step(s, start + slice * i as i64, slice))
            .collect::<Result<_>>()?;
        Ok(Node::Split {
            start,
            dur,
            children,
        })
    }

    fn step(&mut self, step: &Step, start: Time, dur: Time) -> Result<Node> {
        let leaf = |content| {
            Node::Leaf(Leaf {
                start,
                dur,
                content,
                tie_in: false,
                tie_out: false,
            })
        };
        Ok(match step {
            Step::Rest(_) => leaf(Content::Rest),
            Step::Hold(pos) => leaf(Content::Hold(*pos)),
            Step::Sound(atoms) => {
                for a in atoms {
                    self.check_kind(a.kind, a.pos)?;
                }
                leaf(Content::Sounds(
                    atoms
                        .iter()
                        .map(|a| Sound {
                            kind: a.kind,
                            accent: a.accent,
                        })
                        .collect(),
                ))
            }
            Step::Group(children, pos) => self.split(children, start, dur, *pos)?,
            Step::Alt(children, _) => {
                let chosen = &children[self.bar_index % children.len()];
                self.step(chosen, start, dur)?
            }
            Step::Repeat(inner, n, pos) => {
                let copies = vec![(**inner).clone(); *n];
                self.split(&copies, start, dur, *pos)?
            }
        })
    }

    fn check_kind(&self, kind: SoundKind, pos: Pos) -> Result<()> {
        match (kind, self.drums) {
            (SoundKind::Note(_), true) => Err(Error::at(
                pos,
                format!(
                    "track `{}` is a drums track; drums tracks take hit names like bd, sn, hh, not notes",
                    self.track
                ),
            )),
            (SoundKind::Hit(h), false) => Err(Error::at(
                pos,
                format!(
                    "`{}` is a drum hit, but track `{}` plays {}; use notes like c4",
                    h.name,
                    self.track,
                    self.instrument.name()
                ),
            )),
            _ => Ok(()),
        }
    }

    /// Warn once per source split whose step count has an odd factor other
    /// than 1 or 3.
    fn check_tuplet(&mut self, n: usize, pos: Pos) {
        let odd = odd_part(n);
        if odd == 1 || odd == 3 || !self.warned.insert((self.track_index, pos)) {
            return;
        }
        let m = largest_power_of_two_below(odd);
        self.warnings.push(Warning {
            message: format!(
                "{} bar {}: {n} steps -> {odd}:{m} tuplet",
                self.track,
                self.bar_index + 1
            ),
            pos: Some(pos),
        });
    }
}

/// `n` with all factors of two removed.
pub fn odd_part(mut n: usize) -> usize {
    while n > 0 && n.is_multiple_of(2) {
        n /= 2;
    }
    n
}

/// The largest power of two strictly below `n` (for `n >= 2`).
pub fn largest_power_of_two_below(n: usize) -> usize {
    let mut m = 1;
    while m * 2 < n {
        m *= 2;
    }
    m
}

/// Turn each `.` into a continuation of the leaf before it, across barlines.
fn resolve_holds(track: &str, bars: &mut [Bar]) -> Result<()> {
    let mut leaves: Vec<&mut Leaf> = Vec::new();
    for bar in bars.iter_mut() {
        bar.tree.leaves_mut(&mut leaves);
    }
    for i in 0..leaves.len() {
        let Content::Hold(pos) = leaves[i].content else {
            continue;
        };
        let held = match i.checked_sub(1).map(|p| &leaves[p].content) {
            Some(Content::Sounds(sounds)) => sounds.clone(),
            _ => {
                return Err(Error::at(
                    pos,
                    format!(
                        "track `{track}`: `.` has no note to hold (it follows a rest or starts the track)"
                    ),
                ));
            }
        };
        leaves[i - 1].tie_out = true;
        let leaf = &mut leaves[i];
        leaf.tie_in = true;
        leaf.content = Content::Sounds(
            held.into_iter()
                .map(|s| Sound { accent: false, ..s })
                .collect(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::parse_pitch;

    fn t(n: i64, d: i64) -> Time {
        Time::new(n, d)
    }

    fn built(src: &str) -> Built {
        build_source(src).unwrap_or_else(|e| panic!("{e}"))
    }

    /// (start, dur, description) of every leaf in a track's bar.
    fn leaves(b: &Built, track: usize, bar: usize) -> Vec<(Time, Time, String)> {
        b.timeline.tracks[track].bars[bar]
            .tree
            .leaves()
            .iter()
            .map(|l| {
                let what = match &l.content {
                    Content::Rest => "~".to_string(),
                    Content::Hold(_) => "HOLD".to_string(),
                    Content::Sounds(s) => s
                        .iter()
                        .map(|s| match s.kind {
                            SoundKind::Note(p) => format!("{}{}", p.letter_char(), p.octave),
                            SoundKind::Hit(h) => h.name.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(","),
                };
                let what = format!(
                    "{}{what}{}",
                    if l.tie_in { "~" } else { "" },
                    if l.tie_out { "~" } else { "" }
                );
                (l.start, l.dur, what)
            })
            .collect()
    }

    #[test]
    fn four_steps_in_4_4() {
        let b = built("lead = piano | c4 e4 g4 c5");
        let ls = leaves(&b, 0, 0);
        for (i, (start, dur, _)) in ls.iter().enumerate() {
            assert_eq!(*start, t(i as i64, 4));
            assert_eq!(*dur, t(1, 4));
        }
    }

    #[test]
    fn nested_group() {
        let b = built("lead = piano | c4 [e4 g4] c5 ~");
        let ls = leaves(&b, 0, 0);
        assert_eq!(ls[1], (t(1, 4), t(1, 8), "e4".into()));
        assert_eq!(ls[2], (t(3, 8), t(1, 8), "g4".into()));
    }

    #[test]
    fn three_steps_stay_exact() {
        let b = built("lead = piano | c4 e4 g4");
        for (_, dur, _) in leaves(&b, 0, 0) {
            assert_eq!(dur, t(1, 3));
        }
    }

    #[test]
    fn repeat_within_slice() {
        let b = built("drums = drums | hh*8");
        let ls = leaves(&b, 0, 0);
        assert_eq!(ls.len(), 8);
        assert!(ls.iter().all(|(_, d, w)| *d == t(1, 8) && w == "hh"));
    }

    #[test]
    fn alternation_across_bars() {
        let b = built("lead = piano | <c4 e4> ~ ~ ~\npad = piano | c4 | c4 | c4 | c4");
        assert_eq!(b.timeline.num_bars, 4);
        let firsts: Vec<String> = (0..4).map(|bar| leaves(&b, 0, bar)[0].2.clone()).collect();
        assert_eq!(firsts, ["c4", "e4", "c4", "e4"]);
    }

    #[test]
    fn one_bar_drum_loop_under_four_bar_melody() {
        let b = built("lead = piano | c4 | d4 | e4 | f4\ndrums = drums | bd sn bd sn");
        assert_eq!(b.timeline.num_bars, 4);
        let drums = &b.timeline.tracks[1].bars;
        assert_eq!(drums.len(), 4);
        assert!(drums.iter().all(|bar| *bar == drums[0]));
    }

    #[test]
    fn section_reference_expands() {
        let b = built("&verse = c4 e4 g4 c5 | d4 f4 a4 d5\nlead = piano | &verse*2 | c4 ~ ~ ~");
        assert_eq!(b.timeline.num_bars, 5);
        let bars = &b.timeline.tracks[0].bars;
        assert_eq!(bars[0], bars[2]);
        assert_eq!(bars[1], bars[3]);
        assert_eq!(b.timeline.repeat_hints, vec![2]);
    }

    #[test]
    fn section_instruments() {
        let b = built("&a = violin | c4\n&b = d4\nlead = piano | &a &b | e4");
        let insts: Vec<&str> = b.timeline.tracks[0]
            .bars
            .iter()
            .map(|b| b.instrument.name())
            .collect();
        assert_eq!(
            insts,
            ["violin", "acoustic_grand_piano", "acoustic_grand_piano"]
        );
    }

    #[test]
    fn section_errors() {
        for (src, needle) in [
            ("lead = piano | &nope", "undefined section `&nope`"),
            (
                "&a = &b\n&b = &a\nlead = piano | &a",
                "circular section reference: &a -> &b -> &a",
            ),
            ("&a = c4\n&a = d4\nlead = piano | &a", "duplicate section"),
            (
                "&a = violin | c4\ndrums = drums | &a",
                "drums track can't play",
            ),
        ] {
            let e = build_source(src).expect_err(src);
            assert!(e.message.contains(needle), "{src}: {e}");
            assert!(e.pos.is_some(), "{src}: no position");
        }
    }

    #[test]
    fn hold_extends_a_note() {
        let b = built("lead = piano | c4 . . e4");
        let ls = leaves(&b, 0, 0);
        assert_eq!(ls[0].2, "c4~");
        assert_eq!(ls[1].2, "~c4~");
        assert_eq!(ls[2].2, "~c4");
        assert_eq!(ls[3].2, "e4");
    }

    #[test]
    fn hold_across_a_barline() {
        let b = built("lead = piano | c4 e4 g4 c5 | . ~ ~ ~");
        assert_eq!(leaves(&b, 0, 0)[3].2, "c5~");
        assert_eq!(leaves(&b, 0, 1)[0].2, "~c5");
    }

    #[test]
    fn hold_through_chord_drops_accent() {
        let b = built("lead = piano | [c4,e4]^ . ~ ~");
        let bar = &b.timeline.tracks[0].bars[0];
        let ls = bar.tree.leaves();
        let Content::Sounds(held) = &ls[1].content else {
            panic!()
        };
        assert_eq!(held.len(), 2);
        assert!(held.iter().all(|s| !s.accent));
    }

    #[test]
    fn hold_with_nothing_to_hold() {
        for src in ["lead = piano | . c4", "lead = piano | c4 ~ . c4"] {
            let e = build_source(src).expect_err(src);
            assert!(e.message.contains("no note to hold"), "{e}");
            assert!(e.message.contains("lead"), "{e}");
        }
    }

    #[test]
    fn kind_mismatch() {
        let e = build_source("drums = drums | c4").unwrap_err();
        assert!(e.message.contains("drums tracks take hit names"), "{e}");
        let e = build_source("lead = piano | c4 sn").unwrap_err();
        assert!(e.message.contains("`sn` is a drum hit"), "{e}");
        assert_eq!(e.pos.map(|p| p.col), Some(19));
    }

    #[test]
    fn septuplet_warning() {
        let b = built("drums = drums | hh*8 | ~ hh ~ hh ~ hh ~");
        assert_eq!(b.warnings.len(), 1);
        assert_eq!(b.warnings[0].message, "drums bar 2: 7 steps -> 7:4 tuplet");
    }

    #[test]
    fn warnings_are_not_repeated_for_cycled_bars() {
        // A one-bar 5-split looped under a 3-bar melody warns once, not 3 times.
        let b = built("drums = drums | hh*5\nlead = piano | c4 | c4 | c4");
        assert_eq!(b.timeline.num_bars, 3);
        assert_eq!(b.warnings.len(), 1);
        assert_eq!(b.warnings[0].message, "drums bar 1: 5 steps -> 5:4 tuplet");
    }

    #[test]
    fn triplets_are_silent() {
        for src in [
            "lead = piano | c4 e4 g4",
            "lead = piano | c4 [e4 f4 g4] ~ ~",
            "lead = piano | c4*6",
            "lead = piano | c4*12",
        ] {
            assert!(built(src).warnings.is_empty(), "{src}");
        }
    }

    #[test]
    fn pitch_spelling_survives() {
        let b = built("lead = piano | a#3 bb3");
        let bar = &b.timeline.tracks[0].bars[0];
        let kinds: Vec<SoundKind> = bar
            .tree
            .leaves()
            .iter()
            .map(|l| match &l.content {
                Content::Sounds(s) => s[0].kind,
                _ => panic!(),
            })
            .collect();
        assert_eq!(kinds[0], SoundKind::Note(parse_pitch("a#3").unwrap()));
        assert_eq!(kinds[1], SoundKind::Note(parse_pitch("bb3").unwrap()));
    }
}
