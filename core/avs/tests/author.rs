// SPDX-License-Identifier: GPL-3.0-or-later

use alpaca_avs::{
    AlpacaPack, AvsAuthor, AvsBlendMode, AvsComponent, AvsComponentType, AvsEffectListConfig,
    AvsEngine, AvsParser, AvsWriter, BodyReader, BodyWriter,
};

const FADE_OUT: i32 = 3;
const BLUR: i32 = 6;

#[test]
fn body_writer_primitives_round_trip_with_body_reader() {
    assert_eq!(
        BodyWriter::new().int32(0x0403_0201).into_bytes(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(
        BodyReader::new(&BodyWriter::new().int32(-2).into_bytes()).int32(),
        -2
    );
    assert_eq!(
        BodyReader::new(&BodyWriter::new().float(6.5).into_bytes()).float(),
        6.5
    );
    assert_eq!(
        BodyWriter::new().colour(0x7F12_3456).into_bytes(),
        vec![0x56, 0x34, 0x12, 0x00]
    );
    assert_eq!(
        BodyWriter::new()
            .colour_list(&[0xFF_0000, 0x00_FF00])
            .into_bytes(),
        BodyWriter::new()
            .int32(2)
            .int32(0xFF_0000)
            .int32(0x00_FF00)
            .into_bytes()
    );

    let mut expected_str = BodyWriter::new().int32(5).into_bytes();
    expected_str.extend_from_slice(b"n=0;\0");
    assert_eq!(
        BodyWriter::new().sized_string("n=0;").into_bytes(),
        expected_str
    );

    let mut expected_fixed = b"Channel Shift".to_vec();
    expected_fixed.extend_from_slice(&[0, 0, 0]);
    assert_eq!(
        BodyWriter::new()
            .fixed_string("Channel Shift", 16)
            .into_bytes(),
        expected_fixed
    );

    let seq = BodyWriter::new().byte(1).int32(576).float(0.5).into_bytes();
    let mut reader = BodyReader::new(&seq);
    assert_eq!(reader.byte(), 1);
    assert_eq!(reader.int32(), 576);
    assert_eq!(reader.float(), 0.5);
}

#[test]
#[should_panic(expected = "17 colours")]
fn body_writer_refuses_17_colours() {
    let _ = BodyWriter::new().colour_list(&[0xFF_FFFF; 17]);
}

#[test]
#[should_panic(expected = "cannot fit")]
fn body_writer_refuses_overflowing_fixed_string() {
    let _ = BodyWriter::new().fixed_string("Channel Shift", 4);
}

#[test]
fn avs_writer_round_trips_presets_effect_lists_and_all_blend_modes() {
    let empty_bytes = AvsWriter::write(&AvsAuthor::preset(true, Vec::new()));
    let mut header = b"Nullsoft AVS Preset 0.2\x1a".to_vec();
    header.push(1);
    assert_eq!(empty_bytes, header);

    let flat = AvsAuthor::preset(
        false,
        vec![
            AvsAuthor::builtin(BLUR, BodyWriter::new().int32(3).int32(1).into_bytes()),
            AvsAuthor::builtin(FADE_OUT, BodyWriter::new().int32(16).colour(0).into_bytes()),
            AvsAuthor::ape(
                "Channel Shift",
                BodyWriter::new().int32(1018).int32(1).into_bytes(),
            ),
            AvsComponent::Unknown {
                id: 99,
                body: vec![1, 2, 3],
            },
        ],
    );
    assert_eq!(AvsParser::parse(&AvsWriter::write(&flat)).unwrap(), flat);

    let inner = AvsAuthor::effect_list(
        AvsEffectListConfig {
            input: AvsBlendMode::Buffer,
            output: AvsBlendMode::Minimum,
            ..AvsEffectListConfig::default()
        },
        vec![AvsAuthor::builtin(
            BLUR,
            BodyWriter::new().int32(2).int32(0).into_bytes(),
        )],
    );
    let outer = AvsAuthor::effect_list(
        AvsEffectListConfig {
            enabled: true,
            clear_frame: true,
            input: AvsBlendMode::Adjustable,
            output: AvsBlendMode::SubDestSrc,
            in_adjust: 128,
            out_adjust: 64,
            in_buffer: 2,
            out_buffer: 5,
            in_buffer_invert: true,
            out_buffer_invert: true,
            only_on_beat: true,
            on_beat_frames: 20,
        },
        vec![
            AvsAuthor::ape(
                "Color Reduction",
                BodyWriter::new()
                    .fixed_string("", 260)
                    .int32(4)
                    .into_bytes(),
            ),
            inner,
        ],
    );
    let nested = AvsAuthor::preset(true, vec![outer]);
    let written = AvsWriter::write(&nested);
    let parsed = AvsParser::parse(&written).unwrap();
    assert_eq!(parsed, nested);
    assert_eq!(AvsWriter::write(&parsed), written);

    for mode in AvsBlendMode::ALL {
        let p = AvsAuthor::preset(
            false,
            vec![AvsAuthor::effect_list(
                AvsEffectListConfig {
                    input: mode,
                    output: mode,
                    ..AvsEffectListConfig::default()
                },
                Vec::new(),
            )],
        );
        let back = AvsParser::parse(&AvsWriter::write(&p)).unwrap();
        let AvsComponent::EffectList { config, .. } = &back.components[0] else {
            panic!("expected EffectList");
        };
        assert_eq!(config.input, mode);
        assert_eq!(config.output, mode);
    }
}

#[test]
#[should_panic(expected = "no built-in component")]
fn avs_author_refuses_unknown_builtin_id() {
    let _ = AvsAuthor::builtin(99, Vec::new());
}

#[test]
#[should_panic(expected = "Effect List or an APE")]
fn avs_writer_refuses_forged_ape_id_in_builtin() {
    let forged = AvsComponent::Builtin {
        id: 16_384,
        kind: AvsComponentType {
            name: "Forged",
            group: "Render",
        },
        body: Vec::new(),
    };
    let _ = AvsWriter::write(&AvsAuthor::preset(false, vec![forged]));
}

#[test]
fn alpaca_pack_ships_12_presets_that_parse_and_round_trip() {
    let files = AlpacaPack::files();
    assert_eq!(files.len(), 12);

    assert_eq!(
        AlpacaPack::renamed("andamp - dynamo.avs"),
        "alpaca - dynamo.avs"
    );
    assert!(files
        .iter()
        .any(|(name, _)| *name == AlpacaPack::renamed("andamp - dynamo.avs")));
    assert_eq!(AlpacaPack::renamed("mine.avs"), "mine.avs");

    for (name, bytes) in &files {
        assert!(name.starts_with("alpaca - "));
        assert!(std::path::Path::new(name)
            .extension()
            .is_some_and(|ext| ext == "avs"));
        let preset = AvsParser::parse(bytes).unwrap();
        assert!(!preset.components.is_empty());
        assert!(
            AvsEngine::can_run(&preset),
            "{name} should be fully supported by AvsEngine"
        );
        assert_eq!(&AvsWriter::write(&preset), bytes);
        for component in preset.flatten() {
            if let AvsComponent::Ape { name: ape_name, .. } = component {
                assert_eq!(ape_name, "Channel Shift");
            }
        }
    }
}
