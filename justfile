# music-coder dev commands. Run `just` to list them.

song := "examples/coffee_break.mc"
out := "out"

# Use the project's SoundFont unless MUSIC_CODER_SOUNDFONT is already set.
export MUSIC_CODER_SOUNDFONT := env_var_or_default("MUSIC_CODER_SOUNDFONT", justfile_directory() / "soundfonts/GeneralUser-GS.sf2")

mc := "cargo run --quiet --release --"

default:
    @just --list

# Play a song through the speakers (1-9 mute, r repeat, q quit)
play file=song:
    {{mc}} play {{file}}

# Engrave a song to out/<name>.pdf
pdf file=song:
    {{mc}} score {{file}} -o {{out}}/{{file_stem(file)}}.pdf

# Engrave a song to out/<name>.pdf and open it
open file=song: (pdf file)
    xdg-open {{out}}/{{file_stem(file)}}.pdf

# Engrave a song to out/<name>.svg
svg file=song:
    {{mc}} score {{file}} --svg -o {{out}}/{{file_stem(file)}}.svg

# Write the LilyPond source to out/<name>.ly
ly file=song:
    {{mc}} ly {{file}} -o {{out}}/{{file_stem(file)}}.ly

# Export out/<name>.mid
midi file=song:
    {{mc}} midi {{file}} -o {{out}}/{{file_stem(file)}}.mid

# Render out/<name>.wav
wav file=song:
    {{mc}} wav {{file}} -o {{out}}/{{file_stem(file)}}.wav

# Write every output for a song into out/
all file=song: (pdf file) (svg file) (ly file) (midi file) (wav file)

# Run tests, clippy and the formatting check
check:
    cargo test
    cargo clippy --all-targets -- -D warnings
    cargo fmt --check

# Remove generated outputs
clean:
    rm -rf {{out}}
