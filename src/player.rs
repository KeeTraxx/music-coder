//! Live playback through the speakers with keyboard controls.
//!
//! The synthesizer runs inside the audio callback, at the device's sample
//! rate. The callback and the terminal UI share state through atomics only:
//! the UI sets mute and repeat flags, and the callback publishes its position.

use crate::perform::Performance;
use crate::synth::{Engine, SILENCE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::style::Stylize;
use crossterm::{cursor, execute, queue, terminal};
use rustysynth::SoundFont;
use std::io::{IsTerminal, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Tracks beyond this many can't be muted from the keyboard.
pub const MUTE_KEYS: usize = 9;
/// Longest tail played after the song ends (when not repeating).
const MAX_TAIL_SECS: f64 = 2.0;

/// A track as shown in the status display.
pub struct TrackInfo {
    pub name: String,
    pub instrument: String,
}

struct Shared {
    muted: Vec<AtomicBool>,
    repeat: AtomicBool,
    /// Samples since the (last) start of the song.
    position: AtomicU64,
    finished: AtomicBool,
}

struct RawMode;

impl RawMode {
    fn enable() -> Result<RawMode, String> {
        terminal::enable_raw_mode().map_err(|e| format!("could not set up the terminal: {e}"))?;
        let _ = execute!(std::io::stdout(), cursor::Hide);
        Ok(RawMode)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = execute!(std::io::stdout(), cursor::Show);
        let _ = terminal::disable_raw_mode();
    }
}

/// Play `perf` and block until it ends or the user quits.
///
/// When stdin is not a terminal there is nothing to read keys from, so the
/// song plays through once without controls.
pub fn play(
    title: &str,
    tracks: &[TrackInfo],
    bars: usize,
    soundfont: &Arc<SoundFont>,
    perf: &Performance,
) -> Result<(), String> {
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let shared = Arc::new(Shared {
        muted: tracks.iter().map(|_| AtomicBool::new(false)).collect(),
        repeat: AtomicBool::new(false),
        position: AtomicU64::new(0),
        finished: AtomicBool::new(false),
    });

    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("no audio output device available")?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("no default audio output config: {e}"))?;
    let config: cpal::StreamConfig = supported.into();
    let channels = config.channels as usize;
    let rate = config.sample_rate;

    let mut engine = Engine::new(soundfont, perf, rate)?;
    let song_end = engine.song_end();
    let quiet_needed = (rate as f64 * 0.2) as u64;
    let max_tail = (rate as f64 * MAX_TAIL_SECS) as u64;
    let mut quiet = 0u64;

    let state = Arc::clone(&shared);
    let stream = device
        .build_output_stream::<f32, _, _>(
            config,
            move |buf: &mut [f32], _| {
                for (track, flag) in state.muted.iter().enumerate() {
                    engine.set_muted(track, flag.load(Ordering::Relaxed));
                }
                let repeat = state.repeat.load(Ordering::Relaxed);
                if repeat && engine.position() >= song_end {
                    engine.rewind();
                    quiet = 0;
                }
                let frames = buf.len() / channels;
                if state.finished.load(Ordering::Relaxed) {
                    buf.fill(0.0);
                    return;
                }
                let (l, r) = engine.render_block(frames);
                let mut peak = 0.0f32;
                for (i, out) in buf.chunks_mut(channels).enumerate() {
                    peak = peak.max(l[i].abs()).max(r[i].abs());
                    match out {
                        [mono] => *mono = (l[i] + r[i]) * 0.5,
                        [left, right, rest @ ..] => {
                            *left = l[i];
                            *right = r[i];
                            rest.fill(0.0);
                        }
                        [] => {}
                    }
                }
                let pos = engine.position();
                state.position.store(pos.min(song_end), Ordering::Relaxed);
                if !repeat && engine.events_done() && pos >= song_end {
                    quiet = if peak < SILENCE {
                        quiet + frames as u64
                    } else {
                        0
                    };
                    if quiet >= quiet_needed || pos >= song_end + max_tail {
                        state.finished.store(true, Ordering::Relaxed);
                    }
                }
            },
            |e| eprintln!("audio error: {e}"),
            None,
        )
        .map_err(|e| format!("could not open audio stream: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("could not start playback: {e}"))?;

    let total = clock(song_end, rate);
    if !interactive {
        println!("playing {title} ({total})");
        while !shared.finished.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
        }
        return Ok(());
    }

    let samples_per_bar = (song_end / bars.max(1) as u64).max(1);
    let view = View {
        title,
        tracks,
        bars,
        rate,
        song_end,
        samples_per_bar,
    };
    let raw = RawMode::enable()?;
    let mut shown: Vec<String> = Vec::new();
    loop {
        let screen = view.screen(&shared);
        if screen != shown {
            draw(&screen, shown.len());
            shown = screen;
        }
        if shared.finished.load(Ordering::Relaxed) {
            break;
        }
        if !event::poll(Duration::from_millis(50)).map_err(|e| e.to_string())? {
            continue;
        }
        let Event::Key(key) = event::read().map_err(|e| e.to_string())? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match key.code {
            KeyCode::Char(c @ '1'..='9') => {
                let track = c as usize - '1' as usize;
                if let Some(flag) = shared.muted.get(track) {
                    flag.fetch_xor(true, Ordering::Relaxed);
                }
            }
            KeyCode::Char('r') => {
                shared.repeat.fetch_xor(true, Ordering::Relaxed);
            }
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
            KeyCode::Char('q') | KeyCode::Esc => break,
            _ => {}
        }
    }
    drop(raw);
    println!();
    Ok(())
}

struct View<'a> {
    title: &'a str,
    tracks: &'a [TrackInfo],
    bars: usize,
    rate: u32,
    song_end: u64,
    samples_per_bar: u64,
}

impl View<'_> {
    /// The status block, one string per terminal line.
    fn screen(&self, shared: &Shared) -> Vec<String> {
        let pos = shared.position.load(Ordering::Relaxed);
        let bar = ((pos / self.samples_per_bar) as usize + 1).min(self.bars.max(1));
        let finished = shared.finished.load(Ordering::Relaxed);
        let state = if finished {
            "■".dark_grey()
        } else {
            "▶".green()
        };
        let repeat = if shared.repeat.load(Ordering::Relaxed) {
            "on".green()
        } else {
            "off".dark_grey()
        };
        let mut lines = vec![
            self.title.bold().to_string(),
            format!(
                "{state} {} / {}   bar {}   repeat {repeat}",
                clock(pos, self.rate).bold(),
                clock(self.song_end, self.rate),
                format!("{bar}/{}", self.bars).bold(),
            ),
            String::new(),
        ];
        let width = self.tracks.iter().map(|t| t.name.len()).max().unwrap_or(0);
        for (i, t) in self.tracks.iter().enumerate() {
            let key = if i < MUTE_KEYS {
                (i + 1).to_string()
            } else {
                " ".to_string()
            };
            let label = format!("  {key}  {:<width$}  {:<22}", t.name, t.instrument);
            let line = if shared.muted[i].load(Ordering::Relaxed) {
                format!("{label}○ muted").red()
            } else {
                format!("{label}● on").green()
            };
            lines.push(line.to_string());
        }
        lines.push(String::new());
        let mute_keys = format!("1-{}", self.tracks.len().clamp(1, MUTE_KEYS));
        let keys: Vec<String> = [(mute_keys.as_str(), "mute"), ("r", "repeat"), ("q", "quit")]
            .iter()
            .map(|(key, action)| format!("{} {}", key.bold(), action.dark_grey()))
            .collect();
        lines.push(keys.join("   "));
        lines
    }
}

/// Draw `screen`, replacing the `previous` lines drawn before it.
fn draw(screen: &[String], previous: usize) {
    let mut out = std::io::stdout();
    if previous > 1 {
        let _ = queue!(out, cursor::MoveUp(previous as u16 - 1));
    }
    let _ = queue!(
        out,
        cursor::MoveToColumn(0),
        terminal::Clear(terminal::ClearType::FromCursorDown)
    );
    let _ = write!(out, "{}", screen.join("\r\n"));
    let _ = out.flush();
}

/// `m:ss` for a sample count.
fn clock(samples: u64, rate: u32) -> String {
    let secs = samples / rate.max(1) as u64;
    format!("{}:{:02}", secs / 60, secs % 60)
}
