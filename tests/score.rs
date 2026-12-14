//! LilyPond output: snapshots for every fixture and example, and (when
//! `lilypond` is installed) a check that each one compiles.

use music_coder::{expand, lily, notation};
use std::path::{Path, PathBuf};

fn songs() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for dir in ["tests/fixtures", "examples"] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "mc") {
                files.push(path);
            }
        }
    }
    files.sort();
    assert!(!files.is_empty());
    files
}

fn ly_for(path: &Path) -> String {
    let source = std::fs::read_to_string(path).unwrap();
    let built = expand::build_source(&source).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    lily::emit(&notation::layout(&built.timeline))
}

#[test]
fn lilypond_snapshots() {
    for path in songs() {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        insta::assert_snapshot!(name, ly_for(&path));
    }
}

fn have(binary: &str) -> bool {
    std::process::Command::new(binary)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn lilypond_compiles_every_song() {
    if !have("lilypond") {
        eprintln!("skipping: `lilypond` is not on PATH");
        return;
    }
    let out = tempfile::tempdir().unwrap();
    for path in songs() {
        let dest = out
            .path()
            .join(path.file_stem().unwrap())
            .with_extension("pdf");
        let engraved = lily::engrave(
            &ly_for(&path),
            lily::Engraver::Lilypond,
            lily::Format::Pdf,
            &dest,
        )
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(engraved.files, vec![dest.clone()]);
        assert!(
            engraved.warnings.is_empty(),
            "{}: lilypond warned: {:?}",
            path.display(),
            engraved.warnings
        );
        assert!(std::fs::metadata(&dest).unwrap().len() > 1000);
    }
}
