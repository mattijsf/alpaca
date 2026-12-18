// SPDX-License-Identifier: GPL-3.0-or-later

//! Build with the exact Studio and Walkit artifacts selected by maki.py.
use std::{env, fs, path::Path};
use walkit::maki::{parser::parse, program::op};
use walkit_studio::maki_compiler::compile_maki;

// Walkit also accepts some bytecode that native gen_ff rejects. Check a tiny event
// and an intentional return with the very same compiler that builds the skin.
fn check_compiler() {
    let source = r#"Function int f() { return 7; }
        System.onKeyDown(String key) { if (key == "a") return; f(); }
        System.onPlay() {}"#;
    let bytes = compile_maki(source).expect("compile MAKI probe");
    let probe = parse(&bytes, "probe").expect("parse MAKI probe");
    let mut offset = 12 + 16 * probe.classes.len() + 4;
    assert!(!probe.methods.is_empty());
    for method in &probe.methods {
        assert_eq!(
            bytes[offset..offset + 4],
            [method.class_index as u8, 1, 0, 0],
            "missing FG v23 import flag"
        );
        offset += 6 + method.name.len();
    }
    assert!(probe.code.iter().all(|i| i.opcode != op::COMPLETE));
    let returns: Vec<_> = probe
        .code
        .windows(2)
        .filter(|pair| pair[1].opcode == op::RETURN)
        .map(|pair| {
            assert_eq!(pair[0].opcode, op::PUSH, "empty return stack in MAKI probe");
            probe.variables[pair[0].arg as usize].initial.as_int()
        })
        .collect();
    assert!(returns.len() >= 4 && returns[0] == 7 && returns[1..].iter().all(|v| *v == 0));
}

fn main() {
    check_compiler();
    for arg in env::args_os().skip(1) {
        if arg != "--check" {
            compile(Path::new(&arg));
        }
    }
}

fn compile(path: &Path) {
    assert_eq!(path.extension().unwrap(), "m");
    let source = fs::read_to_string(path).expect("read script");
    let script = compile_maki(&source).expect("compile MAKI");
    parse(&script, "skin").expect("parse compiled MAKI");
    fs::write(path.with_extension("maki"), script).expect("write bytecode");
}
