//! Song source parsing: headers, tracks, sections and pattern steps.
//!
//! A song is a list of `key = value` lines. `name`, `meter`, `tempo` and
//! `key` are headers; keys starting with `&` define sections; every other key
//! defines a track:
//!
//! ```text
//! lead  = piano | c4 ~ a3 c4 | &verse*2
//! &verse = c4 e4 g4 c5 | d4 f4 a4 d5
//! ```
//!
//! `#` starts a comment when it is at the start of a line or follows
//! whitespace, so sharps like `c#4` are not mistaken for comments.

use crate::gm::{self, DrumHit, Instrument};
use std::fmt;

/// A 1-based line and column in the source file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl fmt::Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.col)
    }
}

/// A build error, located in the source when possible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub message: String,
    pub pos: Option<Pos>,
}

impl Error {
    pub fn at(pos: Pos, message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
            pos: Some(pos),
        }
    }

    pub fn new(message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
            pos: None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.pos {
            Some(pos) => write!(f, "{pos}: {}", self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for Error {}

/// A non-fatal diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub message: String,
    pub pos: Option<Pos>,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.pos {
            Some(pos) => write!(f, "{pos}: {}", self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

// ---------------------------------------------------------------------------
// Data model
// ---------------------------------------------------------------------------

/// Time signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meter {
    pub num: u32,
    pub den: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Major,
    Minor,
}

/// Key signature: tonic spelling and mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// Letter index, 0 = C ... 6 = B.
    pub letter: u8,
    pub alter: i8,
    pub mode: Mode,
}

/// Song-wide settings from the header lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub name: Option<String>,
    pub meter: Meter,
    /// Quarter notes per minute.
    pub tempo: u32,
    pub key: Key,
}

impl Default for Meta {
    fn default() -> Self {
        Meta {
            name: None,
            meter: Meter { num: 4, den: 4 },
            tempo: 120,
            key: Key {
                letter: 0,
                alter: 0,
                mode: Mode::Major,
            },
        }
    }
}

/// A spelled pitch in scientific pitch notation (`c4` = middle C).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pitch {
    /// Letter index, 0 = C ... 6 = B.
    pub letter: u8,
    /// Semitones: +1 sharp, -1 flat, +2 double sharp, ...
    pub alter: i8,
    pub octave: i8,
}

const LETTER_SEMITONES: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const LETTERS: [char; 7] = ['c', 'd', 'e', 'f', 'g', 'a', 'b'];

impl Pitch {
    /// MIDI note number (middle C = 60). May be outside 0-127 before
    /// validation.
    pub fn midi(self) -> i32 {
        12 * (self.octave as i32 + 1) + LETTER_SEMITONES[self.letter as usize] + self.alter as i32
    }

    pub fn letter_char(self) -> char {
        LETTERS[self.letter as usize]
    }
}

/// One sounding item: a pitch on pitched tracks or a hit on drums tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundKind {
    Note(Pitch),
    Hit(DrumHit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Atom {
    pub kind: SoundKind,
    pub accent: bool,
    pub pos: Pos,
}

/// A pattern step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Rest(Pos),
    Hold(Pos),
    /// One note/hit, or several sounding together (`[c4,e4,g4]`).
    Sound(Vec<Atom>),
    /// `[a b c]`: subdivides the step's slice.
    Group(Vec<Step>, Pos),
    /// `<a b>`: one child per song bar, in turn.
    Alt(Vec<Step>, Pos),
    /// `x*N`: `x` N times within the step's slice.
    Repeat(Box<Step>, usize, Pos),
}

/// One bar: its top-level steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    pub steps: Vec<Step>,
    pub pos: Pos,
}

/// What can fill a `|` slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BarItem {
    Bar(Bar),
    /// `&name*times`
    Ref {
        name: String,
        times: usize,
        pos: Pos,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackDef {
    pub name: String,
    pub instrument: Instrument,
    pub items: Vec<BarItem>,
    pub pos: Pos,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionDef {
    /// Without the leading `&`.
    pub name: String,
    pub instrument: Option<Instrument>,
    pub items: Vec<BarItem>,
    pub pos: Pos,
}

/// A parsed song file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub meta: Meta,
    pub tracks: Vec<TrackDef>,
    pub sections: Vec<SectionDef>,
}

// ---------------------------------------------------------------------------
// Line level
// ---------------------------------------------------------------------------

/// Column (1-based, in characters) of byte offset `byte` in `line`.
fn col_of(line: &str, byte: usize) -> usize {
    line[..byte].chars().count() + 1
}

/// Byte offset where a comment starts, if any.
fn comment_start(line: &str) -> Option<usize> {
    let mut prev_ws = true;
    for (i, c) in line.char_indices() {
        if c == '#' && prev_ws {
            return Some(i);
        }
        prev_ws = c.is_whitespace();
    }
    None
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Parse a whole song file.
pub fn parse(source: &str) -> Result<Song> {
    let mut meta = Meta::default();
    let mut seen_headers: Vec<(&str, usize)> = Vec::new();
    let mut tracks: Vec<TrackDef> = Vec::new();
    let mut sections: Vec<SectionDef> = Vec::new();

    for (index, raw) in source.lines().enumerate() {
        let line_no = index + 1;
        let line = match comment_start(raw) {
            Some(c) => &raw[..c],
            None => raw,
        };
        if line.trim().is_empty() {
            continue;
        }
        let lead = line.len() - line.trim_start().len();
        let pos_of = |byte: usize| Pos {
            line: line_no,
            col: col_of(raw, byte),
        };
        let Some(eq) = line.find('=') else {
            return Err(Error::at(pos_of(lead), "expected `key = value`"));
        };
        let key = line[..eq].trim();
        let value_start = eq + 1 + (line[eq + 1..].len() - line[eq + 1..].trim_start().len());
        let value = line[value_start..].trim_end();
        let key_pos = pos_of(lead);
        let value_pos = pos_of(value_start);

        if matches!(key, "name" | "meter" | "tempo" | "key") {
            if let Some((_, first)) = seen_headers.iter().find(|(k, _)| *k == key) {
                return Err(Error::at(
                    key_pos,
                    format!("duplicate header `{key}` (first set on line {first})"),
                ));
            }
            seen_headers.push((key, line_no));
            match key {
                "name" => meta.name = Some(value.to_string()),
                "meter" => meta.meter = parse_meter(value, value_pos)?,
                "tempo" => meta.tempo = parse_tempo(value, value_pos)?,
                _ => meta.key = parse_key(value, value_pos)?,
            }
            continue;
        }

        let ctx = LineCtx { raw, line: line_no };
        if let Some(name) = key.strip_prefix('&') {
            if !is_identifier(name) {
                return Err(Error::at(key_pos, format!("invalid section name `{key}`")));
            }
            if let Some(first) = sections.iter().find(|s| s.name == name) {
                return Err(Error::at(
                    key_pos,
                    format!(
                        "duplicate section `&{name}` (first defined on line {})",
                        first.pos.line
                    ),
                ));
            }
            let (instrument, items) = parse_section_value(&ctx, value_start, value)?;
            sections.push(SectionDef {
                name: name.to_string(),
                instrument,
                items,
                pos: key_pos,
            });
        } else {
            if !is_identifier(key) {
                return Err(Error::at(key_pos, format!("invalid track name `{key}`")));
            }
            if let Some(first) = tracks.iter().find(|t| t.name == key) {
                return Err(Error::at(
                    key_pos,
                    format!(
                        "duplicate track `{key}` (first defined on line {})",
                        first.pos.line
                    ),
                ));
            }
            let (instrument, items) = parse_track_value(&ctx, value_start, value, key)?;
            tracks.push(TrackDef {
                name: key.to_string(),
                instrument,
                items,
                pos: key_pos,
            });
        }
    }

    Ok(Song {
        meta,
        tracks,
        sections,
    })
}

fn parse_meter(value: &str, pos: Pos) -> Result<Meter> {
    let bad = || {
        Error::at(
            pos,
            format!("invalid meter `{value}` (expected e.g. `4/4` or `6/8`)"),
        )
    };
    let (n, d) = value.split_once('/').ok_or_else(bad)?;
    let num: u32 = n.trim().parse().map_err(|_| bad())?;
    let den: u32 = d.trim().parse().map_err(|_| bad())?;
    if !(1..=32).contains(&num) || !den.is_power_of_two() || den > 64 {
        return Err(bad());
    }
    Ok(Meter { num, den })
}

fn parse_tempo(value: &str, pos: Pos) -> Result<u32> {
    match value.parse::<u32>() {
        Ok(t) if (1..=1000).contains(&t) => Ok(t),
        _ => Err(Error::at(
            pos,
            format!("invalid tempo `{value}` (expected quarter notes per minute, 1-1000)"),
        )),
    }
}

fn parse_key(value: &str, pos: Pos) -> Result<Key> {
    let bad = || {
        Error::at(
            pos,
            format!("invalid key `{value}` (expected e.g. `f major` or `c# minor`)"),
        )
    };
    let mut parts = value.split_whitespace();
    let tonic = parts.next().ok_or_else(bad)?;
    let mode = match parts.next() {
        None | Some("major") => Mode::Major,
        Some("minor") => Mode::Minor,
        Some(_) => return Err(bad()),
    };
    if parts.next().is_some() {
        return Err(bad());
    }
    let (letter, alter, rest) = parse_letter_and_accidentals(tonic).ok_or_else(bad)?;
    if !rest.is_empty() {
        return Err(bad());
    }
    Ok(Key {
        letter,
        alter,
        mode,
    })
}

/// `c`, `c#`, `cs`, `bb`, ... Returns letter, alteration and the remainder.
fn parse_letter_and_accidentals(s: &str) -> Option<(u8, i8, &str)> {
    let mut chars = s.char_indices();
    let (_, first) = chars.next()?;
    let letter = LETTERS
        .iter()
        .position(|&l| l == first.to_ascii_lowercase())? as u8;
    let mut alter: i8 = 0;
    let mut end = first.len_utf8();
    for (i, c) in chars {
        match c {
            '#' | 's' => alter += 1,
            'b' => alter -= 1,
            _ => {
                end = i;
                return Some((letter, alter, &s[end..]));
            }
        }
        end = i + c.len_utf8();
    }
    Some((letter, alter, &s[end..]))
}

/// Parse a pitch like `c4`, `f#3`, `bb5`, `as3`.
pub fn parse_pitch(s: &str) -> Option<Pitch> {
    let (letter, alter, rest) = parse_letter_and_accidentals(s)?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let octave: i8 = rest.parse().ok()?;
    Some(Pitch {
        letter,
        alter,
        octave,
    })
}

struct LineCtx<'a> {
    raw: &'a str,
    line: usize,
}

impl LineCtx<'_> {
    fn pos(&self, byte: usize) -> Pos {
        Pos {
            line: self.line,
            col: col_of(self.raw, byte),
        }
    }
}

/// Split `value` (starting at byte `start` of the line) on `|`, returning each
/// segment with its byte offset.
fn split_slots(start: usize, value: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut offset = start;
    for seg in value.split('|') {
        out.push((offset, seg));
        offset += seg.len() + 1;
    }
    out
}

/// Bar slots after the instrument: trailing empty slots are ignored, other
/// empty slots are errors.
fn parse_slots(ctx: &LineCtx, slots: &[(usize, &str)]) -> Result<Vec<BarItem>> {
    let last_non_empty = slots.iter().rposition(|(_, s)| !s.trim().is_empty());
    let Some(last) = last_non_empty else {
        return Ok(Vec::new());
    };
    let mut items = Vec::new();
    for &(offset, seg) in &slots[..=last] {
        if seg.trim().is_empty() {
            return Err(Error::at(ctx.pos(offset), "empty bar"));
        }
        items.extend(parse_slot(ctx, offset, seg)?);
    }
    Ok(items)
}

fn parse_track_value(
    ctx: &LineCtx,
    start: usize,
    value: &str,
    track: &str,
) -> Result<(Instrument, Vec<BarItem>)> {
    let slots = split_slots(start, value);
    let (inst_offset, inst_text) = slots[0];
    let name = inst_text.trim();
    let inst_pos = ctx.pos(inst_offset + (inst_text.len() - inst_text.trim_start().len()));
    if name.is_empty() {
        return Err(Error::at(
            inst_pos,
            format!("track `{track}` needs an instrument: `{track} = piano | ...`"),
        ));
    }
    let instrument = lookup_instrument(name, inst_pos)?;
    let items = parse_slots(ctx, &slots[1..])?;
    if items.is_empty() {
        return Err(Error::at(inst_pos, format!("track `{track}` has no bars")));
    }
    Ok((instrument, items))
}

fn lookup_instrument(name: &str, pos: Pos) -> Result<Instrument> {
    gm::instrument(name).ok_or_else(|| {
        let hint = match gm::suggest_instrument(name) {
            Some(s) => format!("; did you mean `{s}`?"),
            None => "; run `music-coder instruments` for the list".to_string(),
        };
        Error::at(pos, format!("unknown instrument `{name}`{hint}"))
    })
}

fn parse_section_value(
    ctx: &LineCtx,
    start: usize,
    value: &str,
) -> Result<(Option<Instrument>, Vec<BarItem>)> {
    let slots = split_slots(start, value);
    let first = slots[0].1.trim();
    // The first slot is an instrument when it is a single known name.
    let (instrument, rest) = match gm::instrument(first) {
        Some(inst) if slots.len() > 1 => (Some(inst), &slots[1..]),
        _ => (None, &slots[..]),
    };
    let items = parse_slots(ctx, rest)?;
    if items.is_empty() {
        return Err(Error::at(ctx.pos(start), "section has no bars"));
    }
    Ok((instrument, items))
}

/// One `|` slot: either section references or a bar of steps.
fn parse_slot(ctx: &LineCtx, offset: usize, seg: &str) -> Result<Vec<BarItem>> {
    let lead = seg.len() - seg.trim_start().len();
    let pos = ctx.pos(offset + lead);
    if seg.trim_start().starts_with('&') {
        let mut items = Vec::new();
        let mut byte = offset;
        for word in seg.split(' ') {
            let word_offset = byte;
            byte += word.len() + 1;
            let word = word.trim();
            if word.is_empty() {
                continue;
            }
            let word_pos = ctx.pos(word_offset + (byte - word_offset - 1 - word.len()));
            let Some(reference) = word.strip_prefix('&') else {
                return Err(Error::at(
                    word_pos,
                    "a bar slot holds either section references or notes, not both",
                ));
            };
            let (name, times) = match reference.split_once('*') {
                Some((n, t)) => match t.parse::<usize>() {
                    Ok(t) if t >= 1 => (n, t),
                    _ => {
                        return Err(Error::at(
                            word_pos,
                            format!("invalid repeat count in `{word}`"),
                        ));
                    }
                },
                None => (reference, 1),
            };
            if !is_identifier(name) {
                return Err(Error::at(
                    word_pos,
                    format!("invalid section reference `{word}`"),
                ));
            }
            items.push(BarItem::Ref {
                name: name.to_string(),
                times,
                pos: word_pos,
            });
        }
        return Ok(items);
    }
    let steps = StepParser::new(ctx, offset, seg).parse_bar()?;
    Ok(vec![BarItem::Bar(Bar { steps, pos })])
}

// ---------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------

struct StepParser<'a> {
    ctx: &'a LineCtx<'a>,
    /// Characters with their byte offset in the line.
    chars: Vec<(usize, char)>,
    i: usize,
    end_offset: usize,
}

impl<'a> StepParser<'a> {
    fn new(ctx: &'a LineCtx<'a>, offset: usize, seg: &str) -> Self {
        StepParser {
            ctx,
            chars: seg.char_indices().map(|(i, c)| (offset + i, c)).collect(),
            i: 0,
            end_offset: offset + seg.len(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).map(|&(_, c)| c)
    }

    fn pos(&self) -> Pos {
        let byte = self.chars.get(self.i).map_or(self.end_offset, |&(b, _)| b);
        self.ctx.pos(byte)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.i += 1;
        }
    }

    fn parse_bar(mut self) -> Result<Vec<Step>> {
        let steps = self.parse_seq(&[])?;
        if let Some(c) = self.peek() {
            return Err(Error::at(self.pos(), format!("unmatched `{c}`")));
        }
        Ok(steps)
    }

    /// Steps until end of input or one of `stops` (not consumed).
    fn parse_seq(&mut self, stops: &[char]) -> Result<Vec<Step>> {
        let mut steps = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None => return Ok(steps),
                Some(c) if stops.contains(&c) => return Ok(steps),
                Some(_) => steps.push(self.parse_step()?),
            }
        }
    }

    fn parse_step(&mut self) -> Result<Step> {
        let pos = self.pos();
        let c = self.peek().expect("parse_step at end");
        let mut step = match c {
            '~' => {
                self.i += 1;
                Step::Rest(pos)
            }
            '.' => {
                self.i += 1;
                Step::Hold(pos)
            }
            '[' => {
                self.i += 1;
                self.parse_bracket(pos)?
            }
            '<' => {
                self.i += 1;
                let children = self.parse_seq(&['>', ']', ','])?;
                if self.peek() != Some('>') {
                    return Err(Error::at(pos, "unmatched `<`"));
                }
                self.i += 1;
                if children.is_empty() {
                    return Err(Error::at(pos, "empty alternation `<>`"));
                }
                Step::Alt(children, pos)
            }
            ']' | '>' | ',' => return Err(Error::at(pos, format!("unexpected `{c}`"))),
            '&' => {
                return Err(Error::at(
                    pos,
                    "section references must fill a whole bar slot: `| &name |`",
                ));
            }
            c if c.is_ascii_alphanumeric() || c == '#' => {
                let word = self.read_word();
                Step::Sound(vec![self.atom(&word, pos)?])
            }
            c => return Err(Error::at(pos, format!("unexpected `{c}`"))),
        };
        // Suffixes: `^` accent, `*N` repeat, in any order.
        loop {
            match self.peek() {
                Some('^') => {
                    let accent_pos = self.pos();
                    self.i += 1;
                    accent(&mut step, accent_pos)?;
                }
                Some('*') => {
                    let star_pos = self.pos();
                    self.i += 1;
                    let digits = self.read_word();
                    match digits.parse::<usize>() {
                        Ok(n) if n >= 1 => step = Step::Repeat(Box::new(step), n, star_pos),
                        _ => {
                            return Err(Error::at(
                                star_pos,
                                "expected a repeat count after `*`, e.g. `hh*8`",
                            ));
                        }
                    }
                }
                _ => return Ok(step),
            }
        }
    }

    /// After `[`: a group `[a b]` or a stack `[a,b]`.
    fn parse_bracket(&mut self, open: Pos) -> Result<Step> {
        let mut parts: Vec<(Pos, Vec<Step>)> = Vec::new();
        loop {
            self.skip_ws();
            let part_pos = self.pos();
            let seq = self.parse_seq(&[']', ',', '>'])?;
            parts.push((part_pos, seq));
            match self.peek() {
                Some(']') => {
                    self.i += 1;
                    break;
                }
                Some(',') => self.i += 1,
                _ => return Err(Error::at(open, "unmatched `[`")),
            }
        }
        if parts.len() == 1 {
            let (_, seq) = parts.pop().expect("one part");
            if seq.is_empty() {
                return Err(Error::at(open, "empty group `[]`"));
            }
            return Ok(Step::Group(seq, open));
        }
        let mut atoms = Vec::new();
        for (part_pos, seq) in parts {
            match seq.as_slice() {
                [Step::Sound(inner)] if inner.len() == 1 => atoms.push(inner[0]),
                _ => {
                    return Err(Error::at(
                        part_pos,
                        "stacked items (`[a,b]`) must be single notes or drum hits",
                    ));
                }
            }
        }
        Ok(Step::Sound(atoms))
    }

    fn read_word(&mut self) -> String {
        let mut word = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '#' || c == '_' {
                word.push(c);
                self.i += 1;
            } else {
                break;
            }
        }
        word
    }

    fn atom(&self, word: &str, pos: Pos) -> Result<Atom> {
        if let Some(pitch) = parse_pitch(word) {
            if !(0..=127).contains(&pitch.midi()) {
                return Err(Error::at(
                    pos,
                    format!("note `{word}` is out of range (MIDI notes 0-127, C-1 to G9)"),
                ));
            }
            return Ok(Atom {
                kind: SoundKind::Note(pitch),
                accent: false,
                pos,
            });
        }
        if let Some(hit) = gm::drum_hit(word) {
            return Ok(Atom {
                kind: SoundKind::Hit(hit),
                accent: false,
                pos,
            });
        }
        Err(Error::at(pos, format!("unknown note or drum hit `{word}`")))
    }
}

/// Apply a `^` suffix to a step.
fn accent(step: &mut Step, pos: Pos) -> Result<()> {
    match step {
        Step::Sound(atoms) => {
            for a in atoms {
                a.accent = true;
            }
            Ok(())
        }
        Step::Repeat(inner, _, _) => accent(inner, pos),
        Step::Rest(_) | Step::Hold(_) => Err(Error::at(
            pos,
            "`^` accents notes, chords and drum hits, not rests or holds",
        )),
        Step::Group(..) | Step::Alt(..) => Err(Error::at(
            pos,
            "`^` accents notes, chords and drum hits; accent the notes inside the group",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(src: &str) -> Error {
        parse(src).expect_err("expected an error")
    }

    fn bar_steps(src: &str) -> Vec<Step> {
        let song = parse(src).unwrap();
        match &song.tracks[0].items[0] {
            BarItem::Bar(b) => b.steps.clone(),
            other => panic!("expected a bar, got {other:?}"),
        }
    }

    fn atoms(step: &Step) -> &[Atom] {
        match step {
            Step::Sound(a) => a,
            other => panic!("expected a sound, got {other:?}"),
        }
    }

    // -- 2.1 errors with locations --

    #[test]
    fn unmatched_bracket_reports_line_and_column() {
        let e = err("tempo = 100\nlead = piano | c4 [e4 g4");
        assert_eq!(e.pos, Some(Pos { line: 2, col: 19 }));
        assert!(e.message.contains("unmatched `[`"), "{e}");
    }

    #[test]
    fn error_display_includes_position() {
        let e = err("lead = piano | c4 ]");
        assert_eq!(e.to_string(), "1:19: unexpected `]`");
    }

    // -- 2.2 headers --

    #[test]
    fn headers_are_read() {
        let song = parse(
            "name = Coffee Break\nmeter = 3/4\ntempo = 100\nkey = f major\nlead = piano | c4",
        )
        .unwrap();
        assert_eq!(song.meta.name.as_deref(), Some("Coffee Break"));
        assert_eq!(song.meta.meter, Meter { num: 3, den: 4 });
        assert_eq!(song.meta.tempo, 100);
        assert_eq!(
            song.meta.key,
            Key {
                letter: 3,
                alter: 0,
                mode: Mode::Major
            }
        );
    }

    #[test]
    fn missing_headers_use_defaults() {
        let song = parse("lead = piano | c4").unwrap();
        assert_eq!(song.meta, Meta::default());
        assert_eq!(song.meta.meter, Meter { num: 4, den: 4 });
        assert_eq!(song.meta.tempo, 120);
        assert_eq!(song.meta.name, None);
    }

    #[test]
    fn invalid_header_values() {
        for (src, needle) in [
            ("meter = 4/5", "4/5"),
            ("tempo = fast", "fast"),
            ("key = h major", "h major"),
        ] {
            let e = err(src);
            assert_eq!(e.pos.map(|p| p.line), Some(1));
            assert!(e.message.contains(needle), "{e}");
        }
    }

    #[test]
    fn minor_and_accidental_keys() {
        let song = parse("key = c# minor").unwrap();
        assert_eq!(
            song.meta.key,
            Key {
                letter: 0,
                alter: 1,
                mode: Mode::Minor
            }
        );
        let song = parse("key = bb").unwrap();
        assert_eq!(song.meta.key.alter, -1);
    }

    #[test]
    fn comments_but_not_sharps() {
        let song = parse("# a comment\ntempo = 90 # trailing\nlead = piano | c#4 # note").unwrap();
        assert_eq!(song.meta.tempo, 90);
        let steps = match &song.tracks[0].items[0] {
            BarItem::Bar(b) => &b.steps,
            _ => unreachable!(),
        };
        assert_eq!(steps.len(), 1);
        assert_eq!(
            atoms(&steps[0])[0].kind,
            SoundKind::Note(Pitch {
                letter: 0,
                alter: 1,
                octave: 4
            })
        );
    }

    // -- 2.3 pitches --

    #[test]
    fn enharmonic_spellings_stay_distinct() {
        let sharp = parse_pitch("a#3").unwrap();
        let alias = parse_pitch("as3").unwrap();
        let flat = parse_pitch("bb3").unwrap();
        assert_eq!(sharp.midi(), 58);
        assert_eq!(flat.midi(), 58);
        assert_eq!(sharp, alias);
        assert_ne!(sharp, flat);
        assert_eq!((flat.letter_char(), flat.alter), ('b', -1));
    }

    #[test]
    fn middle_c_and_a440() {
        assert_eq!(parse_pitch("c4").unwrap().midi(), 60);
        assert_eq!(parse_pitch("a4").unwrap().midi(), 69);
    }

    #[test]
    fn out_of_range_note() {
        let e = err("lead = piano | c4 c10");
        assert!(e.message.contains("`c10` is out of range"), "{e}");
        assert_eq!(e.pos, Some(Pos { line: 1, col: 19 }));
    }

    // -- 2.5 steps --

    #[test]
    fn rests_holds_groups_alternation_repeat() {
        let steps = bar_steps("lead = piano | c4 ~ . [e4 g4] <a4 b4> hh*8");
        assert_eq!(steps.len(), 6);
        assert!(matches!(steps[1], Step::Rest(_)));
        assert!(matches!(steps[2], Step::Hold(_)));
        assert!(matches!(&steps[3], Step::Group(c, _) if c.len() == 2));
        assert!(matches!(&steps[4], Step::Alt(c, _) if c.len() == 2));
        assert!(matches!(&steps[5], Step::Repeat(_, 8, _)));
    }

    #[test]
    fn stacks_and_accents() {
        let steps = bar_steps("lead = piano | [c4,e4,g4]^ c4^ e4*2^");
        let chord = atoms(&steps[0]);
        assert_eq!(chord.len(), 3);
        assert!(chord.iter().all(|a| a.accent));
        assert!(atoms(&steps[1])[0].accent);
        match &steps[2] {
            Step::Repeat(inner, 2, _) => assert!(atoms(inner)[0].accent),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn drum_hits_parse() {
        let steps = bar_steps("drums = drums | [bd,hh] hh [sn,hh] hh");
        match atoms(&steps[0])[0].kind {
            SoundKind::Hit(h) => assert_eq!(h.name, "bd"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn sequence_inside_stack_is_rejected() {
        let e = err("lead = piano | [c4 e4, g4]");
        assert!(e.message.contains("single notes or drum hits"), "{e}");
    }

    #[test]
    fn accent_on_rest_or_hold_is_rejected() {
        let e = err("lead = piano | c4 ~^");
        assert!(e.message.contains("not rests or holds"), "{e}");
        assert_eq!(e.pos, Some(Pos { line: 1, col: 20 }));
        let e = err("lead = piano | c4 .^");
        assert!(e.message.contains("not rests or holds"), "{e}");
    }

    #[test]
    fn unknown_word() {
        let e = err("lead = piano | c4 xyz");
        assert!(e.message.contains("unknown note or drum hit `xyz`"), "{e}");
    }

    // -- 2.6 tracks and sections --

    #[test]
    fn track_definition() {
        let song = parse("lead = piano | c4 ~ a3 c4 | d4 ~ c4 ~").unwrap();
        let t = &song.tracks[0];
        assert_eq!(t.name, "lead");
        assert_eq!(t.instrument, Instrument::Program(0));
        assert_eq!(t.items.len(), 2);
    }

    #[test]
    fn trailing_bar_separator_is_ignored() {
        let song = parse("lead = piano | c4 | d4 |").unwrap();
        assert_eq!(song.tracks[0].items.len(), 2);
        assert!(
            err("lead = piano | c4 | | d4")
                .message
                .contains("empty bar")
        );
    }

    #[test]
    fn duplicate_track_names_both_lines() {
        let e = err("lead = piano | c4\nlead = piano | d4");
        assert_eq!(e.pos.map(|p| p.line), Some(2));
        assert!(e.message.contains("line 1"), "{e}");
    }

    #[test]
    fn unknown_instrument_suggests() {
        let e = err("bass = acustic_bass | c2");
        assert!(
            e.message.contains("unknown instrument `acustic_bass`"),
            "{e}"
        );
        assert!(e.message.contains("did you mean `acoustic_bass`"), "{e}");
        assert_eq!(e.pos, Some(Pos { line: 1, col: 8 }));
    }

    #[test]
    fn section_reference() {
        let song = parse("&verse = c4 e4 g4 c5 | d4 f4 a4 d5\nlead = piano | &verse*2 | c4 ~ ~ ~")
            .unwrap();
        assert_eq!(song.sections[0].name, "verse");
        assert_eq!(song.sections[0].instrument, None);
        let items = &song.tracks[0].items;
        assert!(matches!(&items[0], BarItem::Ref { name, times: 2, .. } if name == "verse"));
        assert!(matches!(&items[1], BarItem::Bar(_)));
    }

    #[test]
    fn section_with_instrument_and_shared_slot() {
        let song = parse("&a = violin | c4\n&b = d4\nlead = piano | &a &b*3 | e4").unwrap();
        assert_eq!(song.sections[0].instrument, gm::instrument("violin"));
        assert_eq!(song.sections[1].instrument, None);
        assert_eq!(song.tracks[0].items.len(), 3);
    }

    #[test]
    fn duplicate_section() {
        let e = err("&a = c4\n&a = d4");
        assert!(e.message.contains("duplicate section `&a`"), "{e}");
    }

    #[test]
    fn mixed_reference_slot() {
        let e = err("&a = c4\nlead = piano | &a c4");
        assert!(e.message.contains("not both"), "{e}");
    }
}
