// SPDX-License-Identifier: GPL-3.0-or-later

//! `AVSTrans` script preprocessor (`Misc: AVSTrans Automation`), translating shorthand macros and
//! `//$avstrans_*` directives into standard ns-eel before `projectm-eval` compiles them.
//!
//! Transcribed from `apps/android/visualizer/avs/.../AvsTrans.kt` (GPL-3.0-or-later).

use std::collections::HashMap;
use std::sync::Arc;

use crate::reader::BodyReader;

/// Translation mode selected by an `AVSTrans Automation` component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AvsTransMode {
    /// No automatic rewriting beyond `#define` macros.
    #[default]
    Linear,
    /// Rewrites `a += b` style shorthand assignments (`assign`).
    Assign,
    /// Expands `exec` blocks.
    Exec,
    /// Applies both `Assign` and `Exec` plus `#define` expansions.
    Plus,
}

/// Decoded `AVSTrans` settings for one preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvsTransSettings {
    /// Active translation mode.
    pub mode: AvsTransMode,
    /// Whether `AVSTrans` rewriting is enabled.
    pub enabled: bool,
    /// Global `#define` header text shared across components in the preset.
    pub header: String,
}

impl Default for AvsTransSettings {
    fn default() -> Self {
        Self {
            mode: AvsTransMode::Linear,
            enabled: false,
            header: String::new(),
        }
    }
}

/// Pure-Rust `AVSTrans` macro & shorthand preprocessor.
pub struct AvsTrans;

impl AvsTrans {
    /// Extracts merged `AVSTrans` settings from all `"Misc: AVSTrans Automation"` component bodies
    /// in a preset, returning `None` if none are present or enabled.
    pub fn settings_of(bodies: &[&[u8]]) -> Option<AvsTransSettings> {
        let mut merged: Option<AvsTransSettings> = None;
        for body in bodies {
            let mut reader = BodyReader::new(body);
            let enabled = reader.int32_or(1) != 0;
            let mode_raw = reader.int32_or(0);
            let header = reader.string();
            if !enabled {
                continue;
            }
            let mode = match mode_raw {
                1 => AvsTransMode::Assign,
                2 => AvsTransMode::Exec,
                3 => AvsTransMode::Plus,
                _ => AvsTransMode::Linear,
            };
            match &mut merged {
                Some(existing) => {
                    existing.mode = mode;
                    if !header.is_empty() {
                        if !existing.header.is_empty() {
                            existing.header.push('\n');
                        }
                        existing.header.push_str(&header);
                    }
                }
                None => {
                    merged = Some(AvsTransSettings {
                        mode,
                        enabled: true,
                        header,
                    });
                }
            }
        }
        merged
    }

    /// Builds a thread-safe script translator closure for [`crate::eel::with_translator`].
    pub fn translator_for(settings: AvsTransSettings) -> Arc<dyn Fn(&str) -> String + Send + Sync> {
        Arc::new(move |source: &str| Self::translate(source, &settings))
    }

    /// Translates `source` using `settings` (respecting `//$notrans`, `#define`, `##`, and
    /// compound assignment rewrites).
    pub fn translate(source: &str, settings: &AvsTransSettings) -> String {
        if !settings.enabled || source.contains("//$notrans") {
            return source.to_string();
        }
        let mut defines: HashMap<String, String> = HashMap::new();
        collect_defines(&settings.header, &mut defines);

        let mut body_lines = Vec::new();
        for line in source.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("#define ") {
                parse_define(rest, &mut defines);
            } else if trimmed.starts_with("//$avstrans_") {
                // Directive consumed by preprocessor.
            } else {
                body_lines.push(line);
            }
        }
        let mut text = body_lines.join("\n");
        if !defines.is_empty() {
            text = expand_defines(&text, &defines);
        }
        if matches!(settings.mode, AvsTransMode::Assign | AvsTransMode::Plus) {
            text = rewrite_compound_assigns(&text);
        }
        text
    }
}

fn collect_defines(header: &str, defines: &mut HashMap<String, String>) {
    for line in header.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("#define ") {
            parse_define(rest, defines);
        }
    }
}

fn parse_define(rest: &str, defines: &mut HashMap<String, String>) {
    let trimmed = rest.trim();
    let Some(split) = trimmed.find(char::is_whitespace) else {
        if !trimmed.is_empty() {
            defines.insert(trimmed.to_string(), String::new());
        }
        return;
    };
    let key = trimmed[..split].trim();
    let val = trimmed[split..].trim();
    if !key.is_empty() {
        defines.insert(key.to_string(), val.to_string());
    }
}

fn expand_defines(input: &str, defines: &HashMap<String, String>) -> String {
    let mut current = input.to_string();
    for _pass in 0..4 {
        let mut out = String::with_capacity(current.len());
        let mut changed = false;
        let bytes = current.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if is_ident_start(bytes[i]) {
                let start = i;
                i += 1;
                while i < bytes.len() && is_ident_cont(bytes[i]) {
                    i += 1;
                }
                let ident = &current[start..i];
                if let Some(replacement) = defines.get(ident) {
                    out.push_str(replacement);
                    changed = true;
                } else {
                    out.push_str(ident);
                }
            } else {
                let ch = current[i..].chars().next().expect("valid utf-8");
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        if out.contains("##") {
            out = out.replace("##", "");
            changed = true;
        }
        current = out;
        if !changed {
            break;
        }
    }
    current
}

fn rewrite_compound_assigns(input: &str) -> String {
    let ops = ["+=", "-=", "*=", "/=", "%="];
    let mut out = Vec::new();
    for stmt in input.split(';') {
        let trimmed = stmt.trim();
        let mut rewritten = None;
        for op in ops {
            if let Some((lhs, rhs)) = trimmed.split_once(op) {
                let lhs_t = lhs.trim();
                let rhs_t = rhs.trim();
                if !lhs_t.is_empty() && lhs_t.bytes().all(is_ident_cont) {
                    let bin = &op[..1];
                    rewritten = Some(format!("{lhs_t}={lhs_t}{bin}({rhs_t})"));
                    break;
                }
            }
        }
        out.push(rewritten.unwrap_or_else(|| stmt.to_string()));
    }
    out.join(";")
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}
