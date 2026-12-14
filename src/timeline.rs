//! The exact-time timeline that every output reads.
//!
//! Each track has one [`Bar`] per song bar. A bar keeps the split structure of
//! its source as a tree of [`Node`]s, because that structure *is* the tuplet
//! structure the score needs. Times are exact fractions of a whole note,
//! relative to the start of the bar.

use crate::gm::Instrument;
use crate::syntax::{Meta, Pos, SoundKind};
use num_rational::Ratio;

/// A duration or position in whole notes.
pub type Time = Ratio<i64>;

#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    pub meta: Meta,
    /// Length of one bar in whole notes (`meter.num / meter.den`).
    pub bar_len: Time,
    pub num_bars: usize,
    pub tracks: Vec<Track>,
    /// Bar counts of sections the song repeats with `&name*N` (N >= 2), as
    /// candidate lengths for printed repeats.
    pub repeat_hints: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub name: String,
    /// The track's own instrument (sections may override it per bar).
    pub instrument: Instrument,
    pub bars: Vec<Bar>,
}

impl Track {
    pub fn is_drums(&self) -> bool {
        self.instrument.is_drums()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// Instrument this bar plays on (from the track or a section).
    pub instrument: Instrument,
    /// Always a [`Node::Split`] spanning the whole bar.
    pub tree: Node,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Leaf(Leaf),
    /// A slice divided evenly among its children.
    Split {
        start: Time,
        dur: Time,
        children: Vec<Node>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Leaf {
    pub start: Time,
    pub dur: Time,
    pub content: Content,
    /// Continues the previous leaf's sound (written as `.`).
    pub tie_in: bool,
    /// Continued by the next leaf.
    pub tie_out: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Rest,
    Sounds(Vec<Sound>),
    /// An unresolved `.`; never present in a finished timeline.
    Hold(Pos),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sound {
    pub kind: SoundKind,
    pub accent: bool,
}

impl Node {
    pub fn start(&self) -> Time {
        match self {
            Node::Leaf(l) => l.start,
            Node::Split { start, .. } => *start,
        }
    }

    pub fn dur(&self) -> Time {
        match self {
            Node::Leaf(l) => l.dur,
            Node::Split { dur, .. } => *dur,
        }
    }

    /// Leaves in time order.
    pub fn leaves(&self) -> Vec<&Leaf> {
        let mut out = Vec::new();
        fn walk<'a>(n: &'a Node, out: &mut Vec<&'a Leaf>) {
            match n {
                Node::Leaf(l) => out.push(l),
                Node::Split { children, .. } => children.iter().for_each(|c| walk(c, out)),
            }
        }
        walk(self, &mut out);
        out
    }

    /// Mutable leaves in time order.
    pub fn leaves_mut<'a>(&'a mut self, out: &mut Vec<&'a mut Leaf>) {
        match self {
            Node::Leaf(l) => out.push(l),
            Node::Split { children, .. } => {
                for c in children {
                    c.leaves_mut(out);
                }
            }
        }
    }
}

impl Bar {
    /// True if the bar contains no sound at all.
    pub fn is_silent(&self) -> bool {
        self.tree
            .leaves()
            .iter()
            .all(|l| matches!(l.content, Content::Rest))
    }
}
