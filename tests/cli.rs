//! End-to-end tests of the `music-coder` binary.

use music_coder::{expand, lily, notation};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_music-coder");

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/coffee_break.mc")
}

/// Copy the example song into a fresh temp dir.
fn song_in_tempdir() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let song = dir.path().join("coffee_break.mc");
    std::fs::copy(example(), &song).unwrap();
    (dir, song)
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn expected_ly() -> String {
    let source = std::fs::read_to_string(example()).unwrap();
    let built = expand::build_source(&source).unwrap();
    lily::emit(&notation::layout(&built.timeline))
}

fn have_lilypond() -> bool {
    Command::new("lilypond")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn ly_writes_next_to_the_song() {
    let (_dir, song) = song_in_tempdir();
    let o = run(&["ly", song.to_str().unwrap()]);
    assert!(o.status.success(), "{}", stderr(&o));
    let written = std::fs::read_to_string(song.with_extension("ly")).unwrap();
    assert_eq!(written, expected_ly());
}

#[test]
fn ly_to_stdout() {
    let o = run(&["ly", example().to_str().unwrap(), "-"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(String::from_utf8(o.stdout).unwrap(), expected_ly());
}

#[test]
fn parse_errors_name_file_line_and_column() {
    let dir = tempfile::tempdir().unwrap();
    let song = dir.path().join("bad.mc");
    std::fs::write(&song, "lead = piano | c4 [e4").unwrap();
    let o = run(&["ly", song.to_str().unwrap()]);
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(err.contains("bad.mc:1:19: unmatched `[`"), "{err}");
}

#[test]
fn warnings_go_to_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let song = dir.path().join("sept.mc");
    std::fs::write(&song, "drums = drums | hh*8 | ~ hh ~ hh ~ hh ~").unwrap();
    let o = run(&["ly", song.to_str().unwrap(), "-"]);
    assert!(o.status.success());
    assert!(stderr(&o).contains("warning:"), "{}", stderr(&o));
    assert!(stderr(&o).contains("7 steps -> 7:4 tuplet"));
}

#[test]
fn score_default_pdf() {
    if !have_lilypond() {
        eprintln!("skipping: lilypond not installed");
        return;
    }
    let (_dir, song) = song_in_tempdir();
    let o = run(&["score", song.to_str().unwrap()]);
    assert!(o.status.success(), "{}", stderr(&o));
    let pdf = std::fs::read(song.with_extension("pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

#[test]
fn score_custom_path_and_svg() {
    if !have_lilypond() {
        eprintln!("skipping: lilypond not installed");
        return;
    }
    let (dir, song) = song_in_tempdir();
    let dest = dir.path().join("out/coffee.pdf");
    let o = run(&[
        "score",
        song.to_str().unwrap(),
        "-o",
        dest.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(dest.exists());

    let svg = dir.path().join("coffee.svg");
    let o = run(&[
        "score",
        song.to_str().unwrap(),
        svg.to_str().unwrap(),
        "--svg",
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(std::fs::read_to_string(&svg).unwrap().contains("<svg"));
}

#[test]
fn score_with_missing_engraver() {
    let (_dir, song) = song_in_tempdir();
    let o = Command::new(BIN)
        .args(["score", song.to_str().unwrap()])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(err.contains("`lilypond` was not found"), "{err}");
    assert!(err.contains("music-coder ly"), "{err}");
}

#[test]
fn score_with_missing_lilytub() {
    let (_dir, song) = song_in_tempdir();
    let o = Command::new(BIN)
        .args(["score", song.to_str().unwrap(), "--engraver", "lilytub"])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(
        stderr(&o).contains("`lilytub` was not found"),
        "{}",
        stderr(&o)
    );
}

fn test_soundfont() -> Option<PathBuf> {
    let candidates = [
        std::env::var_os("MUSIC_CODER_SOUNDFONT").map(PathBuf::from),
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("soundfonts/GeneralUser-GS.sf2")),
    ];
    candidates.into_iter().flatten().find(|p| p.is_file())
}

/// A two-bar song that plays for one second at tempo 240.
fn short_song(dir: &Path) -> PathBuf {
    let song = dir.join("short.mc");
    std::fs::write(
        &song,
        "tempo = 240\nlead = piano | c4 e4 g4 c5 | c5^ . . ~\ndrums = drums | bd sn bd sn",
    )
    .unwrap();
    song
}

#[test]
fn midi_writes_a_standard_midi_file() {
    let (_dir, song) = song_in_tempdir();
    let o = run(&["midi", song.to_str().unwrap()]);
    assert!(o.status.success(), "{}", stderr(&o));
    let bytes = std::fs::read(song.with_extension("mid")).unwrap();
    assert!(bytes.starts_with(b"MThd"));
    // Header: format 1, conductor + 4 tracks, 960 PPQ.
    assert_eq!(&bytes[8..14], &[0, 1, 0, 5, 0x03, 0xC0]);
}

#[test]
fn wav_renders_the_song() {
    let Some(sf) = test_soundfont() else {
        eprintln!("skipping: no SoundFont available");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let song = short_song(dir.path());
    let out = dir.path().join("out.wav");
    let o = run(&[
        "wav",
        song.to_str().unwrap(),
        out.to_str().unwrap(),
        "--soundfont",
        sf.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", stderr(&o));
    let reader = hound::WavReader::open(&out).unwrap();
    let spec = reader.spec();
    assert_eq!(
        (spec.channels, spec.sample_rate, spec.bits_per_sample),
        (2, 44_100, 16)
    );
    let secs = reader.duration() as f64 / 44_100.0;
    // Two 4/4 bars at 240 quarter notes per minute = 2 s, plus at most 2 s of tail.
    assert!((2.0..=4.1).contains(&secs), "duration {secs}");
}

#[test]
fn wav_without_soundfont_explains_how_to_get_one() {
    let dir = tempfile::tempdir().unwrap();
    let song = short_song(dir.path());
    let o = Command::new(BIN)
        .args(["wav", song.to_str().unwrap()])
        .env("HOME", dir.path())
        .env_remove("MUSIC_CODER_SOUNDFONT")
        .output()
        .unwrap();
    // /usr/share/soundfonts may hold a SoundFont on some machines.
    if o.status.success() {
        eprintln!("skipping: a system SoundFont was found");
        return;
    }
    let err = stderr(&o);
    assert!(err.contains("--soundfont"), "{err}");
    assert!(err.contains("MUSIC_CODER_SOUNDFONT"), "{err}");
}

#[test]
fn play_with_piped_stdin_plays_once_and_exits() {
    let Some(sf) = test_soundfont() else {
        eprintln!("skipping: no SoundFont available");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let song = short_song(dir.path());
    let start = std::time::Instant::now();
    let o = Command::new(BIN)
        .args([
            "play",
            song.to_str().unwrap(),
            "--soundfont",
            sf.to_str().unwrap(),
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let err = stderr(&o);
    if !o.status.success() && err.contains("audio") {
        eprintln!("skipping: no usable audio device ({err})");
        return;
    }
    assert!(o.status.success(), "{err}");
    let elapsed = start.elapsed().as_secs_f64();
    assert!((1.5..10.0).contains(&elapsed), "played for {elapsed} s");
    assert!(String::from_utf8_lossy(&o.stdout).contains("playing short"));
}

#[test]
fn instruments_lists_programs_and_hits() {
    let o = run(&["instruments"]);
    assert!(o.status.success());
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(
        out.lines().any(|l| l.trim() == "33  acoustic_bass"),
        "{out}"
    );
    assert!(
        out.lines()
            .any(|l| l.contains("38") && l.contains("sn ") && l.contains("snare")),
        "{out}"
    );
    assert!(out.contains("(also: piano)"));
    assert!(out.contains("drums"));
}
