//! Flat note events for playback and MIDI.
//!
//! [`perform`] walks the timeline, joins tied leaves into single notes and
//! returns note-on/off and program-change events in absolute song time.

use crate::gm::Instrument;
use crate::syntax::{Error, SoundKind};
use crate::timeline::{Content, Time, Timeline};
use num_traits::{ToPrimitive, Zero};

pub const DRUM_CHANNEL: u8 = 9;
pub const VELOCITY: u8 = 80;
pub const ACCENT_VELOCITY: u8 = 110;
/// Pitched tracks get one channel each, skipping the drum channel.
pub const MAX_PITCHED_TRACKS: usize = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    NoteOff {
        key: u8,
    },
    /// 0-based General MIDI program.
    Program(u8),
    NoteOn {
        key: u8,
        velocity: u8,
    },
}

impl EventKind {
    /// Order of events at the same instant: offs first so a repeated note
    /// restarts cleanly, then program changes, then ons.
    fn rank(self) -> u8 {
        match self {
            EventKind::NoteOff { .. } => 0,
            EventKind::Program(_) => 1,
            EventKind::NoteOn { .. } => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// Whole notes from the start of the song.
    pub time: Time,
    /// Index into [`Timeline::tracks`].
    pub track: usize,
    pub channel: u8,
    pub kind: EventKind,
}

#[derive(Clone, Debug)]
pub struct Performance {
    /// Sorted by time.
    pub events: Vec<Event>,
    /// MIDI channel of each track.
    pub channels: Vec<u8>,
    /// Song length in whole notes (all bars).
    pub length: Time,
    /// Quarter notes per minute.
    pub tempo: u32,
}

impl Performance {
    /// Seconds from the start of the song to `time`.
    pub fn seconds(&self, time: Time) -> f64 {
        seconds(time, self.tempo)
    }
}

/// Seconds for `time` whole notes at `tempo` quarter notes per minute.
pub fn seconds(time: Time, tempo: u32) -> f64 {
    time.to_f64().unwrap_or(0.0) * 4.0 * 60.0 / tempo as f64
}

/// Assign channels: pitched tracks in file order skipping channel 10 (index
/// 9); all drums tracks share channel 10.
pub fn channels(tl: &Timeline) -> Result<Vec<u8>, Error> {
    let pitched = tl.tracks.iter().filter(|t| !t.is_drums()).count();
    if pitched > MAX_PITCHED_TRACKS {
        return Err(Error::new(format!(
            "this song has {pitched} pitched tracks, but at most {MAX_PITCHED_TRACKS} are supported (16 MIDI channels, one reserved for drums)"
        )));
    }
    let mut next = 0u8;
    Ok(tl
        .tracks
        .iter()
        .map(|t| {
            if t.is_drums() {
                DRUM_CHANNEL
            } else {
                if next == DRUM_CHANNEL {
                    next += 1;
                }
                next += 1;
                next - 1
            }
        })
        .collect())
}

pub fn perform(tl: &Timeline) -> Result<Performance, Error> {
    let channels = channels(tl)?;
    let mut events = Vec::new();
    for (ti, track) in tl.tracks.iter().enumerate() {
        let channel = channels[ti];
        // Program changes at the start and wherever a section switches
        // instrument.
        let mut current: Option<Instrument> = None;
        for (bi, bar) in track.bars.iter().enumerate() {
            if let Instrument::Program(p) = bar.instrument
                && current != Some(bar.instrument)
            {
                events.push(Event {
                    time: tl.bar_len * bi as i64,
                    track: ti,
                    channel,
                    kind: EventKind::Program(p),
                });
            }
            current = Some(bar.instrument);
        }

        let leaves: Vec<(Time, &crate::timeline::Leaf)> = track
            .bars
            .iter()
            .enumerate()
            .flat_map(|(bi, bar)| {
                let offset = tl.bar_len * bi as i64;
                bar.tree
                    .leaves()
                    .into_iter()
                    .map(move |l| (offset + l.start, l))
            })
            .collect();
        for (i, (start, leaf)) in leaves.iter().enumerate() {
            let Content::Sounds(sounds) = &leaf.content else {
                continue;
            };
            if leaf.tie_in {
                continue;
            }
            let mut dur = leaf.dur;
            let mut j = i;
            while leaves[j].1.tie_out && j + 1 < leaves.len() {
                j += 1;
                dur += leaves[j].1.dur;
            }
            for s in sounds {
                let key = match s.kind {
                    SoundKind::Note(p) => p.midi() as u8,
                    SoundKind::Hit(h) => h.key,
                };
                let velocity = if s.accent { ACCENT_VELOCITY } else { VELOCITY };
                events.push(Event {
                    time: *start,
                    track: ti,
                    channel,
                    kind: EventKind::NoteOn { key, velocity },
                });
                events.push(Event {
                    time: *start + dur,
                    track: ti,
                    channel,
                    kind: EventKind::NoteOff { key },
                });
            }
        }
    }
    events.sort_by(|a, b| a.time.cmp(&b.time).then(a.kind.rank().cmp(&b.kind.rank())));
    Ok(Performance {
        events,
        channels,
        length: if tl.num_bars == 0 {
            Time::zero()
        } else {
            tl.bar_len * tl.num_bars as i64
        },
        tempo: tl.meta.tempo,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::build_source;

    fn perf(src: &str) -> Performance {
        perform(&build_source(src).unwrap().timeline).unwrap()
    }

    fn ons(p: &Performance) -> Vec<(u8, u8, u8)> {
        p.events
            .iter()
            .filter_map(|e| match e.kind {
                EventKind::NoteOn { key, velocity } => Some((e.channel, key, velocity)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn backbeat_keys() {
        let p = perf("drums = drums | bd sn bd sn");
        let keys: Vec<(u8, u8)> = ons(&p).iter().map(|(c, k, _)| (*c, *k)).collect();
        assert_eq!(keys, [(9, 36), (9, 38), (9, 36), (9, 38)]);
        // No program change on the drum channel.
        assert!(
            !p.events
                .iter()
                .any(|e| matches!(e.kind, EventKind::Program(_)))
        );
    }

    #[test]
    fn accent_is_louder() {
        let p = perf("lead = piano | c4^ e4 g4 c5");
        let vels: Vec<u8> = ons(&p).iter().map(|(_, _, v)| *v).collect();
        assert_eq!(vels, [110, 80, 80, 80]);
    }

    #[test]
    fn held_note_length() {
        let p = perf("tempo = 120\nlead = piano | c4 . . e4");
        let at =
            |kind: EventKind| p.seconds(p.events.iter().find(|e| e.kind == kind).unwrap().time);
        assert_eq!(
            at(EventKind::NoteOn {
                key: 60,
                velocity: 80
            }),
            0.0
        );
        assert_eq!(at(EventKind::NoteOff { key: 60 }), 1.5);
        assert_eq!(
            at(EventKind::NoteOn {
                key: 64,
                velocity: 80
            }),
            1.5
        );
        // Only one note-on for the held C.
        assert_eq!(ons(&p).len(), 2);
    }

    #[test]
    fn hold_across_barline_is_one_note() {
        let p = perf("tempo = 120\nlead = piano | c4 e4 g4 c5 | . ~ ~ ~");
        let off = p
            .events
            .iter()
            .find(|e| e.kind == EventKind::NoteOff { key: 72 })
            .unwrap();
        assert_eq!(off.time, Time::new(5, 4));
    }

    #[test]
    fn channels_skip_drums() {
        let src: String = (0..12)
            .map(|i| format!("t{i} = piano | c4\n"))
            .chain(std::iter::once("drums = drums | bd\n".to_string()))
            .collect();
        let p = perf(&src);
        assert_eq!(p.channels, [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 9]);
    }

    #[test]
    fn too_many_pitched_tracks() {
        let src: String = (0..16).map(|i| format!("t{i} = piano | c4\n")).collect();
        let tl = build_source(&src).unwrap().timeline;
        let e = perform(&tl).unwrap_err();
        assert!(e.message.contains("at most 15"), "{e}");
    }

    #[test]
    fn repeated_notes_restart() {
        let p = perf("lead = piano | c4 c4");
        let mid: Vec<EventKind> = p
            .events
            .iter()
            .filter(|e| e.time == Time::new(1, 2))
            .map(|e| e.kind)
            .collect();
        assert_eq!(
            mid,
            [
                EventKind::NoteOff { key: 60 },
                EventKind::NoteOn {
                    key: 60,
                    velocity: 80
                }
            ]
        );
    }

    #[test]
    fn section_instrument_changes_program() {
        let p = perf("&v = violin | c4\nlead = piano | c4 | &v");
        let programs: Vec<(Time, u8)> = p
            .events
            .iter()
            .filter_map(|e| match e.kind {
                EventKind::Program(p) => Some((e.time, p)),
                _ => None,
            })
            .collect();
        assert_eq!(programs, [(Time::zero(), 0), (Time::new(1, 1), 40)]);
    }
}
