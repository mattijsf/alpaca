// SPDX-License-Identifier: GPL-3.0-or-later

//! AVS 576-sample audio frame, 512-point Hann-windowed FFT, and logarithmic spectrum shaper.
//!
//! AVS hands components 576 waveform samples (`-1.0..=1.0`) and 576 spectrum bins (`0.0..=1.0`)
//! per frame. [`AvsAudio`] maintains a 2,048-sample mono ring buffer, windows the newest 512
//! samples through a Hann window, runs an in-place radix-2 Cooley-Tukey FFT, maps the 256 linear
//! magnitudes through `vis_avs` `main.cpp`'s `g_logtab` curve (`ln(x * 60 / 255 + 1) / ln(60)`),
//! and stretches them across AVS's 576 bins.

use std::f32::consts::PI;

/// Number of waveform samples and stretched spectrum bins per AVS frame.
pub const AVS_SAMPLES: usize = 576;

/// Which audio domain a component samples from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsAudioSource {
    /// Time-domain PCM waveform (`-1.0..=1.0`).
    Waveform,
    /// Frequency-domain logarithmic magnitudes (`0.0..=1.0`, or `-1.0..=1.0` inside Super Scope).
    Spectrum,
}

/// Which audio channel a component requests (mono taps serve identical samples to all three).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvsAudioChannel {
    /// Left stereo channel.
    Left,
    /// Right stereo channel.
    Right,
    /// Summed center channel.
    Center,
}

/// One frame's 576-sample waveform, 576-bin spectrum, and beat flag.
#[derive(Debug, Clone)]
pub struct AvsAudioFrame {
    waveform: Vec<f32>,
    spectrum: Vec<f32>,
    beat: bool,
}

impl AvsAudioFrame {
    /// Number of samples in a standard AVS frame (`576`).
    pub const SAMPLES: usize = AVS_SAMPLES;

    /// Creates a silent, non-beat frame of [`Self::SAMPLES`] samples.
    pub fn silent() -> Self {
        Self {
            waveform: vec![0.0; Self::SAMPLES],
            spectrum: vec![0.0; Self::SAMPLES],
            beat: false,
        }
    }

    /// Creates a silent frame carrying `beat`.
    pub fn with_beat(beat: bool) -> Self {
        Self {
            beat,
            ..Self::silent()
        }
    }

    /// Creates an audio frame from explicit `waveform`, `spectrum`, and `beat`.
    pub fn new(waveform: Vec<f32>, spectrum: Vec<f32>, beat: bool) -> Self {
        Self {
            waveform,
            spectrum,
            beat,
        }
    }

    /// Time-domain waveform samples (oldest first, `-1.0..=1.0`).
    #[inline]
    pub fn waveform(&self) -> &[f32] {
        &self.waveform
    }

    /// Frequency-domain spectrum bins (low frequency first, `0.0..=1.0`).
    #[inline]
    pub fn spectrum(&self) -> &[f32] {
        &self.spectrum
    }

    /// Whether a beat fired on this frame.
    #[inline]
    pub fn beat(&self) -> bool {
        self.beat
    }

    /// Nearest-index sample lookup for fixed Render components (`0.0..=1.0` for spectrum,
    /// `-1.0..=1.0` for waveform).
    pub fn value_at(&self, source: AvsAudioSource, index: usize, points: usize) -> f32 {
        let from = match source {
            AvsAudioSource::Spectrum => &self.spectrum,
            AvsAudioSource::Waveform => &self.waveform,
        };
        if from.is_empty() || points == 0 {
            return 0.0;
        }
        let at = if points == 1 {
            0
        } else {
            index * (from.len() - 1) / (points - 1)
        };
        from[at.min(from.len() - 1)]
    }

    /// Fractional linearly interpolated `v` sample for Super Scope point `index` of `points`, in
    /// `-1.0..=1.0` for both waveform and spectrum (`e_superscope.cpp:177-182`).
    pub fn scope_value_at(&self, source: AvsAudioSource, index: usize, points: usize) -> f64 {
        let from = match source {
            AvsAudioSource::Spectrum => &self.spectrum,
            AvsAudioSource::Waveform => &self.waveform,
        };
        if from.is_empty() || points == 0 {
            return 0.0;
        }
        let at = (index as f64) * (from.len() as f64) / (points as f64);
        let whole = (at as usize).min(from.len() - 1);
        let lerp = at - (whole as f64);
        let next = (whole + 1).min(from.len() - 1);
        let value = f64::from(from[whole]) * (1.0 - lerp) + f64::from(from[next]) * lerp;
        match source {
            AvsAudioSource::Spectrum => value * 2.0 - 1.0,
            AvsAudioSource::Waveform => value,
        }
    }
}

impl Default for AvsAudioFrame {
    fn default() -> Self {
        Self::silent()
    }
}

/// Converts arbitrary-hop mono PCM (`-1.0..=1.0`) into [`AvsAudioFrame`] snapshots.
pub struct AvsAudio {
    ring: Vec<f32>,
    written: u64,
    real: Vec<f32>,
    imag: Vec<f32>,
    hann: Vec<f32>,
    log_table: [f32; Self::FULL_BYTE + 1],
    bins: Vec<f32>,
    waveform: Vec<f32>,
    out_spectrum: Vec<f32>,
}

impl AvsAudio {
    /// FFT window length (`512`, yielding `256` magnitude bins).
    pub const FFT_SIZE: usize = 512;
    /// Internal mono PCM ring buffer capacity in samples.
    pub const RING: usize = 2048;
    const FULL_BYTE: usize = 255;
    const NORMALISE: f32 = 0.5;

    /// Creates a zeroed audio analyzer with precomputed Hann window and AVS logarithmic LUT.
    pub fn new() -> Self {
        let hann = (0..Self::FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (2.0 * PI * (i as f32) / ((Self::FFT_SIZE - 1) as f32)).cos())
            .collect();
        let mut log_table = [0.0_f32; Self::FULL_BYTE + 1];
        let denom = 60.0_f64.ln();
        for (x, slot) in log_table.iter_mut().enumerate() {
            let a = ((x as f64) * 60.0 / (Self::FULL_BYTE as f64) + 1.0).ln() / denom;
            *slot = a.clamp(0.0, 1.0) as f32;
        }
        Self {
            ring: vec![0.0; Self::RING],
            written: 0,
            real: vec![0.0; Self::FFT_SIZE],
            imag: vec![0.0; Self::FFT_SIZE],
            hann,
            log_table,
            bins: vec![0.0; Self::FFT_SIZE / 2],
            waveform: vec![0.0; AvsAudioFrame::SAMPLES],
            out_spectrum: vec![0.0; AvsAudioFrame::SAMPLES],
        }
    }

    /// Appends mono PCM `samples` (oldest first, `-1.0..=1.0`) into the ring buffer.
    pub fn feed(&mut self, samples: &[f32]) {
        for &sample in samples {
            let slot = (self.written % (Self::RING as u64)) as usize;
            self.ring[slot] = sample;
            self.written += 1;
        }
    }

    /// Captures the newest 576-sample waveform window and runs the 512-point FFT, returning the
    /// 256 logarithmic magnitude bins (`0.0..=1.0`).
    pub fn capture(&mut self) -> &[f32] {
        self.latest_waveform();
        self.analyse();
        &self.bins
    }

    /// Latest 576-sample waveform captured by [`Self::capture`].
    pub fn captured_waveform(&self) -> &[f32] {
        &self.waveform
    }

    /// Refills `out` in place from the most recent [`Self::capture`] without allocating.
    pub fn fill_frame(&mut self, beat: bool, out: &mut AvsAudioFrame) {
        out.waveform.resize(self.waveform.len(), 0.0);
        out.waveform.copy_from_slice(&self.waveform);
        out.spectrum.resize(self.out_spectrum.len(), 0.0);
        let bin_last = self.bins.len() - 1;
        let out_last = out.spectrum.len() - 1;
        for (i, slot) in out.spectrum.iter_mut().enumerate() {
            *slot = self.bins[i * bin_last / out_last];
        }
        out.beat = beat;
    }

    /// Builds a new [`AvsAudioFrame`] from the most recent [`Self::capture`], tagged with `beat`.
    ///
    /// Prefer [`Self::fill_frame`] inside per-frame render loops to avoid allocating two 576-float
    /// buffers each frame.
    pub fn frame(&mut self, beat: bool) -> AvsAudioFrame {
        let mut frame = AvsAudioFrame::silent();
        self.fill_frame(beat, &mut frame);
        frame
    }

    fn latest_waveform(&mut self) {
        let len = self.waveform.len() as u64;
        let kept = self.written.min(Self::RING as u64);
        let oldest_kept = self.written - kept;
        for (i, slot) in self.waveform.iter_mut().enumerate() {
            let offset_from_end = len - (i as u64);
            if self.written >= offset_from_end {
                let at = self.written - offset_from_end;
                if at >= oldest_kept {
                    *slot = self.ring[(at % (Self::RING as u64)) as usize];
                } else {
                    *slot = 0.0;
                }
            } else {
                *slot = 0.0;
            }
        }
    }

    fn analyse(&mut self) {
        for i in 0..Self::FFT_SIZE {
            let sample = self.waveform.get(i).copied().unwrap_or(0.0);
            self.real[i] = sample * self.hann[i];
            self.imag[i] = 0.0;
        }
        fft(&mut self.real, &mut self.imag);
        let norm = (self.bins.len() as f32) * Self::NORMALISE;
        for (i, bin) in self.bins.iter_mut().enumerate() {
            let mag = (self.real[i] * self.real[i] + self.imag[i] * self.imag[i]).sqrt();
            let linear = (mag / norm).min(1.0);
            let idx = ((linear * (Self::FULL_BYTE as f32)) as usize).min(Self::FULL_BYTE);
            *bin = self.log_table[idx];
        }
    }
}

impl Default for AvsAudio {
    fn default() -> Self {
        Self::new()
    }
}

/// In-place radix-2 Cooley-Tukey complex FFT (`re.len() == im.len()`, power of two).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0_usize;
    for i in 0..n.saturating_sub(1) {
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
        let mut mask = n >> 1;
        while (j & mask) != 0 {
            j &= !mask;
            mask >>= 1;
        }
        j |= mask;
    }

    let mut length = 2;
    while length <= n {
        let angle = -2.0 * PI / (length as f32);
        let w_re = angle.cos();
        let w_im = angle.sin();
        let half = length / 2;
        let mut start = 0;
        while start < n {
            let mut cur_re = 1.0_f32;
            let mut cur_im = 0.0_f32;
            for k in 0..half {
                let even = start + k;
                let odd = even + half;
                let t_re = cur_re * re[odd] - cur_im * im[odd];
                let t_im = cur_re * im[odd] + cur_im * re[odd];
                re[odd] = re[even] - t_re;
                im[odd] = im[even] - t_im;
                re[even] += t_re;
                im[even] += t_im;
                let next_re = cur_re * w_re - cur_im * w_im;
                cur_im = cur_re * w_im + cur_im * w_re;
                cur_re = next_re;
            }
            start += length;
        }
        length <<= 1;
    }
}
