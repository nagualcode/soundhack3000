//! Flush-to-zero / denormals-are-zero guard for real-time audio processing.
//!
//! Prevents gradual CPU spikes on x86-64 (and guarantees consistent behavior on
//! aarch64) when reverb/STFT/delay tails decay toward subnormal floats.

pub struct NoDenormals {
    #[cfg(target_arch = "x86_64")]
    prev_mxcsr: u32,
    #[cfg(target_arch = "aarch64")]
    prev_fpcr: u64,
}

impl NoDenormals {
    #[inline]
    pub fn new() -> Self {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            let prev = core::arch::x86_64::_mm_getcsr();
            // FTZ (bit 15 = 0x8000) | DAZ (bit 6 = 0x0040)
            core::arch::x86_64::_mm_setcsr(prev | 0x8040);
            Self { prev_mxcsr: prev }
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            let mut prev: u64;
            core::arch::asm!("mrs {}, fpcr", out(reg) prev, options(nomem, nostack));
            // FZ (bit 24 = 1 << 24)
            let next = prev | (1u64 << 24);
            core::arch::asm!("msr fpcr, {}", in(reg) next, options(nomem, nostack));
            Self { prev_fpcr: prev }
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            Self {}
        }
    }
}

impl Default for NoDenormals {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for NoDenormals {
    #[inline]
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            core::arch::x86_64::_mm_setcsr(self.prev_mxcsr);
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!("msr fpcr, {}", in(reg) self.prev_fpcr, options(nomem, nostack));
        }
    }
}
