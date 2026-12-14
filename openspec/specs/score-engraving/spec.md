# score-engraving Specification

## Purpose

Turns a song's timeline into readable sheet music. The tool writes LilyPond source and, when an engraver is installed, a finished PDF or SVG score.

## Requirements

### Requirement: LilyPond source output
The `ly` command SHALL write LilyPond source for a song (to a given path, or to standard output when the path is `-`) without needing an engraver installed. Running that source through LilyPond SHALL produce a score with no LilyPond errors.

#### Scenario: Write source
- **WHEN** the user runs `music-coder ly song.mc`
- **THEN** `song.ly` is written next to the song file

#### Scenario: Source compiles
- **WHEN** the generated source of any valid song is compiled with LilyPond
- **THEN** LilyPond exits successfully

### Requirement: Engraving to PDF or SVG
The `score` command SHALL produce a PDF by default, or SVG with `--svg`, by running an engraver on the generated source. The engraver SHALL be `lilypond` by default and selectable with `--engraver <lilypond|lilytub>`. If the engraver is not installed, the command SHALL fail with a message naming the missing binary and pointing to `ly` as an alternative.

#### Scenario: Default PDF
- **WHEN** the user runs `music-coder score song.mc` with LilyPond installed
- **THEN** `song.pdf` is written next to the song file

#### Scenario: Custom output path
- **WHEN** the user runs `music-coder score song.mc -o out/coffee.pdf`
- **THEN** the PDF is written to `out/coffee.pdf`

#### Scenario: Engraver missing
- **WHEN** the selected engraver is not on `PATH`
- **THEN** the command fails with an error naming the binary, and suggests `music-coder ly` to get the source only

#### Scenario: Engraver failure
- **WHEN** the engraver exits with an error
- **THEN** the command fails and shows the engraver's error output

### Requirement: Score layout
The score SHALL show the song's `name` as its title, and the tempo as a quarter-note metronome mark. It SHALL have one staff per track, in file order, labelled with the track name, with the song's meter and key signature. Drums tracks SHALL use a percussion staff.

#### Scenario: Multi-track score
- **WHEN** a song has tracks `lead`, `bass` and `drums`
- **THEN** the score has three staves labelled `lead`, `bass` and `drums`, in that order, and the last one is a percussion staff

#### Scenario: Header marks
- **WHEN** the song has `name = Coffee Break`, `tempo = 100`, `meter = 3/4` and `key = f major`
- **THEN** the score is titled "Coffee Break" and shows a metronome mark of quarter note = 100, a 3/4 time signature and one flat

### Requirement: Automatic clef
Each pitched staff SHALL use a treble or bass clef, chosen from the track's pitch range so that most notes need as few ledger lines as possible. The clef SHALL stay the same for the whole piece.

#### Scenario: Bass track
- **WHEN** a track's notes all lie between C2 and C4
- **THEN** its staff uses a bass clef

#### Scenario: Melody track
- **WHEN** a track's notes all lie between A3 and C6
- **THEN** its staff uses a treble clef

### Requirement: Written pitch matches source spelling
Notes SHALL be printed with the spelling written in the source. Which accidentals are printed (including naturals and cautionary accidentals) SHALL follow the key signature and standard notation conventions.

#### Scenario: Sharp and flat spellings
- **WHEN** a bar contains `a#3` and a later bar contains `bb3`
- **THEN** the first prints as A-sharp and the second as B-flat

### Requirement: Rhythm notation
Each event's exact duration SHALL be written as standard note values: dotted notes where they apply, and notes tied across beat boundaries as the meter requires. Notes that sound past a barline SHALL be split at the barline and tied. Rests SHALL be written in the same way, without ties.

#### Scenario: Dotted half
- **WHEN** a 4/4 bar is `c4 . . e4`
- **THEN** it prints as a dotted half note C4 followed by a quarter note E4

#### Scenario: Syncopation across the middle of a bar
- **WHEN** a 4/4 bar is `[~ c4] [. .] [. ~] ~`
- **THEN** C4 is written as tied notes, so that no single note hides the bar's middle beat

#### Scenario: Tie across barline
- **WHEN** a track's bars are `| c4 e4 g4 c5 | . ~ ~ ~ |`
- **THEN** the last C5 of bar 1 is tied to a quarter note C5 in bar 2

### Requirement: Tuplets
Splits that cannot be written with standard note values SHALL be printed as tuplets with a bracket showing their ratio. This applies to groups nested inside a step too.

#### Scenario: Half-note triplet
- **WHEN** a 4/4 bar is `c4 e4 g4`
- **THEN** it prints as three half notes under a `3` tuplet bracket spanning the bar

#### Scenario: Nested eighth-note triplet
- **WHEN** a 4/4 bar is `c4 [e4 f4 g4] ~ ~`
- **THEN** beat 2 prints as three eighth notes under a `3` tuplet bracket

#### Scenario: Septuplet
- **WHEN** a 4/4 drums bar is `~ hh ~ hh ~ hh ~`
- **THEN** it prints as a `7` tuplet spanning the bar

### Requirement: Accents in the score
Accented notes, chords and drum hits SHALL be printed with an accent mark (`>`).

#### Scenario: Accent mark
- **WHEN** a bar contains `c4^`
- **THEN** that note shows an accent mark in the score

### Requirement: Repeat signs for repeated sections
When a run of bars is immediately repeated and every track is identical across all repetitions, the score SHALL print the run once between repeat signs. Repeat counts above two SHALL be shown as text (for example "3x"). If any track differs across the repetitions, the bars SHALL be written out in full.

#### Scenario: Whole-system repeat
- **WHEN** every track plays the same two bars twice in a row (for example `lead` uses `&verse*2` and the other tracks cycle shorter patterns that line up)
- **THEN** the score prints those two bars once between repeat signs

#### Scenario: One track differs
- **WHEN** `lead` repeats `&verse` twice but `bass` plays different bars the second time
- **THEN** the bars are written out in full for all tracks

#### Scenario: Three repetitions
- **WHEN** every track repeats the same bars three times
- **THEN** the bars are printed once between repeat signs with a "3x" marking

### Requirement: Percent repeats for a single staff
When one staff repeats the same bar in a row, and that span is not already covered by a system-wide repeat, the repeated bars SHALL be printed as percent (bar-repeat) signs on that staff only.

#### Scenario: Drum loop
- **WHEN** a drums track plays the same one-bar pattern for 4 bars while the melody changes every bar
- **THEN** the drums staff shows the pattern in bar 1 and bar-repeat signs in bars 2–4

### Requirement: Score output is independent of playback
Repeat signs and percent repeats SHALL change only how the score is printed. Playback and MIDI output SHALL play the full timeline.

#### Scenario: Repeat still plays twice
- **WHEN** a section printed between repeat signs is played or exported to MIDI
- **THEN** it sounds twice
