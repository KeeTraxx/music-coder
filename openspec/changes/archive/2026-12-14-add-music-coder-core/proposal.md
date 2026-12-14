# Proposal

## Why

gb-strudel showed that Strudel-style pattern notation is a fast way to write music, but it targets the Game Boy: four fixed channels, tracker timing and chiptune output. music-coder brings the same way of writing to general-purpose music. You write a plain-text song with any number of General MIDI instrument tracks, and the tool both prints it as readable sheet music and plays it through a SoundFont.

## What Changes

- New Rust CLI project `music-coder`, in its own repository with no code shared with gb-strudel.
- A song file format with `key = value` headers (`name`, `meter`, `tempo` in BPM, optional `key`) and one line per track: `<track> = <instrument> | <bar> | <bar> ...`.
- Pattern notation adopted from gb-strudel: even-split steps, `~` rest, `.` hold, `[ ]` groups, `*N` repeat, `<a b>` alternation, `&section` references and bars that cycle to fill the song.
- New notation: General MIDI instrument names, named drum hits on `drums` tracks, `,` for simultaneous notes (chords or layered drum hits) inside `[ ]`, and a `^` suffix for accents.
- Pitch spelling is kept exactly as written (`a#3` and `bb3` print differently). `key =` sets only the key signature.
- Song timing is exact (fractions, not a fixed grid). Splits that are not powers of two become tuplets, and uncommon tuplet ratios produce a warning.
- Sheet music output: the tool writes LilyPond source and runs the `lilypond` binary (or `lilytub`) to produce PDF or SVG. Section repeats print as repeat signs, and single-staff bar repeats print as percent repeats.
- Playback with `rustysynth` and a user-supplied SF2 SoundFont, through the speakers (`cpal`) or to WAV, plus Standard MIDI File export (`midly`).
- Commands: `play`, `score`, `ly`, `midi`, `wav`, `instruments`.

Out of scope for this change: a web editor, first/second endings (volta), ghost notes, mid-song tempo or meter changes, a grand staff for piano, and bundling a SoundFont.

## Capabilities

### New Capabilities

- `song-syntax`: the song file format and pattern notation, which covers headers, tracks, steps, sections, chords, drum hits and accents. It also covers how a song expands into a timeline with exact timing, and the errors and warnings this step reports.
- `score-engraving`: turning the timeline into sheet music. This covers rhythm spelling (ties, dots, tuplets), clefs, key signatures, accents, repeat detection, the LilyPond source output, and running an engraver to produce PDF or SVG (`score`, `ly`).
- `playback`: turning the timeline into sound. This covers the General MIDI instrument and drum mapping, velocities, SoundFont loading, live playback with track muting, WAV rendering and MIDI export (`play`, `wav`, `midi`, `instruments`).

### Modified Capabilities

None. This is a new project.

## Impact

- New Rust crate (binary) at the repository root.
- Dependencies: `rustysynth`, `cpal`, `midly`, `crossterm` (live status in `play`), a WAV writer such as `hound`, and a CLI parser such as `clap`.
- Runtime requirements: a `lilypond` (or `lilytub`) binary on `PATH` for `score`. `ly` works without it. `play` and `wav` need an SF2 SoundFont that the user provides. On Linux, `play` needs ALSA.
