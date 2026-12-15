// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};

use alpaca_avs::{AvsAudioFrame, AvsComponent, AvsEngine, AvsParser};

const CORPUS_ENV: &str = "ALPACA_AVS_CORPUS";
const MINIMUM_SHARE: f64 = 0.99;
const MAXIMUM_UNKNOWN: f64 = 0.01;

fn collect_avs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|d| d.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_avs_files(&path, out);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("avs"))
        {
            out.push(path);
        }
    }
}

#[test]
fn corpus_presets_frame_and_render_when_corpus_env_is_set() {
    let Some(raw) = std::env::var_os(CORPUS_ENV) else {
        return;
    };
    let root = PathBuf::from(raw);
    if !root.is_dir() {
        return;
    }
    let mut files = Vec::new();
    collect_avs_files(&root, &mut files);
    if files.is_empty() {
        return;
    }

    let mut parsed = Vec::new();
    let mut failures = Vec::new();
    for file in &files {
        let bytes = std::fs::read(file).unwrap();
        match AvsParser::parse(&bytes) {
            Ok(preset) => parsed.push((file.clone(), preset)),
            Err(err) => failures.push(format!("{}: {err}", file.display())),
        }
    }

    let share = (parsed.len() as f64) / (files.len() as f64);
    assert!(
        share >= MINIMUM_SHARE,
        "only {}/{} framed: {}",
        parsed.len(),
        files.len(),
        failures.join("; ")
    );

    let total_components: usize = parsed.iter().map(|(_, p)| p.flatten().len()).sum();
    let unknown_components: usize = parsed
        .iter()
        .map(|(_, p)| {
            p.flatten()
                .into_iter()
                .filter(|c| matches!(c, AvsComponent::Unknown { .. }))
                .count()
        })
        .sum();
    assert!(
        (unknown_components as f64) / (total_components.max(1) as f64) <= MAXIMUM_UNKNOWN,
        "too many unknown components: {unknown_components}/{total_components}"
    );

    let runnable: Vec<_> = parsed
        .iter()
        .filter(|(_, p)| AvsEngine::can_run(p))
        .collect();
    assert!(
        !runnable.is_empty(),
        "expected at least one runnable corpus preset"
    );

    for (_, preset) in runnable {
        let mut engine = AvsEngine::new(64, 48);
        engine.load(preset);
        let _ = engine.render(&AvsAudioFrame::with_beat(true));
        let _ = engine.render_silent();
    }
}
