// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS host asset providers (`CorePackImages`, `CoreTextPainter`) and managed `.avs` preset packs
//! under `<config>/AVS/`.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use alpaca_avs::{AlpacaPack, AvsFont, AvsImage, AvsImages, AvsTextMask, AvsTextPainter, OPAQUE};
use walkit::truetype::{Font, Style};

use crate::milkdrop_packs::PackInfo;

/// Display and folder name of the built-in AVS starter pack.
pub(crate) const AVS_STARTER_PACK_NAME: &str = "Alpaca Pack";
/// Version stamp so built-in AVS presets refresh once on updates.
const AVS_STARTER_VERSION: u32 = 1;
/// Folder name for standalone imported `.avs` files.
pub(crate) const AVS_IMPORTED_PACK_NAME: &str = "Imported";
const MAX_PACK_NAME_LEN: usize = 64;

/// Resolves AVS pack images (`Picture`, `Picture II`, `Texer`, `Texer II`) from disk using
/// `alpaca_skin::host::read_picture` with path-traversal protection.
#[derive(Debug, Clone)]
pub struct CorePackImages {
    roots: Vec<PathBuf>,
}

impl CorePackImages {
    /// Creates an image loader searching `preset_dir` and (when present) its parent pack folder.
    pub fn for_preset(preset_path: &Path) -> Self {
        let mut roots = Vec::new();
        if let Some(dir) = preset_path.parent() {
            roots.push(dir.to_path_buf());
            if let Some(parent) = dir.parent() {
                roots.push(parent.to_path_buf());
            }
        }
        Self { roots }
    }

    fn find_file(&self, name: &str) -> Option<PathBuf> {
        let normalized = name.replace('\\', "/");
        let rel = safe_relative_path(&normalized)?;
        let file_name = rel.file_name()?.to_string_lossy().to_ascii_lowercase();
        for root in &self.roots {
            let direct = root.join(&rel);
            if direct.is_file() {
                return Some(direct);
            }
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file()
                        && path
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase() == file_name)
                    {
                        return Some(path);
                    }
                }
            }
        }
        None
    }
}

impl AvsImages for CorePackImages {
    fn load(&self, name: &str) -> Option<AvsImage> {
        let path = self.find_file(name)?;
        let bytes = std::fs::read(path).ok()?;
        let pic = alpaca_skin::host::read_picture(&bytes)?;
        if pic.w <= 0 || pic.h <= 0 {
            return None;
        }
        let pixels: Vec<u32> = pic.argb.into_iter().map(|p| p | OPAQUE).collect();
        Some(AvsImage::new(pic.w as usize, pic.h as usize, pixels))
    }
}

/// Rasterizes AVS `Text` component strings via `walkit::truetype::Font` using the first available
/// system TrueType font.
#[derive(Debug, Clone)]
pub struct CoreTextPainter {
    font_bytes: Option<Vec<u8>>,
}

impl CoreTextPainter {
    /// Probes standard system font paths for a TrueType sans-serif face.
    pub fn system() -> Self {
        const CANDIDATES: &[&str] = &[
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "/Library/Fonts/Arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "C:\\Windows\\Fonts\\tahoma.ttf",
        ];
        let font_bytes = CANDIDATES.iter().find_map(|p| std::fs::read(p).ok());
        Self { font_bytes }
    }

    /// Creates a text painter from explicit TrueType font bytes.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self {
            font_bytes: Some(bytes),
        }
    }
}

impl AvsTextPainter for CoreTextPainter {
    fn paint(&self, text: &str, font: &AvsFont) -> Option<AvsTextMask> {
        if text.is_empty() {
            return None;
        }
        let bytes = self.font_bytes.as_ref()?;
        let parsed = Font::parse(Rc::from(bytes.as_slice()))?;
        let px = (font.height.clamp(8, 128)) as f32;
        let letters = parsed.run(text, Style::Modern, px, i32::from(font.bold));
        if letters.is_empty() {
            return None;
        }
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for (at, glyph) in &letters {
            if glyph.w == 0 || glyph.h == 0 {
                continue;
            }
            let gx = at + glyph.left;
            let gy = -glyph.top;
            min_x = min_x.min(gx);
            min_y = min_y.min(gy);
            max_x = max_x.max(gx + glyph.w as i32);
            max_y = max_y.max(gy + glyph.h as i32);
        }
        if min_x >= max_x || min_y >= max_y {
            return None;
        }
        let width = (max_x - min_x) as usize;
        let height = (max_y - min_y) as usize;
        let mut covered = vec![false; width * height];
        for (at, glyph) in &letters {
            let gx = at + glyph.left - min_x;
            let gy = -glyph.top - min_y;
            for row in 0..glyph.h {
                for col in 0..glyph.w {
                    if glyph.coverage[row * glyph.w + col] >= 96 {
                        let dx = gx + col as i32;
                        let dy = gy + row as i32;
                        if dx >= 0 && dx < width as i32 && dy >= 0 && dy < height as i32 {
                            covered[dy as usize * width + dx as usize] = true;
                        }
                    }
                }
            }
        }
        Some(AvsTextMask::new(width, height, covered))
    }
}

/// Ensures the built-in 12-preset `"Alpaca Pack"` AVS pack exists under `root`.
pub(crate) fn ensure_avs_starter_pack(root: &Path) -> Option<PathBuf> {
    let clean = sanitize_pack_name(AVS_STARTER_PACK_NAME);
    let dir = root.join(&clean);
    let stamp = root.join(format!(".{clean}-version"));
    let version = AVS_STARTER_VERSION.to_string();
    let up_to_date =
        dir.is_dir() && std::fs::read_to_string(&stamp).is_ok_and(|s| s.trim() == version);
    if up_to_date {
        return Some(dir);
    }
    let _ = std::fs::create_dir_all(root);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    for (file_name, content) in AlpacaPack::files() {
        let _ = std::fs::write(dir.join(file_name), &content);
    }
    let _ = std::fs::write(&stamp, version);
    Some(dir)
}

/// Lists all non-empty AVS preset packs under `root`, built-in `"Alpaca Pack"` first.
pub(crate) fn list_avs_packs(root: &Path) -> Vec<PackInfo> {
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
        let count = count_avs_files(&path);
        if count > 0 {
            packs.push(PackInfo {
                built_in: name == AVS_STARTER_PACK_NAME,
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

/// Extracts a `.zip` archive of `.avs` presets (and optional pack bitmaps) into `root`.
pub(crate) fn import_avs_zip(
    root: &Path,
    archive_path: &Path,
) -> Result<(String, PathBuf, usize), String> {
    let raw_name = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("avs-presets.zip");
    let clean = sanitize_pack_name(raw_name);
    if clean == AVS_STARTER_PACK_NAME {
        return Err("Cannot overwrite the built-in Alpaca Pack".to_string());
    }
    let file = std::fs::File::open(archive_path)
        .map_err(|e| format!("{}: {e}", archive_path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid preset archive: {e}"))?;

    std::fs::create_dir_all(root).map_err(|e| format!("Could not create AVS folder: {e}"))?;
    let dir = root.join(&clean);
    let staging = root.join(format!(".staging-{clean}"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("Could not stage pack: {e}"))?;

    let mut avs_written = 0usize;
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
        if !is_wanted_avs_pack_file(&rel) {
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
        if is_avs_file(&rel) {
            avs_written += 1;
        }
    }

    if avs_written == 0 {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("{clean}: no .avs presets found in archive"));
    }

    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&staging, &dir).map_err(|e| {
        let _ = std::fs::remove_dir_all(&staging);
        format!("Could not finalize pack: {e}")
    })?;
    Ok((clean, dir, avs_written))
}

/// Copies a standalone `.avs` file into `<root>/Imported/`.
pub(crate) fn import_avs_file(root: &Path, source: &Path) -> Result<(String, PathBuf), String> {
    let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let base = source
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("preset.avs");
    let safe_name = sanitize_file_name(base);
    let file_name = if safe_name.to_ascii_lowercase().ends_with(".avs") {
        safe_name
    } else {
        format!("{safe_name}.avs")
    };
    let dir = root.join(AVS_IMPORTED_PACK_NAME);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create Imported pack: {e}"))?;
    let dest = dir.join(file_name);
    std::fs::write(&dest, &bytes).map_err(|e| format!("Could not save preset: {e}"))?;
    Ok((AVS_IMPORTED_PACK_NAME.to_string(), dest))
}

/// Deletes a user-imported AVS pack under `root`.
pub(crate) fn delete_avs_pack(root: &Path, name: &str) -> Result<(), String> {
    let clean = sanitize_pack_name(name);
    if clean == AVS_STARTER_PACK_NAME {
        return Err("Built-in Alpaca Pack cannot be removed".to_string());
    }
    let dir = root.join(&clean);
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Could not remove pack: {e}"))?;
    }
    Ok(())
}

/// Checks whether a `.zip` archive contains at least one `.avs` file.
pub(crate) fn zip_has_avs(archive_path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(archive_path) else {
        return false;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    for idx in 0..archive.len() {
        if let Ok(entry) = archive.by_index(idx) {
            if !entry.is_dir()
                && entry
                    .name()
                    .is_ok_and(|n| is_avs_file(Path::new(n.as_ref())))
            {
                return true;
            }
        }
    }
    false
}

fn count_avs_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_avs_files(&path);
        } else if is_avs_file(&path) {
            count += 1;
        }
    }
    count
}

fn is_avs_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("avs"))
}

fn is_wanted_avs_pack_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "avs" | "bmp" | "png" | "jpg" | "jpeg" | "gif"
    )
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
        "preset.avs".to_string()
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
    fn seeds_avs_pack_imports_zip_with_zip_slip_protection_and_deletes_pack() {
        let root = alpaca_scratch::folder("desktop-avs-packs");
        let starter = ensure_avs_starter_pack(&root).expect("starter pack");
        assert!(starter.is_dir());
        let packs = list_avs_packs(&root);
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].name, AVS_STARTER_PACK_NAME);
        assert_eq!(packs[0].count, 12);
        assert!(packs[0].built_in);
        assert!(delete_avs_pack(&root, AVS_STARTER_PACK_NAME).is_err());

        let zip_path = root.join("Retro AVS.zip");
        write_zip(
            &zip_path,
            &[
                ("pack/Demo.avs", b"Nullsoft AVS Preset 0.2\x1a\x00"),
                ("pack/tex.bmp", b"BM"),
                ("../escape.avs", b"evil"),
            ],
        );
        assert!(zip_has_avs(&zip_path));
        let (name, dir, count) = import_avs_zip(&root, &zip_path).expect("import zip");
        assert_eq!(name, "Retro AVS");
        assert_eq!(count, 1);
        assert!(dir.join("pack/Demo.avs").is_file());
        assert!(!root.join("escape.avs").exists());

        let single = root.join("solo.avs");
        std::fs::write(&single, b"Nullsoft AVS Preset 0.2\x1a\x00").unwrap();
        let (imp_pack, imp_file) = import_avs_file(&root, &single).expect("import avs");
        assert_eq!(imp_pack, AVS_IMPORTED_PACK_NAME);
        assert!(imp_file.is_file());

        delete_avs_pack(&root, "Retro AVS").expect("delete pack");
        assert!(list_avs_packs(&root).iter().all(|p| p.name != "Retro AVS"));
    }
}
