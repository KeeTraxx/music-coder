# music-coder

Compose music as plain text, print it as sheet music, and play it through a
SoundFont.

Inspired by [gb-strudel](https://github.com/KeeTraxx/gb-strudel) and
[Strudel](https://strudel.cc) pattern notation, but for General MIDI
instruments instead of Game Boy channels.

```
name  = Coffee Break
meter = 4/4
tempo = 100
key   = f major

&riff = c5 ~ a4 c5^ | d5 . c5 ~
&turn = [bb4 a4] g4 [f4 g4] a4 | f4 . . ~

lead  = piano         | &riff*2 | &turn
bass  = acoustic_bass | f2 . c3 . | bb2 . f2 . | f2 . c3 . | bb2 . f2 . | c3 . g2 . | f2 . . ~
drums = drums         | [bd,hh]^ hh [sn,hh] hh | [bd,hh] hh [sn,hh] [hh hh]
```

The complete song, with a chords track, is in
[`examples/coffee_break.mc`](examples/coffee_break.mc).

## Install

```sh
cargo install --path .
```

- **Sheet music** (`score`) needs [LilyPond](https://lilypond.org) 2.24 or
  newer on `PATH` (`pacman -S lilypond`, `apt install lilypond`,
  `brew install lilypond`). `ly` writes the LilyPond source without it.
- **Playback** (`play`) needs ALSA on Linux: install `alsa-lib` (Arch),
  `libasound2-dev` (Debian/Ubuntu) or `alsa-lib-devel` (Fedora) before building.
- **Sound** (`play`, `wav`) needs a General MIDI SoundFont (`.sf2`), see below.

### Getting a SoundFont

SoundFonts are not bundled. Any General MIDI `.sf2` works. Two good free
ones are [GeneralUser GS](https://schristiancollins.com/generaluser.php)
(about 30 MB) and MuseScore_General (about 200 MB). music-coder looks for one in this order:

1. `--soundfont <file.sf2>`
2. the `MUSIC_CODER_SOUNDFONT` environment variable
3. the first `.sf2` file in `~/.local/share/soundfonts`, then
   `/usr/share/soundfonts`

## Usage

```sh
music-coder play  examples/coffee_break.mc      # play through the speakers
music-coder score examples/coffee_break.mc      # -> examples/coffee_break.pdf
music-coder score examples/coffee_break.mc --svg
music-coder score examples/coffee_break.mc -o out/coffee.pdf
music-coder ly    examples/coffee_break.mc      # -> examples/coffee_break.ly
music-coder ly    examples/coffee_break.mc -    # LilyPond source to stdout
music-coder midi  examples/coffee_break.mc      # -> examples/coffee_break.mid
music-coder wav   examples/coffee_break.mc out.wav
music-coder instruments                         # instrument and drum names
```

Output defaults to the song's path with the matching extension; pass a second
argument or `-o` to choose another. `score --engraver lilytub` uses
[LilyTub](https://github.com/ad-si/LilyTub) instead of LilyPond.

While `play` runs it shows the position, the bar and one line per track.
Keys `1`–`9` mute and unmute the first nine tracks, `r` toggles looping, and
`q`, `Esc` or `ctrl-c` quit. When stdin isn't a terminal, the song plays once
without controls.

Parse errors give the file, line and column (`song.mc:3:19: unmatched [`).
Warnings, such as unusual tuplets, go to stderr and don't stop the build.

## Song files

A song is a list of `key = value` lines. `#` starts a comment when it is at
the start of a line or follows whitespace, so `c#4` is a note, not a comment.

### Headers

| header  | meaning                                 | default   |
|---------|-----------------------------------------|-----------|
| `name`  | title printed on the score              | none      |
| `meter` | time signature, e.g. `3/4`, `6/8`       | `4/4`     |
| `tempo` | quarter notes per minute                | `120`     |
| `key`   | key signature, e.g. `f major`, `c# minor` | `c major` |

`key` only sets the key signature. Notes are always printed with the spelling
you write.

### Tracks

```
<track> = <instrument> | <bar> | <bar> | ...
```

The instrument is a General MIDI name in snake_case (`acoustic_bass`,
`string_ensemble_1`, ... see `music-coder instruments`), `piano` for
`acoustic_grand_piano`, or `drums`. Each track gets its own staff in the
score. Up to 15 pitched tracks are supported, and drums tracks share MIDI
channel 10.

The song is as long as its longest track. Shorter tracks repeat from their
first bar, so a one-bar drum pattern loops under a four-bar melody.

### Pattern notation

Steps split each bar evenly. In 4/4, `c4 e4 g4 c5` is four quarter notes and
`c4 e4` is two half notes.

| syntax         | meaning                                               |
|----------------|-------------------------------------------------------|
| `c4 f#3 bb5`   | notes: letter, `#`/`s` (sharp) or `b` (flat), octave  |
| `~`            | rest                                                  |
| `.`            | hold: sustain the previous note (also across barlines) |
| `[c4 e4]`      | group: subdivide one step's slice                     |
| `[c4,e4,g4]`   | stack: sound together (a chord, or layered drum hits) |
| `c4*4`         | repeat a step within its slice                        |
| `<c4 e4>`      | alternate: one per bar, in turn                       |
| `c4^`          | accent: louder (velocity 110 instead of 80), marked `>` |

Notes use scientific pitch: `c4` is middle C and `a4` is 440 Hz. `a#3` and
`bb3` sound the same but print differently.

A step count that doesn't fit plain note values becomes a tuplet, for
example `c4 e4 g4` in 4/4 is a half-note triplet. Triplets are silent, but
other ratios produce a warning (`drums bar 2: 7 steps -> 7:4 tuplet`) in case
they were a typo.

### Drums

`drums` tracks take hit names instead of notes. These are LilyPond's drum
names, so they print on a percussion staff:

| hit     | sound          | | hit     | sound          |
|---------|----------------|-|---------|----------------|
| `bd`    | bass drum      | | `cymc`  | crash cymbal   |
| `sn`    | snare          | | `cymr`  | ride cymbal    |
| `ss`    | side stick     | | `cb`    | cowbell        |
| `hc`    | hand clap      | | `tomh`  | high tom       |
| `hh`    | closed hi-hat  | | `tomm`  | low-mid tom    |
| `hhp`   | pedal hi-hat   | | `toml`  | low tom        |
| `hho`   | open hi-hat    | | `tomfh` | high floor tom |
|         |                | | `tomfl` | low floor tom  |

```
drums = drums | [bd,hh]^ hh [sn,hh] hh
```

### Sections

A key starting with `&` defines a named run of bars. Tracks use `&name` in
place of a bar, and `&name*N` repeats it:

```
&verse = c4 e4 g4 c5 | d4 f4 a4 d5
lead   = piano | &verse*2 | c5 ~ ~ ~
```

- A section may start with its own instrument (`&solo = violin | ...`).
  Without one, it plays on the instrument of the track that uses it.
- Several references can share a slot (`| &a &b*2 |`), sections can
  reference other sections, and they can be defined after use.
- Undefined, duplicate or circular references are errors.

## Sheet music

- **Durations** are written as standard note values. Notes are split and
  tied at beats and at the middle of a 4/4 bar, so `c4 . . e4` prints as a
  dotted half and a quarter.
- **Tuplets** get brackets.
- **Clefs** are chosen per track: bass clef when most notes are below
  middle C.
- **Repeats:** when every track plays the same bars again, the score prints
  them once between repeat signs, with "3x" for more than two passes. A
  single staff that repeats a bar, such as a drum loop, uses bar-repeat
  signs. Printed repeats don't change playback.

## Development

```sh
cargo test
```

The [justfile](justfile) has shortcuts that default to
`examples/coffee_break.mc` and write into `out/`: `just play`, `just pdf`,
`just open`, `just svg`, `just ly`, `just midi`, `just wav`, `just all` and
`just check`. Pass another song as an argument: `just pdf tests/fixtures/tuplets.mc`.
These recipes use `soundfonts/GeneralUser-GS.sf2` unless
`MUSIC_CODER_SOUNDFONT` is set.

Snapshot tests pin the generated LilyPond source for every file in
`tests/fixtures/` and `examples/`. When `lilypond` is installed, the tests
also compile each file and fail on any LilyPond warning. Synthesis tests use
`MUSIC_CODER_SOUNDFONT` or `soundfonts/GeneralUser-GS.sf2` if present, and
skip otherwise.

## License

MIT, see [LICENSE](LICENSE).
