// SPDX-License-Identifier: GPL-3.0-or-later

use alpaca_avs::{AvsAudioFrame, Eel, EelScope};

#[test]
fn expression_returns_value_and_variables_bridge_both_ways() {
    let mut eel = Eel::new();
    let sum = eel.compile("3 + 4").unwrap();
    assert_eq!(eel.run(sum), 7.0);

    let x = eel.variable("x");
    let double = eel.compile("x * 2").unwrap();
    eel.set(x, 21.0);
    assert_eq!(eel.run(double), 42.0);

    let y = eel.variable("y");
    let assign = eel.compile("y = 5.5").unwrap();
    eel.run(assign);
    assert_eq!(eel.get(y), 5.5);

    let n = eel.variable("n");
    eel.set(n, 3.0);
    let n_upper = eel.variable("N");
    assert_eq!(eel.get(n_upper), 3.0);
}

#[test]
fn compiled_code_runs_repeatedly_and_supports_avs_math_functions() {
    let mut eel = Eel::new();
    let i = eel.variable("i");
    let out = eel.variable("out");
    let code = eel.compile("out = i * i").unwrap();

    let squares: Vec<f64> = (0..=4)
        .map(|k| {
            eel.set(i, f64::from(k));
            eel.run(code);
            eel.get(out)
        })
        .collect();
    assert_eq!(squares, vec![0.0, 1.0, 4.0, 9.0, 16.0]);

    let r = eel.variable("r");
    let seq = eel.compile("a = 2; b = 3; r = a * b;").unwrap();
    eel.run(seq);
    assert_eq!(eel.get(r), 6.0);

    let math = eel
        .compile("r = sin(0) + cos(0) + abs(-2) + sqrt(9) + pow(2,3) + if(1,10,20)")
        .unwrap();
    eel.run(math);
    assert!((eel.get(r) - 24.0).abs() < 0.0001);
}

#[test]
fn syntax_errors_reset_close_and_context_isolation() {
    let mut eel = Eel::new();
    assert!(eel.compile("this is ( not eel").is_none());
    assert!(eel.last_error().is_some());

    let x = eel.variable("x");
    eel.set(x, 9.0);
    eel.reset();
    assert_eq!(eel.get(x), 0.0);
    let x_again = eel.variable("x");
    assert_eq!(eel.get(x_again), 0.0);

    let two = eel.compile("1 + 1").unwrap();
    eel.close();
    eel.close();
    assert!(eel.is_closed());
    assert_eq!(eel.run(two), 0.0);

    let mut first = Eel::new();
    let mut second = Eel::new();
    let fx = first.variable("x");
    let sx = second.variable("x");
    first.set(fx, 1.0);
    second.set(sx, 2.0);
    assert_eq!(first.get(fx), 1.0);
    assert_eq!(second.get(sx), 2.0);
}

#[test]
fn avs_host_functions_getosc_getspec_gettime_and_mouse_stubs_work() {
    let rising: Vec<f32> = (0..AvsAudioFrame::SAMPLES)
        .map(|i| (i as f32) / ((AvsAudioFrame::SAMPLES - 1) as f32))
        .collect();
    let mut eel = Eel::new();

    let low = eel.variable("low");
    let high = eel.variable("high");
    let wide = eel.variable("wide");
    let osc = eel
        .compile("low=getosc(0.1,0,0); high=getosc(0.9,0,0); wide=getosc(0.5,1,0);")
        .unwrap();
    Eel::hear(&AvsAudioFrame::new(
        rising,
        vec![1.0; AvsAudioFrame::SAMPLES],
        false,
    ));
    eel.run(osc);
    assert!((eel.get(low) - 0.1).abs() <= 0.02);
    assert!((eel.get(high) - 0.9).abs() <= 0.02);
    assert!((eel.get(wide) - 0.5).abs() <= 0.02);

    let full = eel.variable("full");
    let none = eel.variable("none");
    let spec = eel
        .compile("full=getspec(0.5,0,0); none=getspec(0.5,0,7);")
        .unwrap();
    eel.run(spec);
    assert!((eel.get(full) - 1.0).abs() <= 0.01);
    assert_eq!(eel.get(none), 0.0);

    let now = eel.variable("now");
    let since = eel.variable("since");
    let position = eel.variable("position");
    let keys = eel.variable("keys");
    let clock = eel
        .compile(
            "now=gettime(0); since=gettime(now); position=gettime(-1); keys=getkbmouse(3) + setmousepos(1,2);",
        )
        .unwrap();
    eel.run(clock);
    assert!(eel.get(now) > 0.0);
    assert!(eel.get(since).abs() <= 0.05);
    assert_eq!(eel.get(position), 0.0);
    assert_eq!(eel.get(keys), 0.0);
}

#[test]
fn reg_and_gmegabuf_share_within_scope_and_isolate_across_scopes_and_threads() {
    let scope_a = EelScope::new();
    let scope_b = EelScope::new();

    let mut writer_a = Eel::in_scope(&scope_a);
    let mut reader_a = Eel::in_scope(&scope_a);
    let mut reader_b = Eel::in_scope(&scope_b);

    let w = writer_a
        .compile("reg07 = 42.5; gmegabuf(12) = 99.0; megabuf(12) = 11.0")
        .unwrap();
    writer_a.run(w);

    let r_a = reader_a
        .compile("reg07 + gmegabuf(12) + megabuf(12)")
        .unwrap();
    // reg07 (42.5) and gmegabuf(12) (99.0) are shared in scope_a, while megabuf(12) (0.0) is local
    assert_eq!(reader_a.run(r_a), 141.5);

    let r_b = reader_b.compile("reg07 + gmegabuf(12)").unwrap();
    assert_eq!(reader_b.run(r_b), 0.0);

    let handles: Vec<_> = (0..4)
        .map(|tid| {
            std::thread::spawn(move || {
                let scope = EelScope::new();
                let mut c1 = Eel::in_scope(&scope);
                let mut c2 = Eel::in_scope(&scope);
                let val = f64::from((tid + 1) * 10);
                let set = c1
                    .compile(&format!("reg00 = {val}; gmegabuf(0) = {val} * 2"))
                    .unwrap();
                let get = c2.compile("reg00 + gmegabuf(0)").unwrap();
                for _ in 0..50 {
                    c1.run(set);
                    assert_eq!(c2.run(get), val * 3.0);
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

#[test]
fn eel_hear_before_context_creation_and_translator_unwind_cleanup() {
    // Calling Eel::hear before any Eel exists on this thread must still populate getosc/getspec.
    std::thread::spawn(|| {
        Eel::hear(&AvsAudioFrame::new(
            vec![0.5; AvsAudioFrame::SAMPLES],
            vec![1.0; AvsAudioFrame::SAMPLES],
            false,
        ));
        let mut eel = Eel::new();
        let spec = eel.compile("getspec(0.5, 0, 0)").unwrap();
        assert!((eel.run(spec) - 1.0).abs() <= 0.01);
    })
    .join()
    .unwrap();

    // Translator guard restores previous state even when the inner closure panics.
    let res = std::panic::catch_unwind(|| {
        alpaca_avs::eel::with_translator(
            Some(std::sync::Arc::new(|s| s.replace("FOO", "42"))),
            || {
                assert_eq!(alpaca_avs::eel::as_eel("x=FOO"), "x=42");
                panic!("simulated translator panic");
            },
        );
    });
    assert!(res.is_err());
    assert_eq!(alpaca_avs::eel::as_eel("x=FOO"), "x=FOO");
}
