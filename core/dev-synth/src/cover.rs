// SPDX-License-Identifier: GPL-3.0-or-later

//! Procedural 128×128 PNG album cover generator (zero external dependencies).

use crate::songs::CoverTheme;

const SIZE: usize = 128;

/// Renders a valid 128×128 24-bit RGB PNG for `theme`.
pub(crate) fn render_cover_png(theme: CoverTheme) -> Vec<u8> {
    let mut rgb = vec![0u8; SIZE * SIZE * 3];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = x as f32 / (SIZE - 1) as f32;
            let v = y as f32 / (SIZE - 1) as f32;
            let (r, g, b) = sample_pixel(theme, x, y, u, v);
            let idx = (y * SIZE + x) * 3;
            rgb[idx] = to_u8(r);
            rgb[idx + 1] = to_u8(g);
            rgb[idx + 2] = to_u8(b);
        }
    }
    encode_png_rgb(SIZE as u32, SIZE as u32, &rgb)
}

fn sample_pixel(theme: CoverTheme, x: usize, y: usize, u: f32, v: f32) -> (f32, f32, f32) {
    match theme {
        CoverTheme::Synthwave => pixel_synthwave(u, v),
        CoverTheme::LoFi => pixel_lofi(x, y, u, v),
        CoverTheme::Chiptune => pixel_chiptune(x, y),
        CoverTheme::Electronic => pixel_electronic(u, v),
        CoverTheme::Ambient => pixel_ambient(u, v),
    }
}

fn pixel_synthwave(u: f32, v: f32) -> (f32, f32, f32) {
    let horizon = 0.62;
    if v < horizon {
        // Dusk gradient: deep violet -> hot magenta -> warm orange
        let t = v / horizon;
        let mut col = lerp3((0.08, 0.03, 0.22), (0.68, 0.12, 0.45), t.powf(1.2));
        col = lerp3(col, (0.98, 0.46, 0.18), (t - 0.55).max(0.0) / 0.45);
        // Retro sliced sun
        let dx = u - 0.5;
        let dy = v - 0.40;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist < 0.22 {
            let sun_t = ((v - 0.18) / 0.44).clamp(0.0, 1.0);
            let stripe = (v * 42.0).fract();
            let cut = v > 0.36 && stripe < (sun_t - 0.30).max(0.0) * 0.58;
            if !cut {
                col = lerp3((1.0, 0.94, 0.40), (1.0, 0.22, 0.42), sun_t);
            }
        } else if dist < 0.30 {
            let glow = ((0.30 - dist) / 0.08).powf(2.0) * 0.35;
            col = (col.0 + glow, col.1 + glow * 0.3, col.2 + glow * 0.4);
        }
        col
    } else {
        // Neon cyan perspective grid
        let depth = (v - horizon).max(0.008);
        let z = 0.14 / depth;
        let gx = (u - 0.5) * z * 2.2;
        let line_x = (gx.fract().abs()).min(1.0 - gx.fract().abs());
        let line_z = (z.fract().abs()).min(1.0 - z.fract().abs());
        let grid_hit = line_x < 0.055 || line_z < 0.065;
        let fade = (depth / (1.0 - horizon)).clamp(0.0, 1.0);
        let base = lerp3((0.20, 0.04, 0.30), (0.04, 0.02, 0.12), fade);
        if grid_hit {
            lerp3((1.0, 0.35, 0.85), (0.12, 0.92, 0.98), fade)
        } else {
            base
        }
    }
}

fn pixel_lofi(x: usize, y: usize, u: f32, v: f32) -> (f32, f32, f32) {
    // Warm rainy night amber/indigo backdrop
    let mut col = lerp3((0.11, 0.08, 0.18), (0.58, 0.30, 0.22), v * 0.85 + u * 0.15);
    // Warm vinyl record disk
    let dx = u - 0.5;
    let dy = v - 0.52;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < 0.36 {
        let groove = ((dist * 110.0).sin() * 0.5 + 0.5) * 0.04;
        let sheen = ((dx * 0.7 - dy * 0.7).abs() * 2.5).min(1.0);
        col = (
            0.09 + groove + (1.0 - sheen) * 0.07,
            0.08 + groove + (1.0 - sheen) * 0.05,
            0.10 + groove + (1.0 - sheen) * 0.06,
        );
        if dist < 0.14 {
            col = lerp3((0.96, 0.68, 0.32), (0.86, 0.36, 0.24), f32::midpoint(u, v));
        }
        if dist < 0.025 {
            col = (0.12, 0.09, 0.12);
        }
    }
    // Subtle diagonal rain streaks
    let hash = ((x.wrapping_mul(37) ^ y.wrapping_mul(17)) & 255) as f32 / 255.0;
    let streak = ((u * 26.0 + v * 6.0).fract() - 0.5).abs();
    if streak < 0.028 && ((v * 9.0 + u * 3.0).fract() < 0.25) {
        col = lerp3(col, (0.98, 0.88, 0.76), 0.22);
    }
    let grain = (hash - 0.5) * 0.03;
    (col.0 + grain, col.1 + grain, col.2 + grain)
}

fn pixel_chiptune(x: usize, y: usize) -> (f32, f32, f32) {
    // Chunky 4×4 pixel-art space scene
    let px = x / 4;
    let py = y / 4;
    let mut col = lerp3((0.04, 0.05, 0.18), (0.14, 0.06, 0.30), py as f32 / 31.0);
    // Deterministic pixel stars
    let h = px.wrapping_mul(73) ^ py.wrapping_mul(151) ^ (px + py).wrapping_mul(29);
    if h.is_multiple_of(31) {
        col = (0.98, 0.96, 0.70);
    } else if h.is_multiple_of(47) {
        col = (0.45, 0.92, 1.0);
    }
    // Pixelated ringed planet
    let dx = px as f32 - 15.5;
    let dy = py as f32 - 15.5;
    let d = (dx * dx + dy * dy).sqrt();
    let ring = ((dx * 0.45 + dy * 0.85).abs() < 1.3) && d > 7.2 && d < 12.6;
    if d < 7.0 {
        let shade = ((dx + dy) / 14.0 + 0.5).clamp(0.0, 1.0);
        let band = f32::from(u8::from((py + (px / 4)).is_multiple_of(3)));
        col = lerp3(
            (0.22, 0.92, 0.68),
            (0.14, 0.42, 0.86),
            (shade + band * 0.25).min(1.0),
        );
    }
    if ring && (dy > -1.0 || d >= 7.0) {
        col = (1.0, 0.78, 0.24);
    }
    // Crisp retro pixel border
    if px == 1 || px == 30 || py == 1 || py == 30 {
        col = (0.98, 0.32, 0.64);
    }
    col
}

fn pixel_electronic(u: f32, v: f32) -> (f32, f32, f32) {
    let dx = u - 0.5;
    let dy = v - 0.5;
    let r = (dx * dx + dy * dy).sqrt();
    let mut col = lerp3((0.03, 0.06, 0.14), (0.04, 0.16, 0.24), 1.0 - r * 1.4);
    // Concentric resonant pulse rings
    let wave = (r * 38.0).sin() * 0.5 + 0.5;
    let ring = wave.powf(7.0) * (1.0 - r * 1.35).max(0.0);
    col = (
        col.0 + ring * 0.12,
        col.1 + ring * 0.85,
        col.2 + ring * 0.98,
    );
    // Sharp rotated diamond core
    let diamond = dx.abs() + dy.abs();
    if (diamond - 0.22).abs() < 0.015 {
        col = (0.40, 0.98, 0.92);
    } else if diamond < 0.08 {
        col = lerp3((0.96, 0.98, 1.0), (0.20, 0.85, 0.96), diamond / 0.08);
    }
    col
}

fn pixel_ambient(u: f32, v: f32) -> (f32, f32, f32) {
    let water = 0.68;
    let mountain = |x: f32| -> f32 {
        let p1 = 0.22 * (1.0 - ((x - 0.32).abs() * 3.6).min(1.0));
        let p2 = 0.28 * (1.0 - ((x - 0.66).abs() * 3.1).min(1.0));
        water - p1.max(p2)
    };
    let sky = |su: f32, sv: f32| -> (f32, f32, f32) {
        let mut c = lerp3((0.05, 0.09, 0.18), (0.14, 0.28, 0.36), sv / water);
        // Shimmering aurora ribbon
        let ribbon = 0.24 + 0.08 * (su * 7.2).sin() + 0.04 * (su * 13.0).cos();
        let d = (sv - ribbon).abs();
        let glow = (1.0 - (d / 0.16).min(1.0)).powf(2.0);
        c = (
            c.0 + glow * 0.18,
            c.1 + glow * 0.72 * (0.6 + 0.4 * (su * 5.0).sin()),
            c.2 + glow * 0.56,
        );
        c
    };
    if v < water {
        let ridge = mountain(u);
        if v >= ridge {
            lerp3((0.10, 0.14, 0.22), (0.05, 0.08, 0.14), (v - ridge) / 0.28)
        } else {
            sky(u, v)
        }
    } else {
        // Mirrored water reflection with gentle ripples
        let mirror_v = (water - (v - water) * 1.4).max(0.0);
        let ripple = ((v * 70.0).sin() * 0.012).clamp(-0.02, 0.02);
        let reflected = sky((u + ripple).clamp(0.0, 1.0), mirror_v);
        lerp3(reflected, (0.04, 0.08, 0.15), 0.42)
    }
}

fn lerp3(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    let t = t.clamp(0.0, 1.0);
    (
        a.0 + (b.0 - a.0) * t,
        a.1 + (b.1 - a.1) * t,
        a.2 + (b.2 - a.2) * t,
    )
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Minimal standards-compliant 24-bit RGB PNG encoder using uncompressed zlib store blocks.
fn encode_png_rgb(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row_bytes = width as usize * 3;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0); // filter type 0 (None)
        raw.extend_from_slice(&rgb[y * row_bytes..(y + 1) * row_bytes]);
    }
    let zlib = zlib_store(&raw);

    let mut out = Vec::with_capacity(zlib.len() + 64);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 2; // color type: Truecolor RGB
    write_chunk(&mut out, *b"IHDR", &ihdr);
    write_chunk(&mut out, *b"IDAT", &zlib);
    write_chunk(&mut out, *b"IEND", &[]);
    out
}

fn zlib_store(data: &[u8]) -> Vec<u8> {
    const MAX_BLOCK: usize = 65_535;
    let mut out = Vec::with_capacity(data.len() + 32);
    out.extend_from_slice(&[0x78, 0x01]); // CMF/FLG (deflate, no preset dict)
    let mut pos = 0;
    while pos < data.len() {
        let len = (data.len() - pos).min(MAX_BLOCK);
        let is_final = pos + len == data.len();
        out.push(u8::from(is_final));
        let len16 = len as u16;
        out.extend_from_slice(&len16.to_le_bytes());
        out.extend_from_slice(&(!len16).to_le_bytes());
        out.extend_from_slice(&data[pos..pos + len]);
        pos += len;
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn write_chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let mut crc = crc32_update(0xFFFF_FFFF, &kind);
    crc = crc32_update(crc, data) ^ 0xFFFF_FFFF;
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}
