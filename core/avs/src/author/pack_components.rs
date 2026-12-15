// SPDX-License-Identifier: GPL-3.0-or-later

//! Binary component builders used to author [`super::AlpacaPack`]'s 12 original presets.

use crate::author::body::BodyWriter;
use crate::author::builder::AvsAuthor;
use crate::preset::AvsComponent;

const SUPER_SCOPE: i32 = 36;
const MOVEMENT: i32 = 15;
const MOVEMENT_CUSTOM: i32 = 0x7FFF;
const DYNAMIC_MOVEMENT: i32 = 43;
const COLOR_MODIFIER: i32 = 45;
const ROTO_BLITTER: i32 = 9;
const BLITTER_FEEDBACK: i32 = 4;
const BLUR: i32 = 6;
const FADE_OUT: i32 = 3;
const SET_RENDER_MODE: i32 = 40;
const DOT_GRID: i32 = 17;
const RING: i32 = 14;
const STARFIELD: i32 = 27;
const MOVING_PARTICLE: i32 = 8;
const BASS_SPIN: i32 = 7;
const GRAIN: i32 = 24;
const COLORFADE: i32 = 11;
const COLOR_CLIP: i32 = 12;
const ONBEAT_CLEAR: i32 = 5;
const INTERFERENCES: i32 = 41;

const ENABLED_BYTE: i32 = 0x80;
const RING_CENTRE: i32 = 0x20;
const PARTICLE_ON_AND_GROWS: i32 = 0x03;
const BOTH_ARMS: i32 = 0x03;
const COLORFADE_ALL_ON: i32 = 0x05;

#[derive(Clone, Copy)]
pub(crate) struct ScopeScripts<'a> {
    pub(crate) init: &'a str,
    pub(crate) frame: &'a str,
    pub(crate) beat: &'a str,
    pub(crate) point: &'a str,
}

pub(crate) fn super_scope(
    scripts: ScopeScripts<'_>,
    flags: i32,
    colours: &[u32],
    draw_mode: i32,
) -> AvsComponent {
    AvsAuthor::builtin(
        SUPER_SCOPE,
        BodyWriter::new()
            .byte(1)
            .sized_string(scripts.point)
            .sized_string(scripts.frame)
            .sized_string(scripts.beat)
            .sized_string(scripts.init)
            .int32(flags)
            .colour_list(colours)
            .int32(draw_mode)
            .into_bytes(),
    )
}

pub(crate) fn movement_builtin(effect: i32, fifty_fifty: i32, wrap: i32) -> AvsComponent {
    AvsAuthor::builtin(
        MOVEMENT,
        BodyWriter::new()
            .int32(effect)
            .int32(fifty_fifty)
            .int32(0)
            .int32(0)
            .int32(0)
            .int32(wrap)
            .into_bytes(),
    )
}

pub(crate) fn movement_script(code: &str, cartesian: i32, wrap: i32) -> AvsComponent {
    AvsAuthor::builtin(
        MOVEMENT,
        BodyWriter::new()
            .int32(MOVEMENT_CUSTOM)
            .byte(1)
            .sized_string(code)
            .int32(1)
            .int32(0)
            .int32(cartesian)
            .int32(1)
            .int32(wrap)
            .into_bytes(),
    )
}

pub(crate) fn dynamic_movement(
    scripts: ScopeScripts<'_>,
    coordinates: i32,
    grid_width: i32,
    grid_height: i32,
    wrap: i32,
) -> AvsComponent {
    AvsAuthor::builtin(
        DYNAMIC_MOVEMENT,
        BodyWriter::new()
            .byte(1)
            .sized_string(scripts.point)
            .sized_string(scripts.frame)
            .sized_string(scripts.beat)
            .sized_string(scripts.init)
            .int32(0)
            .int32(coordinates)
            .int32(grid_width)
            .int32(grid_height)
            .int32(0)
            .int32(wrap)
            .int32(0)
            .int32(0)
            .into_bytes(),
    )
}

pub(crate) fn color_modifier(point: &str) -> AvsComponent {
    AvsAuthor::builtin(
        COLOR_MODIFIER,
        BodyWriter::new()
            .byte(1)
            .sized_string(point)
            .sized_string("")
            .sized_string("")
            .sized_string("")
            .int32(0)
            .into_bytes(),
    )
}

pub(crate) fn roto_blitter(
    zoom: i32,
    rotate: i32,
    on_beat_reverse: i32,
    reversal_speed: i32,
    beat_zoom: i32,
    on_beat: i32,
) -> AvsComponent {
    AvsAuthor::builtin(
        ROTO_BLITTER,
        BodyWriter::new()
            .int32(zoom)
            .int32(rotate)
            .int32(1)
            .int32(on_beat_reverse)
            .int32(reversal_speed)
            .int32(beat_zoom)
            .int32(on_beat)
            .into_bytes(),
    )
}

pub(crate) fn blitter_feedback(zoom: i32, beat_zoom: i32, on_beat: i32) -> AvsComponent {
    AvsAuthor::builtin(
        BLITTER_FEEDBACK,
        BodyWriter::new()
            .int32(zoom)
            .int32(beat_zoom)
            .int32(1)
            .int32(on_beat)
            .into_bytes(),
    )
}

pub(crate) fn blur(level: i32, round_up: i32) -> AvsComponent {
    AvsAuthor::builtin(
        BLUR,
        BodyWriter::new().int32(level).int32(round_up).into_bytes(),
    )
}

pub(crate) fn fade_out(speed: i32, colour: u32) -> AvsComponent {
    AvsAuthor::builtin(
        FADE_OUT,
        BodyWriter::new().int32(speed).colour(colour).into_bytes(),
    )
}

pub(crate) fn set_render_mode(blend: i32, line_size: i32) -> AvsComponent {
    AvsAuthor::builtin(
        SET_RENDER_MODE,
        BodyWriter::new()
            .int32(blend | (line_size << 16) | (ENABLED_BYTE << 24))
            .into_bytes(),
    )
}

pub(crate) fn dot_grid(colours: &[u32], spacing: i32, speed_x: i32, speed_y: i32) -> AvsComponent {
    AvsAuthor::builtin(
        DOT_GRID,
        BodyWriter::new()
            .colour_list(colours)
            .int32(spacing)
            .int32(speed_x)
            .int32(speed_y)
            .int32(1)
            .into_bytes(),
    )
}

pub(crate) fn ring(colours: &[u32], size: i32) -> AvsComponent {
    AvsAuthor::builtin(
        RING,
        BodyWriter::new()
            .int32(RING_CENTRE)
            .colour_list(colours)
            .int32(size)
            .int32(0)
            .into_bytes(),
    )
}

pub(crate) fn starfield(
    colour: u32,
    warp_speed: f32,
    stars: i32,
    on_beat: i32,
    beat_speed: f32,
    beat_frames: i32,
) -> AvsComponent {
    AvsAuthor::builtin(
        STARFIELD,
        BodyWriter::new()
            .int32(1)
            .colour(colour)
            .int32(1)
            .int32(0)
            .float(warp_speed)
            .int32(stars)
            .int32(on_beat)
            .float(beat_speed)
            .int32(beat_frames)
            .into_bytes(),
    )
}

pub(crate) fn moving_particle(
    colour: u32,
    distance: i32,
    size: i32,
    beat_size: i32,
) -> AvsComponent {
    AvsAuthor::builtin(
        MOVING_PARTICLE,
        BodyWriter::new()
            .int32(PARTICLE_ON_AND_GROWS)
            .colour(colour)
            .int32(distance)
            .int32(size)
            .int32(beat_size)
            .int32(1)
            .into_bytes(),
    )
}

pub(crate) fn bass_spin(colour_left: u32, colour_right: u32) -> AvsComponent {
    AvsAuthor::builtin(
        BASS_SPIN,
        BodyWriter::new()
            .int32(BOTH_ARMS)
            .colour(colour_left)
            .colour(colour_right)
            .int32(1)
            .into_bytes(),
    )
}

pub(crate) fn grain(amount: i32) -> AvsComponent {
    AvsAuthor::builtin(
        GRAIN,
        BodyWriter::new()
            .int32(1)
            .int32(1)
            .int32(0)
            .int32(amount)
            .int32(0)
            .into_bytes(),
    )
}

pub(crate) fn colorfade(faders: [i32; 3], beat_faders: [i32; 3]) -> AvsComponent {
    AvsAuthor::builtin(
        COLORFADE,
        BodyWriter::new()
            .int32(COLORFADE_ALL_ON)
            .int32(faders[0])
            .int32(faders[1])
            .int32(faders[2])
            .int32(beat_faders[0])
            .int32(beat_faders[1])
            .int32(beat_faders[2])
            .into_bytes(),
    )
}

pub(crate) fn color_clip_below(against: u32, replacement: u32) -> AvsComponent {
    AvsAuthor::builtin(
        COLOR_CLIP,
        BodyWriter::new()
            .int32(1)
            .colour(against)
            .colour(replacement)
            .int32(0)
            .into_bytes(),
    )
}

pub(crate) fn channel_shift(mode: i32, on_beat_random: i32) -> AvsComponent {
    AvsAuthor::ape(
        "Channel Shift",
        BodyWriter::new()
            .int32(mode)
            .int32(on_beat_random)
            .into_bytes(),
    )
}

pub(crate) fn on_beat_clear(colour: u32, blend: i32, beats: i32) -> AvsComponent {
    AvsAuthor::builtin(
        ONBEAT_CLEAR,
        BodyWriter::new()
            .colour(colour)
            .int32(blend)
            .int32(beats)
            .into_bytes(),
    )
}

#[derive(Clone, Copy)]
pub(crate) struct InterferencesSpec {
    pub(crate) layers: i32,
    pub(crate) distance: i32,
    pub(crate) alpha: i32,
    pub(crate) rotation: i32,
    pub(crate) additive: i32,
    pub(crate) on_beat_distance: i32,
    pub(crate) on_beat_alpha: i32,
    pub(crate) on_beat_rotation: i32,
    pub(crate) on_beat_speed: f32,
}

pub(crate) fn interferences(spec: InterferencesSpec) -> AvsComponent {
    AvsAuthor::builtin(
        INTERFERENCES,
        BodyWriter::new()
            .int32(1)
            .int32(spec.layers)
            .int32(0)
            .int32(spec.distance)
            .int32(spec.alpha)
            .int32(spec.rotation)
            .int32(spec.additive)
            .int32(0)
            .int32(spec.on_beat_distance)
            .int32(spec.on_beat_alpha)
            .int32(spec.on_beat_rotation)
            .int32(1)
            .int32(1)
            .float(spec.on_beat_speed)
            .into_bytes(),
    )
}
