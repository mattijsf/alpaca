// SPDX-License-Identifier: GPL-3.0-or-later

use alpaca_avs::{AvsBlend, AvsBlendMode, AvsFrame, OPAQUE};

const RED: u32 = 0xFFFF_0000;
const GREEN: u32 = 0xFF00_FF00;

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    OPAQUE | (r << 16) | (g << 8) | b
}

fn filled(w: usize, h: usize, colour: u32) -> AvsFrame {
    AvsFrame::with_pixels(w, h, vec![colour; w * h])
}

#[test]
fn outgoing_numbering_swaps_adjacent_pairs() {
    assert_eq!(AvsBlendMode::incoming(1), AvsBlendMode::Replace);
    assert_eq!(AvsBlendMode::outgoing(0), AvsBlendMode::Replace);
    assert_eq!(AvsBlendMode::incoming(0), AvsBlendMode::Ignore);
    assert_eq!(AvsBlendMode::outgoing(1), AvsBlendMode::Ignore);
    assert_eq!(AvsBlendMode::incoming(12), AvsBlendMode::Buffer);
    assert_eq!(AvsBlendMode::outgoing(13), AvsBlendMode::Buffer);
}

#[test]
fn minimum_and_default_fallbacks_match_vis_avs() {
    assert_eq!(AvsBlendMode::incoming(13), AvsBlendMode::Minimum);
    assert_eq!(AvsBlendMode::outgoing(12), AvsBlendMode::Minimum);
    assert_eq!(AvsBlendMode::rendering(9), AvsBlendMode::Minimum);
    assert_eq!(AvsBlendMode::buffered(8), AvsBlendMode::Minimum);

    assert_eq!(AvsBlendMode::incoming(99), AvsBlendMode::Ignore);
    assert_eq!(AvsBlendMode::outgoing(14), AvsBlendMode::Ignore);
    assert_eq!(AvsBlendMode::rendering(10), AvsBlendMode::Replace);
    assert_eq!(AvsBlendMode::buffered(12), AvsBlendMode::Replace);
}

#[test]
fn per_pixel_blend_arithmetic_matches_blend_cpp() {
    assert_eq!(AvsBlend::pixel(AvsBlendMode::Replace, RED, GREEN, 255), RED);
    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::Ignore, RED, GREEN, 255),
        GREEN
    );

    // (a >> 1) + (b >> 1): 3 and 3 make 2
    assert_eq!(
        AvsBlend::pixel(
            AvsBlendMode::FiftyFifty,
            rgb(255, 0, 0),
            rgb(1, 255, 0),
            255
        ),
        rgb(127, 127, 0)
    );
    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::FiftyFifty, rgb(3, 0, 0), rgb(3, 0, 0), 255),
        rgb(2, 0, 0)
    );

    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::Maximum, rgb(255, 20, 9), rgb(3, 128, 0), 255),
        rgb(255, 128, 9)
    );
    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::Minimum, rgb(255, 20, 9), rgb(3, 128, 0), 255),
        rgb(3, 20, 0)
    );
    assert_eq!(
        AvsBlend::pixel(
            AvsBlendMode::Additive,
            rgb(200, 20, 0),
            rgb(200, 40, 0),
            255
        ),
        rgb(255, 60, 0)
    );
    assert_eq!(
        AvsBlend::pixel(
            AvsBlendMode::SubDestSrc,
            rgb(200, 20, 0),
            rgb(100, 50, 0),
            255
        ),
        rgb(0, 30, 0)
    );
    assert_eq!(
        AvsBlend::pixel(
            AvsBlendMode::SubSrcDest,
            rgb(200, 20, 0),
            rgb(100, 50, 0),
            255
        ),
        rgb(100, 0, 0)
    );
    assert_eq!(
        AvsBlend::pixel(
            AvsBlendMode::Multiply,
            rgb(255, 255, 255),
            rgb(255, 0, 0),
            255
        ),
        rgb(255, 0, 0)
    );
    assert_eq!(
        AvsBlend::pixel(
            AvsBlendMode::Multiply,
            rgb(0, 0, 0),
            rgb(255, 255, 255),
            255
        ),
        rgb(0, 0, 0)
    );
    assert_eq!(
        AvsBlend::pixel(
            AvsBlendMode::Multiply,
            rgb(255, 0, 0),
            rgb(128, 255, 0),
            255
        ),
        rgb(128, 0, 0)
    );
    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::Xor, rgb(255, 0, 15), rgb(255, 0, 9), 255),
        rgb(0, 0, 6)
    );
}

#[test]
fn adjustable_blend_floors_each_term_independently() {
    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::Adjustable, RED, GREEN, 255),
        RED
    );
    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::Adjustable, RED, GREEN, 0),
        GREEN
    );
    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::Adjustable, RED, GREEN, 128),
        rgb(128, 127, 0)
    );
    assert_eq!(
        AvsBlend::pixel(AvsBlendMode::Adjustable, rgb(1, 1, 1), rgb(1, 1, 1), 128),
        rgb(0, 0, 0)
    );
}

#[test]
fn every_other_line_and_every_other_pixel_patterns() {
    let src = filled(2, 2, RED);
    let mut dst = filled(2, 2, GREEN);
    AvsBlend::blend(AvsBlendMode::EveryOtherLine, &src, &mut dst, 255);
    assert_eq!(dst.pixels(), &[RED, RED, GREEN, GREEN]);

    let src3 = filled(3, 3, RED);
    let mut dst3 = filled(3, 3, GREEN);
    AvsBlend::blend(AvsBlendMode::EveryOtherPixel, &src3, &mut dst3, 255);
    assert_eq!(
        dst3.pixels(),
        &[RED, GREEN, RED, GREEN, RED, GREEN, RED, GREEN, RED]
    );
}

#[test]
fn buffer_mask_blend_and_invert() {
    assert_eq!(
        AvsBlend::buffer_pixel(rgb(255, 0, 0), rgb(0, 255, 0), rgb(60, 0, 0), false),
        rgb(60, 195, 0)
    );
    assert_eq!(
        AvsBlend::buffer_pixel(RED, GREEN, rgb(0, 0, 0), false),
        GREEN
    );
    assert_eq!(
        AvsBlend::buffer_pixel(RED, GREEN, rgb(255, 255, 255), false),
        RED
    );
    assert_eq!(
        AvsBlend::buffer_pixel(rgb(255, 0, 0), rgb(0, 255, 0), rgb(60, 0, 0), true),
        rgb(195, 60, 0)
    );
    assert_eq!(AvsBlend::buffer_pixel(RED, GREEN, rgb(0, 0, 0), true), RED);

    let src = filled(2, 1, RED);
    let mut dst = filled(2, 1, GREEN);
    let mask = AvsFrame::with_pixels(2, 1, vec![rgb(0, 0, 0), rgb(255, 255, 255)]);
    AvsBlend::buffer_blend(&src, &mut dst, &mask, false);
    assert_eq!(dst.pixels(), &[GREEN, RED]);
}

#[test]
#[should_panic(expected = "different sizes")]
fn blending_mismatched_frame_sizes_panics() {
    let src = filled(2, 2, RED);
    let mut dst = filled(3, 3, GREEN);
    AvsBlend::blend(AvsBlendMode::Replace, &src, &mut dst, 255);
}
