// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::print_stdout)]

//! Generates Rust design token constants from `design/tokens.json` at compile time.

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let tokens_path = manifest_dir.join("../../design/tokens.json");
    println!("cargo:rerun-if-changed={}", tokens_path.display());

    let raw = fs::read_to_string(&tokens_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", tokens_path.display()));
    let root = parse_object(&raw, &tokens_path);

    let color = root.get("color").expect("tokens.json missing 'color'");
    let dark = as_object(color.get("dark").expect("missing color.dark"));
    let light = as_object(color.get("light").expect("missing color.light"));
    let spacing = as_object(root.get("spacing").expect("missing spacing"));
    let radius = as_object(root.get("radius").expect("missing radius"));
    let typography = as_object(root.get("typography").expect("missing typography"));

    let mut out = String::with_capacity(4096);
    out.push_str("/// Design tokens generated from `design/tokens.json`.\n");
    out.push_str("#[allow(dead_code)]\n");
    out.push_str("pub(crate) mod tokens {\n");
    write_palette_mod(&mut out, "dark", dark);
    write_palette_mod(&mut out, "light", light);
    write_f32_mod(&mut out, "spacing", spacing);
    write_f32_mod(&mut out, "radius", radius);
    write_f32_mod(&mut out, "typography", typography);
    out.push_str("}\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("tokens.rs"), out).expect("write tokens.rs");
}

fn write_palette_mod(out: &mut String, name: &str, map: &BTreeMap<String, JsonVal>) {
    let _ = writeln!(out, "    pub(crate) mod {name} {{");
    for (k, v) in map {
        let JsonVal::Str(hex) = v else {
            panic!("expected hex string for color.{name}.{k}");
        };
        let rgb = parse_hex_rgb(hex);
        let const_name = camel_to_screaming_snake(k);
        let _ = writeln!(
            out,
            "        pub(crate) const {const_name}: u32 = 0x{rgb:06x};"
        );
    }
    out.push_str("    }\n");
}

fn write_f32_mod(out: &mut String, name: &str, map: &BTreeMap<String, JsonVal>) {
    let _ = writeln!(out, "    pub(crate) mod {name} {{");
    for (k, v) in map {
        let JsonVal::Num(num) = *v else {
            panic!("expected number for {name}.{k}");
        };
        let const_name = camel_to_screaming_snake(k);
        let _ = writeln!(
            out,
            "        pub(crate) const {const_name}: f32 = {num:.2};"
        );
    }
    out.push_str("    }\n");
}

fn parse_hex_rgb(hex: &str) -> u32 {
    let trimmed = hex
        .trim()
        .strip_prefix('#')
        .expect("hex color must start with #");
    assert_eq!(trimmed.len(), 6, "expected 6-digit hex color, got {hex}");
    u32::from_str_radix(trimmed, 16).expect("valid hex RGB")
}

fn camel_to_screaming_snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() && i > 0 {
            out.push('_');
        }
        for up in ch.to_uppercase() {
            out.push(up);
        }
    }
    out
}

enum JsonVal {
    Str(String),
    Num(f32),
    Obj(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    fn get(&self, key: &str) -> Option<&JsonVal> {
        match self {
            JsonVal::Obj(map) => map.get(key),
            _ => None,
        }
    }
}

fn as_object(val: &JsonVal) -> &BTreeMap<String, JsonVal> {
    let JsonVal::Obj(map) = val else {
        panic!("expected JSON object");
    };
    map
}

fn parse_object(input: &str, path: &Path) -> BTreeMap<String, JsonVal> {
    let bytes = input.as_bytes();
    let mut pos = 0;
    let JsonVal::Obj(map) = parse_val(bytes, &mut pos, path) else {
        panic!("{}: root must be JSON object", path.display());
    };
    map
}

fn parse_val(bytes: &[u8], pos: &mut usize, path: &Path) -> JsonVal {
    skip_ws(bytes, pos);
    match bytes.get(*pos).copied() {
        Some(b'{') => {
            *pos += 1;
            let mut map = BTreeMap::new();
            skip_ws(bytes, pos);
            if bytes.get(*pos) == Some(&b'}') {
                *pos += 1;
                return JsonVal::Obj(map);
            }
            loop {
                skip_ws(bytes, pos);
                let key = parse_string(bytes, pos, path);
                skip_ws(bytes, pos);
                assert_eq!(
                    bytes.get(*pos),
                    Some(&b':'),
                    "{}: expected ':'",
                    path.display()
                );
                *pos += 1;
                let val = parse_val(bytes, pos, path);
                map.insert(key, val);
                skip_ws(bytes, pos);
                match bytes.get(*pos).copied() {
                    Some(b',') => *pos += 1,
                    Some(b'}') => {
                        *pos += 1;
                        return JsonVal::Obj(map);
                    }
                    _ => panic!("{}: expected ',' or '}}' at byte {}", path.display(), *pos),
                }
            }
        }
        Some(b'"') => JsonVal::Str(parse_string(bytes, pos, path)),
        Some(b) if b.is_ascii_digit() || b == b'-' => {
            let start = *pos;
            *pos += 1;
            while *pos < bytes.len() && (bytes[*pos].is_ascii_digit() || bytes[*pos] == b'.') {
                *pos += 1;
            }
            let slice = std::str::from_utf8(&bytes[start..*pos]).expect("utf8 number");
            JsonVal::Num(slice.parse::<f32>().expect("f32 number"))
        }
        other => panic!(
            "{}: unexpected token {other:?} at byte {}",
            path.display(),
            *pos
        ),
    }
}

fn parse_string(bytes: &[u8], pos: &mut usize, path: &Path) -> String {
    assert_eq!(
        bytes.get(*pos),
        Some(&b'"'),
        "{}: expected '\"'",
        path.display()
    );
    *pos += 1;
    let mut s = String::new();
    while *pos < bytes.len() {
        let b = bytes[*pos];
        *pos += 1;
        if b == b'"' {
            return s;
        }
        if b == b'\\' {
            let esc = bytes[*pos];
            *pos += 1;
            match esc {
                b'"' => s.push('"'),
                b'\\' => s.push('\\'),
                b'/' => s.push('/'),
                _ => panic!("{}: unsupported escape \\{esc}", path.display()),
            }
        } else {
            s.push(b as char);
        }
    }
    panic!("{}: unterminated string", path.display());
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}
