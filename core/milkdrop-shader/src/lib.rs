// SPDX-License-Identifier: GPL-3.0-or-later

//! Translates `libprojectM` OpenGL 3.3 / GLSL ES 3.00 shader pairs into native Metal Shading
//! Language (MSL) with full uniform & texture binding reflection via `naga`.
//!
//! Used by `vis/metal` so `libprojectM` runs natively on Apple Metal (iOS and macOS) without
//! deprecated OpenGL or ANGLE.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};

use naga::back::msl;
use naga::front::glsl::{Frontend, Options};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Module, ResourceBinding, ShaderStage, TypeInner};
use serde::{Deserialize, Serialize};

/// Uniform category reflected from a linked GLSL shader pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UniformKind {
    /// Numeric scalar, vector, matrix, or array packed in the stage's `std140` uniform buffer.
    Value,
    /// `sampler2D` bound to a texture + sampler slot.
    Sampler2d,
    /// `sampler3D` bound to a 3D texture + sampler slot.
    Sampler3d,
}

/// Reflected uniform entry shared across the vertex and fragment stages of a program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniformSlot {
    /// GLSL uniform name (e.g. `"vertex_transformation"`, `"texture_sampler"`, `"_c0"`).
    pub name: String,
    /// Value or sampler kind.
    pub kind: UniformKind,
    /// Byte offset inside the vertex `[[buffer(0)]]` uniform buffer, if present in vertex stage.
    pub vertex_offset: Option<u32>,
    /// Byte offset inside the fragment `[[buffer(0)]]` uniform buffer, if present in fragment stage.
    pub fragment_offset: Option<u32>,
    /// Byte size in `std140` layout (0 for samplers).
    pub size: u32,
    /// Matrix columns (1 for scalars/vectors).
    pub cols: u8,
    /// Vector/matrix rows (1 for scalars).
    pub rows: u8,
    /// Array length (1 for non-arrays).
    pub array_len: u32,
    /// Array element stride in bytes (0 for non-arrays).
    pub array_stride: u32,
    /// Metal `[[texture(N)]]` / `[[sampler(N)]]` slot in vertex stage, if sampler is used there.
    pub vertex_texture_slot: Option<u32>,
    /// Metal `[[texture(N)]]` / `[[sampler(N)]]` slot in fragment stage, if sampler is used there.
    pub fragment_texture_slot: Option<u32>,
}

/// Reflected vertex input attribute location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VertexAttrSlot {
    /// GLSL `layout(location = N)` index, matching Metal `[[attribute(N)]]`.
    pub location: u32,
    /// True if the GLSL attribute is integer (`int`/`ivec*`/`uint`/`uvec*`).
    pub is_int: bool,
}

/// Result of translating a linked `(vertex, fragment)` GLSL pair into MSL.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledProgram {
    /// Metal Shading Language source for the vertex stage (entry point `"main0"`).
    pub vertex_msl: String,
    /// Metal Shading Language source for the fragment stage (entry point `"main0"`).
    pub fragment_msl: String,
    /// Byte size of the vertex uniform buffer (`[[buffer(0)]]`).
    pub vertex_ubo_size: u32,
    /// Byte size of the fragment uniform buffer (`[[buffer(0)]]`).
    pub fragment_ubo_size: u32,
    /// Byte offset of `_alpaca_y_flip` in the vertex uniform buffer (`-1.0` for FBOs, `+1.0` for screen).
    pub y_flip_offset: Option<u32>,
    /// Uniform reflection table (indexed sequentially as GL uniform locations `0..len`).
    pub uniforms: Vec<UniformSlot>,
    /// Vertex shader input attributes.
    pub vertex_attributes: Vec<VertexAttrSlot>,
}

#[derive(Debug, Clone)]
struct SamplerDecl {
    name: String,
    kind: UniformKind,
    tex_binding: u32,
    smp_binding: u32,
    slot: u32,
}

#[derive(Debug, Clone)]
struct PreprocessedStage {
    glsl450: String,
    samplers: Vec<SamplerDecl>,
    has_ubo: bool,
}

/// Compiles a linked `libprojectM` `(vertex_glsl, fragment_glsl)` program into MSL + reflection.
///
/// # Errors
/// Returns a diagnostic message if GLSL parsing, Naga validation, or MSL code generation fails.
pub fn compile_program(vert_glsl: &str, frag_glsl: &str) -> Result<CompiledProgram, String> {
    let mut varying_locs = HashMap::new();
    let vert_prep = preprocess_stage(vert_glsl, ShaderStage::Vertex, &mut varying_locs);
    let frag_prep = preprocess_stage(frag_glsl, ShaderStage::Fragment, &mut varying_locs);

    let (vert_module, vert_msl) = translate_stage(&vert_prep, ShaderStage::Vertex)?;
    let (frag_module, frag_msl) = translate_stage(&frag_prep, ShaderStage::Fragment)?;

    let (vertex_ubo_size, vert_members) = reflect_ubo(&vert_module);
    let (fragment_ubo_size, frag_members) = reflect_ubo(&frag_module);
    let y_flip_offset = vert_members.get("_alpaca_y_flip").map(|m| m.offset);

    let mut by_name: BTreeMap<String, UniformSlot> = BTreeMap::new();

    for (name, m) in &vert_members {
        if name == "_alpaca_y_flip" {
            continue;
        }
        by_name.insert(
            name.clone(),
            UniformSlot {
                name: name.clone(),
                kind: UniformKind::Value,
                vertex_offset: Some(m.offset),
                fragment_offset: None,
                size: m.size,
                cols: m.cols,
                rows: m.rows,
                array_len: m.array_len,
                array_stride: m.array_stride,
                vertex_texture_slot: None,
                fragment_texture_slot: None,
            },
        );
    }

    for (name, m) in &frag_members {
        by_name
            .entry(name.clone())
            .and_modify(|slot| slot.fragment_offset = Some(m.offset))
            .or_insert_with(|| UniformSlot {
                name: name.clone(),
                kind: UniformKind::Value,
                vertex_offset: None,
                fragment_offset: Some(m.offset),
                size: m.size,
                cols: m.cols,
                rows: m.rows,
                array_len: m.array_len,
                array_stride: m.array_stride,
                vertex_texture_slot: None,
                fragment_texture_slot: None,
            });
    }

    for s in &vert_prep.samplers {
        by_name
            .entry(s.name.clone())
            .and_modify(|slot| slot.vertex_texture_slot = Some(s.slot))
            .or_insert_with(|| UniformSlot {
                name: s.name.clone(),
                kind: s.kind,
                vertex_offset: None,
                fragment_offset: None,
                size: 0,
                cols: 1,
                rows: 1,
                array_len: 1,
                array_stride: 0,
                vertex_texture_slot: Some(s.slot),
                fragment_texture_slot: None,
            });
    }

    for s in &frag_prep.samplers {
        by_name
            .entry(s.name.clone())
            .and_modify(|slot| slot.fragment_texture_slot = Some(s.slot))
            .or_insert_with(|| UniformSlot {
                name: s.name.clone(),
                kind: s.kind,
                vertex_offset: None,
                fragment_offset: None,
                size: 0,
                cols: 1,
                rows: 1,
                array_len: 1,
                array_stride: 0,
                vertex_texture_slot: None,
                fragment_texture_slot: Some(s.slot),
            });
    }

    let vertex_attributes = reflect_vertex_attrs(&vert_module);

    Ok(CompiledProgram {
        vertex_msl: vert_msl,
        fragment_msl: frag_msl,
        vertex_ubo_size,
        fragment_ubo_size,
        y_flip_offset,
        uniforms: by_name.into_values().collect(),
        vertex_attributes,
    })
}

fn translate_stage(
    prep: &PreprocessedStage,
    stage: ShaderStage,
) -> Result<(Module, String), String> {
    let mut frontend = Frontend::default();
    let module = frontend
        .parse(&Options::from(stage), &prep.glsl450)
        .map_err(|err| format!("GLSL parse ({stage:?}): {err:?}\n---\n{}", prep.glsl450))?;

    let info = Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .map_err(|err| format!("Naga validate ({stage:?}): {err:?}"))?;

    let mut binding_map = msl::BindingMap::default();
    if prep.has_ubo {
        binding_map.insert(
            ResourceBinding {
                group: 0,
                binding: 0,
            },
            msl::BindTarget {
                buffer: Some(0),
                ..Default::default()
            },
        );
    }
    for s in &prep.samplers {
        binding_map.insert(
            ResourceBinding {
                group: 0,
                binding: s.tex_binding,
            },
            msl::BindTarget {
                texture: Some(s.slot as u8),
                ..Default::default()
            },
        );
        binding_map.insert(
            ResourceBinding {
                group: 0,
                binding: s.smp_binding,
            },
            msl::BindTarget {
                sampler: Some(msl::BindSamplerTarget::Resource(s.slot as u8)),
                ..Default::default()
            },
        );
    }

    let mut per_entry = BTreeMap::new();
    per_entry.insert(
        "main".to_string(),
        msl::EntryPointResources {
            resources: binding_map,
            ..Default::default()
        },
    );

    let options = msl::Options {
        lang_version: (2, 4),
        per_entry_point_map: per_entry,
        fake_missing_bindings: false,
        ..Default::default()
    };
    let pipeline_options = msl::PipelineOptions::default();

    let (mut msl_source, translation_info) =
        msl::write_string(&module, &info, &options, &pipeline_options)
            .map_err(|err| format!("MSL emit ({stage:?}): {err:?}"))?;

    // Ensure the Metal entry point is always predictably named `main0`.
    if let Some(Ok(actual_name)) = translation_info.entry_point_names.first() {
        if actual_name != "main0" {
            msl_source = msl_source.replace(actual_name, "main0");
        }
    }

    Ok((module, msl_source))
}

#[derive(Debug, Clone)]
struct UboMemberInfo {
    offset: u32,
    size: u32,
    cols: u8,
    rows: u8,
    array_len: u32,
    array_stride: u32,
}

fn reflect_ubo(module: &Module) -> (u32, HashMap<String, UboMemberInfo>) {
    let mut members_out = HashMap::new();
    let mut total_span = 0u32;

    for (_, gv) in module.global_variables.iter() {
        if gv.binding
            == Some(ResourceBinding {
                group: 0,
                binding: 0,
            })
        {
            if let TypeInner::Struct { members, span } = &module.types[gv.ty].inner {
                total_span = *span;
                for m in members {
                    let Some(name) = m.name.clone() else {
                        continue;
                    };
                    let (size, cols, rows, array_len, array_stride) =
                        describe_type(module, &module.types[m.ty].inner);
                    members_out.insert(
                        name,
                        UboMemberInfo {
                            offset: m.offset,
                            size,
                            cols,
                            rows,
                            array_len,
                            array_stride,
                        },
                    );
                }
            }
        }
    }

    (total_span, members_out)
}

fn describe_type(module: &Module, inner: &TypeInner) -> (u32, u8, u8, u32, u32) {
    match inner {
        TypeInner::Scalar(s) => (u32::from(s.width), 1, 1, 1, 0),
        TypeInner::Vector { size, scalar } => {
            let rows = *size as u8;
            (u32::from(rows) * u32::from(scalar.width), 1, rows, 1, 0)
        }
        TypeInner::Matrix {
            columns,
            rows,
            scalar,
        } => {
            let cols = *columns as u8;
            let r = *rows as u8;
            let col_stride = if r == 3 {
                16
            } else {
                u32::from(r) * u32::from(scalar.width)
            };
            (u32::from(cols) * col_stride, cols, r, 1, 0)
        }
        TypeInner::Array { base, size, stride } => {
            let count = match size {
                naga::ArraySize::Constant(n) => n.get(),
                _ => 1,
            };
            let (_, cols, rows, _, _) = describe_type(module, &module.types[*base].inner);
            (count * *stride, cols, rows, count, *stride)
        }
        _ => (0, 1, 1, 1, 0),
    }
}

fn reflect_vertex_attrs(module: &Module) -> Vec<VertexAttrSlot> {
    let mut attrs = Vec::new();
    let Some(ep) = module
        .entry_points
        .iter()
        .find(|e| e.stage == ShaderStage::Vertex)
    else {
        return attrs;
    };
    for arg in &ep.function.arguments {
        if let Some(naga::Binding::Location { location, .. }) = arg.binding {
            let is_int = matches!(
                module.types[arg.ty].inner,
                TypeInner::Scalar(naga::Scalar {
                    kind: naga::ScalarKind::Sint | naga::ScalarKind::Uint,
                    ..
                }) | TypeInner::Vector {
                    scalar: naga::Scalar {
                        kind: naga::ScalarKind::Sint | naga::ScalarKind::Uint,
                        ..
                    },
                    ..
                }
            );
            attrs.push(VertexAttrSlot { location, is_int });
        }
    }
    attrs.sort_by_key(|a| a.location);
    attrs
}

fn preprocess_stage(
    raw: &str,
    stage: ShaderStage,
    varying_locs: &mut HashMap<String, u32>,
) -> PreprocessedStage {
    let mut ubo_decls: Vec<String> = Vec::new();
    let mut samplers: Vec<SamplerDecl> = Vec::new();
    let mut body_lines: Vec<String> = Vec::new();
    let mut next_sampler_binding = 1u32;
    let mut next_sampler_slot = 0u32;
    let mut next_frag_out_loc = 0u32;
    let mut brace_depth = 0i32;

    if stage == ShaderStage::Vertex {
        ubo_decls.push("    float _alpaca_y_flip;".to_string());
    }

    for line in raw.lines() {
        let trimmed = line.trim();
        let code_only = strip_line_comment(trimmed).trim();

        if brace_depth == 0 {
            if code_only.starts_with("#version")
                || code_only.starts_with("#extension")
                || code_only.starts_with("precision ")
            {
                continue;
            }
            if let Some(handled) = try_handle_uniform(
                code_only,
                &mut ubo_decls,
                &mut samplers,
                &mut next_sampler_binding,
                &mut next_sampler_slot,
            ) {
                if !handled.is_empty() {
                    body_lines.push(handled);
                }
                continue;
            }
            if let Some(rewritten) =
                try_rewrite_io(code_only, stage, varying_locs, &mut next_frag_out_loc)
            {
                body_lines.push(rewritten);
                continue;
            }
        }

        brace_depth += count_braces(code_only);
        body_lines.push(line.to_string());
    }

    let mut body = body_lines.join("\n");
    if stage == ShaderStage::Vertex {
        body = rewrite_vertex_texture_to_lod(&body);
        body = wrap_vertex_main(&body);
    }

    let mut out = String::from("#version 450\n");
    let has_ubo = !ubo_decls.is_empty();
    if has_ubo {
        out.push_str("layout(std140, set = 0, binding = 0) uniform _AlpacaUniforms {\n");
        for decl in &ubo_decls {
            out.push_str(decl);
            out.push('\n');
        }
        out.push_str("};\n");
    }
    out.push_str(&body);
    out.push('\n');

    PreprocessedStage {
        glsl450: out,
        samplers,
        has_ubo,
    }
}

fn strip_line_comment(s: &str) -> &str {
    s.split("//").next().unwrap_or(s)
}

fn count_braces(code: &str) -> i32 {
    let mut d = 0i32;
    for b in code.bytes() {
        match b {
            b'{' => d += 1,
            b'}' => d -= 1,
            _ => {}
        }
    }
    d
}

fn try_handle_uniform(
    code: &str,
    ubo_decls: &mut Vec<String>,
    samplers: &mut Vec<SamplerDecl>,
    next_binding: &mut u32,
    next_slot: &mut u32,
) -> Option<String> {
    if !code.starts_with("uniform ") || !code.ends_with(';') || code.contains('{') {
        return None;
    }
    let rest = code.strip_prefix("uniform ")?.trim();
    let without_semi = rest.strip_suffix(';')?.trim();
    let mut tokens: Vec<&str> = without_semi.split_whitespace().collect();
    // Drop optional precision qualifier (lowp / mediump / highp).
    if tokens
        .first()
        .is_some_and(|t| matches!(*t, "lowp" | "mediump" | "highp"))
    {
        tokens.remove(0);
    }
    if tokens.len() < 2 {
        return None;
    }
    let ty = tokens[0];
    let names_part = tokens[1..].join(" ");

    if ty == "sampler2D" || ty == "sampler3D" {
        let (kind, tex_ty) = if ty == "sampler3D" {
            (UniformKind::Sampler3d, "texture3D")
        } else {
            (UniformKind::Sampler2d, "texture2D")
        };
        let mut lines = Vec::new();
        for decl in names_part.split(',') {
            let name = decl.trim();
            if name.is_empty() {
                continue;
            }
            let tex_binding = *next_binding;
            let smp_binding = tex_binding + 1;
            *next_binding += 2;
            let slot = *next_slot;
            *next_slot += 1;
            samplers.push(SamplerDecl {
                name: name.to_string(),
                kind,
                tex_binding,
                smp_binding,
                slot,
            });
            lines.push(format!(
                "layout(set = 0, binding = {tex_binding}) uniform {tex_ty} _alpaca_tex_{name};\n\
                 layout(set = 0, binding = {smp_binding}) uniform sampler _alpaca_smp_{name};\n\
                 #define {name} {ty}(_alpaca_tex_{name}, _alpaca_smp_{name})"
            ));
        }
        return Some(lines.join("\n"));
    }

    for decl in names_part.split(',') {
        let d = decl.split('=').next().unwrap_or(decl).trim();
        if !d.is_empty() {
            ubo_decls.push(format!("    {ty} {d};"));
        }
    }
    Some(String::new())
}

fn try_rewrite_io(
    code: &str,
    stage: ShaderStage,
    varying_locs: &mut HashMap<String, u32>,
    next_frag_out_loc: &mut u32,
) -> Option<String> {
    if code.starts_with("layout(") || !code.ends_with(';') || code.contains('(') {
        return None;
    }
    let without_semi = code.strip_suffix(';')?.trim();
    let tokens: Vec<&str> = without_semi.split_whitespace().collect();
    if tokens.len() < 3 {
        return None;
    }

    let mut idx = 0usize;
    let mut interp = String::new();
    while idx < tokens.len()
        && matches!(
            tokens[idx],
            "flat" | "smooth" | "noperspective" | "centroid" | "lowp" | "mediump" | "highp"
        )
    {
        if !interp.is_empty() {
            interp.push(' ');
        }
        interp.push_str(tokens[idx]);
        idx += 1;
    }
    if idx + 2 >= tokens.len() {
        return None;
    }
    let dir = tokens[idx];
    if dir != "in" && dir != "out" {
        return None;
    }
    let rest_after_dir = &tokens[idx + 1..];
    let name_raw = *rest_after_dir.last()?;
    let base_name = name_raw.split('[').next().unwrap_or(name_raw);
    let prefix = if interp.is_empty() {
        String::new()
    } else {
        format!("{interp} ")
    };

    match (stage, dir) {
        (ShaderStage::Vertex, "out") => {
            let next_id = varying_locs.len() as u32;
            let loc = *varying_locs.entry(base_name.to_string()).or_insert(next_id);
            Some(format!(
                "layout(location = {loc}) {prefix}out {};",
                rest_after_dir.join(" ")
            ))
        }
        (ShaderStage::Fragment, "in") => {
            let next_id = varying_locs.len() as u32;
            let loc = *varying_locs.entry(base_name.to_string()).or_insert(next_id);
            Some(format!(
                "layout(location = {loc}) {prefix}in {};",
                rest_after_dir.join(" ")
            ))
        }
        (ShaderStage::Fragment, "out") => {
            let loc = *next_frag_out_loc;
            *next_frag_out_loc += 1;
            Some(format!(
                "layout(location = {loc}) {prefix}out {};",
                rest_after_dir.join(" ")
            ))
        }
        _ => None,
    }
}

fn rewrite_vertex_texture_to_lod(src: &str) -> String {
    // Vertex shaders have no implicit screen-space derivatives in Vulkan/Metal;
    // rewrite 2-argument `texture(s, uv)` calls to `textureLod(s, uv, 0.0)`.
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 32);
    let mut i = 0usize;
    while i < bytes.len() {
        if src[i..].starts_with("texture")
            && (i == 0 || !is_ident_char(bytes[i - 1]))
            && i + 7 < bytes.len()
            && !is_ident_char(bytes[i + 7])
        {
            let mut j = i + 7;
            while j < bytes.len() && is_ws(bytes[j]) {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'(' {
                let mut depth = 0i32;
                let mut k = j;
                let mut commas = 0usize;
                let mut close = None;
                while k < bytes.len() {
                    match bytes[k] {
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                close = Some(k);
                                break;
                            }
                        }
                        b',' if depth == 1 => commas += 1,
                        _ => {}
                    }
                    k += 1;
                }
                if let Some(end_paren) = close {
                    if commas == 1 {
                        out.push_str("textureLod");
                        out.push_str(&src[j..end_paren]);
                        out.push_str(", 0.0)");
                        i = end_paren + 1;
                        continue;
                    }
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn wrap_vertex_main(src: &str) -> String {
    // Replace `void main(` or `void main (` with `void _alpaca_orig_main(` and invoke it from main().
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut found = None;
    while i + 9 <= bytes.len() {
        if src[i..].starts_with("void")
            && (i == 0 || !is_ident_char(bytes[i - 1]))
            && is_ws(bytes[i + 4])
        {
            let mut j = i + 4;
            while j < bytes.len() && is_ws(bytes[j]) {
                j += 1;
            }
            if src[j..].starts_with("main") {
                let mut k = j + 4;
                while k < bytes.len() && is_ws(bytes[k]) {
                    k += 1;
                }
                if k < bytes.len() && bytes[k] == b'(' {
                    found = Some((j, j + 4));
                    break;
                }
            }
        }
        i += 1;
    }

    if let Some((start, end)) = found {
        let mut out = String::with_capacity(src.len() + 96);
        out.push_str(&src[..start]);
        out.push_str("_alpaca_orig_main");
        out.push_str(&src[end..]);
        out.push_str(
            "\nvoid main() {\n    _alpaca_orig_main();\n    gl_Position.y *= _alpaca_y_flip;\n}\n",
        );
        out
    } else {
        src.to_string()
    }
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADERS_DIR: &str = "../../third_party/projectm/src/libprojectM/MilkdropPreset/Shaders";
    const TRANS_DIR: &str = "../../third_party/projectm/src/libprojectM/Renderer/TransitionShaders";

    fn read_shader(dir: &str, name: &str) -> String {
        let path = format!("{}/{dir}/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
    }

    #[test]
    fn compiles_all_builtin_projectm_shader_pairs() {
        let pairs = [
            (
                "PresetWarpVertexShaderGlsl330.vert",
                "PresetWarpFragmentShaderGlsl330.frag",
            ),
            (
                "UntexturedDrawVertexShaderGlsl330.vert",
                "UntexturedDrawFragmentShaderGlsl330.frag",
            ),
            (
                "TexturedDrawVertexShaderGlsl330.vert",
                "TexturedDrawFragmentShaderGlsl330.frag",
            ),
            (
                "BlurVertexShaderGlsl330.vert",
                "Blur1FragmentShaderGlsl330.frag",
            ),
            (
                "BlurVertexShaderGlsl330.vert",
                "Blur2FragmentShaderGlsl330.frag",
            ),
            (
                "PresetMotionVectorsVertexShaderGlsl330.vert",
                "UntexturedDrawFragmentShaderGlsl330.frag",
            ),
        ];

        for (v_file, f_file) in pairs {
            let v_src = read_shader(SHADERS_DIR, v_file);
            let f_src = read_shader(SHADERS_DIR, f_file);
            let compiled = compile_program(&v_src, &f_src)
                .unwrap_or_else(|e| panic!("failed {v_file} + {f_file}:\n{e}"));
            assert!(
                compiled.vertex_msl.contains("vertex "),
                "{v_file} missing vertex fn"
            );
            assert!(
                compiled.fragment_msl.contains("fragment "),
                "{f_file} missing fragment fn"
            );
            assert!(
                compiled.y_flip_offset.is_some(),
                "{v_file} missing _alpaca_y_flip"
            );
        }
    }

    #[test]
    fn compiles_all_builtin_transition_shaders() {
        let vert = read_shader(TRANS_DIR, "TransitionVertexShaderGlsl330.vert");
        let header = read_shader(TRANS_DIR, "TransitionShaderHeaderGlsl330.frag");
        let main = read_shader(TRANS_DIR, "TransitionShaderMainGlsl330.frag");
        let transitions = [
            "TransitionShaderBuiltInCircleGlsl330.frag",
            "TransitionShaderBuiltInPlasmaGlsl330.frag",
            "TransitionShaderBuiltInSimpleBlendGlsl330.frag",
            "TransitionShaderBuiltInSweepGlsl330.frag",
            "TransitionShaderBuiltInWarpGlsl330.frag",
            "TransitionShaderBuiltInZoomBlurGlsl330.frag",
        ];

        for t in transitions {
            let body = read_shader(TRANS_DIR, t);
            let frag = format!("{header}\n{body}\n{main}");
            let compiled = compile_program(&vert, &frag)
                .unwrap_or_else(|e| panic!("failed transition {t}:\n{e}"));
            assert!(compiled.fragment_msl.contains("fragment "));
            assert!(compiled.uniforms.iter().any(|u| u.name == "iChannel0"));
            assert!(compiled.uniforms.iter().any(|u| u.name == "iResolution"));
        }
    }

    #[test]
    fn compiles_hlslparser_style_milkdrop_warp_shader() {
        let vert = read_shader(SHADERS_DIR, "PresetWarpVertexShaderGlsl330.vert");
        let frag = r"
#version 330
precision mediump float;
in vec4 frag_COLOR;
in vec4 frag_TEXCOORD0;
in vec2 frag_TEXCOORD1;
layout(location = 0) out vec4 _fragColor;
layout(location = 1) out vec2 _texCoords;
uniform sampler2D sampler_main;
uniform sampler3D sampler_noisevol_lq;
uniform vec4 _c0, _c1, _c2;
uniform mat3x4 rot_s1;
void main() {
    vec2 uv = frag_TEXCOORD0.xy;
    vec3 n = texture(sampler_noisevol_lq, vec3(uv, _c0.x)).xyz;
    vec3 c = texture(sampler_main, uv + n.xy * 0.01).xyz * frag_COLOR.xyz;
    vec3 r = (vec4(c, 1.0) * rot_s1).xyz;
    _fragColor = vec4(r, 1.0);
    _texCoords = uv;
}
";
        let compiled = compile_program(&vert, frag).expect("compile milkdrop warp shader");
        assert!(compiled.vertex_msl.contains("[[buffer(0)]]"));
        assert!(compiled.fragment_msl.contains("[[buffer(0)]]"));
        assert!(compiled.fragment_msl.contains("[[texture(0)]]"));
        assert!(compiled.fragment_msl.contains("[[sampler(0)]]"));
        assert!(compiled
            .uniforms
            .iter()
            .any(|u| u.name == "rot_s1" && u.cols == 3 && u.rows == 4));
        assert!(compiled
            .uniforms
            .iter()
            .any(|u| u.name == "sampler_noisevol_lq" && u.kind == UniformKind::Sampler3d));
    }
}
