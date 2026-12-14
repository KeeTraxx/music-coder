# playback Specification

## Purpose

Turns a song's timeline into sound. It plays live through a SoundFont, renders to a WAV file, or exports a Standard MIDI File, using General MIDI instruments and drum sounds.

## Requirements

### Requirement: General MIDI instrument names
Pitched instruments SHALL be named by the 128 General MIDI program names written in lowercase snake_case (for example `piano` / `acoustic_grand_piano`, `acoustic_bass`, `string_ensemble_1`). `piano` SHALL be an alias for program 1. The `drums` instrument SHALL play on the General MIDI percussion channel.

#### Scenario: Bass program
- **WHEN** a track uses `acoustic_bass`
- **THEN** it plays with General MIDI program 33 (Acoustic Bass)

#### Scenario: Drums channel
- **WHEN** a track uses `drums`
- **THEN** it plays on MIDI channel 10

### Requirement: Drum hit mapping
Each drum hit name SHALL play its General MIDI percussion key: `bd` 36, `ss` 37, `sn` 38, `hc` 39, `hh` 42, `hhp` 44, `hho` 46, `tomfl` 41, `tomfh` 43, `toml` 45, `tomm` 47, `tomh` 50, `cymc` 49, `cymr` 51, `cb` 56.

#### Scenario: Backbeat keys
- **WHEN** a drums bar is `bd sn bd sn`
- **THEN** keys 36, 38, 36 and 38 are played on channel 10

### Requirement: Channel allocation
Each pitched track SHALL get its own MIDI channel, skipping channel 10. A song with more than 15 pitched tracks SHALL fail with an error. More than one drums track SHALL share channel 10.

#### Scenario: Too many pitched tracks
- **WHEN** a song has 16 pitched tracks
- **THEN** the build fails with an error saying at most 15 pitched tracks are supported

### Requirement: Velocity from accents
Unaccented notes and hits SHALL play at velocity 80, and accented ones at velocity 110.

#### Scenario: Accent is louder
- **WHEN** a bar is `c4^ e4 g4 c5`
- **THEN** `c4` plays at velocity 110 and the others at velocity 80

### Requirement: Note timing
Each note SHALL start at its timeline position and stop at the end of its duration, including any holds. The tempo SHALL be the song's `tempo` in quarter notes per minute.

#### Scenario: Held note length
- **WHEN** at `tempo = 120` a 4/4 bar is `c4 . . e4`
- **THEN** `c4` sounds for 1.5 seconds and `e4` starts 1.5 seconds after the bar begins

### Requirement: SoundFont selection
`play` and `wav` SHALL load an SF2 SoundFont from `--soundfont <path>`. Without that option they SHALL use the `MUSIC_CODER_SOUNDFONT` environment variable, and without that, the first `.sf2` file found in the user and system soundfont directories (`~/.local/share/soundfonts`, `/usr/share/soundfonts`). If no SoundFont is found, or the file cannot be loaded, the command SHALL fail with a message saying how to supply one.

#### Scenario: Explicit SoundFont
- **WHEN** the user runs `music-coder play song.mc --soundfont ~/sf/GeneralUser.sf2`
- **THEN** that SoundFont is used

#### Scenario: No SoundFont available
- **WHEN** no option, environment variable or `.sf2` file in the searched directories is available
- **THEN** the command fails with a message listing `--soundfont`, `MUSIC_CODER_SOUNDFONT` and the searched directories

### Requirement: Live playback
`play` SHALL play the song through the default audio output. In an interactive terminal it SHALL show the title, position, current bar and one line per track with its mute state. Number keys `1`–`9` SHALL mute and unmute the first nine tracks, `r` SHALL toggle looping back to the start, and `q`, `Esc` or `Ctrl-C` SHALL quit. When standard input is not a terminal, it SHALL play once without controls.

#### Scenario: Mute a track
- **WHEN** the user presses `2` during playback
- **THEN** the second track goes silent from that moment and its status line shows it as muted

#### Scenario: Loop
- **WHEN** looping is on and the song reaches its end
- **THEN** playback continues from bar 1

#### Scenario: Non-interactive
- **WHEN** `play` is run with standard input piped
- **THEN** the song plays once and the command exits

### Requirement: WAV rendering
`wav` SHALL render the whole song through the SoundFont to a 44.1 kHz stereo 16-bit WAV file, faster than real time. The file SHALL include a tail of up to 2 seconds after the last note ends, so that notes can decay.

#### Scenario: Render
- **WHEN** the user runs `music-coder wav song.mc out.wav`
- **THEN** `out.wav` contains the song's audio, at least as long as the song itself

### Requirement: MIDI export
`midi` SHALL write a Standard MIDI File (format 1) with one track per song track. Each track SHALL carry its track name and its program change, or use channel 10 for drums. The first track SHALL carry the song's tempo, time signature and key signature.

#### Scenario: Export
- **WHEN** the user runs `music-coder midi song.mc`
- **THEN** `song.mid` is written, and opening it in a MIDI-capable program shows the tracks named as in the song with the correct instruments and tempo

### Requirement: Instrument listing
`instruments` SHALL list every accepted instrument name with its General MIDI program number, plus `drums`, and every drum hit name with its key and description.

#### Scenario: List
- **WHEN** the user runs `music-coder instruments`
- **THEN** the output includes `acoustic_bass` with program 33 and `sn` with key 38
