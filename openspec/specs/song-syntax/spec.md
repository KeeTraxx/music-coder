# song-syntax Specification

## Purpose

Defines the plain-text song format: its headers, tracks, pattern notation and sections. It also defines how a song expands into one exact-time timeline, which sheet-music output and playback both read.

## Requirements

### Requirement: Song headers
A song file SHALL accept `key = value` header lines for `name`, `meter`, `tempo` and `key`. `meter` defaults to `4/4`, `tempo` (quarter notes per minute) defaults to `120`, `key` defaults to C major and `name` is optional. A `#` at the start of a line or after whitespace SHALL start a comment that runs to the end of the line. A `#` inside a word (a sharp, as in `c#4`) SHALL NOT.

#### Scenario: Headers are read
- **WHEN** a song contains `name = Coffee Break`, `meter = 3/4`, `tempo = 100` and `key = f major`
- **THEN** the song has title "Coffee Break", three quarter-note beats per bar, 100 quarter notes per minute and an F major key signature

#### Scenario: Comments and sharps
- **WHEN** a line is `lead = piano | c#4 e4 # the tune`
- **THEN** the bar has the two notes C-sharp 4 and E4, and the rest of the line is ignored

#### Scenario: Missing headers use defaults
- **WHEN** a song contains only track lines
- **THEN** it is treated as 4/4, 120 quarter notes per minute, C major, with no title

#### Scenario: Invalid header value
- **WHEN** a song contains `meter = 4/5` or `tempo = fast` or `key = h major`
- **THEN** the build fails with an error naming the line and the invalid value

### Requirement: Track lines
Any line whose key is not a header and does not start with `&` SHALL define a track: `<track> = <instrument> | <bar> | <bar> ...`. Track names SHALL be unique, and tracks SHALL keep the order in which they appear in the file.

#### Scenario: Track definition
- **WHEN** a song contains `lead = piano | c4 ~ a3 c4 | d4 ~ c4 ~`
- **THEN** it has a track `lead` played on `piano` with two bars

#### Scenario: Duplicate track name
- **WHEN** two lines both define `lead`
- **THEN** the build fails with an error naming both lines

#### Scenario: Unknown instrument
- **WHEN** a track uses an instrument name that is neither a General MIDI instrument name nor `drums`
- **THEN** the build fails with an error naming the instrument, and suggests the closest known name when one is similar

### Requirement: Even-split steps
Each bar SHALL be divided evenly among its whitespace-separated top-level steps. A `[ ]` group SHALL divide its step's time slice evenly among its children, and `x*N` SHALL play `x` N times within its own slice. Timing SHALL be exact, with no rounding to a fixed grid.

#### Scenario: Four steps in 4/4
- **WHEN** a 4/4 bar is `c4 e4 g4 c5`
- **THEN** each note starts on a beat and lasts one quarter note

#### Scenario: Nested group
- **WHEN** a 4/4 bar is `c4 [e4 g4] c5 ~`
- **THEN** `e4` and `g4` each last one eighth note and start at 1/4 and 3/8 of a whole note

#### Scenario: Three steps stay exact
- **WHEN** a 4/4 bar is `c4 e4 g4`
- **THEN** each note lasts exactly 1/3 of the bar

#### Scenario: Repeat within a slice
- **WHEN** a 4/4 bar is `hh*8`
- **THEN** eight hits sound, each lasting one eighth note

### Requirement: Rests and holds
`~` SHALL be a rest. `.` SHALL extend the previous step's sounding note or chord through its own slice. A `.` at the start of a bar SHALL continue the note sounding at the end of the previous bar of the same track.

#### Scenario: Hold extends a note
- **WHEN** a 4/4 bar is `c4 . . e4`
- **THEN** `c4` lasts a dotted half note and `e4` a quarter note

#### Scenario: Hold across a barline
- **WHEN** a track's bars are `| c4 e4 g4 c5 | . ~ ~ ~ |`
- **THEN** `c5` sounds for two quarter notes in total, across the barline

#### Scenario: Hold with nothing to hold
- **WHEN** the first step of a track is `.`, or a `.` follows a rest
- **THEN** the build fails with an error naming the track and bar

### Requirement: Pitch notation with preserved spelling
On a pitched track, a note SHALL be written as a letter `a`–`g`, then zero or more accidentals (`#` or `s` for sharp, `b` for flat), then an octave number in scientific pitch notation (`c4` is middle C, `a4` is 440 Hz). The written spelling SHALL be preserved. The resulting MIDI note number SHALL be within 0–127.

#### Scenario: Enharmonic spellings stay distinct
- **WHEN** one bar contains `a#3` and another contains `bb3`
- **THEN** both play MIDI note 58, and the timeline keeps them as A-sharp 3 and B-flat 3 respectively

#### Scenario: Sharp alias
- **WHEN** a bar contains `as3`
- **THEN** it is treated exactly like `a#3`

#### Scenario: Out-of-range note
- **WHEN** a bar contains `c10`
- **THEN** the build fails with an error naming the note, track and bar

### Requirement: Drum hits on drums tracks
A track whose instrument is `drums` SHALL accept named drum hits instead of pitches. At least these hits SHALL be supported: `bd`, `sn`, `ss`, `hc`, `hh`, `hhp`, `hho`, `cymc`, `cymr`, `cb`, `tomh`, `tomm`, `toml`, `tomfh`, `tomfl`. Writing a pitch on a drums track, or a drum hit on a pitched track, SHALL be an error.

#### Scenario: Drum pattern
- **WHEN** a drums track bar is `[bd hh] [sn hh] [bd hh] [sn hh]`
- **THEN** the timeline holds kick and snare hits on the beats and hi-hats on the off-beat eighths

#### Scenario: Pitch on a drums track
- **WHEN** a drums track bar contains `c4`
- **THEN** the build fails with an error saying drums tracks take hit names

#### Scenario: Drum hit on a pitched track
- **WHEN** a piano track bar contains `sn`
- **THEN** the build fails with an error naming the track and bar

### Requirement: Simultaneous notes
Inside `[ ]`, items separated by `,` SHALL sound together for the whole slice as a chord, or as layered hits on drums tracks. In this version each comma-separated item SHALL be a single note or hit. A `.` after a chord SHALL extend every note of the chord.

#### Scenario: Chord
- **WHEN** a piano bar is `[c4,e4,g4] ~ ~ ~`
- **THEN** C4, E4 and G4 start together and each last a quarter note

#### Scenario: Layered drum hits
- **WHEN** a drums bar is `[bd,hh] hh [sn,hh] hh`
- **THEN** a kick and a hi-hat start together on beat 1, and a snare and a hi-hat start together on beat 3

#### Scenario: Sequence inside a stack is rejected
- **WHEN** a bar contains `[c4 e4, g4]`
- **THEN** the build fails with an error saying stacked items must be single notes or hits

### Requirement: Accents
A `^` suffix on a note, chord group or drum hit SHALL mark it as accented. A `^` on a rest or hold SHALL be an error.

#### Scenario: Accented note
- **WHEN** a bar is `c4^ e4 g4 c5`
- **THEN** `c4` is accented in the timeline and the other notes are not

#### Scenario: Accented chord
- **WHEN** a bar contains `[c4,e4,g4]^`
- **THEN** all three notes are accented

#### Scenario: Accent on a rest
- **WHEN** a bar contains `~^`
- **THEN** the build fails with an error naming the track and bar

### Requirement: Alternation
`<a b ...>` SHALL pick one child per song bar in turn, counting the bar's position in the whole song (starting at 0), as in gb-strudel.

#### Scenario: Alternation across bars
- **WHEN** a track's only bar is `<c4 e4> ~ ~ ~` and the song is 4 bars long
- **THEN** the first step plays `c4`, `e4`, `c4`, `e4` in bars 1–4

### Requirement: Sections
A line whose key starts with `&` SHALL define a named run of bars that tracks can reference with `&name` in place of a bar. `&name*N` SHALL repeat it N times, and several references may share one `|` slot. A section with an instrument prefix SHALL play on that instrument; one without takes the instrument of the track that uses it. Sections may reference other sections and may be defined after use.

#### Scenario: Section reference
- **WHEN** `&verse = c4 e4 g4 c5 | d4 f4 a4 d5` is defined and a track is `lead = piano | &verse*2 | c4 ~ ~ ~`
- **THEN** `lead` has five bars: the verse twice, then one inline bar

#### Scenario: Undefined, duplicate or circular section
- **WHEN** a track references an undefined section, a section is defined twice, or sections reference each other in a cycle
- **THEN** the build fails with an error naming the section

### Requirement: Song length and cycling tracks
The song's length SHALL be the bar count of its longest track after sections are expanded. Shorter tracks SHALL repeat their bars from the start until they reach that length.

#### Scenario: One-bar drum loop under a four-bar melody
- **WHEN** `lead` has 4 bars and `drums` has 1 bar
- **THEN** the song is 4 bars long and the drum bar plays in every bar

### Requirement: Tuplet warnings
A split whose step count is not a power of two times 1 or 3 SHALL build successfully as a tuplet, and SHALL produce a warning naming the track, bar and ratio. Splits into 2^n, 3·2^n or 1 step SHALL NOT produce a warning.

#### Scenario: Septuplet warning
- **WHEN** a 4/4 bar is `~ hh ~ hh ~ hh ~`
- **THEN** the build succeeds and warns `drums bar 2: 7 steps -> 7:4 tuplet` (or equivalent wording with the same information)

#### Scenario: Triplet is silent
- **WHEN** a 4/4 bar is `c4 e4 g4` or `c4 [e4 f4 g4] ~ ~`
- **THEN** no warning is produced

### Requirement: Error locations
Every parse or build error SHALL name the line and column in the source file where it occurred. Warnings SHALL be written to standard error and SHALL NOT stop the build.

#### Scenario: Unmatched bracket
- **WHEN** a bar contains `[c4 e4`
- **THEN** the build fails with an error giving the line and column of the unmatched `[`
