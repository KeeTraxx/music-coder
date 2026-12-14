//! SoundFont loading and offline/online synthesis.
//!
//! [`Engine`] feeds a [`rustysynth::Synthesizer`] from a [`Performance`]
//! with sample-accurate event timing, and supports muting tracks while
//! playing. The live player and the WAV renderer both use it.

use crate::perform::{EventKind, Performance};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Environment variable naming a SoundFont file.
pub const SOUNDFONT_ENV: &str = "MUSIC_CODER_SOUNDFONT";

/// Directories searched for an `.sf2` file, in order.
pub fn default_soundfont_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/soundfonts"));
    }
    dirs.push(PathBuf::from("/usr/share/soundfonts"));
    dirs
}

/// Pick a SoundFont: an explicit path, then `env`, then the first `.sf2`
/// (alphabetically) in `dirs`.
pub fn resolve_soundfont(
    explicit: Option<&Path>,
    env: Option<&Path>,
    dirs: &[PathBuf],
) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        return existing(p, "--soundfont");
    }
    if let Some(p) = env.filter(|p| !p.as_os_str().is_empty()) {
        return existing(p, SOUNDFONT_ENV);
    }
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut found: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sf2")))
            .collect();
        found.sort();
        if let Some(first) = found.into_iter().next() {
            return Ok(first);
        }
    }
    let searched: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
    Err(format!(
        "no SoundFont found. Pass --soundfont <file.sf2>, set {SOUNDFONT_ENV}=<file.sf2>, or put an .sf2 file in one of: {}",
        searched.join(", ")
    ))
}

fn existing(p: &Path, source: &str) -> Result<PathBuf, String> {
    if p.is_file() {
        Ok(p.to_path_buf())
    } else {
        Err(format!(
            "SoundFont {} (from {source}) does not exist",
            p.display()
        ))
    }
}

/// Resolve using the process environment and the default directories.
pub fn find_soundfont(explicit: Option<&Path>) -> Result<PathBuf, String> {
    let env = std::env::var_os(SOUNDFONT_ENV).map(PathBuf::from);
    resolve_soundfont(explicit, env.as_deref(), &default_soundfont_dirs())
}

pub fn load_soundfont(path: &Path) -> Result<Arc<SoundFont>, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("could not open SoundFont {}: {e}", path.display()))?;
    SoundFont::new(&mut file)
        .map(Arc::new)
        .map_err(|e| format!("could not load SoundFont {}: {e:?}", path.display()))
}

/// A scheduled synth event.
#[derive(Clone, Copy, Debug)]
struct Scheduled {
    sample: u64,
    track: usize,
    channel: u8,
    kind: EventKind,
}

/// Plays a performance through a synthesizer, block by block.
pub struct Engine {
    synth: Synthesizer,
    events: Vec<Scheduled>,
    next: usize,
    /// Samples rendered since the start of the song.
    position: u64,
    /// Sample at which the song's last bar ends.
    song_end: u64,
    /// Sample of the last event (normally the last note-off).
    last_event: u64,
    muted: Vec<bool>,
    /// Sounding (channel, key) pairs per track.
    active: Vec<HashSet<(u8, u8)>>,
    scratch: (Vec<f32>, Vec<f32>),
}

impl Engine {
    pub fn new(
        soundfont: &Arc<SoundFont>,
        perf: &Performance,
        sample_rate: u32,
    ) -> Result<Self, String> {
        let settings = SynthesizerSettings::new(sample_rate as i32);
        let synth = Synthesizer::new(soundfont, &settings)
            .map_err(|e| format!("could not start the synthesizer: {e:?}"))?;
        let to_sample = |t| (perf.seconds(t) * sample_rate as f64).round().max(0.0) as u64;
        let events: Vec<Scheduled> = perf
            .events
            .iter()
            .map(|e| Scheduled {
                sample: to_sample(e.time),
                track: e.track,
                channel: e.channel,
                kind: e.kind,
            })
            .collect();
        let tracks = perf.channels.len();
        Ok(Engine {
            synth,
            last_event: events.last().map_or(0, |e| e.sample),
            song_end: to_sample(perf.length),
            events,
            next: 0,
            position: 0,
            muted: vec![false; tracks],
            active: vec![HashSet::new(); tracks],
            scratch: (Vec::new(), Vec::new()),
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.synth.get_sample_rate() as u32
    }

    pub fn position(&self) -> u64 {
        self.position
    }

    pub fn song_end(&self) -> u64 {
        self.song_end
    }

    /// True once every event has been played.
    pub fn events_done(&self) -> bool {
        self.next >= self.events.len() && self.position >= self.last_event
    }

    /// Mute or unmute a track. Muting stops its sounding notes at once.
    pub fn set_muted(&mut self, track: usize, muted: bool) {
        if self.muted[track] == muted {
            return;
        }
        self.muted[track] = muted;
        if muted {
            for (channel, key) in self.active[track].drain() {
                self.synth.note_off(channel as i32, key as i32);
            }
        }
    }

    /// Restart from the beginning of the song, silencing everything.
    pub fn rewind(&mut self) {
        self.synth.note_off_all(true);
        self.active.iter_mut().for_each(HashSet::clear);
        self.next = 0;
        self.position = 0;
    }

    fn apply(&mut self, e: Scheduled) {
        let ch = e.channel as i32;
        match e.kind {
            EventKind::Program(p) => self.synth.process_midi_message(ch, 0xC0, p as i32, 0),
            EventKind::NoteOn { key, velocity } => {
                if !self.muted[e.track] {
                    self.synth.note_on(ch, key as i32, velocity as i32);
                    self.active[e.track].insert((e.channel, key));
                }
            }
            EventKind::NoteOff { key } => {
                if self.active[e.track].remove(&(e.channel, key)) {
                    self.synth.note_off(ch, key as i32);
                }
            }
        }
    }

    /// Render the next `left.len()` samples (both slices the same length).
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let mut done = 0;
        while done < left.len() {
            while let Some(&e) = self.events.get(self.next) {
                if e.sample > self.position {
                    break;
                }
                self.apply(e);
                self.next += 1;
            }
            let until_event = self
                .events
                .get(self.next)
                .map_or(u64::MAX, |e| e.sample - self.position);
            let n = ((left.len() - done) as u64).min(until_event).max(1) as usize;
            self.synth
                .render(&mut left[done..done + n], &mut right[done..done + n]);
            done += n;
            self.position += n as u64;
        }
    }

    /// Render into internal buffers and return them.
    pub fn render_block(&mut self, frames: usize) -> (&[f32], &[f32]) {
        let (mut l, mut r) = std::mem::take(&mut self.scratch);
        l.resize(frames, 0.0);
        r.resize(frames, 0.0);
        self.render(&mut l, &mut r);
        self.scratch = (l, r);
        (&self.scratch.0[..frames], &self.scratch.1[..frames])
    }
}

/// Peak level below which output counts as silent (-60 dBFS).
pub const SILENCE: f32 = 0.001;

/// Render the whole performance offline. After the last event, keeps
/// rendering until the output has stayed below -60 dBFS for 200 ms, or for at
/// most `max_tail_secs`.
pub fn render_offline(
    soundfont: &Arc<SoundFont>,
    perf: &Performance,
    sample_rate: u32,
    muted: &[usize],
    max_tail_secs: f64,
) -> Result<(Vec<f32>, Vec<f32>), String> {
    let mut engine = Engine::new(soundfont, perf, sample_rate)?;
    for &t in muted {
        engine.set_muted(t, true);
    }
    let block = 1024;
    let quiet_needed = (sample_rate as f64 * 0.2) as u64;
    let max_tail = (sample_rate as f64 * max_tail_secs) as u64;
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut quiet = 0u64;
    let mut tail = 0u64;
    loop {
        let finished = engine.events_done() && engine.position() >= engine.song_end();
        if finished && (quiet >= quiet_needed || tail >= max_tail) {
            break;
        }
        let (l, r) = engine.render_block(block);
        let peak = l.iter().chain(r).fold(0.0f32, |m, s| m.max(s.abs()));
        left.extend_from_slice(l);
        right.extend_from_slice(r);
        if finished {
            tail += block as u64;
            quiet = if peak < SILENCE {
                quiet + block as u64
            } else {
                0
            };
        }
    }
    Ok((left, right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::build_source;
    use crate::perform::perform;

    #[test]
    fn explicit_path_wins() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.sf2");
        let b = dir.path().join("b.sf2");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"x").unwrap();
        let got = resolve_soundfont(Some(&b), Some(&a), &[dir.path().to_path_buf()]).unwrap();
        assert_eq!(got, b);
    }

    #[test]
    fn env_before_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.sf2");
        let env = dir.path().join("env.sf2");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&env, b"x").unwrap();
        let got = resolve_soundfont(None, Some(&env), &[dir.path().to_path_buf()]).unwrap();
        assert_eq!(got, env);
    }

    #[test]
    fn first_sf2_in_first_dir_with_one() {
        let empty = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("readme.txt"), b"x").unwrap();
        std::fs::write(dir.path().join("b.sf2"), b"x").unwrap();
        std::fs::write(dir.path().join("a.SF2"), b"x").unwrap();
        let dirs = [
            empty.path().to_path_buf(),
            PathBuf::from("/nonexistent"),
            dir.path().to_path_buf(),
        ];
        let got = resolve_soundfont(None, None, &dirs).unwrap();
        assert_eq!(got, dir.path().join("a.SF2"));
    }

    #[test]
    fn nothing_found_lists_all_options() {
        let empty = tempfile::tempdir().unwrap();
        let e = resolve_soundfont(None, None, &[empty.path().to_path_buf()]).unwrap_err();
        assert!(e.contains("--soundfont"), "{e}");
        assert!(e.contains(SOUNDFONT_ENV), "{e}");
        assert!(e.contains(&empty.path().display().to_string()), "{e}");
    }

    #[test]
    fn missing_explicit_file() {
        let e = resolve_soundfont(Some(Path::new("/nope.sf2")), None, &[]).unwrap_err();
        assert!(e.contains("/nope.sf2"), "{e}");
    }

    /// A SoundFont for synthesis tests, if one is available.
    pub fn test_soundfont() -> Option<Arc<SoundFont>> {
        let candidates = [
            std::env::var_os(SOUNDFONT_ENV).map(PathBuf::from),
            Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("soundfonts/GeneralUser-GS.sf2")),
        ];
        let path = candidates.into_iter().flatten().find(|p| p.is_file())?;
        Some(load_soundfont(&path).expect("test soundfont loads"))
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn renders_sound_and_mutes() {
        let Some(sf) = test_soundfont() else {
            eprintln!("skipping: no test SoundFont available");
            return;
        };
        let tl =
            build_source("tempo = 240\nlead = piano | c4 e4 g4 c5\ndrums = drums | bd sn bd sn")
                .unwrap()
                .timeline;
        let perf = perform(&tl).unwrap();
        let rate = 22_050;
        let song_samples = (perf.seconds(perf.length) * rate as f64) as usize;

        let (l, r) = render_offline(&sf, &perf, rate, &[], 2.0).unwrap();
        assert!(l.len() >= song_samples);
        assert!(peak(&l[..song_samples]) > 0.01, "no sound while notes play");
        assert_eq!(l.len(), r.len());

        let (l, _) = render_offline(&sf, &perf, rate, &[0, 1], 2.0).unwrap();
        assert!(peak(&l) < SILENCE, "muted tracks still sound: {}", peak(&l));
    }

    #[test]
    fn rewind_replays_from_the_start() {
        let Some(sf) = test_soundfont() else {
            eprintln!("skipping: no test SoundFont available");
            return;
        };
        let tl = build_source("tempo = 240\nlead = piano | c4 ~ ~ ~")
            .unwrap()
            .timeline;
        let perf = perform(&tl).unwrap();
        let mut engine = Engine::new(&sf, &perf, 22_050).unwrap();
        let end = engine.song_end() as usize;
        engine.render_block(end + 22_050);
        assert!(engine.events_done());
        engine.rewind();
        assert_eq!(engine.position(), 0);
        assert!(!engine.events_done());
        let (l, _) = engine.render_block(4096);
        assert!(peak(l) > 0.01, "no sound after rewind");
    }
}
