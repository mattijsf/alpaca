// SPDX-License-Identifier: GPL-3.0-or-later

//! Tests for `Picture`, `Picture II`, `Texer`, `Texer II`, `Text`, `Global Variables`,
//! `AvsTrans`, `AvsPlaylist`, and `AvsPresetCheck`.

use std::path::PathBuf;
use std::sync::Arc;

use alpaca_avs::builtins::media::{
    strip_text_tokens, GlobalVariablesRenderer, Picture2Renderer, PictureRenderer, Texer2Renderer,
    Texer2Settings, TexerRenderer, TextRenderer, TextSettings,
};
use alpaca_avs::{
    AlpacaPack, AvsAudioFrame, AvsBlendMode, AvsBuffers, AvsComponentRenderer, AvsFont, AvsFrame,
    AvsImage, AvsImages, AvsParser, AvsPlaylist, AvsPresetCheck, AvsRenderState, AvsTextMask,
    AvsTextPainter, AvsTrans, AvsTransMode, AvsTransSettings, BodyWriter, Eel, EelScope, OPAQUE,
};

struct StubImages;
impl AvsImages for StubImages {
    fn load(&self, name: &str) -> Option<AvsImage> {
        if name == "red.bmp" {
            Some(AvsImage::new(2, 2, vec![0xFFFF_0000; 4]))
        } else {
            None
        }
    }
}

struct StubText;
impl AvsTextPainter for StubText {
    fn paint(&self, text: &str, _font: &AvsFont) -> Option<AvsTextMask> {
        if text.is_empty() {
            None
        } else {
            Some(AvsTextMask::new(4, 2, vec![true; 8]))
        }
    }
}

#[test]
fn picture_texer_and_text_render_with_host_providers() {
    let mut state = AvsRenderState::new(AvsBuffers::new(16, 16));
    state.text = Arc::new(StubText);
    let audio = AvsAudioFrame::silent();

    let pic_body = BodyWriter::new()
        .int32(1)
        .int32(0)
        .int32(0)
        .int32(0)
        .int32(6)
        .bytes(b"red.bmp\0")
        .into_bytes();
    let mut pic = PictureRenderer::read(&pic_body);
    assert_eq!(pic.attach_images(&StubImages), None);
    let mut frame = AvsFrame::new(16, 16);
    pic.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(8, 8), 0xFFFF_0000);

    let pic2_body = BodyWriter::new()
        .fixed_string("red.bmp", 260)
        .int32(1)
        .int32(1)
        .int32(0)
        .int32(0)
        .int32(1)
        .into_bytes();
    let mut pic2 = Picture2Renderer::read(&pic2_body);
    assert_eq!(pic2.attach_images(&StubImages), None);
    frame.clear();
    pic2.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(8, 8), 0xFFFF_0000);

    let mut texer = TexerRenderer::read(&[]);
    frame.clear();
    frame.set(8, 8, 0xFFFF_FFFF);
    texer.render(&mut frame, &audio, &mut state);
    assert!(frame.pixels().iter().filter(|&&p| p != OPAQUE).count() > 10);

    let mut texer2 = Texer2Renderer::new(
        Texer2Settings {
            filename: String::new(),
            resize: true,
            wrap: false,
            colorize: true,
            init: "n=1;".to_string(),
            per_frame: String::new(),
            on_beat: String::new(),
            per_point: "x=0;y=0;red=0;green=1;blue=0;".to_string(),
        },
        Eel::new(),
    );
    frame.clear();
    texer2.render(&mut frame, &audio, &mut state);
    assert_eq!(frame.get(8, 8), 0xFF00_FF00);

    assert_eq!(
        strip_text_tokens("Hello $(title) world $(reg00)"),
        "Hello  world"
    );
    let mut text = TextRenderer::new(TextSettings {
        enabled: true,
        colour: 0xFF00_FFFF,
        blend: AvsBlendMode::Replace,
        on_beat: false,
        insert_blanks: false,
        random_pos: false,
        valign: 2,
        halign: 2,
        on_beat_speed: 1,
        outline_colour: 0xFF00_0000,
        outline: 0,
        outline_size: 1,
        font: AvsFont::default(),
        lines: vec!["Alpaca".to_string()],
    });
    frame.clear();
    text.render(&mut frame, &audio, &mut state);
    assert!(frame.pixels().contains(&0xFF00_FFFF));
}

#[test]
fn global_variables_shares_reg00_across_components_in_same_scope() {
    let scope = EelScope::new();
    let mut gv = GlobalVariablesRenderer::new("reg00=42;", "", "", Eel::in_scope(&scope));
    let mut reader = Eel::in_scope(&scope);
    let r0 = reader.variable("reg00");
    let mut frame = AvsFrame::new(4, 4);
    let mut state = AvsRenderState::new(AvsBuffers::new(4, 4));
    gv.render(&mut frame, &AvsAudioFrame::silent(), &mut state);
    assert!((reader.get(r0) - 42.0).abs() < 1e-6);
}

#[test]
fn avs_trans_expands_defines_token_paste_and_compound_assigns() {
    let settings = AvsTransSettings {
        mode: AvsTransMode::Plus,
        enabled: true,
        header: "#define STEP 0.25".to_string(),
    };
    let out = AvsTrans::translate("x += STEP;", &settings);
    assert_eq!(out, "x=x+(0.25);");

    let skipped = AvsTrans::translate("//$notrans\nx += STEP;", &settings);
    assert_eq!(skipped, "//$notrans\nx += STEP;");
}

#[test]
fn avs_playlist_navigation_and_deterministic_shuffle() {
    let paths: Vec<PathBuf> = (0..5)
        .map(|i| PathBuf::from(format!("preset_{i}.avs")))
        .collect();
    let mut pl = AvsPlaylist::from_paths(paths.clone());
    assert_eq!(pl.len(), 5);
    assert_eq!(pl.current(), Some(paths[0].as_path()));
    assert_eq!(pl.advance(), Some(paths[1].as_path()));
    assert_eq!(pl.previous(), Some(paths[0].as_path()));
    assert_eq!(pl.previous(), Some(paths[4].as_path()));

    pl.set_shuffled(true, 12345);
    assert!(pl.is_shuffled());
    // Preserves current item across shuffle.
    assert_eq!(pl.current(), Some(paths[4].as_path()));
}

#[test]
fn avs_preset_check_reports_supported_pack_presets() {
    let (_, bytes) = &AlpacaPack::files()[0];
    let preset = AvsParser::parse(bytes).unwrap();
    let gaps = AvsPresetCheck::check(&preset);
    assert!(gaps.is_supported());
    let outline = AvsPresetCheck::outline(&preset);
    assert!(!outline.parts.is_empty());
    assert!(outline.parts.iter().all(|p| p.supported));
}
