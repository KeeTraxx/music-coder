//! Standard MIDI File export.
//!
//! Format 1 at 960 ticks per quarter note: track 0 carries tempo, time
//! signature and key signature; then one MIDI track per song track with its
//! name, program changes and notes.

use crate::perform::{EventKind, Performance};
use crate::syntax::{Key, Meta, Mode};
use crate::timeline::{Time, Timeline};
use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use num_traits::ToPrimitive;

pub const TICKS_PER_QUARTER: u16 = 960;

fn ticks(t: Time) -> u64 {
    (t * 4 * TICKS_PER_QUARTER as i64)
        .round()
        .to_u64()
        .unwrap_or(0)
}

/// Sharps (positive) or flats (negative) in a key signature, clamped to ±7.
pub fn key_fifths(key: Key) -> i8 {
    // Fifths of the natural-letter major keys C D E F G A B.
    const MAJOR: [i32; 7] = [0, 2, 4, -1, 1, 3, 5];
    let mut fifths = MAJOR[key.letter as usize] + 7 * key.alter as i32;
    if key.mode == Mode::Minor {
        fifths -= 3;
    }
    fifths.clamp(-7, 7) as i8
}

/// Turn (absolute tick, kind) pairs into delta-timed events.
fn delta_track(mut events: Vec<(u64, TrackEventKind<'_>)>) -> Vec<TrackEvent<'_>> {
    events.sort_by_key(|(t, _)| *t);
    let mut last = 0;
    let mut out: Vec<TrackEvent> = events
        .into_iter()
        .map(|(t, kind)| {
            let delta = (t - last) as u32;
            last = t;
            TrackEvent {
                delta: u28::new(delta),
                kind,
            }
        })
        .collect();
    out.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });
    out
}

fn conductor(meta: &Meta) -> Vec<TrackEvent<'static>> {
    let us_per_quarter = 60_000_000 / meta.tempo;
    let den_log2 = meta.meter.den.trailing_zeros() as u8;
    delta_track(vec![
        (
            0,
            TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us_per_quarter))),
        ),
        (
            0,
            TrackEventKind::Meta(MetaMessage::TimeSignature(
                meta.meter.num as u8,
                den_log2,
                24,
                8,
            )),
        ),
        (
            0,
            TrackEventKind::Meta(MetaMessage::KeySignature(
                key_fifths(meta.key),
                meta.key.mode == Mode::Minor,
            )),
        ),
    ])
}

/// Encode the song as a Standard MIDI File.
pub fn to_smf_bytes(tl: &Timeline, perf: &Performance) -> Vec<u8> {
    let mut tracks = vec![conductor(&tl.meta)];
    for (ti, track) in tl.tracks.iter().enumerate() {
        let mut events = vec![(
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(track.name.as_bytes())),
        )];
        for e in perf.events.iter().filter(|e| e.track == ti) {
            let channel = u4::new(e.channel);
            let message = match e.kind {
                EventKind::NoteOn { key, velocity } => MidiMessage::NoteOn {
                    key: u7::new(key),
                    vel: u7::new(velocity),
                },
                EventKind::NoteOff { key } => MidiMessage::NoteOff {
                    key: u7::new(key),
                    vel: u7::new(0),
                },
                EventKind::Program(p) => MidiMessage::ProgramChange {
                    program: u7::new(p),
                },
            };
            events.push((ticks(e.time), TrackEventKind::Midi { channel, message }));
        }
        tracks.push(delta_track(events));
    }
    let smf = Smf {
        header: Header::new(
            Format::Parallel,
            Timing::Metrical(u15::new(TICKS_PER_QUARTER)),
        ),
        tracks,
    };
    let mut bytes = Vec::new();
    smf.write_std(&mut bytes)
        .expect("writing to a Vec cannot fail");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::build_source;
    use crate::perform::perform;

    fn smf_for(src: &str) -> Vec<u8> {
        let tl = build_source(src).unwrap().timeline;
        let perf = perform(&tl).unwrap();
        to_smf_bytes(&tl, &perf)
    }

    #[test]
    fn key_signatures() {
        let k = |letter, alter, mode| {
            key_fifths(Key {
                letter,
                alter,
                mode,
            })
        };
        assert_eq!(k(3, 0, Mode::Major), -1); // F major
        assert_eq!(k(2, 0, Mode::Minor), 1); // E minor
        assert_eq!(k(6, -1, Mode::Major), -2); // Bb major
        assert_eq!(k(0, 1, Mode::Minor), 4); // C# minor
        assert_eq!(k(5, 0, Mode::Minor), 0); // A minor
    }

    #[test]
    fn round_trip_through_midly() {
        let bytes = smf_for(
            "tempo = 100\nmeter = 3/4\nkey = f major\n\
             lead = piano | c4 . e4\nbass = acoustic_bass | c3\ndrums = drums | bd sn sn",
        );
        let smf = Smf::parse(&bytes).unwrap();
        assert_eq!(smf.header.format, Format::Parallel);
        assert_eq!(smf.tracks.len(), 4);

        let metas: Vec<&MetaMessage> = smf.tracks[0]
            .iter()
            .filter_map(|e| match &e.kind {
                TrackEventKind::Meta(m) => Some(m),
                _ => None,
            })
            .collect();
        assert!(metas.contains(&&MetaMessage::Tempo(u24::new(600_000))));
        assert!(metas.contains(&&MetaMessage::TimeSignature(3, 2, 24, 8)));
        assert!(metas.contains(&&MetaMessage::KeySignature(-1, false)));

        let name = |t: usize| {
            smf.tracks[t].iter().find_map(|e| match e.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) => {
                    Some(String::from_utf8_lossy(n).to_string())
                }
                _ => None,
            })
        };
        assert_eq!(name(1).as_deref(), Some("lead"));
        assert_eq!(name(2).as_deref(), Some("bass"));
        assert_eq!(name(3).as_deref(), Some("drums"));

        let program = |t: usize| {
            smf.tracks[t].iter().find_map(|e| match e.kind {
                TrackEventKind::Midi {
                    message: MidiMessage::ProgramChange { program },
                    ..
                } => Some(program.as_int()),
                _ => None,
            })
        };
        assert_eq!(program(1), Some(0));
        assert_eq!(program(2), Some(32));
        assert_eq!(program(3), None);

        // lead: C held for two beats, then E on beat 3. Absolute ticks:
        let mut t = 0u32;
        let mut notes = Vec::new();
        for e in smf.tracks[1].iter() {
            t += e.delta.as_int();
            if let TrackEventKind::Midi { channel, message } = e.kind {
                match message {
                    MidiMessage::NoteOn { key, .. } => {
                        notes.push(("on", channel.as_int(), key.as_int(), t))
                    }
                    MidiMessage::NoteOff { key, .. } => {
                        notes.push(("off", channel.as_int(), key.as_int(), t))
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(
            notes,
            [
                ("on", 0, 60, 0),
                ("off", 0, 60, 1920),
                ("on", 0, 64, 1920),
                ("off", 0, 64, 2880)
            ]
        );

        // Drums on channel 10 (index 9).
        assert!(smf.tracks[3].iter().any(|e| matches!(
            e.kind,
            TrackEventKind::Midi { channel, message: MidiMessage::NoteOn { key, .. } }
                if channel.as_int() == 9 && key.as_int() == 38
        )));
    }
}
