// SPDX-License-Identifier: GPL-3.0-or-later

//! Compiles `projectm-eval` (MIT) and `csrc/avs_eel.c` into a static library with every
//! global symbol prefixed by `alpaca_avs_` so linking alongside `libprojectM` never collides.
//! Never runs `flex` or `bison`: upstream ships pre-generated `Scanner.c` and `Compiler.c`.

use std::path::{Path, PathBuf};

const UPSTREAM_FILES: &[&str] = &[
    "CompileContext.c",
    "Compiler.c",
    "CompilerFunctions.c",
    "ExpressionTree.c",
    "MemoryBuffer.c",
    "Scanner.c",
    "TreeFunctions.c",
    "TreeVariables.c",
    "api/projectm-eval.c",
];

fn configure_common(build: &mut cc::Build, eval_root: &Path, eval_src: &Path, prefix: &Path) {
    build
        .include(eval_root)
        .include(eval_src)
        .include(eval_src.join("api"))
        .define("PRJM_F_SIZE", "8");

    let compiler = build.get_compiler();
    if compiler.is_like_msvc() {
        build.define("_CRT_NONSTDC_NO_DEPRECATE", None);
        build.define("_CRT_SECURE_NO_WARNINGS", None);
        build.flag(format!("/FI{}", prefix.display()));
    } else {
        build.flag("-include");
        build.flag(prefix.as_os_str());
    }
}

fn main() {
    let manifest_dir = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );
    let eval_root =
        manifest_dir.join("../../apps/android/visualizer/avs/third_party/projectm-eval");
    let eval_src = eval_root.join("projectm-eval");
    let csrc = manifest_dir.join("csrc");
    let prefix_header = csrc.join("avs_eval_prefix.h");

    assert!(
        eval_src.join("api/projectm-eval.h").is_file(),
        "projectm-eval submodule is missing at {}. Run: \
         git submodule update --init apps/android/visualizer/avs/third_party/projectm-eval",
        eval_root.display()
    );

    println!(
        "cargo:rerun-if-changed={}",
        csrc.join("avs_eel.c").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        csrc.join("avs_eel.h").display()
    );
    println!("cargo:rerun-if-changed={}", prefix_header.display());
    println!(
        "cargo:rerun-if-changed={}",
        eval_src.join("api/projectm-eval.h").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        eval_src.join("CompilerTypes.h").display()
    );

    let mut upstream = cc::Build::new();
    configure_common(&mut upstream, &eval_root, &eval_src, &prefix_header);
    upstream.warnings(false);
    for rel in UPSTREAM_FILES {
        let path = eval_src.join(rel);
        println!("cargo:rerun-if-changed={}", path.display());
        upstream.file(path);
    }
    upstream.compile("alpaca_avs_projectm_eval");

    let mut shim = cc::Build::new();
    configure_common(&mut shim, &eval_root, &eval_src, &prefix_header);
    shim.include(&csrc)
        .warnings(true)
        .file(csrc.join("avs_eel.c"))
        .compile("alpaca_avs_eel_shim");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if matches!(target_os.as_str(), "linux" | "android") {
        println!("cargo:rustc-link-lib=m");
    }
}
