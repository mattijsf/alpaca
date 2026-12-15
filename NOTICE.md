# Third-party notices

Alpaca's own code is under the GNU GPL, version 3 or later (`LICENSE`). See
`apps/android/NOTICE.md` for Android-specific notices and bundled assets. The shared Rust
workspace (`core/`) carries the following third-party attributions for `core/avs`
(`alpaca-avs`):

## AVS (`vis_avs`): BSD 3-clause

<https://github.com/grandchild/vis_avs>

Winamp's Advanced Visualization Studio, originally released by Nullsoft in 2005 under a
BSD 3-clause license (Copyright 2005 Nullsoft, Inc.) and maintained in `grandchild/vis_avs`,
together with community APE plug-in sources under the same license (Tom Holden, Steven
Wittens, TomyLobo, Goebish, Semi Essessi). `core/avs` is a clean Rust implementation; where
exact arithmetic or field semantics are transcribed (blend modes, blur kernels, Effect List
frame flow, beat detector, spectrum log curve, line drawing, component math), the source is
marked `"Transcribed from vis_avs"`. No C++ from `vis_avs` is vendored or linked, and the
name Nullsoft is not used to promote this app.

## AVS-File-Decoder: MIT

<https://github.com/grandchild/AVS-File-Decoder>

`.avs` binary framing, component ID tables, and component body field layouts in `core/avs`
are transcribed from `AVS-File-Decoder` with attribution. No code is vendored.

## projectM-eval: MIT

<https://github.com/projectM-visualizer/projectm-eval>

The MIT-licensed ns-eel2 expression evaluator used by scripted AVS components. Built
statically from the git submodule at `apps/android/visualizer/avs/third_party/projectm-eval`
via `core/avs/build.rs` with symbol prefixing so it never collides with `libprojectM`.
