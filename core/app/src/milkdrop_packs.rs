// SPDX-License-Identifier: GPL-3.0-or-later

//! Managed Milkdrop preset packs on desktop: seeds the built-in starter presets under
//! `<config>/Milkdrop/`, imports `.zip` preset packs and standalone `.milk` files with
//! zip-slip protection, and lists/deletes installed packs.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Display and folder name of the built-in starter preset pack.
pub(crate) const STARTER_PACK_NAME: &str = "Alpaca Starter";
/// Version stamp so starter preset updates refresh automatically once.
const STARTER_PACK_VERSION: u32 = 1;
/// Folder name for standalone imported `.milk` presets.
pub(crate) const IMPORTED_PACK_NAME: &str = "Imported";
const MAX_PACK_NAME_LEN: usize = 64;

/// Summary of one Milkdrop preset pack on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackInfo {
    pub(crate) name: String,
    pub(crate) dir: PathBuf,
    pub(crate) count: usize,
    pub(crate) built_in: bool,
}

/// Ensures the built-in `"Alpaca Starter"` pack exists under `root` and returns its directory.
pub(crate) fn ensure_starter_pack(root: &Path) -> Option<PathBuf> {
    let clean = sanitize_pack_name(STARTER_PACK_NAME);
    let dir = root.join(&clean);
    let stamp = root.join(format!(".{clean}-version"));
    let version = STARTER_PACK_VERSION.to_string();
    let up_to_date =
        dir.is_dir() && std::fs::read_to_string(&stamp).is_ok_and(|s| s.trim() == version);
    if up_to_date {
        return Some(dir);
    }
    let _ = std::fs::create_dir_all(root);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    for (file_name, content) in STARTER_PRESETS {
        let _ = std::fs::write(dir.join(file_name), content.as_bytes());
    }
    let _ = std::fs::write(&stamp, version);
    Some(dir)
}

/// Lists all non-empty Milkdrop preset packs under `root`, built-in starter pack first.
pub(crate) fn list_packs(root: &Path) -> Vec<PackInfo> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut packs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !path.is_dir() {
            continue;
        }
        let count = count_milk_files(&path);
        if count > 0 {
            packs.push(PackInfo {
                built_in: name == STARTER_PACK_NAME,
                name,
                dir: path,
                count,
            });
        }
    }
    packs.sort_by(|a, b| {
        b.built_in
            .cmp(&a.built_in)
            .then_with(|| crate::vis::by_name(&a.name, &b.name))
    });
    packs
}

/// Extracts a `.zip` archive of `.milk` presets (and optional shader textures) into a named
/// pack under `root`. Returns `(pack_name, pack_dir, preset_count)`.
pub(crate) fn import_zip(
    root: &Path,
    archive_path: &Path,
) -> Result<(String, PathBuf, usize), String> {
    let raw_name = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("presets.zip");
    let clean = sanitize_pack_name(raw_name);
    if clean == STARTER_PACK_NAME {
        return Err("Cannot overwrite the built-in Alpaca Starter pack".to_string());
    }
    let file = std::fs::File::open(archive_path)
        .map_err(|e| format!("{}: {e}", archive_path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid preset archive: {e}"))?;

    std::fs::create_dir_all(root).map_err(|e| format!("Could not create Milkdrop folder: {e}"))?;
    let dir = root.join(&clean);
    let staging = root.join(format!(".staging-{clean}"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("Could not stage pack: {e}"))?;

    let mut milk_written = 0usize;
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Could not read archive entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Ok(entry_name) = entry.name() else {
            continue;
        };
        let Some(rel) = safe_relative_path(&entry_name) else {
            continue;
        };
        if !is_wanted_pack_file(&rel) {
            continue;
        }
        let dest = staging.join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Could not create folder: {e}"))?;
        }
        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|e| format!("Could not extract entry: {e}"))?;
        std::fs::write(&dest, &buf).map_err(|e| format!("Could not write entry: {e}"))?;
        if is_milk_file(&rel) {
            milk_written += 1;
        }
    }

    if milk_written == 0 {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("{clean}: no .milk presets found in archive"));
    }

    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&staging, &dir).map_err(|e| {
        let _ = std::fs::remove_dir_all(&staging);
        format!("Could not finalize pack: {e}")
    })?;
    Ok((clean, dir, milk_written))
}

/// Copies a standalone `.milk` preset file into the `"Imported"` pack under `root`.
/// Returns `(pack_name, preset_path)`.
pub(crate) fn import_milk_file(root: &Path, source: &Path) -> Result<(String, PathBuf), String> {
    let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let base = source
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("preset.milk");
    let safe_name = sanitize_file_name(base);
    let file_name = if safe_name.to_ascii_lowercase().ends_with(".milk") {
        safe_name
    } else {
        format!("{safe_name}.milk")
    };
    let dir = root.join(IMPORTED_PACK_NAME);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create Imported pack: {e}"))?;
    let dest = dir.join(file_name);
    std::fs::write(&dest, &bytes).map_err(|e| format!("Could not save preset: {e}"))?;
    Ok((IMPORTED_PACK_NAME.to_string(), dest))
}

/// Deletes a user-imported pack under `root`. Refuses to delete the built-in starter pack.
pub(crate) fn delete_pack(root: &Path, name: &str) -> Result<(), String> {
    let clean = sanitize_pack_name(name);
    if clean == STARTER_PACK_NAME {
        return Err("Built-in starter pack cannot be removed".to_string());
    }
    let dir = root.join(&clean);
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Could not remove pack: {e}"))?;
    }
    Ok(())
}

/// Cleaned display title for a `.milk` preset file.
pub(crate) fn preset_title(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Preset");
    stem.replace('_', " ").trim().to_string()
}

fn count_milk_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_milk_files(&path);
        } else if is_milk_file(&path) {
            count += 1;
        }
    }
    count
}

fn sanitize_pack_name(name: &str) -> String {
    let stem = name
        .strip_suffix(".zip")
        .or_else(|| name.strip_suffix(".ZIP"))
        .unwrap_or(name);
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .take(MAX_PACK_NAME_LEN)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "presets".to_string()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-' | '(' | ')') {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "preset.milk".to_string()
    } else {
        trimmed.to_string()
    }
}

fn safe_relative_path(entry_name: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for comp in Path::new(entry_name).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn is_milk_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("milk"))
}

fn is_wanted_pack_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "milk" | "jpg" | "jpeg" | "png" | "tga" | "bmp" | "dds" | "gif"
    )
}

const STARTER_PRESETS: &[(&str, &str)] = &[
    (
        "Alpaca - Metal Vortex Bloom.milk",
        r"MILKDROP_PRESET_VERSION=201
PSVERSION=2
PSVERSION_WARP=2
PSVERSION_COMP=2
[preset00]
fRating=5.000
fGammaAdj=1.800
fDecay=0.960
fVideoEchoZoom=1.000
fVideoEchoAlpha=0.000
nVideoEchoOrientation=0
nWaveMode=0
bAdditiveWaves=1
bWaveDots=0
bWaveThick=1
bModWaveAlphaByVolume=0
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=0.900
fWaveScale=1.200
fWaveSmoothing=0.600
fWarpAnimSpeed=1.000
fWarpScale=1.331
fZoomExponent=1.00000
zoom=1.01500
rot=0.02000
cx=0.500
cy=0.500
warp=0.12000
sx=1.00000
sy=1.00000
wave_r=0.350
wave_g=0.850
wave_b=1.000
wave_x=0.500
wave_y=0.500
nMotionVectorsX=24.000
nMotionVectorsY=16.000
mv_l=1.200
mv_r=0.400
mv_g=0.950
mv_b=0.850
mv_a=0.450
per_frame_1=wave_r = 0.55 + 0.45 * sin(time * 0.9);
per_frame_2=wave_g = 0.55 + 0.45 * sin(time * 1.3 + 2.1);
per_frame_3=wave_b = 0.55 + 0.45 * sin(time * 1.7 + 4.2);
per_frame_4=rot = 0.025 * sin(time * 0.4) + 0.03 * (bass_att - 1.0);
per_frame_5=zoom = 1.018 + 0.025 * max(0, bass - 0.8);
per_pixel_1=zoom = zoom + 0.015 * sin(rad * 8.0 - time * 2.5);
warp_1=`shader_body
warp_2=`{
warp_3=`    float2 d = uv - 0.5;
warp_4=`    float r = length(d);
warp_5=`    float a = atan2(d.y, d.x) + 0.03 * sin(r * 10.0 - time * 1.5);
warp_6=`    float2 warped = 0.5 + float2(cos(a), sin(a)) * (r * 0.985);
warp_7=`    float3 col = tex2D(sampler_main, warped).xyz;
warp_8=`    float3 noise = tex2D(sampler_noise_lq, uv * 2.0 + float2(time * 0.05, -time * 0.03)).xyz;
warp_9=`    ret = col * 0.965 + (noise - 0.5) * 0.015;
warp_10=`}
comp_1=`shader_body
comp_2=`{
comp_3=`    float3 main_col = tex2D(sampler_main, uv).xyz;
comp_4=`    float3 glow = GetBlur1(uv) * 0.55;
comp_5=`    ret = main_col + glow;
comp_6=`    ret = pow(saturate(ret), 0.92);
comp_7=`}
",
    ),
    (
        "Alpaca - Spiral Wave Trails.milk",
        r"MILKDROP_PRESET_VERSION=201
[preset00]
fRating=5.000
fGammaAdj=1.900
fDecay=0.955
fVideoEchoZoom=1.007
fVideoEchoAlpha=0.350
nVideoEchoOrientation=1
nWaveMode=4
bAdditiveWaves=1
bWaveDots=0
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=1.000
fWaveScale=1.600
fWaveSmoothing=0.500
fWarpAnimSpeed=1.000
fWarpScale=1.772
fZoomExponent=1.00000
zoom=1.03000
rot=0.04000
cx=0.500
cy=0.500
warp=0.35000
sx=1.00000
sy=1.00000
wave_r=1.000
wave_g=0.550
wave_b=0.200
wave_x=0.500
wave_y=0.500
nMotionVectorsX=32.000
nMotionVectorsY=24.000
mv_l=1.500
mv_r=1.000
mv_g=0.750
mv_b=0.300
mv_a=0.600
per_frame_1=wave_r = 0.6 + 0.4 * sin(time * 1.1);
per_frame_2=wave_g = 0.6 + 0.4 * sin(time * 0.7 + 2.0);
per_frame_3=wave_b = 0.6 + 0.4 * sin(time * 1.5 + 4.0);
per_frame_4=rot = 0.04 * cos(time * 0.35);
per_frame_5=zoom = 1.02 + 0.03 * sin(time * 0.8);
per_pixel_1=rot = rot + 0.06 * (1.0 - rad);
wavecode_0_enabled=1
wavecode_0_samples=256
wavecode_0_bDrawThick=1
wavecode_0_bAdditive=1
wavecode_0_scaling=1.00000
wavecode_0_smoothing=0.50000
wavecode_0_r=0.300
wavecode_0_g=0.950
wavecode_0_b=0.750
wavecode_0_a=1.000
wave_0_per_point1=a = sample * 6.28318 * 3.0 + time * 1.4;
wave_0_per_point2=r0 = 0.14 + 0.24 * sample + value1 * 0.12;
wave_0_per_point3=x = 0.5 + cos(a) * r0;
wave_0_per_point4=y = 0.5 + sin(a) * r0;
wave_0_per_point5=r = 0.5 + 0.5 * sin(sample * 6.28 + time);
wave_0_per_point6=g = 0.5 + 0.5 * sin(sample * 6.28 + time + 2.09);
wave_0_per_point7=b = 0.5 + 0.5 * sin(sample * 6.28 + time + 4.18);
",
    ),
    (
        "Alpaca - Lime Plasma Tunnel.milk",
        r"MILKDROP_PRESET_VERSION=201
PSVERSION=2
PSVERSION_WARP=2
PSVERSION_COMP=2
[preset00]
fRating=5.000
fGammaAdj=1.700
fDecay=0.965
nWaveMode=0
bAdditiveWaves=1
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=0.950
fWaveScale=1.350
fWaveSmoothing=0.550
zoom=1.04500
rot=0.01500
cx=0.500
cy=0.500
warp=0.18000
wave_r=0.720
wave_g=0.960
wave_b=0.300
per_frame_1=zoom = 1.035 + 0.03 * max(0, bass_att - 0.85);
per_frame_2=rot = 0.025 * sin(time * 0.55);
per_frame_3=wave_r = 0.55 + 0.40 * sin(time * 0.8);
per_frame_4=wave_g = 0.85 + 0.15 * cos(time * 0.6);
per_frame_5=wave_b = 0.35 + 0.45 * sin(time * 1.2 + 1.8);
warp_1=`shader_body
warp_2=`{
warp_3=`    float2 c = uv - 0.5;
warp_4=`    float r = length(c);
warp_5=`    float2 dir = c / max(r, 0.001);
warp_6=`    float2 uv2 = uv - dir * (0.012 + 0.008 * sin(r * 16.0 - time * 3.0));
warp_7=`    float3 prev = tex2D(sampler_main, uv2).xyz;
warp_8=`    float3 tint = float3(0.95, 0.98, 0.92);
warp_9=`    ret = prev * tint * 0.96;
warp_10=`}
comp_1=`shader_body
comp_2=`{
comp_3=`    float3 c = tex2D(sampler_main, uv).xyz;
comp_4=`    float3 b = GetBlur1(uv);
comp_5=`    ret = c + b * float3(0.45, 0.70, 0.25);
comp_6=`}
",
    ),
    (
        "Alpaca - Kaleidoscope Prism.milk",
        r"MILKDROP_PRESET_VERSION=201
PSVERSION=2
PSVERSION_WARP=2
PSVERSION_COMP=2
[preset00]
fRating=5.000
fGammaAdj=1.850
fDecay=0.950
nWaveMode=2
bAdditiveWaves=1
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=0.920
fWaveScale=1.400
fWaveSmoothing=0.400
zoom=1.02000
rot=0.03000
cx=0.500
cy=0.500
warp=0.22000
wave_r=0.950
wave_g=0.350
wave_b=0.850
per_frame_1=wave_r = 0.6 + 0.4 * sin(time * 1.4);
per_frame_2=wave_g = 0.5 + 0.5 * sin(time * 0.9 + 2.2);
per_frame_3=wave_b = 0.65 + 0.35 * cos(time * 1.1);
per_frame_4=rot = 0.03 * sin(time * 0.5);
warp_1=`shader_body
warp_2=`{
warp_3=`    float2 p = uv - 0.5;
warp_4=`    float a = atan2(p.y, p.x);
warp_5=`    float r = length(p);
warp_6=`    float sector = 3.14159 / 3.0;
warp_7=`    a = abs(fmod(a + 3.14159, sector) - sector * 0.5) + time * 0.15;
warp_8=`    float2 k = 0.5 + float2(cos(a), sin(a)) * (r * 0.98);
warp_9=`    ret = tex2D(sampler_main, k).xyz * 0.95;
warp_10=`}
comp_1=`shader_body
comp_2=`{
comp_3=`    float3 col = tex2D(sampler_main, uv).xyz;
comp_4=`    float3 blur = GetBlur1(uv);
comp_5=`    ret = col * 0.85 + blur * 0.75;
comp_6=`}
",
    ),
    (
        "Alpaca - Horizon Pulse Scope.milk",
        r"MILKDROP_PRESET_VERSION=201
[preset00]
fRating=4.500
fGammaAdj=1.800
fDecay=0.960
fVideoEchoZoom=1.015
fVideoEchoAlpha=0.450
nVideoEchoOrientation=2
nWaveMode=7
bAdditiveWaves=1
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=0
fWaveAlpha=1.000
fWaveScale=1.700
fWaveSmoothing=0.500
zoom=1.01000
rot=0.00000
cx=0.500
cy=0.500
dy=-0.01200
warp=0.08000
wave_r=0.250
wave_g=0.900
wave_b=1.000
nMotionVectorsX=20.000
nMotionVectorsY=14.000
mv_l=1.100
mv_r=0.200
mv_g=0.800
mv_b=1.000
mv_a=0.400
per_frame_1=dy = -0.012 - 0.008 * max(0, mid - 0.8);
per_frame_2=wave_r = 0.35 + 0.35 * sin(time * 0.6);
per_frame_3=wave_g = 0.75 + 0.25 * cos(time * 0.8);
per_frame_4=wave_b = 0.85 + 0.15 * sin(time * 0.5 + 1.2);
per_pixel_1=zoom = zoom + 0.02 * (y - 0.5);
",
    ),
    (
        "Alpaca - Solar Flare Rings.milk",
        r"MILKDROP_PRESET_VERSION=201
PSVERSION=2
PSVERSION_WARP=2
PSVERSION_COMP=2
[preset00]
fRating=5.000
fGammaAdj=1.900
fDecay=0.955
nWaveMode=0
bAdditiveWaves=1
bWaveThick=1
bMaximizeWaveColor=1
bTexWrap=1
fWaveAlpha=0.950
fWaveScale=1.450
fWaveSmoothing=0.450
zoom=1.02800
rot=-0.02200
cx=0.500
cy=0.500
warp=0.25000
wave_r=1.000
wave_g=0.650
wave_b=0.150
per_frame_1=rot = -0.025 * cos(time * 0.45);
per_frame_2=zoom = 1.022 + 0.03 * max(0, treb - 0.85);
per_frame_3=wave_r = 0.95;
per_frame_4=wave_g = 0.45 + 0.35 * sin(time * 1.1);
per_frame_5=wave_b = 0.15 + 0.30 * cos(time * 0.9);
wavecode_0_enabled=1
wavecode_0_samples=180
wavecode_0_bDrawThick=1
wavecode_0_bAdditive=1
wavecode_0_r=1.000
wavecode_0_g=0.720
wavecode_0_b=0.220
wavecode_0_a=0.950
wave_0_per_point1=a = sample * 6.28318 * 2.0 - time * 1.2;
wave_0_per_point2=rad0 = 0.22 + 0.08 * sin(sample * 18.85 + time * 2.0) + value1 * 0.14;
wave_0_per_point3=x = 0.5 + cos(a) * rad0;
wave_0_per_point4=y = 0.5 + sin(a) * rad0;
warp_1=`shader_body
warp_2=`{
warp_3=`    float2 d = uv - 0.5;
warp_4=`    float r = length(d);
warp_5=`    float2 n = tex2D(sampler_noise_lq, uv * 3.0 + float2(0.0, time * 0.08)).xy - 0.5;
warp_6=`    float2 uv2 = 0.5 + d * (0.978 + 0.01 * sin(r * 12.0 - time * 2.0)) + n * 0.008;
warp_7=`    ret = tex2D(sampler_main, uv2).xyz * 0.955;
warp_8=`}
comp_1=`shader_body
comp_2=`{
comp_3=`    float3 c = tex2D(sampler_main, uv).xyz;
comp_4=`    float3 g = GetBlur1(uv);
comp_5=`    ret = c + g * float3(0.80, 0.45, 0.18);
comp_6=`}
",
    ),
];

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).expect("create zip");
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            writer.start_file(*name, options).expect("start entry");
            writer.write_all(bytes).expect("write entry");
        }
        writer.finish().expect("finish zip");
    }

    #[test]
    fn seeds_starter_pack_imports_zip_with_zip_slip_protection_and_deletes_pack() {
        let root = alpaca_scratch::folder("desktop-milkdrop-packs");
        let starter = ensure_starter_pack(&root).expect("starter pack");
        assert!(starter.is_dir());
        let packs = list_packs(&root);
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].name, STARTER_PACK_NAME);
        assert_eq!(packs[0].count, STARTER_PRESETS.len());
        assert!(packs[0].built_in);
        assert!(delete_pack(&root, STARTER_PACK_NAME).is_err());

        let zip_path = root.join("Cream Pack.zip");
        write_zip(
            &zip_path,
            &[
                ("pack/Glow.milk", b"[preset00]\nzoom=1.01\n"),
                ("pack/textures/noise.png", b"png"),
                ("../escape.milk", b"evil"),
            ],
        );
        let (name, dir, count) = import_zip(&root, &zip_path).expect("import zip");
        assert_eq!(name, "Cream Pack");
        assert_eq!(count, 1);
        assert!(dir.join("pack/Glow.milk").is_file());
        assert!(!root.join("escape.milk").exists());

        let empty_zip = root.join("Empty.zip");
        write_zip(&empty_zip, &[("readme.txt", b"no milk files")]);
        assert!(import_zip(&root, &empty_zip).is_err());

        let single = root.join("solo.milk");
        std::fs::write(&single, b"[preset00]\n").unwrap();
        let (imp_pack, imp_file) = import_milk_file(&root, &single).expect("import milk");
        assert_eq!(imp_pack, IMPORTED_PACK_NAME);
        assert!(imp_file.is_file());

        delete_pack(&root, "Cream Pack").expect("delete pack");
        assert!(list_packs(&root).iter().all(|p| p.name != "Cream Pack"));
    }
}
