//! Command-line interface.

use crate::expand::{self, Built};
use crate::lily::{self, Engraver, Format};
use crate::{gm, midi, notation, perform, player, synth, wav};
use clap::{Parser, Subcommand, ValueEnum};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "music-coder",
    version,
    about = "Compose music in a Strudel-style text notation, print it as sheet music and play it through a SoundFont"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Args)]
struct Output {
    /// Output file (defaults to the song's name with the matching extension)
    out: Option<PathBuf>,
    /// Output file, as an alternative to the positional argument
    #[arg(short = 'o', long = "output", conflicts_with = "out")]
    output: Option<PathBuf>,
}

impl Output {
    fn path(&self, song: &Path, ext: &str) -> PathBuf {
        self.output
            .clone()
            .or_else(|| self.out.clone())
            .unwrap_or_else(|| song.with_extension(ext))
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum EngraverArg {
    Lilypond,
    Lilytub,
}

#[derive(Subcommand)]
enum Command {
    /// Play a song through the speakers
    Play {
        song: PathBuf,
        /// SF2 SoundFont to play with
        #[arg(long)]
        soundfont: Option<PathBuf>,
    },
    /// Engrave a song as sheet music (PDF, or SVG with --svg)
    Score {
        song: PathBuf,
        #[command(flatten)]
        output: Output,
        /// Write SVG instead of PDF
        #[arg(long)]
        svg: bool,
        /// Engraver binary to run
        #[arg(long, value_enum, default_value = "lilypond")]
        engraver: EngraverArg,
    },
    /// Write the LilyPond source for a song (`-` writes to stdout)
    Ly {
        song: PathBuf,
        #[command(flatten)]
        output: Output,
    },
    /// Export a Standard MIDI File
    Midi {
        song: PathBuf,
        #[command(flatten)]
        output: Output,
    },
    /// Render a song to a WAV file
    Wav {
        song: PathBuf,
        #[command(flatten)]
        output: Output,
        /// SF2 SoundFont to render with
        #[arg(long)]
        soundfont: Option<PathBuf>,
    },
    /// List instrument and drum hit names
    Instruments,
}

/// Run the CLI; returns the process exit code.
pub fn run() -> i32 {
    let cli = Cli::parse();
    match dispatch(cli.command) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("error: {message}");
            1
        }
    }
}

/// Read, parse and expand a song, printing warnings to stderr.
pub fn load(path: &Path) -> Result<Built, String> {
    let source = std::fs::read_to_string(path)
        .map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let built = expand::build_source(&source).map_err(|e| format!("{}:{e}", path.display()))?;
    for w in &built.warnings {
        eprintln!("warning: {}:{w}", path.display());
    }
    Ok(built)
}

fn dispatch(command: Command) -> Result<(), String> {
    match command {
        Command::Ly { song, output } => {
            let built = load(&song)?;
            let source = lily::emit(&notation::layout(&built.timeline));
            let dest = output.path(&song, "ly");
            if dest.as_os_str() == "-" {
                print!("{source}");
            } else {
                write_file(&dest, source.as_bytes())?;
                eprintln!("wrote {}", dest.display());
            }
            Ok(())
        }
        Command::Score {
            song,
            output,
            svg,
            engraver,
        } => {
            let built = load(&song)?;
            let source = lily::emit(&notation::layout(&built.timeline));
            let format = if svg { Format::Svg } else { Format::Pdf };
            let engraver = match engraver {
                EngraverArg::Lilypond => Engraver::Lilypond,
                EngraverArg::Lilytub => Engraver::Lilytub,
            };
            let dest = output.path(&song, format.extension());
            let engraved = lily::engrave(&source, engraver, format, &dest)?;
            for w in &engraved.warnings {
                eprintln!("{}: {w}", engraver.binary());
            }
            for f in &engraved.files {
                eprintln!("wrote {}", f.display());
            }
            Ok(())
        }
        Command::Midi { song, output } => {
            let built = load(&song)?;
            let perf = perform::perform(&built.timeline).map_err(|e| e.to_string())?;
            let dest = output.path(&song, "mid");
            write_file(&dest, &midi::to_smf_bytes(&built.timeline, &perf))?;
            eprintln!("wrote {}", dest.display());
            Ok(())
        }
        Command::Wav {
            song,
            output,
            soundfont,
        } => {
            let built = load(&song)?;
            let perf = perform::perform(&built.timeline).map_err(|e| e.to_string())?;
            let sf = synth::load_soundfont(&synth::find_soundfont(soundfont.as_deref())?)?;
            let dest = output.path(&song, "wav");
            wav::write_wav(&sf, &perf, &dest)?;
            eprintln!("wrote {}", dest.display());
            Ok(())
        }
        Command::Play { song, soundfont } => {
            let built = load(&song)?;
            let tl = &built.timeline;
            let perf = perform::perform(tl).map_err(|e| e.to_string())?;
            let path = synth::find_soundfont(soundfont.as_deref())?;
            eprintln!("loading soundfont {}...", path.display());
            let sf = synth::load_soundfont(&path)?;
            let title = tl.meta.name.clone().unwrap_or_else(|| {
                song.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            });
            let tracks: Vec<player::TrackInfo> = tl
                .tracks
                .iter()
                .map(|t| player::TrackInfo {
                    name: t.name.clone(),
                    instrument: t.instrument.name().to_string(),
                })
                .collect();
            player::play(&title, &tracks, tl.num_bars, &sf, &perf)
        }
        Command::Instruments => {
            print!("{}", instruments_text());
            Ok(())
        }
    }
}

/// The `instruments` listing.
pub fn instruments_text() -> String {
    let mut out = String::from("Instruments (General MIDI program, name):\n");
    for (i, name) in gm::INSTRUMENTS.iter().enumerate() {
        let aliases: Vec<&str> = gm::ALIASES
            .iter()
            .filter(|(_, target)| target == name)
            .map(|(alias, _)| *alias)
            .collect();
        let alias = if aliases.is_empty() {
            String::new()
        } else {
            format!("  (also: {})", aliases.join(", "))
        };
        out.push_str(&format!("  {:>3}  {name}{alias}\n", i + 1));
    }
    out.push_str("       drums  (General MIDI percussion, channel 10)\n\n");
    out.push_str("Drum hits (for `drums` tracks; key, name, sound):\n");
    for hit in gm::DRUM_HITS {
        out.push_str(&format!(
            "  {:>3}  {:<6} {}\n",
            hit.key, hit.name, hit.description
        ));
    }
    out
}

/// Write `bytes` to `path`, creating parent directories.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("could not write {}: {e}", path.display()))
}
