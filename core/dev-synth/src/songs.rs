// SPDX-License-Identifier: GPL-3.0-or-later

//! Handcrafted multi-section song catalog across five genres and albums.

use alpaca_sources::Track;

/// Procedural cover artwork style shared by all tracks on an album.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoverTheme {
    Synthwave,
    LoFi,
    Chiptune,
    Electronic,
    Ambient,
}

/// Timbral character of a synth voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VoiceKind {
    /// Warm detuned analog saw/triangle pair through a resonant low-pass filter.
    AnalogPad,
    /// Bright detuned supersaw lead through an envelope-modulated filter.
    AnalogLead,
    /// Classic 2-operator FM Rhodes / electric piano with bell attack and warm decay.
    Rhodes,
    /// Plucked acoustic / kalimba / harp harmonic decay voice.
    Pluck,
    /// Deep sub + filtered saw/acid bass with snappy filter envelope.
    SynthBass,
    /// Retro pulse-width-modulated square wave (chiptune lead/arp).
    ChipPulse,
    /// Retro stepped triangle wave (NES-style chiptune bass).
    ChipTriangle,
}

/// Drum kit palette suited to each genre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrumStyle {
    /// Punchy 80s gated snare + tight 909 kick and crisp hats.
    Synthwave,
    /// Warm muffled dusty kick, soft brushed snare, laid-back hats.
    LoFi,
    /// Crunchy retro noise snare/hats + tight pitched triangle kick.
    Chiptune,
    /// Deep club 909 kick, crisp offbeat hats, snappy handclap.
    Club,
    /// Drumless ambient / acoustic.
    None,
}

/// Musical section controlling which layers play and how open the filter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Intro,
    Verse,
    Chorus,
    Bridge,
    ChorusB,
    Outro,
}

/// One 4-note chord voicing (MIDI note numbers; 0 means unused voice).
pub(crate) type Chord = [u8; 4];

/// Complete blueprint for one procedural track.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SongSpec {
    pub id: &'static str,
    pub album_id: &'static str,
    pub title: &'static str,
    pub artist: &'static str,
    pub album: &'static str,
    pub genre: &'static str,
    pub year: i32,
    pub number: i32,
    pub cover: CoverTheme,
    /// Tempo in beats per minute.
    pub bpm: f32,
    /// 16th-note swing amount (`0.0` = straight, `0.28` = laid-back lo-fi shuffle).
    pub swing: f32,
    /// Four 1-bar chords forming the harmonic loop.
    pub chords: [Chord; 4],
    /// Bass root offsets relative to chord root (MIDI notes per bar, 16 steps).
    /// `0` = rest, `1` = chord root - 12, `2` = chord root, `3` = chord fifth - 12,
    /// `4` = chord octave, `5` = chord minor/major third.
    pub bass_pattern: [u8; 16],
    /// Primary melody (MIDI notes for a 2-bar phrase = 16 eighth-notes; 0 = rest).
    pub melody_a: [u8; 16],
    /// Secondary/chorus melody (16 eighth-notes; 0 = rest).
    pub melody_b: [u8; 16],
    /// Arpeggio chord-tone order (`0..4` indexing into current chord; `255` = rest).
    pub arp_pattern: [u8; 16],
    /// Kick pattern across 16 sixteenth-notes (`0` = off, `1..=10` = velocity).
    pub kick: [u8; 16],
    /// Snare/clap pattern across 16 sixteenth-notes.
    pub snare: [u8; 16],
    /// Hi-hat pattern (`0` = off, `1..=6` = closed hat, `7..=10` = open hat).
    pub hat: [u8; 16],
    pub pad_voice: VoiceKind,
    pub bass_voice: VoiceKind,
    pub lead_voice: VoiceKind,
    pub arp_voice: VoiceKind,
    pub drums: DrumStyle,
    /// Stereo ping-pong delay wet mix (`0.0..=0.55`).
    pub delay_wet: f32,
    /// Delay feedback (`0.0..=0.65`).
    pub delay_feedback: f32,
    /// Subtle vinyl crackle & tape wow amount (for Lo-Fi tracks).
    pub lofi_dust: f32,
    /// Ordered 4-bar sections that make up the full track.
    pub structure: &'static [Section],
}

impl SongSpec {
    /// Total number of bars in the arrangement (4 bars per section).
    pub(crate) fn total_bars(&self) -> usize {
        self.structure.len() * 4
    }

    /// Exact song duration in milliseconds derived from BPM and arrangement length.
    pub(crate) fn length_ms(&self) -> i32 {
        let beats = self.total_bars() as f64 * 4.0;
        ((beats * 60_000.0) / f64::from(self.bpm)).round() as i32
    }

    /// Converts this blueprint into an `alpaca_sources::Track`.
    pub(crate) fn to_track(self) -> Track {
        Track {
            id: self.id.to_string(),
            title: self.title.to_string(),
            artist: self.artist.to_string(),
            album: self.album.to_string(),
            length_ms: self.length_ms(),
            number: self.number,
            disc: 1,
            year: self.year,
            genre: self.genre.to_string(),
            album_artist: self.artist.to_string(),
            rating: 80,
        }
    }
}

/// Album metadata for `Question::Albums` and cover art lookup.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AlbumInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub artist: &'static str,
    pub genre: &'static str,
    pub cover: CoverTheme,
}

const STRUCT_STANDARD: &[Section] = &[
    Section::Intro,
    Section::Verse,
    Section::Verse,
    Section::Chorus,
    Section::Chorus,
    Section::Bridge,
    Section::ChorusB,
    Section::ChorusB,
    Section::Outro,
];

const STRUCT_DRIVING: &[Section] = &[
    Section::Intro,
    Section::Verse,
    Section::Chorus,
    Section::Chorus,
    Section::Verse,
    Section::Bridge,
    Section::ChorusB,
    Section::ChorusB,
    Section::Chorus,
    Section::Outro,
];

const STRUCT_CHILL: &[Section] = &[
    Section::Intro,
    Section::Verse,
    Section::Chorus,
    Section::Verse,
    Section::Bridge,
    Section::ChorusB,
    Section::Outro,
];

/// All five albums in the dev catalog.
pub(crate) const ALBUMS: &[AlbumInfo] = &[
    AlbumInfo {
        id: "alb-neon-horizon",
        title: "Neon Horizon",
        artist: "Night Drive",
        genre: "Synthwave",
        cover: CoverTheme::Synthwave,
    },
    AlbumInfo {
        id: "alb-rainy-tape",
        title: "Rainy Tape Loops",
        artist: "Velvet Cassette",
        genre: "Lo-Fi",
        cover: CoverTheme::LoFi,
    },
    AlbumInfo {
        id: "alb-8bit-odyssey",
        title: "8-Bit Odyssey",
        artist: "Pixel Forge",
        genre: "Chiptune",
        cover: CoverTheme::Chiptune,
    },
    AlbumInfo {
        id: "alb-subzero-pulse",
        title: "Subzero Pulse",
        artist: "Klangwerk",
        genre: "Electronic",
        cover: CoverTheme::Electronic,
    },
    AlbumInfo {
        id: "alb-glass-and-wood",
        title: "Glass & Wood",
        artist: "Sora",
        genre: "Ambient",
        cover: CoverTheme::Ambient,
    },
];

/// All fourteen handcrafted tracks in the dev catalog.
pub(crate) const SONGS: &[SongSpec] = &[
    // --- Album 1: Night Drive - Neon Horizon (Synthwave) ---
    SongSpec {
        id: "sw-midnight-freeway",
        album_id: "alb-neon-horizon",
        title: "Midnight Freeway",
        artist: "Night Drive",
        album: "Neon Horizon",
        genre: "Synthwave",
        year: 2024,
        number: 1,
        cover: CoverTheme::Synthwave,
        bpm: 116.0,
        swing: 0.0,
        // Dm9 -> Bbmaj7 -> Fmaj7 -> Csus4
        chords: [
            [50, 57, 60, 64],
            [46, 53, 57, 62],
            [45, 53, 57, 60],
            [48, 55, 60, 62],
        ],
        bass_pattern: [1, 1, 2, 1, 1, 1, 2, 1, 1, 1, 2, 1, 1, 3, 2, 1],
        melody_a: [74, 0, 72, 69, 0, 65, 67, 69, 74, 0, 76, 74, 72, 0, 69, 0],
        melody_b: [81, 0, 79, 77, 76, 0, 74, 72, 74, 77, 79, 0, 76, 0, 72, 0],
        arp_pattern: [0, 1, 2, 3, 2, 1, 0, 2, 3, 2, 1, 2, 3, 1, 2, 0],
        kick: [10, 0, 0, 0, 0, 0, 0, 0, 9, 0, 6, 0, 0, 0, 0, 0],
        snare: [0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 4],
        hat: [5, 0, 4, 0, 5, 0, 4, 0, 5, 0, 4, 0, 5, 0, 8, 0],
        pad_voice: VoiceKind::AnalogPad,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::AnalogLead,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::Synthwave,
        delay_wet: 0.30,
        delay_feedback: 0.42,
        lofi_dust: 0.0,
        structure: STRUCT_STANDARD,
    },
    SongSpec {
        id: "sw-chrome-sunset",
        album_id: "alb-neon-horizon",
        title: "Chrome Sunset",
        artist: "Night Drive",
        album: "Neon Horizon",
        genre: "Synthwave",
        year: 2024,
        number: 2,
        cover: CoverTheme::Synthwave,
        bpm: 102.0,
        swing: 0.04,
        // Fmaj7 -> Dm7 -> Am7 -> G6
        chords: [
            [53, 57, 60, 64],
            [50, 57, 60, 65],
            [45, 52, 57, 60],
            [43, 50, 55, 59],
        ],
        bass_pattern: [1, 0, 1, 0, 2, 0, 1, 0, 1, 0, 1, 0, 3, 0, 2, 0],
        melody_a: [72, 0, 76, 79, 0, 76, 74, 72, 69, 0, 72, 74, 76, 0, 0, 0],
        melody_b: [79, 0, 81, 79, 76, 0, 72, 74, 76, 0, 74, 72, 69, 0, 72, 0],
        arp_pattern: [0, 2, 1, 3, 0, 2, 3, 1, 0, 2, 1, 3, 2, 1, 3, 2],
        kick: [9, 0, 0, 0, 0, 0, 7, 0, 9, 0, 0, 0, 0, 0, 4, 0],
        snare: [0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0],
        hat: [4, 0, 3, 0, 4, 0, 3, 5, 4, 0, 3, 0, 4, 0, 7, 0],
        pad_voice: VoiceKind::AnalogPad,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::Rhodes,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::Synthwave,
        delay_wet: 0.36,
        delay_feedback: 0.46,
        lofi_dust: 0.0,
        structure: STRUCT_STANDARD,
    },
    SongSpec {
        id: "sw-turbo-arcade",
        album_id: "alb-neon-horizon",
        title: "Turbo Arcade",
        artist: "Night Drive",
        album: "Neon Horizon",
        genre: "Synthwave",
        year: 2024,
        number: 3,
        cover: CoverTheme::Synthwave,
        bpm: 126.0,
        swing: 0.0,
        // Am -> F -> C -> G
        chords: [
            [45, 52, 57, 60],
            [41, 48, 53, 57],
            [48, 55, 60, 64],
            [43, 50, 55, 59],
        ],
        bass_pattern: [1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 3, 2, 4],
        melody_a: [76, 79, 81, 0, 79, 76, 72, 0, 74, 76, 79, 0, 76, 0, 72, 0],
        melody_b: [84, 0, 81, 79, 81, 0, 76, 79, 76, 74, 72, 0, 74, 76, 79, 0],
        arp_pattern: [0, 1, 2, 3, 3, 2, 1, 0, 0, 2, 1, 3, 2, 3, 1, 2],
        kick: [10, 0, 0, 0, 0, 0, 6, 0, 10, 0, 0, 0, 0, 0, 5, 0],
        snare: [0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 10, 0, 6, 5],
        hat: [6, 3, 5, 3, 6, 3, 5, 3, 6, 3, 5, 3, 6, 3, 9, 4],
        pad_voice: VoiceKind::AnalogPad,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::AnalogLead,
        arp_voice: VoiceKind::AnalogLead,
        drums: DrumStyle::Synthwave,
        delay_wet: 0.28,
        delay_feedback: 0.38,
        lofi_dust: 0.0,
        structure: STRUCT_DRIVING,
    },
    // --- Album 2: Velvet Cassette - Rainy Tape Loops (Lo-Fi) ---
    SongSpec {
        id: "lf-coffee-at-2am",
        album_id: "alb-rainy-tape",
        title: "Coffee at 2 AM",
        artist: "Velvet Cassette",
        album: "Rainy Tape Loops",
        genre: "Lo-Fi",
        year: 2023,
        number: 1,
        cover: CoverTheme::LoFi,
        bpm: 78.0,
        swing: 0.24,
        // Fmaj7 -> Em7 -> Dm9 -> Cmaj9
        chords: [
            [53, 57, 60, 64],
            [52, 55, 59, 62],
            [50, 53, 57, 64],
            [48, 52, 59, 62],
        ],
        bass_pattern: [1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0, 2, 0],
        melody_a: [72, 0, 74, 76, 0, 72, 69, 0, 67, 0, 69, 72, 0, 71, 67, 0],
        melody_b: [76, 0, 79, 76, 74, 0, 72, 69, 72, 0, 74, 72, 71, 0, 67, 0],
        arp_pattern: [
            0, 255, 1, 255, 2, 255, 3, 255, 2, 255, 1, 255, 3, 255, 2, 255,
        ],
        kick: [9, 0, 0, 0, 0, 0, 0, 5, 0, 0, 8, 0, 0, 0, 0, 0],
        snare: [0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 3],
        hat: [4, 0, 3, 0, 5, 0, 3, 2, 4, 0, 3, 0, 5, 0, 4, 2],
        pad_voice: VoiceKind::Rhodes,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::Rhodes,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::LoFi,
        delay_wet: 0.26,
        delay_feedback: 0.35,
        lofi_dust: 0.35,
        structure: STRUCT_CHILL,
    },
    SongSpec {
        id: "lf-subway-drizzle",
        album_id: "alb-rainy-tape",
        title: "Subway Drizzle",
        artist: "Velvet Cassette",
        album: "Rainy Tape Loops",
        genre: "Lo-Fi",
        year: 2023,
        number: 2,
        cover: CoverTheme::LoFi,
        bpm: 84.0,
        swing: 0.22,
        // Ebmaj7 -> Cm9 -> Abmaj7 -> Bb13
        chords: [
            [51, 55, 58, 62],
            [48, 55, 58, 62],
            [44, 51, 55, 60],
            [46, 53, 56, 62],
        ],
        bass_pattern: [1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0, 3, 0],
        melody_a: [70, 0, 72, 74, 0, 70, 67, 0, 68, 0, 70, 72, 0, 70, 0, 0],
        melody_b: [74, 0, 77, 74, 72, 0, 70, 67, 70, 0, 72, 74, 70, 0, 67, 0],
        arp_pattern: [
            0, 255, 2, 255, 1, 255, 3, 255, 0, 255, 2, 255, 3, 255, 1, 255,
        ],
        kick: [9, 0, 0, 0, 0, 0, 6, 0, 0, 0, 8, 0, 0, 0, 4, 0],
        snare: [0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0],
        hat: [4, 2, 3, 0, 5, 0, 3, 2, 4, 2, 3, 0, 5, 0, 7, 0],
        pad_voice: VoiceKind::Rhodes,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::Pluck,
        arp_voice: VoiceKind::Rhodes,
        drums: DrumStyle::LoFi,
        delay_wet: 0.28,
        delay_feedback: 0.36,
        lofi_dust: 0.40,
        structure: STRUCT_CHILL,
    },
    SongSpec {
        id: "lf-late-study",
        album_id: "alb-rainy-tape",
        title: "Late Study",
        artist: "Velvet Cassette",
        album: "Rainy Tape Loops",
        genre: "Lo-Fi",
        year: 2023,
        number: 3,
        cover: CoverTheme::LoFi,
        bpm: 74.0,
        swing: 0.26,
        // Gmaj7 -> Em9 -> Cmaj7 -> D6
        chords: [
            [55, 59, 62, 66],
            [52, 55, 59, 66],
            [48, 52, 55, 59],
            [50, 54, 57, 62],
        ],
        bass_pattern: [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 3, 0, 0, 0, 0],
        melody_a: [74, 0, 71, 67, 0, 69, 71, 0, 74, 0, 76, 74, 71, 0, 69, 0],
        melody_b: [78, 0, 76, 74, 71, 0, 67, 69, 71, 0, 74, 71, 69, 0, 67, 0],
        arp_pattern: [
            0, 255, 1, 255, 3, 255, 2, 255, 1, 255, 3, 255, 2, 255, 0, 255,
        ],
        kick: [8, 0, 0, 0, 0, 0, 0, 4, 0, 0, 7, 0, 0, 0, 0, 0],
        snare: [0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 2],
        hat: [3, 0, 3, 0, 4, 0, 3, 0, 3, 0, 3, 0, 4, 0, 3, 2],
        pad_voice: VoiceKind::Rhodes,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::Rhodes,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::LoFi,
        delay_wet: 0.32,
        delay_feedback: 0.40,
        lofi_dust: 0.45,
        structure: STRUCT_CHILL,
    },
    // --- Album 3: Pixel Forge - 8-Bit Odyssey (Chiptune) ---
    SongSpec {
        id: "ch-starlight-boss",
        album_id: "alb-8bit-odyssey",
        title: "Starlight Boss",
        artist: "Pixel Forge",
        album: "8-Bit Odyssey",
        genre: "Chiptune",
        year: 1998,
        number: 1,
        cover: CoverTheme::Chiptune,
        bpm: 142.0,
        swing: 0.0,
        // Em -> C -> D -> Bm
        chords: [
            [52, 55, 59, 64],
            [48, 52, 55, 60],
            [50, 54, 57, 62],
            [47, 50, 54, 59],
        ],
        bass_pattern: [1, 0, 2, 0, 1, 0, 3, 0, 1, 0, 2, 0, 1, 3, 2, 4],
        melody_a: [
            76, 79, 83, 79, 81, 79, 76, 74, 76, 79, 81, 83, 86, 83, 79, 0,
        ],
        melody_b: [
            88, 86, 83, 81, 83, 79, 76, 79, 81, 83, 86, 83, 81, 79, 76, 0,
        ],
        arp_pattern: [0, 1, 2, 3, 0, 1, 2, 3, 0, 2, 1, 3, 2, 1, 3, 0],
        kick: [10, 0, 0, 0, 0, 0, 7, 0, 10, 0, 0, 0, 0, 0, 6, 0],
        snare: [0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 9, 0, 5, 4],
        hat: [6, 0, 5, 0, 6, 0, 5, 0, 6, 0, 5, 0, 6, 4, 8, 4],
        pad_voice: VoiceKind::ChipPulse,
        bass_voice: VoiceKind::ChipTriangle,
        lead_voice: VoiceKind::ChipPulse,
        arp_voice: VoiceKind::ChipPulse,
        drums: DrumStyle::Chiptune,
        delay_wet: 0.16,
        delay_feedback: 0.25,
        lofi_dust: 0.0,
        structure: STRUCT_DRIVING,
    },
    SongSpec {
        id: "ch-dungeon-crystal",
        album_id: "alb-8bit-odyssey",
        title: "Dungeon Crystal",
        artist: "Pixel Forge",
        album: "8-Bit Odyssey",
        genre: "Chiptune",
        year: 1998,
        number: 2,
        cover: CoverTheme::Chiptune,
        bpm: 120.0,
        swing: 0.0,
        // Cm -> Ab -> Fm -> G7
        chords: [
            [48, 51, 55, 60],
            [44, 48, 51, 56],
            [41, 44, 48, 53],
            [43, 47, 50, 55],
        ],
        bass_pattern: [1, 0, 1, 2, 1, 0, 3, 0, 1, 0, 1, 2, 3, 0, 2, 0],
        melody_a: [72, 0, 75, 79, 77, 75, 74, 0, 72, 74, 75, 79, 80, 79, 74, 0],
        melody_b: [84, 0, 82, 80, 79, 77, 75, 74, 75, 79, 84, 82, 79, 0, 74, 0],
        arp_pattern: [0, 1, 2, 1, 3, 2, 1, 0, 0, 2, 3, 2, 1, 2, 3, 1],
        kick: [9, 0, 0, 0, 0, 0, 0, 0, 9, 0, 5, 0, 0, 0, 0, 0],
        snare: [0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 3],
        hat: [5, 0, 4, 0, 5, 0, 4, 3, 5, 0, 4, 0, 5, 0, 7, 0],
        pad_voice: VoiceKind::ChipPulse,
        bass_voice: VoiceKind::ChipTriangle,
        lead_voice: VoiceKind::ChipPulse,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::Chiptune,
        delay_wet: 0.22,
        delay_feedback: 0.30,
        lofi_dust: 0.0,
        structure: STRUCT_STANDARD,
    },
    SongSpec {
        id: "ch-victory-warp",
        album_id: "alb-8bit-odyssey",
        title: "Victory Warp",
        artist: "Pixel Forge",
        album: "8-Bit Odyssey",
        genre: "Chiptune",
        year: 1998,
        number: 3,
        cover: CoverTheme::Chiptune,
        bpm: 136.0,
        swing: 0.0,
        // C -> G -> Am -> F
        chords: [
            [48, 52, 55, 60],
            [43, 47, 50, 55],
            [45, 48, 52, 57],
            [41, 45, 48, 53],
        ],
        bass_pattern: [1, 0, 2, 1, 3, 0, 2, 0, 1, 0, 2, 1, 4, 0, 3, 0],
        melody_a: [72, 76, 79, 0, 84, 0, 79, 76, 77, 79, 81, 0, 79, 76, 74, 0],
        melody_b: [84, 86, 88, 0, 84, 79, 81, 84, 86, 84, 81, 79, 81, 79, 76, 0],
        arp_pattern: [0, 2, 1, 3, 2, 3, 1, 2, 0, 1, 2, 3, 3, 2, 1, 0],
        kick: [10, 0, 0, 0, 6, 0, 0, 0, 10, 0, 0, 0, 6, 0, 4, 0],
        snare: [0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 9, 0, 5, 0],
        hat: [5, 3, 5, 0, 6, 3, 5, 0, 5, 3, 5, 0, 6, 3, 8, 3],
        pad_voice: VoiceKind::ChipPulse,
        bass_voice: VoiceKind::ChipTriangle,
        lead_voice: VoiceKind::ChipPulse,
        arp_voice: VoiceKind::ChipPulse,
        drums: DrumStyle::Chiptune,
        delay_wet: 0.18,
        delay_feedback: 0.25,
        lofi_dust: 0.0,
        structure: STRUCT_DRIVING,
    },
    // --- Album 4: Klangwerk - Subzero Pulse (Electronic / Deep House) ---
    SongSpec {
        id: "el-warehouse-4am",
        album_id: "alb-subzero-pulse",
        title: "Warehouse 4AM",
        artist: "Klangwerk",
        album: "Subzero Pulse",
        genre: "Electronic",
        year: 2025,
        number: 1,
        cover: CoverTheme::Electronic,
        bpm: 124.0,
        swing: 0.08,
        // Fm7 -> Dbmaj7 -> Eb6 -> Cm7
        chords: [
            [41, 48, 51, 56],
            [37, 44, 48, 53],
            [39, 46, 51, 55],
            [36, 43, 46, 51],
        ],
        bass_pattern: [1, 0, 0, 1, 0, 0, 2, 0, 1, 0, 3, 0, 0, 1, 2, 0],
        melody_a: [68, 0, 0, 72, 0, 75, 0, 72, 70, 0, 0, 68, 0, 67, 0, 0],
        melody_b: [77, 0, 75, 0, 72, 0, 70, 72, 75, 0, 72, 0, 70, 0, 68, 0],
        arp_pattern: [0, 255, 2, 1, 255, 3, 2, 255, 0, 255, 3, 2, 1, 255, 2, 3],
        kick: [10, 0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0],
        snare: [0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0],
        hat: [0, 0, 8, 0, 0, 0, 8, 3, 0, 0, 8, 0, 0, 4, 8, 3],
        pad_voice: VoiceKind::AnalogPad,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::Pluck,
        arp_voice: VoiceKind::SynthBass,
        drums: DrumStyle::Club,
        delay_wet: 0.34,
        delay_feedback: 0.48,
        lofi_dust: 0.0,
        structure: STRUCT_DRIVING,
    },
    SongSpec {
        id: "el-deep-drift",
        album_id: "alb-subzero-pulse",
        title: "Deep Drift",
        artist: "Klangwerk",
        album: "Subzero Pulse",
        genre: "Electronic",
        year: 2025,
        number: 2,
        cover: CoverTheme::Electronic,
        bpm: 118.0,
        swing: 0.12,
        // Gm9 -> Ebmaj7 -> Cm9 -> D7sus4
        chords: [
            [43, 50, 53, 57],
            [39, 46, 50, 55],
            [36, 43, 46, 50],
            [38, 45, 48, 55],
        ],
        bass_pattern: [1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 2, 0, 0, 1, 3, 0],
        melody_a: [70, 0, 74, 0, 77, 0, 74, 0, 72, 0, 70, 0, 67, 0, 0, 0],
        melody_b: [79, 0, 77, 74, 0, 70, 72, 74, 77, 0, 74, 72, 70, 0, 67, 0],
        arp_pattern: [0, 255, 1, 255, 2, 3, 255, 1, 0, 255, 2, 255, 3, 1, 255, 2],
        kick: [10, 0, 0, 0, 9, 0, 0, 0, 10, 0, 0, 0, 9, 0, 0, 0],
        snare: [0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 3],
        hat: [3, 0, 7, 0, 3, 0, 7, 2, 3, 0, 7, 0, 3, 2, 7, 4],
        pad_voice: VoiceKind::AnalogPad,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::Rhodes,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::Club,
        delay_wet: 0.38,
        delay_feedback: 0.50,
        lofi_dust: 0.0,
        structure: STRUCT_STANDARD,
    },
    SongSpec {
        id: "el-neon-pulse",
        album_id: "alb-subzero-pulse",
        title: "Neon Pulse",
        artist: "Klangwerk",
        album: "Subzero Pulse",
        genre: "Electronic",
        year: 2025,
        number: 3,
        cover: CoverTheme::Electronic,
        bpm: 128.0,
        swing: 0.0,
        // Am9 -> Fmaj7 -> Dm9 -> Em7
        chords: [
            [45, 52, 55, 59],
            [41, 48, 52, 57],
            [38, 45, 48, 52],
            [40, 47, 50, 55],
        ],
        bass_pattern: [1, 0, 1, 0, 2, 0, 1, 0, 1, 0, 3, 0, 2, 0, 1, 2],
        melody_a: [76, 0, 79, 76, 72, 0, 74, 76, 79, 0, 81, 79, 76, 0, 74, 0],
        melody_b: [84, 0, 83, 81, 79, 0, 76, 79, 81, 0, 79, 76, 74, 0, 76, 0],
        arp_pattern: [0, 1, 2, 3, 1, 2, 3, 0, 2, 3, 0, 1, 3, 2, 1, 0],
        kick: [10, 0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0],
        snare: [0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 5],
        hat: [4, 2, 8, 2, 4, 2, 8, 2, 4, 2, 8, 2, 4, 2, 9, 4],
        pad_voice: VoiceKind::AnalogPad,
        bass_voice: VoiceKind::SynthBass,
        lead_voice: VoiceKind::AnalogLead,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::Club,
        delay_wet: 0.34,
        delay_feedback: 0.45,
        lofi_dust: 0.0,
        structure: STRUCT_DRIVING,
    },
    // --- Album 5: Sora - Glass & Wood (Ambient / Neo-Classical) ---
    SongSpec {
        id: "am-morning-dew",
        album_id: "alb-glass-and-wood",
        title: "Morning Dew",
        artist: "Sora",
        album: "Glass & Wood",
        genre: "Ambient",
        year: 2024,
        number: 1,
        cover: CoverTheme::Ambient,
        bpm: 68.0,
        swing: 0.0,
        // Dmaj9 -> Bm7 -> Gmaj9 -> Asus4
        chords: [
            [50, 57, 61, 66],
            [47, 54, 57, 62],
            [43, 50, 54, 59],
            [45, 52, 57, 62],
        ],
        bass_pattern: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0],
        melody_a: [74, 0, 78, 0, 81, 0, 78, 76, 74, 0, 71, 0, 69, 0, 0, 0],
        melody_b: [86, 0, 81, 0, 78, 0, 76, 78, 81, 0, 78, 0, 74, 0, 0, 0],
        arp_pattern: [
            0, 255, 1, 255, 2, 255, 3, 255, 1, 255, 2, 255, 3, 255, 2, 255,
        ],
        kick: [0; 16],
        snare: [0; 16],
        hat: [0; 16],
        pad_voice: VoiceKind::AnalogPad,
        bass_voice: VoiceKind::Rhodes,
        lead_voice: VoiceKind::Pluck,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::None,
        delay_wet: 0.48,
        delay_feedback: 0.56,
        lofi_dust: 0.0,
        structure: STRUCT_CHILL,
    },
    SongSpec {
        id: "am-northern-lights",
        album_id: "alb-glass-and-wood",
        title: "Northern Lights",
        artist: "Sora",
        album: "Glass & Wood",
        genre: "Ambient",
        year: 2024,
        number: 2,
        cover: CoverTheme::Ambient,
        bpm: 62.0,
        swing: 0.0,
        // Am9 -> Fmaj7 -> Cmaj9 -> G6
        chords: [
            [45, 52, 59, 64],
            [41, 48, 52, 57],
            [48, 55, 59, 62],
            [43, 50, 55, 59],
        ],
        bass_pattern: [1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0],
        melody_a: [76, 0, 0, 79, 0, 76, 0, 72, 74, 0, 0, 71, 0, 69, 0, 0],
        melody_b: [84, 0, 83, 0, 79, 0, 76, 0, 79, 0, 76, 0, 74, 0, 72, 0],
        arp_pattern: [
            0, 255, 2, 255, 3, 255, 1, 255, 2, 255, 3, 255, 1, 255, 2, 255,
        ],
        kick: [0; 16],
        snare: [0; 16],
        hat: [0; 16],
        pad_voice: VoiceKind::AnalogPad,
        bass_voice: VoiceKind::Rhodes,
        lead_voice: VoiceKind::Rhodes,
        arp_voice: VoiceKind::Pluck,
        drums: DrumStyle::None,
        delay_wet: 0.52,
        delay_feedback: 0.58,
        lofi_dust: 0.0,
        structure: STRUCT_CHILL,
    },
];

/// Looks up a song by track id.
pub(crate) fn find_song(id: &str) -> Option<&'static SongSpec> {
    SONGS.iter().find(|s| s.id == id)
}

/// Resolves cover artwork theme from either a track id or an album id.
pub(crate) fn cover_for(id: &str) -> Option<CoverTheme> {
    if let Some(song) = find_song(id) {
        return Some(song.cover);
    }
    ALBUMS.iter().find(|a| a.id == id).map(|a| a.cover)
}
