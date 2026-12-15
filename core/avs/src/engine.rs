// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS rendering pipeline, Effect List recursion, and component registry.
//!
//! Effect List blend/canvas behavior is transcribed from `vis_avs` `e_effectlist.cpp` and
//! `blend.cpp` (BSD 3-clause; see `NOTICE.md`).

use std::sync::Arc;

use crate::audio::AvsAudioFrame;
use crate::blend::{AvsBlend, AvsBlendMode};
use crate::buffers::AvsBuffers;
use crate::builtins::beat_color::{
    ChannelShiftRenderer, ColorReductionRenderer, CustomBpmRenderer, OnBeatClearRenderer,
};
use crate::builtins::blitter_particle::{BlitterFeedbackRenderer, MovingParticleRenderer};
use crate::builtins::simple::SimpleRenderer;
use crate::builtins::superscope::{SuperScopeReader, SuperScopeRenderer};
use crate::builtins::trans::{
    BlurRenderer, BufferSaveRenderer, CommentRenderer, FadeOutRenderer, InvertRenderer,
    SetRenderModeRenderer,
};
use crate::eel::{Eel, EelScope};
use crate::frame::AvsFrame;
use crate::images::{AvsImages, NoAvsImages};
use crate::preset::{AvsComponent, AvsEffectListConfig, AvsPreset};
use crate::renderer::{AvsComponentRenderer, AvsRenderState};
use crate::text::{AvsTextPainter, NoAvsTextPainter};

const FULL: i32 = 255;

type ComponentFactory = fn(&[u8], &EelScope) -> Option<Box<dyn AvsComponentRenderer>>;

const SUPPORTED_COMPONENTS: &[(&str, ComponentFactory)] = &[
    ("Super Scope", |body, scope| {
        let cfg = SuperScopeReader::read(body)?;
        Some(Box::new(SuperScopeRenderer::new(cfg, Eel::in_scope(scope))))
    }),
    ("Invert", |body, _| {
        Some(Box::new(InvertRenderer::read(body)))
    }),
    ("FadeOut", |body, _| {
        Some(Box::new(FadeOutRenderer::read(body)))
    }),
    ("Blur", |body, _| Some(Box::new(BlurRenderer::read(body)))),
    ("Buffer Save", |body, _| {
        Some(Box::new(BufferSaveRenderer::read(body)))
    }),
    ("Set Render Mode", |body, _| {
        Some(Box::new(SetRenderModeRenderer::read(body)))
    }),
    ("Comment", |_, _| Some(Box::new(CommentRenderer))),
    ("OnBeat Clear", |body, _| {
        Some(Box::new(OnBeatClearRenderer::read(body)))
    }),
    ("Custom BPM", |body, _| {
        Some(Box::new(CustomBpmRenderer::read(body)))
    }),
    ("Color Reduction", |body, _| {
        Some(Box::new(ColorReductionRenderer::read(body)?))
    }),
    ("Channel Shift", |body, _| {
        Some(Box::new(ChannelShiftRenderer::read(body)))
    }),
    ("Simple", |body, _| {
        Some(Box::new(SimpleRenderer::read(body)))
    }),
    ("Blitter Feedback", |body, _| {
        Some(Box::new(BlitterFeedbackRenderer::read(body)))
    }),
    ("Moving Particle", |body, _| {
        Some(Box::new(MovingParticleRenderer::read(body)))
    }),
];

enum Node {
    Leaf(Box<dyn AvsComponentRenderer>),
    Group {
        config: AvsEffectListConfig,
        children: Vec<Node>,
        beat_frames_left: i32,
        canvas: Option<AvsFrame>,
    },
}

/// Executes parsed [`AvsPreset`] trees into a 2D `0xAARRGGBB` [`AvsFrame`].
pub struct AvsEngine {
    frame: AvsFrame,
    loaded_clear_every_frame: Option<bool>,
    nodes: Vec<Node>,
    state: AvsRenderState,
    images: Arc<dyn AvsImages>,
    text: Arc<dyn AvsTextPainter>,
    unimplemented: Vec<String>,
}

impl AvsEngine {
    /// Creates an engine rendering into a `width` by `height` framebuffer.
    pub fn new(width: usize, height: usize) -> Self {
        let images: Arc<dyn AvsImages> = Arc::new(NoAvsImages);
        let text: Arc<dyn AvsTextPainter> = Arc::new(NoAvsTextPainter);
        let mut state = AvsRenderState::new(AvsBuffers::new(width, height));
        state.images = Arc::clone(&images);
        state.text = Arc::clone(&text);
        Self {
            frame: AvsFrame::new(width, height),
            loaded_clear_every_frame: None,
            nodes: Vec::new(),
            state,
            images,
            text,
            unimplemented: Vec::new(),
        }
    }

    /// Names of all built-in and APE components supported by this build.
    pub fn supported() -> impl Iterator<Item = &'static str> {
        SUPPORTED_COMPONENTS.iter().map(|&(name, _)| name)
    }

    /// Whether `name` is implemented by this build.
    pub fn is_supported(name: &str) -> bool {
        SUPPORTED_COMPONENTS.iter().any(|&(n, _)| n == name)
    }

    /// Whether every component in `preset` is either an `Effect List` or in [`Self::supported`].
    pub fn can_run(preset: &AvsPreset) -> bool {
        preset.flatten().into_iter().all(|c| {
            let name = c.name();
            name == "Effect List" || Self::is_supported(&name)
        })
    }

    /// Current rendered framebuffer.
    #[inline]
    pub fn frame(&self) -> &AvsFrame {
        &self.frame
    }

    /// Mutable reference to the engine's framebuffer.
    #[inline]
    pub fn frame_mut(&mut self) -> &mut AvsFrame {
        &mut self.frame
    }

    /// Missing components, unparsable bodies, missing pictures, or failed script sections from
    /// the last [`Self::load`] call (deduplicated in encounter order).
    #[inline]
    pub fn unimplemented(&self) -> &[String] {
        &self.unimplemented
    }

    /// Configures the host image provider (call before [`Self::load`] when presets reference pack
    /// bitmaps).
    pub fn set_images(&mut self, images: Arc<dyn AvsImages>) {
        self.state.images = Arc::clone(&images);
        self.images = images;
    }

    /// Configures the host text rasterizer for `Text` components.
    pub fn set_text(&mut self, text: Arc<dyn AvsTextPainter>) {
        self.state.text = Arc::clone(&text);
        self.text = text;
    }

    /// Resizes the output framebuffer and resets the global buffer bank when dimensions change.
    pub fn resize(&mut self, width: usize, height: usize) {
        if self.frame.width() == width && self.frame.height() == height {
            return;
        }
        self.frame = AvsFrame::new(width, height);
        let _ = self.state.buffers.resize(width, height);
    }

    /// Compiles and instantiates every component in `preset`, populating [`Self::unimplemented`].
    pub fn load(&mut self, preset: &AvsPreset) {
        self.nodes.clear();
        self.loaded_clear_every_frame = Some(preset.clear_every_frame);
        let scope = EelScope::new();
        let mut missing = Vec::new();
        self.nodes = self.build_nodes(&preset.components, &scope, &mut missing);
        self.unimplemented = missing;
    }

    /// Renders one frame with `audio` and returns the updated [`AvsFrame`].
    pub fn render(&mut self, audio: &AvsAudioFrame) -> &AvsFrame {
        let Some(clear_every_frame) = self.loaded_clear_every_frame else {
            return &self.frame;
        };
        if clear_every_frame {
            self.frame.clear();
        }
        self.state.reset(audio.beat());
        Eel::hear(audio);
        run_nodes(&mut self.nodes, &mut self.frame, audio, &mut self.state);
        &self.frame
    }

    /// Renders one silent non-beat frame and returns the updated [`AvsFrame`].
    pub fn render_silent(&mut self) -> &AvsFrame {
        let silent = AvsAudioFrame::silent();
        self.render(&silent)
    }

    fn build_nodes(
        &self,
        components: &[AvsComponent],
        scope: &EelScope,
        missing: &mut Vec<String>,
    ) -> Vec<Node> {
        let mut out = Vec::with_capacity(components.len());
        for component in components {
            if let AvsComponent::EffectList {
                config,
                components: children,
                ..
            } = component
            {
                let built = self.build_nodes(children, scope, missing);
                out.push(Node::Group {
                    config: config.clone(),
                    children: built,
                    beat_frames_left: 0,
                    canvas: None,
                });
            } else {
                let name = component.name();
                let Some(mut renderer) = build_renderer(component, scope) else {
                    push_unique(missing, name);
                    continue;
                };
                let errs = renderer.errors();
                if !errs.is_empty() {
                    push_unique(missing, format!("{name} ({})", errs.join(", ")));
                }
                if let Some(missing_img) = renderer.attach_images(self.images.as_ref()) {
                    push_unique(missing, format!("{name} ({missing_img})"));
                }
                out.push(Node::Leaf(renderer));
            }
        }
        out
    }
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

fn build_renderer(
    component: &AvsComponent,
    scope: &EelScope,
) -> Option<Box<dyn AvsComponentRenderer>> {
    if matches!(
        component,
        AvsComponent::EffectList { .. } | AvsComponent::Unknown { .. }
    ) {
        return None;
    }
    let name = component.name();
    let &(_, factory) = SUPPORTED_COMPONENTS.iter().find(|&&(n, _)| n == name)?;
    factory(component.body(), scope)
}

fn run_nodes(
    nodes: &mut [Node],
    target: &mut AvsFrame,
    audio: &AvsAudioFrame,
    state: &mut AvsRenderState,
) {
    for node in nodes {
        match node {
            Node::Leaf(renderer) => renderer.render(target, audio, state),
            Node::Group {
                config,
                children,
                beat_frames_left,
                canvas,
            } => render_list(
                config,
                children,
                beat_frames_left,
                canvas,
                target,
                audio,
                state,
            ),
        }
    }
}

fn render_list(
    config: &AvsEffectListConfig,
    children: &mut [Node],
    beat_frames_left: &mut i32,
    canvas_slot: &mut Option<AvsFrame>,
    target: &mut AvsFrame,
    audio: &AvsAudioFrame,
    state: &mut AvsRenderState,
) {
    if state.beat && config.only_on_beat {
        *beat_frames_left = config.on_beat_frames;
    }
    let enabled_this_frame = config.enabled || *beat_frames_left > 0;
    if *beat_frames_left > 0 {
        *beat_frames_left -= 1;
    }
    if !enabled_this_frame {
        *canvas_slot = None;
        return;
    }

    let saved = state.save();
    state.zero_render_mode();

    if config.input == AvsBlendMode::Replace && config.output == AvsBlendMode::Replace {
        *canvas_slot = None;
        if config.clear_frame {
            target.clear();
        }
        run_nodes(children, target, audio, state);
        state.restore(saved);
        return;
    }

    let needs_alloc = canvas_slot
        .as_ref()
        .is_none_or(|existing| !existing.same_size_as(target));
    if needs_alloc {
        *canvas_slot = Some(AvsFrame::new(target.width(), target.height()));
    }
    let canvas = canvas_slot.as_mut().expect("canvas just allocated");
    if config.clear_frame {
        canvas.clear();
    }

    blend_in(config, target, canvas, &state.buffers);
    run_nodes(children, canvas, audio, state);
    blend_out(config, canvas, target, &state.buffers);
    state.restore(saved);
}

fn blend_in(
    config: &AvsEffectListConfig,
    target: &AvsFrame,
    canvas: &mut AvsFrame,
    buffers: &AvsBuffers,
) {
    if config.input == AvsBlendMode::Ignore {
        return;
    }
    if config.input == AvsBlendMode::Buffer {
        let Ok(idx) = usize::try_from(config.in_buffer) else {
            return;
        };
        let Some(mask) = buffers.peek(idx) else {
            return;
        };
        if mask.same_size_as(canvas) {
            AvsBlend::buffer_blend(target, canvas, mask, config.in_buffer_invert);
        }
        return;
    }
    AvsBlend::blend(
        config.input,
        target,
        canvas,
        config.in_adjust.clamp(0, FULL),
    );
}

fn blend_out(
    config: &AvsEffectListConfig,
    canvas: &AvsFrame,
    target: &mut AvsFrame,
    buffers: &AvsBuffers,
) {
    if config.output == AvsBlendMode::Buffer {
        let Ok(idx) = usize::try_from(config.out_buffer) else {
            return;
        };
        let Some(mask) = buffers.peek(idx) else {
            return;
        };
        if mask.same_size_as(target) {
            AvsBlend::buffer_blend(canvas, target, mask, config.out_buffer_invert);
        }
        return;
    }
    AvsBlend::blend(
        config.output,
        canvas,
        target,
        config.out_adjust.clamp(0, FULL),
    );
}
