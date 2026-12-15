// SPDX-License-Identifier: GPL-3.0-or-later

//! Deterministic 48-bit linear congruential generator used by randomized AVS effects (`Grain`,
//! `Moving Particle`, `Starfield`, `Channel Shift`, `Text`, `Scatter`) so tests and cross-platform
//! renders stay reproducible without external crate dependencies.

const MULTIPLIER: u64 = 0x0005_DEEC_E66D;
const ADDEND: u64 = 0xB;
const MASK: u64 = (1_u64 << 48) - 1;

/// Deterministic 48-bit LCG matching classic `java.util.Random` / Knuth LCG stepping.
#[derive(Debug, Clone)]
pub(crate) struct AvsRng {
    state: u64,
}

impl AvsRng {
    pub(crate) const fn new(seed: u64) -> Self {
        Self {
            state: (seed ^ MULTIPLIER) & MASK,
        }
    }

    fn next_bits(&mut self, bits: u32) -> u32 {
        self.state = (self.state.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND)) & MASK;
        (self.state >> (48 - bits)) as u32
    }

    /// Uniform integer in `0..bound` (`0` when `bound <= 1`).
    pub(crate) fn next_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        let b = bound as u32;
        if b.is_power_of_two() {
            return (((b as u64).wrapping_mul(u64::from(self.next_bits(31)))) >> 31) as usize;
        }
        loop {
            let bits = self.next_bits(31);
            let val = bits % b;
            if bits.wrapping_sub(val).wrapping_add(b - 1) < (1_u32 << 31) {
                return val as usize;
            }
        }
    }

    /// Uniform `i32` in `0..bound` (`0` when `bound <= 1`).
    pub(crate) fn next_i32(&mut self, bound: i32) -> i32 {
        if bound <= 1 {
            return 0;
        }
        self.next_usize(bound as usize) as i32
    }

    /// Uniform `f64` in `[0.0, 1.0)`.
    pub(crate) fn next_f64(&mut self) -> f64 {
        let hi = u64::from(self.next_bits(26)) << 27;
        let lo = u64::from(self.next_bits(27));
        ((hi | lo) as f64) / ((1_u64 << 53) as f64)
    }
}
