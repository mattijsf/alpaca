// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: &[(&str, &str)] = &[
    ("en", "En"),
    ("de", "De"),
    ("fr", "Fr"),
    ("nl", "Nl"),
    ("zh-CN", "ZhCn"),
];

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let strings_dir = manifest_dir.join("../../design/strings");

    let mut catalogs: Vec<(&str, BTreeMap<String, String>)> = Vec::new();
    for (file_code, variant) in LOCALES {
        let path = strings_dir.join(format!("{file_code}.json"));
        println!("cargo:rerun-if-changed={}", path.display());
        let raw = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let map = parse_string_map(&raw, &path);
        catalogs.push((variant, map));
    }

    let base_keys: Vec<String> = catalogs[0].1.keys().cloned().collect();
    for (variant, map) in &catalogs[1..] {
        let keys: Vec<&String> = map.keys().collect();
        assert_eq!(
            keys.len(),
            base_keys.len(),
            "locale {variant} key count mismatch against en.json"
        );
        for key in &base_keys {
            assert!(
                map.contains_key(key),
                "locale {variant} missing key '{key}'"
            );
        }
    }

    let mut out = String::with_capacity(64 * 1024);
    out.push_str("/// Compile-time checked localization keys from `design/strings/*.json`.\n");
    out.push_str("#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\n");
    out.push_str("pub enum Key {\n");
    for key in &base_keys {
        let _ = writeln!(out, "    {},", snake_to_pascal(key));
    }
    out.push_str("}\n\n");

    out.push_str("/// Every localization key in `design/strings/en.json`.\n");
    out.push_str("pub const ALL_KEYS: &[Key] = &[\n");
    for key in &base_keys {
        let _ = writeln!(out, "    Key::{},", snake_to_pascal(key));
    }
    out.push_str("];\n\n");

    for (variant, map) in &catalogs {
        let fn_name = variant.to_lowercase();
        out.push_str("#[allow(clippy::too_many_lines)]\n");
        let _ = writeln!(
            out,
            "const fn lookup_{fn_name}(key: Key) -> &'static str {{"
        );
        out.push_str("    match key {\n");
        for key in &base_keys {
            let val = &map[key];
            let _ = writeln!(out, "        Key::{} => {:?},", snake_to_pascal(key), val);
        }
        out.push_str("    }\n}\n\n");
    }

    out.push_str("/// Looks up the static localized string for `locale` and `key`.\n");
    out.push_str("pub const fn lookup(locale: Locale, key: Key) -> &'static str {\n");
    out.push_str("    match locale {\n");
    for (_, variant) in LOCALES {
        let fn_name = variant.to_lowercase();
        let _ = writeln!(out, "        Locale::{variant} => lookup_{fn_name}(key),");
    }
    out.push_str("    }\n}\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("strings.rs"), out).expect("write strings.rs");
}

fn snake_to_pascal(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for part in key.split('_') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            for up in first.to_uppercase() {
                out.push(up);
            }
            out.push_str(chars.as_str());
        }
    }
    out
}

/// Minimal strict JSON object (`{ "k": "v", ... }`) parser with full UTF-8 and escape support.
fn parse_string_map(input: &str, path: &Path) -> BTreeMap<String, String> {
    let bytes = input.as_bytes();
    let mut pos = 0usize;
    let mut map = BTreeMap::new();

    skip_ws(bytes, &mut pos);
    expect_byte(bytes, &mut pos, b'{', path);
    skip_ws(bytes, &mut pos);
    if pos < bytes.len() && bytes[pos] == b'}' {
        return map;
    }

    loop {
        skip_ws(bytes, &mut pos);
        let key = parse_json_string(input, &mut pos, path);
        skip_ws(bytes, &mut pos);
        expect_byte(bytes, &mut pos, b':', path);
        skip_ws(bytes, &mut pos);
        let value = parse_json_string(input, &mut pos, path);
        assert!(
            map.insert(key.clone(), value).is_none(),
            "duplicate key '{key}' in {}",
            path.display()
        );
        skip_ws(bytes, &mut pos);
        if pos < bytes.len() && bytes[pos] == b',' {
            pos += 1;
            continue;
        }
        expect_byte(bytes, &mut pos, b'}', path);
        break;
    }
    map
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn expect_byte(bytes: &[u8], pos: &mut usize, expected: u8, path: &Path) {
    assert!(
        *pos < bytes.len() && bytes[*pos] == expected,
        "expected '{}' at byte {} in {}",
        expected as char,
        *pos,
        path.display()
    );
    *pos += 1;
}

fn parse_json_string(input: &str, pos: &mut usize, path: &Path) -> String {
    let bytes = input.as_bytes();
    expect_byte(bytes, pos, b'"', path);
    let mut out = String::new();
    while *pos < bytes.len() {
        let b = bytes[*pos];
        if b == b'"' {
            *pos += 1;
            return out;
        }
        if b == b'\\' {
            *pos += 1;
            assert!(*pos < bytes.len(), "truncated escape in {}", path.display());
            let esc = bytes[*pos];
            *pos += 1;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let hex = &input[*pos..*pos + 4];
                    *pos += 4;
                    let code = u32::from_str_radix(hex, 16)
                        .unwrap_or_else(|_| panic!("invalid \\u escape in {}", path.display()));
                    let ch = char::from_u32(code)
                        .unwrap_or_else(|| panic!("invalid unicode scalar in {}", path.display()));
                    out.push(ch);
                }
                other => panic!(
                    "unsupported escape \\{} in {}",
                    other as char,
                    path.display()
                ),
            }
            continue;
        }
        let ch = input[*pos..]
            .chars()
            .next()
            .expect("valid UTF-8 char inside JSON string");
        out.push(ch);
        *pos += ch.len_utf8();
    }
    panic!("unterminated string in {}", path.display());
}
