# Design

## Context

This is a new repository with no code yet. The pattern grammar comes from gb-strudel (`src/pattern.rs`), but that crate's data model doesn't fit this tool, for two reasons. It samples bars onto a 64-row tracker grid, so triplets become rounded row positions. It also reduces each note to a hUGE note number, so spelling is lost. Sheet music needs both exact durations and the spelling as written. So the grammar is re-implemented here, not shared. See proposal.md for motivation and specs/ for the behaviour this design must satisfy.

The tool is CLI-only. No browser support is needed, so we can depend on native binaries (`lilypond`) and native audio (`cpal`, ALSA).

## Goals / Non-Goals

**Goals:**
- A single timeline representation with exact timing, used by every output, so the score and the audio can't disagree.
- Keep the notation and performance paths separate after the timeline. Engraving needs structure (bars, tuplet groups, repeats), while playback needs a flat list of events.
- Fast, deterministic tests for everything except the external engraver and the audio device.

**Non-Goals:**
- Laying out music ourselves. Line breaking, spacing and beaming are left to LilyPond.
- A general LilyPond library or bindings. We only emit the subset of LilyPond we need.
- Real-time editing while playing (reloading the file during `play`).

## Decisions

### 1. Pipeline and modules

```
 source --> lexer/parser --> AST --> expand --> Timeline --+--> notation  --> ly emitter --> engraver (PDF/SVG)
                                                           |
                                                           +--> perform   --> EventList --+--> midi (midly)
                                                                                          +--> synth (rustysynth) --> cpal / wav
```

- `syntax`: tokenizer and parser that produce an AST with byte spans, so errors can report line and column.
- `expand`: resolves sections, cycles shorter tracks, chooses alternations by song bar, and links holds (including across barlines), producing the `Timeline`.
- `notation`: rhythm spelling, tuplet structure, clef choice and repeat detection, producing a notation tree per staff.
- `lily`: renders the notation tree as LilyPond text.
- `perform`: turns the `Timeline` into absolute-time note-on/off events with channels and velocities.
- `midi`, `synth`, `player` (cpal plus crossterm UI), `wav`, `cli`.

### 2. Exact time with fractions

Positions and durations are `Ratio<u64>` (from `num-rational`, or a small hand-written equivalent) in whole notes, measured from the start of the song. Bar length is `meter.num / meter.den`. Even splits divide exactly, so `[c4 e4 g4]` gives three slices of exactly 1/12.

*Alternative:* a fixed number of ticks per quarter note (as in MIDI, e.g. 960). We rejected it because combining nested groups (a 5-split inside a 3-split) produces denominators that no fixed resolution covers. We convert to ticks only when writing MIDI and audio, using the LCM of all denominators or 960 PPQ with rounding. The score never rounds.

### 3. Timeline data model

```
Timeline { meta: Meta{title, meter, tempo_qpm, key}, bars: u32, tracks: Vec<Track> }
Track    { name, kind: Pitched{program} | Drums, bars: Vec<BarContent> }
BarContent { tree: StepTree }          // keeps the split structure for tuplets
StepTree = Leaf{ start, dur, content: Rest | Notes(Vec<Sound>) , accent, tie_in, tie_out }
         | Split{ start, dur, children: Vec<StepTree> }
Sound    = Pitch{ letter, alter: i8, octave: i8 } | Hit(DrumHit)
```

The tree keeps the split hierarchy because it is the tuplet structure. A split into n children whose slice can't hold n standard note values becomes a tuplet. `tie_in`/`tie_out` are set while resolving holds (`.`): a hold doesn't become a separate event, it extends the previous leaf. The performance path follows tie chains to get each note's single sounding duration. The notation path keeps the original leaves, so holds print where they were written.

*Alternative:* a flat event list with the structure rebuilt afterwards for notation. We rejected it because working out tuplet grouping from flat times is ambiguous and error-prone, while the source already contains the grouping.

### 4. Rhythm spelling

For each leaf, we work out its duration as written. With `tie_out`, a held run is engraved as tied pieces:

1. **Tuplet context.** If a split of n children can't be written in standard note values within its parent's slice (n is not a power of two that fits, or the slice is itself a tuplet), wrap it in `\tuplet n/m`, where m is the largest power of two ≤ n. Every child's duration is then scaled by n/m. The tuplet warnings described in the song-syntax spec are raised here.
2. **Splitting into note values.** Inside the plain (non-tuplet) context, consecutive held leaves and consecutive rests are first merged into spans. A span is written as a single note value (plain or dotted) when two conditions hold. Its start must be a multiple of its own length, which gives `4. 4.` in 3/4 and 6/8, and a dotted half from beat 1. It also must not hide the middle of the bar, which applies to meters with an even number (4 or more) of beats, unless the span starts the bar. Otherwise the span is cut at beat boundaries (beats are 1/den in simple meters, and dotted beats in compound meters where num is divisible by 3 and > 3) and at the bar's middle, and each piece is written greedily. So `c4 . . e4` gives `2. 4`, `c4 e4 . g4` gives `4 4~ 4 4`, and a rest from beat 2 to the end of a 4/4 bar gives `r4 r2`. Inside tuplets, spans are written greedily in written time.
3. Pieces that sound past a barline are cut at the barline and tied (`~`).

LilyPond's `Completion_heads_engraver` was considered as a substitute for step 2 but not used. It splits only at barlines, not at beats, and it hides the output from our tests. The emitter is deterministic, so we test it with golden `.ly` snapshots.

### 5. Pitch spelling and key

Pitches keep `(letter, alter, octave)`. The emitter writes LilyPond `\language "english"` note names (`as`, `bf` → `cs'`, `bf,`) in absolute octave mode, plus `\key f \major`. LilyPond works out which accidentals to print (naturals, cautionary accidentals) from the key, so we contain no accidental logic. The MIDI number is `12*(octave+1) + letter_semitone + alter`, range-checked to 0–127.

### 6. Clef choice

For each pitched track, compute the median MIDI note: below 60 (C4) gives bass clef, otherwise treble. Drums tracks use `\new DrumStaff` with `\drummode`. LilyPond's `drumpitch-init.ly` (2.26) defines 14 of our hit names exactly (`bd sn ss hc hh hhp hho cymc cymr cb tomh toml tomfh tomfl`), so they are passed through unchanged. The exception is `tomm`. LilyPond calls the low-mid tom `tomml`, so the emitter translates that one name.

### 7. Repeat detection

This runs over the whole notation (all staves together), from the first bar onward:
- **System repeats:** at bar i, find the longest span length L, and then the largest count k ≥ 2, such that bars [i, i+L) equal [i+jL, i+(j+1)L) for every j < k, in every track. Prefer the span lengths of `&section*N` references from the AST (they are the user's intent) before searching other lengths, and limit the search to L ≤ 16 bars. Emit `\repeat volta k { ... }`, and add the markup "k x" when k > 2.
- **Percent repeats:** in bars not covered by a system repeat, runs of identical single bars on one staff become `\repeat percent n { ... }` on that staff.
- Bars are compared by value on the notation tree, including ties at the bar's start and end. A bar whose note ties into the next bar never equals one that doesn't.

Because of the "every track identical" rule, a repeat never misrepresents any staff. The cost is that it repeats less often than a human copyist might.

### 8. LilyPond emission and engraver invocation

We emit a single `.ly` file containing a version statement, `\header{title}`, `\score{ << \new Staff \with{instrumentName=...} {...} ... >> \layout{} }`, and `\tempo 4 = N`. There is no `\midi` block, since we produce MIDI ourselves.

`score` writes the `.ly` file to a temporary directory and runs `<engraver> --pdf -o <tmp>/out <file>`, or `--svg` instead of `--pdf`. Never pass both flags in one run: LilyPond 2.26 then writes only the PDF and warns that its PS backend doesn't support SVG. On success it moves the result to its destination, and on failure it shows the engraver's stderr. SVG output from a score longer than one page comes as one file per page (`out-1.svg`, `out-2.svg`, ...). All of them are moved, with `-N` inserted before the extension of the destination name.

LilyPond 2.26.0 compiled a hand-written spike of the planned output with no warnings. The spike used `\version "2.24.0"`, `\language "english"` in absolute octave mode, a nested `\tuplet 3/2` and `\tuplet 7/4`, ties across beats, `->` accents (also on `<bd hh>` drum chords), `\repeat volta`, a single-staff `\repeat percent` and `DrumStaff`/`\drummode`. `\repeat volta 3` prints no repeat count, so the "k x" markup described in section 7 has to be added explicitly. LilyTub's README shows it accepting LilyPond-style flags (`-dbackend=...`), so we expect `--engraver lilytub` to only change the binary name. This is unverified. If its flags turn out to differ, they get their own small argument mapping.

*Alternative:* the `lilypond` crate (0.1.1, last updated 2022). Rejected: it adds nothing over writing text and running a process. *Alternative:* Verovio, via `verovio-rs`. Rejected for now: it needs a C++20 build, is LGPL, and its main advantage, running in the browser, is not needed. The notation tree is generic enough that a MusicXML or MEI emitter could be added later.

### 9. Performance and synthesis

`perform` walks the timeline and emits `(time: Ratio, ch, key, vel, on/off)`, sorted with note-offs before note-ons at the same time, so repeated notes restart cleanly. Channels: pitched tracks get 0..=15 skipping 9, in file order, and drums use 9. Velocities are 80 for normal notes and 110 for accented ones.

- **MIDI:** `midly` writes SMF format 1 at 960 PPQ. Track 0 holds the tempo, time signature and key signature. Each song track gets its own MIDI track with a track name and a program change (programs are stored 0-based on the wire, 1-based in docs and specs).
- **Synth:** `rustysynth::Synthesizer`, fed from our own event scheduler (we don't round-trip through its MIDI file sequencer). This lets `play` mute tracks by dropping their note-ons and sending note-offs to their channel.
- **Live audio:** a `cpal` output stream. The audio callback pulls from the synth and advances a sample clock. The scheduler sends events whose sample time has come. The UI thread (crossterm) shares mute flags and loop state through atomics, and position is read from the sample clock. This structure follows gb-strudel's `player.rs`.
- **WAV:** render blocks offline at 44.1 kHz until the last note-off, plus a tail of up to 2 seconds (cut early when output stays below −60 dBFS for 200 ms), then write with `hound`.

*Alternative:* `oxisynth` (a FluidSynth port). Rejected: `rustysynth` was chosen during exploration, is more widely used, and is pure Rust.

### 10. Instrument table

We include a static table of the 128 GM names in snake_case (e.g. `acoustic_grand_piano`, `electric_bass_finger`, `string_ensemble_1`), plus a single alias in v1, `piano` for `acoustic_grand_piano`. Short names like `bass` are left out to avoid ambiguity. Unknown names are matched to suggestions using Levenshtein distance ≤ 3.

### 11. CLI

`clap` derive. `ly`, `score`, `midi` and `wav` take `<song> [out]` or `-o <out>`, and by default write next to the song with the matching extension, as gb-strudel does. The song file extension is `.mc`, though any extension is accepted.

## Risks / Trade-offs

- [Rhythm spelling produces correct but awkward notation in edge cases, such as nested tuplets with holds] → Golden-snapshot tests for a corpus of tricky bars. Rendered PDFs are reviewed by hand once, then their `.ly` files are pinned.
- [Repeat detection that requires every track to match misses repeats a human would print] → This is the accepted trade-off for correctness. Per-staff percent repeats still compress loops.
- [LilyPond isn't installed here, and the version on users' machines varies] → Emit `\version "2.24.0"` and use only syntax that is stable since 2.24. CI installs LilyPond and compiles every fixture to check that it builds without errors.
- [Large SoundFonts (100+ MB) slow down `play` startup] → Load once, and show "loading soundfont…" in the status line. Acceptable for v1.
- [`.mc` may clash with other tools' file associations] → It's only a default, and any extension is accepted.
- [Splits made of very long chains of nested groups produce huge LCM denominators] → `u64` ratios overflow only in absurd cases. Use checked arithmetic and report an error naming the bar.

## Open Questions

- Which SoundFont to recommend in the README (GeneralUser GS vs MuseScore_General). This is a documentation choice only.
- The exact median threshold for clef choice, and whether to add `treble_8`/`bass_8` for extreme ranges. Fixture output can settle this without changing the specs.
