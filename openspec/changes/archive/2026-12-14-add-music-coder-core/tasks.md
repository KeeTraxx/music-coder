# Tasks

## 1. Project setup

- [x] 1.1 Run `cargo init --bin --name music-coder` and `git init` at the repo root, keeping the existing `openspec/` and `.gitignore` (add `/target`). Verify that `cargo build` succeeds and `git status` shows the scaffold.
- [x] 1.2 Add dependencies (`clap` derive, `num-rational` or a hand-written `Ratio`, `rustysynth`, `cpal`, `crossterm`, `midly`, `hound`, `tempfile`) and dev-dependency `insta` for snapshot tests. Verify that `cargo build` succeeds.
- [x] 1.3 Create the module skeleton from design §1 (`syntax`, `expand`, `timeline`, `notation`, `lily`, `perform`, `midi`, `synth`, `player`, `wav`, `gm`, `cli`). Verify that `cargo build` succeeds with all modules declared.

## 2. Song syntax: parsing

- [x] 2.1 Implement source spans and an error type that reports line and column, plus a warnings collector. Verify with unit tests that an unmatched `[` reports the correct line and column.
- [x] 2.2 Parse header lines (`name`, `meter`, `tempo`, `key`) with their defaults and `#` comments. Verify with unit tests covering the "Headers are read", "Missing headers use defaults" and "Invalid header value" scenarios.
- [x] 2.3 Parse pitches as `(letter, alter, octave)` with `#`/`s`/`b` and check the MIDI range 0–127. Verify with unit tests for `a#3`/`as3`/`bb3` (all MIDI 58, spelling kept) and a `c10` error.
- [x] 2.4 Implement the `gm` tables: 128 GM names in snake_case plus the `piano` alias, the drum-hit → key table, and Levenshtein suggestions. Verify with unit tests for `acoustic_bass` = program 33, `sn` = 38, and `acustic_bass` suggesting `acoustic_bass`.
- [x] 2.5 Parse step patterns into an AST: notes and hits, `~`, `.`, `[ ]`, `x*N`, `<a b>`, `[a,b]` stacks (single items only) and the `^` suffix. Verify with unit tests for each construct and for the errors (sequence inside a stack, `~^`, pitch on a drums track, hit on a pitched track).
- [x] 2.6 Parse track lines and `&section` lines: unique track names, instrument lookup, section references, `&name*N`, and several references in one slot. Verify with unit tests for duplicate tracks, unknown instruments and the "Section reference" scenario.

## 3. Song syntax: expansion to the timeline

- [x] 3.1 Define the `Timeline` types from design §3 (exact `Ratio` time and a `StepTree` with leaves and splits). Verify that it compiles and that a `Debug` snapshot of a tiny song is stable.
- [x] 3.2 Expand sections (including nested and forward references, with detection of undefined, duplicate and circular references), apply section instruments, and cycle shorter tracks up to the length of the longest track. Verify with unit tests for the "One-bar drum loop" scenario and for the section error cases.
- [x] 3.3 Divide time evenly through nested splits and `*N`, and pick alternations by song bar. Verify with unit tests for "Four steps in 4/4", "Nested group", "Three steps stay exact", `hh*8` and "Alternation across bars".
- [x] 3.4 Resolve holds into tie links, including across barlines and through chords, and report an error for a hold with nothing to hold. Verify with unit tests for "Hold extends a note", "Hold across a barline" and the error case.
- [x] 3.5 Emit tuplet warnings (silent for 1, 2^n and 3·2^n steps). Verify with unit tests for the septuplet warning and for silent triplets.

## 4. Score engraving

- [x] 4.1 Implement rhythm spelling (design §4): tuplet contexts, cutting at beat boundaries with the strong-beat exception, dotted values, and ties at barlines. Verify with unit tests for the dotted half, syncopation, tie-across-barline, half-note triplet, nested triplet and septuplet scenarios.
- [x] 4.2 Implement clef choice (median MIDI note below 60 gives bass clef) and the percussion staff for drums. Verify with unit tests for the "Bass track" and "Melody track" scenarios.
- [x] 4.3 Implement repeat detection (design §7): system-wide volta repeats tried first at `&section*N` span lengths with L ≤ 16, the count markup for k > 2, and per-staff percent repeats for the remaining bars. Verify with unit tests for "Whole-system repeat", "One track differs", "Three repetitions" and "Drum loop".
- [x] 4.4 Implement the LilyPond emitter (`\version "2.24.0"`, `\language "english"`, absolute octaves, header, `\tempo`, key, time, labelled staves, `->` accents, tuplets, ties, repeats and `\drummode`). Verify with `insta` snapshots of `.ly` output for a corpus of fixture songs in `tests/fixtures/`.
- [x] 4.5 Add a test that compiles every fixture's `.ly` with `lilypond`, and is skipped with a notice when `lilypond` is not on `PATH`. Verify that it passes locally with LilyPond 2.26.
- [x] 4.6 Implement the `ly` command (default path next to the song, `-o`, `-` for stdout). Verify with an integration test that the file is written and matches its snapshot.
- [x] 4.7 Implement the `score` command: a temporary directory, separate `--pdf` or `--svg` runs, `--engraver <lilypond|lilytub>`, `-o`, renaming of multi-page SVG files, a missing-binary error that suggests `ly`, and engraver stderr shown on failure. Verify with integration tests for the default PDF, a custom path and a missing engraver (simulated with a bogus `PATH`).
- [x] 4.8 Render a Coffee Break example song to PDF and review it by hand against the score-engraving scenarios. Verify by committing `examples/coffee_break.mc`, with its `.ly` snapshot pinned.

## 5. Playback

- [x] 5.1 Implement `perform` (design §9): channel allocation that skips channel 10, the error for more than 15 pitched tracks, drums on channel 10, velocities 80/110, tie chains merged into single notes, and note-offs sorted before note-ons. Verify with unit tests for "Backbeat keys", "Accent is louder", "Held note length" (1.5 s at 120 BPM) and "Too many pitched tracks".
- [x] 5.2 Implement the `midi` command (SMF format 1 at 960 PPQ, a conductor track with tempo, time signature and key, and per-track name and program change). Verify with a test that re-reads the file using `midly` and checks the track names, programs, tempo and note times.
- [x] 5.3 Implement SoundFont resolution (`--soundfont`, then `MUSIC_CODER_SOUNDFONT`, then `~/.local/share/soundfonts`, then `/usr/share/soundfonts`), with an error message listing all three. Verify with unit tests using temporary directories and environment overrides.
- [x] 5.4 Implement the synth driver: an event scheduler that feeds a `rustysynth::Synthesizer`, with per-track mute (drop note-ons and send note-offs). Verify with a unit test using a tiny test SoundFont (or skipped if none is available) that rendered samples are non-silent while notes are playing and silent for a muted track.
- [x] 5.5 Implement the `wav` command (44.1 kHz stereo 16-bit, a tail of up to 2 s ending early at −60 dBFS). Verify with an integration test that the output is at least as long as the song and has the expected header.
- [x] 5.6 Implement `play`: a `cpal` stream, a sample clock, the crossterm status display (title, position, bar, per-track mute state), keys `1`–`9`/`r`/`q`/`Esc`/`Ctrl-C`, and play-once when stdin is not a TTY. Verify by playing `examples/coffee_break.mc` by hand (mute, loop and quit), and with an automated piped-stdin run that exits on its own.
- [x] 5.7 Implement the `instruments` command. Verify with an integration test that the output contains `acoustic_bass` with 33 and `sn` with 38.

## 6. Documentation and integration

- [x] 6.1 Write `README.md`: install (including ALSA headers and LilyPond), getting a SoundFont, the commands, song format, pattern notation, drum hits and accents, with every example taken from `examples/`. Verify that every command in the README runs successfully against the examples.
- [x] 6.2 End-to-end check: `ly`, `score`, `score --svg`, `midi`, `wav` and `instruments` all succeed on every file in `examples/`, and `cargo test` and `cargo clippy -- -D warnings` pass. Verify by recording the commands and their results in the change's final notes.

## Verification notes

Recorded on 2026-12-14 (LilyPond 2.26.0, rustc 1.100.1, GeneralUser GS SoundFont).

- In a copy of `examples/coffee_break.mc` (release build, `MUSIC_CODER_SOUNDFONT` set), every command succeeded:
  - `score` wrote a 1-page PDF, `score --svg` wrote an SVG, and `score -o out/coffee.pdf` created `out/`.
  - `ly` and `ly -` both produced the source.
  - `midi` wrote "Standard MIDI data (format 1) using 5 tracks at 1/960".
  - `wav out.wav` wrote 16-bit stereo 44.1 kHz audio, 14.9 s long.
  - `instruments` printed 147 lines.
  - `play` with stdin from `/dev/null` played once and exited.
- `play` in a terminal was driven through a pseudo-terminal (`script`). The status display drew, `2` muted bass, `r` turned on repeat, and `q` quit with exit code 0.
- The song at the top of the README parses (`music-coder ly ... -`).
- `cargo test`: 104 passed (89 unit, 13 CLI, 2 score), with none skipped on this machine.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` are clean.
- Every fixture's `.ly` compiles with LilyPond 2.26.0 without warnings. Coffee Break, Tuplets, Ties and Repeats were rendered and reviewed by eye.

## Workflow follow-up

- Archive the change once implementation is complete and reviewed.
