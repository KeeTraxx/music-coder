//! General MIDI instrument names and drum hit keys.
//!
//! Instruments are the 128 General MIDI programs, named in lowercase
//! snake_case. Program numbers are 1-based in user-facing text (as in the GM
//! spec) and 0-based on the wire; [`Instrument::Program`] holds the 0-based
//! value.

/// What a track (or section) plays on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Instrument {
    /// A General MIDI program, 0-based (0 = Acoustic Grand Piano).
    Program(u8),
    /// The General MIDI percussion channel.
    Drums,
}

impl Instrument {
    pub fn is_drums(self) -> bool {
        self == Instrument::Drums
    }

    /// The name used in song files.
    pub fn name(self) -> &'static str {
        match self {
            Instrument::Program(p) => INSTRUMENTS[p as usize],
            Instrument::Drums => "drums",
        }
    }
}

/// The 128 General MIDI programs, in program order.
pub const INSTRUMENTS: [&str; 128] = [
    // 1-8 piano
    "acoustic_grand_piano",
    "bright_acoustic_piano",
    "electric_grand_piano",
    "honky_tonk_piano",
    "electric_piano_1",
    "electric_piano_2",
    "harpsichord",
    "clavinet",
    // 9-16 chromatic percussion
    "celesta",
    "glockenspiel",
    "music_box",
    "vibraphone",
    "marimba",
    "xylophone",
    "tubular_bells",
    "dulcimer",
    // 17-24 organ
    "drawbar_organ",
    "percussive_organ",
    "rock_organ",
    "church_organ",
    "reed_organ",
    "accordion",
    "harmonica",
    "tango_accordion",
    // 25-32 guitar
    "acoustic_guitar_nylon",
    "acoustic_guitar_steel",
    "electric_guitar_jazz",
    "electric_guitar_clean",
    "electric_guitar_muted",
    "overdriven_guitar",
    "distortion_guitar",
    "guitar_harmonics",
    // 33-40 bass
    "acoustic_bass",
    "electric_bass_finger",
    "electric_bass_pick",
    "fretless_bass",
    "slap_bass_1",
    "slap_bass_2",
    "synth_bass_1",
    "synth_bass_2",
    // 41-48 strings
    "violin",
    "viola",
    "cello",
    "contrabass",
    "tremolo_strings",
    "pizzicato_strings",
    "orchestral_harp",
    "timpani",
    // 49-56 ensemble
    "string_ensemble_1",
    "string_ensemble_2",
    "synth_strings_1",
    "synth_strings_2",
    "choir_aahs",
    "voice_oohs",
    "synth_voice",
    "orchestra_hit",
    // 57-64 brass
    "trumpet",
    "trombone",
    "tuba",
    "muted_trumpet",
    "french_horn",
    "brass_section",
    "synth_brass_1",
    "synth_brass_2",
    // 65-72 reed
    "soprano_sax",
    "alto_sax",
    "tenor_sax",
    "baritone_sax",
    "oboe",
    "english_horn",
    "bassoon",
    "clarinet",
    // 73-80 pipe
    "piccolo",
    "flute",
    "recorder",
    "pan_flute",
    "blown_bottle",
    "shakuhachi",
    "whistle",
    "ocarina",
    // 81-88 synth lead
    "lead_1_square",
    "lead_2_sawtooth",
    "lead_3_calliope",
    "lead_4_chiff",
    "lead_5_charang",
    "lead_6_voice",
    "lead_7_fifths",
    "lead_8_bass_lead",
    // 89-96 synth pad
    "pad_1_new_age",
    "pad_2_warm",
    "pad_3_polysynth",
    "pad_4_choir",
    "pad_5_bowed",
    "pad_6_metallic",
    "pad_7_halo",
    "pad_8_sweep",
    // 97-104 synth effects
    "fx_1_rain",
    "fx_2_soundtrack",
    "fx_3_crystal",
    "fx_4_atmosphere",
    "fx_5_brightness",
    "fx_6_goblins",
    "fx_7_echoes",
    "fx_8_sci_fi",
    // 105-112 ethnic
    "sitar",
    "banjo",
    "shamisen",
    "koto",
    "kalimba",
    "bagpipe",
    "fiddle",
    "shanai",
    // 113-120 percussive
    "tinkle_bell",
    "agogo",
    "steel_drums",
    "woodblock",
    "taiko_drum",
    "melodic_tom",
    "synth_drum",
    "reverse_cymbal",
    // 121-128 sound effects
    "guitar_fret_noise",
    "breath_noise",
    "seashore",
    "bird_tweet",
    "telephone_ring",
    "helicopter",
    "applause",
    "gunshot",
];

/// Short names accepted in addition to [`INSTRUMENTS`].
pub const ALIASES: [(&str, &str); 1] = [("piano", "acoustic_grand_piano")];

/// A named drum hit on the General MIDI percussion channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DrumHit {
    /// Name in song files; also LilyPond's `\drummode` name.
    pub name: &'static str,
    /// General MIDI percussion key.
    pub key: u8,
    pub description: &'static str,
}

pub const DRUM_HITS: [DrumHit; 15] = [
    DrumHit {
        name: "bd",
        key: 36,
        description: "bass drum",
    },
    DrumHit {
        name: "ss",
        key: 37,
        description: "side stick",
    },
    DrumHit {
        name: "sn",
        key: 38,
        description: "snare",
    },
    DrumHit {
        name: "hc",
        key: 39,
        description: "hand clap",
    },
    DrumHit {
        name: "tomfl",
        key: 41,
        description: "low floor tom",
    },
    DrumHit {
        name: "hh",
        key: 42,
        description: "closed hi-hat",
    },
    DrumHit {
        name: "tomfh",
        key: 43,
        description: "high floor tom",
    },
    DrumHit {
        name: "hhp",
        key: 44,
        description: "pedal hi-hat",
    },
    DrumHit {
        name: "toml",
        key: 45,
        description: "low tom",
    },
    DrumHit {
        name: "hho",
        key: 46,
        description: "open hi-hat",
    },
    DrumHit {
        name: "tomm",
        key: 47,
        description: "low-mid tom",
    },
    DrumHit {
        name: "cymc",
        key: 49,
        description: "crash cymbal",
    },
    DrumHit {
        name: "tomh",
        key: 50,
        description: "high tom",
    },
    DrumHit {
        name: "cymr",
        key: 51,
        description: "ride cymbal",
    },
    DrumHit {
        name: "cb",
        key: 56,
        description: "cowbell",
    },
];

/// Look up an instrument name (GM name, alias, or `drums`).
pub fn instrument(name: &str) -> Option<Instrument> {
    if name == "drums" {
        return Some(Instrument::Drums);
    }
    let name = ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or(name, |(_, target)| target);
    INSTRUMENTS
        .iter()
        .position(|n| *n == name)
        .map(|p| Instrument::Program(p as u8))
}

/// Look up a drum hit by name.
pub fn drum_hit(name: &str) -> Option<DrumHit> {
    DRUM_HITS.iter().copied().find(|h| h.name == name)
}

/// The closest known instrument name, if one is within edit distance 3.
pub fn suggest_instrument(name: &str) -> Option<&'static str> {
    let candidates = INSTRUMENTS
        .iter()
        .copied()
        .chain(ALIASES.iter().map(|(a, _)| *a))
        .chain(std::iter::once("drums"));
    candidates
        .map(|c| (levenshtein(name, c), c))
        .filter(|(d, _)| *d <= 3)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acoustic_bass_is_program_33() {
        // 1-based program 33 is 0-based 32.
        assert_eq!(instrument("acoustic_bass"), Some(Instrument::Program(32)));
    }

    #[test]
    fn piano_alias() {
        assert_eq!(instrument("piano"), Some(Instrument::Program(0)));
        assert_eq!(instrument("drums"), Some(Instrument::Drums));
    }

    #[test]
    fn snare_is_key_38() {
        assert_eq!(drum_hit("sn").map(|h| h.key), Some(38));
        assert_eq!(drum_hit("c4"), None);
    }

    #[test]
    fn suggests_close_names() {
        assert_eq!(suggest_instrument("acustic_bass"), Some("acoustic_bass"));
        assert_eq!(suggest_instrument("pianoo"), Some("piano"));
        assert_eq!(suggest_instrument("xyzzyplugh"), None);
    }

    #[test]
    fn names_are_unique() {
        let mut names: Vec<_> = INSTRUMENTS.to_vec();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 128);
    }
}
