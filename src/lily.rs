//! LilyPond source emission and engraver invocation.
//!
//! [`emit`] writes a self-contained `.ly` file from a laid-out [`Score`]:
//! English note names in absolute octave mode (`c'` is middle C), one staff
//! per track, and the repeat structure from [`crate::notation`].
//! [`engrave`] runs `lilypond` (or `lilytub`) on it.

use crate::gm::DrumHit;
use crate::notation::{Block, Clef, Item, Score, Seg, duration_str};
use crate::syntax::{Key, Mode, Pitch, SoundKind};
use crate::timeline::{Content, Sound, Time};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The LilyPond version the output is written for.
pub const LILYPOND_VERSION: &str = "2.24.0";

/// Note name in LilyPond's English names, absolute octave (`c'` = C4).
pub fn pitch_name(p: Pitch) -> String {
    let mut s = String::new();
    s.push(p.letter_char());
    let accidental = if p.alter >= 0 { "s" } else { "f" };
    for _ in 0..p.alter.unsigned_abs() {
        s.push_str(accidental);
    }
    let marks = p.octave as i32 - 3;
    let mark = if marks >= 0 { '\'' } else { ',' };
    for _ in 0..marks.unsigned_abs() {
        s.push(mark);
    }
    s
}

/// `\drummode` name of a hit. LilyPond calls the low-mid tom `tomml`.
pub fn drum_name(hit: DrumHit) -> &'static str {
    match hit.name {
        "tomm" => "tomml",
        other => other,
    }
}

fn sound_name(s: &Sound) -> String {
    match s.kind {
        SoundKind::Note(p) => pitch_name(p),
        SoundKind::Hit(h) => drum_name(h).to_string(),
    }
}

fn key_str(key: Key) -> String {
    let tonic = pitch_name(Pitch {
        letter: key.letter,
        alter: key.alter,
        octave: 3,
    });
    let mode = match key.mode {
        Mode::Major => "\\major",
        Mode::Minor => "\\minor",
    };
    format!("\\key {tonic} {mode}")
}

fn quote(s: &str) -> String {
    let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn dur(d: Time) -> String {
    duration_str(d).unwrap_or_else(|| panic!("unwritable duration {d} reached the emitter"))
}

fn event_str(d: Time, content: &Content, tie: bool) -> String {
    let d = dur(d);
    let tie = if tie { "~" } else { "" };
    match content {
        Content::Rest => format!("r{d}"),
        Content::Sounds(sounds) if sounds.len() == 1 => {
            let accent = if sounds[0].accent { "->" } else { "" };
            format!("{}{d}{accent}{tie}", sound_name(&sounds[0]))
        }
        Content::Sounds(sounds) => {
            let all = sounds.iter().all(|s| s.accent);
            let notes: Vec<String> = sounds
                .iter()
                .map(|s| {
                    let per_note = if s.accent && !all { "->" } else { "" };
                    format!("{}{per_note}", sound_name(s))
                })
                .collect();
            let accent = if all { "->" } else { "" };
            format!("<{}>{d}{accent}{tie}", notes.join(" "))
        }
        Content::Hold(_) => unreachable!("unresolved hold reached the emitter"),
    }
}

fn items_str(items: &[Item], bar_len: Time) -> String {
    items
        .iter()
        .map(|item| match item {
            Item::Event { dur, content, tie } => event_str(*dur, content, *tie),
            Item::FullBarRest => match duration_str(bar_len) {
                Some(d) => format!("R{d}"),
                None => format!("R1*{}/{}", bar_len.numer(), bar_len.denom()),
            },
            Item::Tuplet {
                num,
                den,
                span,
                items,
            } => {
                let span = span.map(|s| format!(" {}", dur(s))).unwrap_or_default();
                format!(
                    "\\tuplet {num}/{den}{span} {{ {} }}",
                    items_str(items, bar_len)
                )
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Render the whole score as LilyPond source.
pub fn emit(score: &Score) -> String {
    let mut out = String::new();
    let meta = &score.meta;
    let _ = writeln!(out, "\\version {}", quote(LILYPOND_VERSION));
    let _ = writeln!(out, "\\language \"english\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "\\header {{");
    if let Some(name) = &meta.name {
        let _ = writeln!(out, "  title = {}", quote(name));
    }
    let _ = writeln!(out, "  tagline = ##f");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "\\score {{");
    let _ = writeln!(out, "  <<");
    let time = format!("\\time {}/{}", meta.meter.num, meta.meter.den);
    for (si, staff) in score.staves.iter().enumerate() {
        let label = format!("\\with {{ instrumentName = {} }}", quote(&staff.name));
        let mut setup = Vec::new();
        match staff.clef {
            Clef::Percussion => {
                let _ = writeln!(out, "    \\new DrumStaff {label} \\drummode {{");
            }
            clef => {
                let _ = writeln!(out, "    \\new Staff {label} {{");
                setup.push(match clef {
                    Clef::Bass => "\\clef bass".to_string(),
                    _ => "\\clef treble".to_string(),
                });
                setup.push(key_str(meta.key));
            }
        }
        setup.push(time.clone());
        if si == 0 {
            setup.push(format!("\\tempo 4 = {}", meta.tempo));
        }
        let _ = writeln!(out, "      {}", setup.join(" "));
        for (bi, block) in score.blocks.iter().enumerate() {
            let segs = &staff.segments[bi];
            match block {
                Block::Plain(_) => write_segments(&mut out, staff, segs, score.bar_len, "      "),
                Block::Volta { times, .. } => {
                    let _ = writeln!(out, "      \\repeat volta {times} {{");
                    write_segments(&mut out, staff, segs, score.bar_len, "        ");
                    if *times > 2 && si == 0 {
                        let _ = writeln!(out, "        \\textEndMark \"{times}x\"");
                    }
                    let _ = writeln!(out, "      }}");
                }
            }
        }
        let _ = writeln!(out, "    }}");
    }
    let _ = writeln!(out, "  >>");
    let _ = writeln!(out, "  \\layout {{ }}");
    let _ = writeln!(out, "}}");
    out
}

fn write_segments(
    out: &mut String,
    staff: &crate::notation::Staff,
    segs: &[Seg],
    bar_len: Time,
    indent: &str,
) {
    for seg in segs {
        match *seg {
            Seg::Bar(i) => {
                let _ = writeln!(out, "{indent}{} |", items_str(&staff.bars[i], bar_len));
            }
            Seg::Percent { bar, count } => {
                let _ = writeln!(
                    out,
                    "{indent}\\repeat percent {count} {{ {} | }}",
                    items_str(&staff.bars[bar], bar_len)
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Engraving
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engraver {
    Lilypond,
    Lilytub,
}

impl Engraver {
    pub fn binary(self) -> &'static str {
        match self {
            Engraver::Lilypond => "lilypond",
            Engraver::Lilytub => "lilytub",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Pdf,
    Svg,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Svg => "svg",
        }
    }
}

/// What [`engrave`] produced.
#[derive(Debug)]
pub struct Engraved {
    /// Files written, in page order.
    pub files: Vec<PathBuf>,
    /// The engraver's `warning:` lines (it succeeded despite them).
    pub warnings: Vec<String>,
}

/// Run the engraver on `source` and write the result to `dest`.
///
/// Multi-page SVG output comes as one file per page; those are written as
/// `<dest stem>-1.svg`, `<dest stem>-2.svg`, ...
pub fn engrave(
    source: &str,
    engraver: Engraver,
    format: Format,
    dest: &Path,
) -> Result<Engraved, String> {
    let dir = tempfile::tempdir().map_err(|e| format!("could not create a temp dir: {e}"))?;
    let ly = dir.path().join("score.ly");
    std::fs::write(&ly, source).map_err(|e| format!("could not write {}: {e}", ly.display()))?;
    let binary = engraver.binary();
    let flag = match format {
        Format::Pdf => "--pdf",
        Format::Svg => "--svg",
    };
    let output = Command::new(binary)
        .arg(flag)
        .arg("-o")
        .arg(dir.path().join("score"))
        .arg(&ly)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!(
                    "`{binary}` was not found on PATH; install it, or run `music-coder ly` to get the LilyPond source only"
                )
            } else {
                format!("could not run `{binary}`: {e}")
            }
        })?;
    if !output.status.success() {
        return Err(format!(
            "`{binary}` failed:\n{}",
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }

    let ext = format.extension();
    let single = dir.path().join(format!("score.{ext}"));
    let mut produced = Vec::new();
    if single.exists() {
        produced.push(single);
    } else {
        for page in 1.. {
            let p = dir.path().join(format!("score-{page}.{ext}"));
            if !p.exists() {
                break;
            }
            produced.push(p);
        }
    }
    if produced.is_empty() {
        return Err(format!(
            "`{binary}` succeeded but wrote no .{ext} file:\n{}",
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }

    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    let mut written = Vec::new();
    let paged = produced.len() > 1;
    for (i, from) in produced.iter().enumerate() {
        let to = if paged {
            let stem = dest.file_stem().unwrap_or_default().to_string_lossy();
            dest.with_file_name(format!("{stem}-{}.{ext}", i + 1))
        } else {
            dest.to_path_buf()
        };
        std::fs::copy(from, &to).map_err(|e| format!("could not write {}: {e}", to.display()))?;
        written.push(to);
    }
    let warnings = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|l| l.contains("warning:"))
        .map(str::to_string)
        .collect();
    Ok(Engraved {
        files: written,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::parse_pitch;

    #[test]
    fn pitch_names() {
        let n = |s| pitch_name(parse_pitch(s).unwrap());
        assert_eq!(n("c4"), "c'");
        assert_eq!(n("a3"), "a");
        assert_eq!(n("a#3"), "as");
        assert_eq!(n("bb3"), "bf");
        assert_eq!(n("c2"), "c,");
        assert_eq!(n("f##5"), "fss''");
    }

    #[test]
    fn low_mid_tom() {
        assert_eq!(drum_name(crate::gm::drum_hit("tomm").unwrap()), "tomml");
        assert_eq!(drum_name(crate::gm::drum_hit("sn").unwrap()), "sn");
    }

    #[test]
    fn keys() {
        let k = |letter, alter, mode| {
            key_str(Key {
                letter,
                alter,
                mode,
            })
        };
        assert_eq!(k(3, 0, Mode::Major), "\\key f \\major");
        assert_eq!(k(0, 1, Mode::Minor), "\\key cs \\minor");
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("a \"b\" \\c"), "\"a \\\"b\\\" \\\\c\"");
    }
}
