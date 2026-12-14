//! music-coder: compose music in a Strudel-style text notation, print it as
//! sheet music through LilyPond and play it through a SoundFont.

pub mod cli;
pub mod expand;
pub mod gm;
pub mod lily;
pub mod midi;
pub mod notation;
pub mod perform;
pub mod player;
pub mod syntax;
pub mod synth;
pub mod timeline;
pub mod wav;
