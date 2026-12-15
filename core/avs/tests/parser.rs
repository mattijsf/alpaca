// SPDX-License-Identifier: GPL-3.0-or-later

use alpaca_avs::{AvsBlendMode, AvsComponent, AvsComponents, AvsParser};

const BLUR: i32 = 6;
const INVERT: i32 = 37;
const FADE_OUT: i32 = 3;
const APE_NAME_SIZE: usize = 32;
const MODE_BIT: u8 = 0x80;
const CONFIG_SIZE: usize = 37;
const INT_SIZE: usize = 4;
const MARKER_SIZE: usize = 36;

fn int32(v: i32) -> [u8; 4] {
    v.to_le_bytes()
}

fn preset_bytes(clear_every_frame: bool, body: &[u8]) -> Vec<u8> {
    let mut out = b"Nullsoft AVS Preset 0.2\x1a".to_vec();
    out.push(u8::from(clear_every_frame));
    out.extend_from_slice(body);
    out
}

fn builtin_bytes(id: i32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&int32(id));
    out.extend_from_slice(&int32(body.len() as i32));
    out.extend_from_slice(body);
    out
}

fn ape_bytes(name: &str, body: &[u8]) -> Vec<u8> {
    let mut padded = [0_u8; APE_NAME_SIZE];
    let raw = name.as_bytes();
    padded[..raw.len()].copy_from_slice(raw);
    let mut out = Vec::with_capacity(8 + APE_NAME_SIZE + body.len());
    out.extend_from_slice(&int32(AvsComponents::APE_MIN + 1));
    out.extend_from_slice(&padded);
    out.extend_from_slice(&int32(body.len() as i32));
    out.extend_from_slice(body);
    out
}

fn effect_list_bytes(
    children: &[u8],
    list_code: Option<&[u8]>,
    flags: u8,
    input: u8,
    output: u8,
) -> Vec<u8> {
    let mut config = vec![0_u8; CONFIG_SIZE];
    config[0] = flags;
    config[2] = input;
    config[3] = output;
    config[4] = (CONFIG_SIZE - 1) as u8;

    let mut body = config;
    if let Some(code) = list_code {
        const MARKER: [u8; MARKER_SIZE] =
            *b"\x00\x40\x00\x00AVS 2.8+ Effect List Config\x00\x00\x00\x00\x00";
        body.extend_from_slice(&MARKER);
        body.extend_from_slice(&int32(code.len() as i32));
        body.extend_from_slice(code);
    }
    body.extend_from_slice(children);

    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&int32(AvsComponents::EFFECT_LIST));
    out.extend_from_slice(&int32(body.len() as i32));
    out.extend_from_slice(&body);
    out
}

fn hostile_list(code_length: i32) -> Vec<u8> {
    let blur = builtin_bytes(BLUR, &[]);
    let mut honest = effect_list_bytes(&blur, Some(&[]), MODE_BIT, 0, 0);
    let length_at = INT_SIZE * 2 + CONFIG_SIZE + MARKER_SIZE;
    honest[length_at..length_at + 4].copy_from_slice(&int32(code_length));
    honest
}

#[test]
fn preset_carries_clear_flag_and_components() {
    let preset = AvsParser::parse(&preset_bytes(true, &builtin_bytes(BLUR, &[]))).unwrap();
    assert!(preset.clear_every_frame);
    let names: Vec<_> = preset.components.iter().map(AvsComponent::name).collect();
    assert_eq!(names, vec!["Blur"]);
}

#[test]
fn not_clearing_is_false_clear_byte() {
    let preset = AvsParser::parse(&preset_bytes(false, &[])).unwrap();
    assert!(!preset.clear_every_frame);
}

#[test]
fn components_keep_execution_order() {
    let mut stream = builtin_bytes(BLUR, &[]);
    stream.extend_from_slice(&builtin_bytes(INVERT, &[]));
    stream.extend_from_slice(&builtin_bytes(FADE_OUT, &[]));
    let preset = AvsParser::parse(&preset_bytes(false, &stream)).unwrap();
    let names: Vec<_> = preset.components.iter().map(AvsComponent::name).collect();
    assert_eq!(names, vec!["Blur", "Invert", "FadeOut"]);
}

#[test]
fn component_preserves_raw_body() {
    let body = [1_u8, 2, 3, 4, 5];
    let preset = AvsParser::parse(&preset_bytes(false, &builtin_bytes(BLUR, &body))).unwrap();
    assert_eq!(preset.components[0].body(), &body);
}

#[test]
fn effect_list_holds_children() {
    let mut children = builtin_bytes(BLUR, &[]);
    children.extend_from_slice(&builtin_bytes(INVERT, &[]));
    let list = effect_list_bytes(&children, None, MODE_BIT, 0, 0);
    let preset = AvsParser::parse(&preset_bytes(false, &list)).unwrap();
    assert!(matches!(
        preset.components[0],
        AvsComponent::EffectList { .. }
    ));
    let names: Vec<_> = preset.components[0]
        .children()
        .iter()
        .map(AvsComponent::name)
        .collect();
    assert_eq!(names, vec!["Blur", "Invert"]);
}

#[test]
fn effect_lists_nest() {
    let inner = effect_list_bytes(&builtin_bytes(BLUR, &[]), None, MODE_BIT, 0, 0);
    let mut outer_children = inner;
    outer_children.extend_from_slice(&builtin_bytes(INVERT, &[]));
    let outer = effect_list_bytes(&outer_children, None, MODE_BIT, 0, 0);
    let preset = AvsParser::parse(&preset_bytes(false, &outer)).unwrap();
    let outer_names: Vec<_> = preset.components[0]
        .children()
        .iter()
        .map(AvsComponent::name)
        .collect();
    assert_eq!(outer_names, vec!["Effect List", "Invert"]);
    let inner_names: Vec<_> = preset.components[0].children()[0]
        .children()
        .iter()
        .map(AvsComponent::name)
        .collect();
    assert_eq!(inner_names, vec!["Blur"]);
}

#[test]
fn effect_list_28_code_block_is_skipped() {
    let list = effect_list_bytes(&builtin_bytes(BLUR, &[]), Some(b"n=0;"), MODE_BIT, 0, 0);
    let preset = AvsParser::parse(&preset_bytes(false, &list)).unwrap();
    let names: Vec<_> = preset.components[0]
        .children()
        .iter()
        .map(AvsComponent::name)
        .collect();
    assert_eq!(names, vec!["Blur"]);
}

#[test]
fn ape_is_identified_by_32_byte_name() {
    let preset = AvsParser::parse(&preset_bytes(false, &ape_bytes("Texer II", &[]))).unwrap();
    assert!(matches!(preset.components[0], AvsComponent::Ape { .. }));
    assert_eq!(preset.components[0].name(), "Texer II");
}

#[test]
fn ape_beside_builtins_keeps_stream_aligned() {
    let mut stream = builtin_bytes(BLUR, &[]);
    stream.extend_from_slice(&ape_bytes("Texer II", &[]));
    stream.extend_from_slice(&builtin_bytes(INVERT, &[]));
    let preset = AvsParser::parse(&preset_bytes(false, &stream)).unwrap();
    let names: Vec<_> = preset.components.iter().map(AvsComponent::name).collect();
    assert_eq!(names, vec!["Blur", "Texer II", "Invert"]);
}

#[test]
fn unknown_builtin_id_parses_as_unknown() {
    let preset = AvsParser::parse(&preset_bytes(false, &builtin_bytes(200, &[]))).unwrap();
    assert!(matches!(
        preset.components[0],
        AvsComponent::Unknown { id: 200, .. }
    ));
    assert_eq!(preset.components[0].name(), "Unknown(200)");
}

#[test]
fn non_avs_header_is_rejected() {
    let mut bad = b"Nullsoft AVS Preset 9.9\x1a".to_vec();
    bad.extend_from_slice(&[0; 8]);
    let err = AvsParser::parse(&bad).unwrap_err();
    assert!(err.message().contains("not an AVS preset"));
}

#[test]
fn version_0_1_header_parses_identically() {
    let mut bytes = preset_bytes(false, &builtin_bytes(BLUR, &[]));
    bytes[..23].copy_from_slice(b"Nullsoft AVS Preset 0.1");
    let preset = AvsParser::parse(&bytes).unwrap();
    assert_eq!(preset.components[0].name(), "Blur");
}

#[test]
fn trailing_bytes_shorter_than_component_header_are_ignored() {
    let mut stream = builtin_bytes(BLUR, &[]);
    stream.extend_from_slice(&[7, 7, 7]);
    let preset = AvsParser::parse(&preset_bytes(false, &stream)).unwrap();
    assert_eq!(preset.components.len(), 1);
    assert_eq!(preset.components[0].name(), "Blur");
}

#[test]
fn component_cut_off_mid_header_fails() {
    let mut stream = int32(AvsComponents::APE_MIN + 1).to_vec();
    stream.extend_from_slice(&[0; 10]);
    let err = AvsParser::parse(&preset_bytes(false, &stream)).unwrap_err();
    assert!(err.message().contains("cut off"));
}

#[test]
fn component_size_running_past_file_fails() {
    let mut stream = int32(BLUR).to_vec();
    stream.extend_from_slice(&int32(9_000));
    let err = AvsParser::parse(&preset_bytes(false, &stream)).unwrap_err();
    assert!(err.message().contains("9000"));
}

#[test]
fn effect_list_negative_code_block_length_fails() {
    let err = AvsParser::parse(&preset_bytes(false, &hostile_list(-44))).unwrap_err();
    assert!(err.message().contains("code block"));
}

#[test]
fn effect_list_oversized_code_block_length_fails() {
    for len in [i32::MAX, i32::MAX - 40, 9_000] {
        assert!(AvsParser::parse(&preset_bytes(false, &hostile_list(len))).is_err());
    }
}

#[test]
fn effect_lists_nested_100_deep_are_refused() {
    let mut nested = builtin_bytes(BLUR, &[]);
    for _ in 0..100 {
        nested = effect_list_bytes(&nested, None, MODE_BIT, 0, 0);
    }
    let err = AvsParser::parse(&preset_bytes(false, &nested)).unwrap_err();
    assert!(err.message().contains("nested"));
}

#[test]
fn effect_list_settings_and_disabled_flag_decode() {
    let list = effect_list_bytes(&builtin_bytes(BLUR, &[]), None, MODE_BIT | 0x01, 12, 13);
    let preset = AvsParser::parse(&preset_bytes(false, &list)).unwrap();
    let AvsComponent::EffectList { config, .. } = &preset.components[0] else {
        panic!("expected EffectList");
    };
    assert!(config.enabled);
    assert!(config.clear_frame);
    assert_eq!(config.input, AvsBlendMode::Buffer);
    assert_eq!(config.output, AvsBlendMode::Buffer);

    let off = effect_list_bytes(&builtin_bytes(BLUR, &[]), None, MODE_BIT | 0x02, 0, 0);
    let off_preset = AvsParser::parse(&preset_bytes(false, &off)).unwrap();
    let AvsComponent::EffectList {
        config: off_cfg, ..
    } = &off_preset.components[0]
    else {
        panic!("expected EffectList");
    };
    assert!(!off_cfg.enabled);
}

#[test]
fn legacy_single_byte_and_zero_extended_effect_lists_decode() {
    let mut children = builtin_bytes(BLUR, &[1, 0, 0, 0]);
    children.extend_from_slice(&builtin_bytes(INVERT, &[1, 0, 0, 0]));

    let mut legacy_body = vec![0x01];
    legacy_body.extend_from_slice(&children);
    let mut legacy_list = int32(AvsComponents::EFFECT_LIST).to_vec();
    legacy_list.extend_from_slice(&int32(legacy_body.len() as i32));
    legacy_list.extend_from_slice(&legacy_body);

    let parsed = AvsParser::parse(&preset_bytes(false, &legacy_list)).unwrap();
    let AvsComponent::EffectList {
        config, components, ..
    } = &parsed.components[0]
    else {
        panic!("expected EffectList");
    };
    let names: Vec<_> = components.iter().map(AvsComponent::name).collect();
    assert_eq!(names, vec!["Blur", "Invert"]);
    assert!(config.clear_frame);
    assert!(config.enabled);
    assert_eq!(config.input, AvsBlendMode::Ignore);
    assert_eq!(config.output, AvsBlendMode::Replace);

    let mut empty_list = int32(AvsComponents::EFFECT_LIST).to_vec();
    empty_list.extend_from_slice(&int32(0));
    let empty_parsed = AvsParser::parse(&preset_bytes(false, &empty_list)).unwrap();
    assert!(empty_parsed.components[0].children().is_empty());
}

#[test]
fn former_ape_promotes_to_builtin_and_flatten_walks_tree() {
    let body = [1_u8, 2, 3, 4];
    let mut stream = ape_bytes("Winamp Starfield v1", &body);
    stream.extend_from_slice(&ape_bytes("Nullsoft MIRROR v1", &[]));
    let preset = AvsParser::parse(&preset_bytes(false, &stream)).unwrap();
    let names: Vec<_> = preset.components.iter().map(AvsComponent::name).collect();
    assert_eq!(names, vec!["Starfield", "Mirror"]);
    assert!(preset
        .components
        .iter()
        .all(|c| matches!(c, AvsComponent::Builtin { .. })));
    assert_eq!(preset.components[0].body(), &body);

    let mut nested = builtin_bytes(BLUR, &[]);
    nested.extend_from_slice(&builtin_bytes(INVERT, &[]));
    let mut top = effect_list_bytes(&nested, None, MODE_BIT, 0, 0);
    top.extend_from_slice(&builtin_bytes(FADE_OUT, &[]));
    let tree = AvsParser::parse(&preset_bytes(false, &top)).unwrap();
    let flat: Vec<_> = tree.flatten().into_iter().map(AvsComponent::name).collect();
    assert_eq!(flat, vec!["Effect List", "Blur", "Invert", "FadeOut"]);
}
