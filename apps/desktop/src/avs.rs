// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS desktop visualizer backend: runs `alpaca_avs::AvsEngine` on the CPU at up to 384px on the
//! long edge and presents opaque `0xAARRGGBB` frames through [`crate::present::Surface`] with no
//! OpenGL or Metal context.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alpaca_app::{Area, CorePackImages, CoreTextPainter};
use alpaca_avs::{AvsAudio, AvsAudioFrame, AvsBeat, AvsEngine, AvsIdlePreset, AvsParser};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

use crate::present;

/// Desktop internal AVS resolution cap on the long edge (preserves aspect ratio).
const MAX_LONG_EDGE: usize = 384;
/// Fallback dimensions before the window reports a non-zero size.
const DEFAULT_SIZE: (usize, usize) = (320, 240);

/// CPU-rendered AVS visualizer inside a desktop window.
pub(crate) struct Avs {
    window: Rc<Window>,
    surface: present::Surface,
    engine: AvsEngine,
    audio: AvsAudio,
    beat: AvsBeat,
    audio_frame: AvsAudioFrame,
    text: Arc<CoreTextPainter>,
    #[cfg(not(target_os = "macos"))]
    scale_buf: Vec<u32>,
    frames: u64,
    spent: Duration,
}

impl Avs {
    /// Opens a desktop window with `attributes` and starts an `AvsEngine` in it.
    ///
    /// # Errors
    /// Returns an error message if the OS window cannot be created.
    pub(crate) fn open(
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<Self, String> {
        let window = Rc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| e.to_string())?,
        );
        let surface = present::Surface::new(&window);
        let (w, h) = target_size(&window);
        let text = Arc::new(CoreTextPainter::system());
        let mut engine = AvsEngine::new(w, h);
        engine.set_text(Arc::clone(&text) as Arc<dyn alpaca_avs::AvsTextPainter>);
        engine.load(&AvsIdlePreset::preset());
        Ok(Self {
            window,
            surface,
            engine,
            audio: AvsAudio::new(),
            beat: AvsBeat::new(),
            audio_frame: AvsAudioFrame::silent(),
            text,
            #[cfg(not(target_os = "macos"))]
            scale_buf: Vec::new(),
            frames: 0,
            spent: Duration::ZERO,
        })
    }

    /// Moves AVS into a new window with `attributes`, preserving the loaded preset state.
    ///
    /// # Errors
    /// Returns an error if the replacement window cannot be created.
    pub(crate) fn move_to(
        &mut self,
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<(), String> {
        let window = Rc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| e.to_string())?,
        );
        let surface = present::Surface::new(&window);
        self.window = window;
        self.surface = surface;
        self.resized();
        Ok(())
    }

    /// The window AVS draws into.
    pub(crate) fn window(&self) -> &Rc<Window> {
        &self.window
    }

    /// Updates internal AVS framebuffer dimensions to match the window's aspect ratio.
    pub(crate) fn resized(&mut self) {
        let (w, h) = target_size(&self.window);
        self.engine.resize(w, h);
    }

    /// Loads a `.avs` preset file from disk, attaching pack images from its folder, or falls back
    /// to [`AvsIdlePreset`] if unreadable.
    pub(crate) fn load(&mut self, file: &Path) {
        let images = Arc::new(CorePackImages::for_preset(file));
        self.engine.set_images(images);
        self.engine
            .set_text(Arc::clone(&self.text) as Arc<dyn alpaca_avs::AvsTextPainter>);
        let preset = std::fs::read(file)
            .ok()
            .and_then(|bytes| AvsParser::parse(&bytes).ok())
            .unwrap_or_else(AvsIdlePreset::preset);
        self.engine.load(&preset);
    }

    /// Advances AVS by one frame with mono PCM `heard` and presents it to the window surface.
    pub(crate) fn frame(&mut self, heard: &[f32]) {
        let began = Instant::now();
        self.render_only(heard);
        self.present_current();
        self.frames += 1;
        self.spent += began.elapsed();
    }

    /// Renders one frame and returns `(width, height, pixels)` for `--dump`.
    pub(crate) fn picture(&mut self, heard: &[f32]) -> (i32, i32, Vec<u32>) {
        self.render_only(heard);
        let frame = self.engine.frame();
        (
            frame.width() as i32,
            frame.height() as i32,
            frame.pixels().to_vec(),
        )
    }

    /// Frames rendered so far and total CPU time spent, for `--bench`.
    pub(crate) fn cost(&self) -> (u64, Duration) {
        (self.frames, self.spent)
    }

    fn render_only(&mut self, heard: &[f32]) {
        if !heard.is_empty() {
            self.audio.feed(heard);
        }
        let _bins = self.audio.capture();
        let is_beat = self.beat.update(self.audio.captured_waveform());
        self.audio.fill_frame(is_beat, &mut self.audio_frame);
        let _ = self.engine.render(&self.audio_frame);
    }

    fn present_current(&mut self) {
        let inner = self.window.inner_size();
        let area = Area::new(0, 0, inner.width as i32, inner.height as i32);
        let frame = self.engine.frame();
        let src_w = frame.width();
        let src_h = frame.height();

        #[cfg(target_os = "macos")]
        {
            self.surface.show(
                frame.pixels(),
                src_w as i32,
                src_h as i32,
                1,
                None,
                area,
                100,
            );
        }

        #[cfg(not(target_os = "macos"))]
        {
            let dst_w = (inner.width as usize).max(1);
            let dst_h = (inner.height as usize).max(1);
            if dst_w == src_w && dst_h == src_h {
                self.surface.show(
                    frame.pixels(),
                    src_w as i32,
                    src_h as i32,
                    1,
                    None,
                    area,
                    100,
                );
            } else {
                let len = dst_w * dst_h;
                if self.scale_buf.len() != len {
                    self.scale_buf.resize(len, 0xFF00_0000);
                }
                let src = frame.pixels();
                for y in 0..dst_h {
                    let sy = y * src_h / dst_h;
                    let src_row = sy * src_w;
                    let dst_row = y * dst_w;
                    for x in 0..dst_w {
                        let sx = x * src_w / dst_w;
                        self.scale_buf[dst_row + x] = src[src_row + sx];
                    }
                }
                self.surface.show(
                    &self.scale_buf,
                    dst_w as i32,
                    dst_h as i32,
                    1,
                    None,
                    area,
                    100,
                );
            }
        }
    }
}

fn target_size(window: &Window) -> (usize, usize) {
    let size = window.inner_size();
    let w = size.width as usize;
    let h = size.height as usize;
    if w == 0 || h == 0 {
        return DEFAULT_SIZE;
    }
    let long = w.max(h);
    if long <= MAX_LONG_EDGE {
        (w.max(32), h.max(32))
    } else {
        let tw = (w * MAX_LONG_EDGE / long).max(32);
        let th = (h * MAX_LONG_EDGE / long).max(32);
        (tw, th)
    }
}
