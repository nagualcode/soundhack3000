//! Zero-allocation stereo STFT overlap-add framework supporting dynamic FFT sizes
//! (256, 512, 1024, 2048) and all 7 SoundHack window functions.

use super::math::{MAX_FFT, MAX_HALF_FFT, SoundHackFft, WindowType, build_cola_windows};

const RING_SIZE: usize = MAX_FFT * 4;
const RING_MASK: usize = RING_SIZE - 1;

/// Stereo STFT ring-buffer + overlap-add processor.
///
/// All buffers are statically sized for `MAX_FFT = 2048` so switching FFT size or
/// window type never allocates on the audio thread.
pub struct StftProcessor {
    fft: SoundHackFft,
    fft_size: usize,
    hop_size: usize,
    window_type: WindowType,

    analysis_win: [f32; MAX_FFT],
    synthesis_win: [f32; MAX_FFT],

    // Per-channel input ring buffer and output overlap-add ring buffer
    in_ring: [[f32; RING_SIZE]; 2],
    out_ring: [[f32; RING_SIZE]; 2],
    in_write: usize,
    out_read: usize,
    out_write: usize,
    hop_counter: usize,

    // Scratch buffers (never allocated per call)
    complex_buf: [f32; MAX_FFT * 2],
    pub bins_re: [[f32; MAX_HALF_FFT + 1]; 2],
    pub bins_im: [[f32; MAX_HALF_FFT + 1]; 2],
}

impl Default for StftProcessor {
    fn default() -> Self {
        Self::new(1024, WindowType::VonHann)
    }
}

impl StftProcessor {
    pub fn new(fft_size: usize, window_type: WindowType) -> Self {
        let mut s = Self {
            fft: SoundHackFft::new(),
            fft_size: 0,
            hop_size: 0,
            window_type,
            analysis_win: [0.0; MAX_FFT],
            synthesis_win: [0.0; MAX_FFT],
            in_ring: [[0.0; RING_SIZE]; 2],
            out_ring: [[0.0; RING_SIZE]; 2],
            in_write: 0,
            out_read: 0,
            out_write: 0,
            hop_counter: 0,
            complex_buf: [0.0; MAX_FFT * 2],
            bins_re: [[0.0; MAX_HALF_FFT + 1]; 2],
            bins_im: [[0.0; MAX_HALF_FFT + 1]; 2],
        };
        s.configure(fft_size, window_type);
        s
    }

    #[inline]
    pub fn fft_size(&self) -> usize {
        self.fft_size
    }

    #[inline]
    pub fn hop_size(&self) -> usize {
        self.hop_size
    }

    #[inline]
    pub fn latency_samples(&self) -> usize {
        self.fft_size
    }

    /// Reconfigure FFT size or window type if changed. Zero allocations.
    pub fn configure(&mut self, fft_size: usize, window_type: WindowType) {
        let clamped = match fft_size {
            256 | 512 | 1024 | 2048 => fft_size,
            _ => 1024,
        };
        if clamped == self.fft_size && window_type == self.window_type {
            return;
        }
        let size_changed = clamped != self.fft_size;
        self.fft_size = clamped;
        self.hop_size = clamped / 4; // 4x overlap (classic SoundHack default)
        self.window_type = window_type;
        build_cola_windows(
            &mut self.analysis_win,
            &mut self.synthesis_win,
            self.fft_size,
            self.hop_size,
            self.window_type,
        );
        if size_changed {
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.in_ring[ch].fill(0.0);
            self.out_ring[ch].fill(0.0);
            self.bins_re[ch].fill(0.0);
            self.bins_im[ch].fill(0.0);
        }
        self.in_write = 0;
        self.out_read = 0;
        self.out_write = self.hop_size;
        self.hop_counter = 0;
    }

    /// Push one stereo sample and pull one stereo output sample.
    /// Every `hop_size` samples, invokes `on_frame(&mut bins_re, &mut bins_im, fft_size, hop_size)`.
    #[inline]
    pub fn process_sample<F>(&mut self, in_l: f32, in_r: f32, mut on_frame: F) -> (f32, f32)
    where
        F: FnMut(&mut [[f32; MAX_HALF_FFT + 1]; 2], &mut [[f32; MAX_HALF_FFT + 1]; 2], usize, usize),
    {
        self.in_ring[0][self.in_write] = in_l;
        self.in_ring[1][self.in_write] = in_r;
        self.in_write = (self.in_write + 1) & RING_MASK;

        let out_l = self.out_ring[0][self.out_read];
        let out_r = self.out_ring[1][self.out_read];
        self.out_ring[0][self.out_read] = 0.0;
        self.out_ring[1][self.out_read] = 0.0;
        self.out_read = (self.out_read + 1) & RING_MASK;

        self.hop_counter += 1;
        if self.hop_counter >= self.hop_size {
            self.hop_counter = 0;
            self.run_frame(&mut on_frame);
        }

        (out_l, out_r)
    }

    fn run_frame<F>(&mut self, on_frame: &mut F)
    where
        F: FnMut(&mut [[f32; MAX_HALF_FFT + 1]; 2], &mut [[f32; MAX_HALF_FFT + 1]; 2], usize, usize),
    {
        let n = self.fft_size;
        let half = n >> 1;
        let start = self.in_write.wrapping_sub(n) & RING_MASK;

        // Pack stereo L + i*R into a single N-point complex forward FFT (2x faster, exact!)
        for i in 0..n {
            let idx = (start + i) & RING_MASK;
            let w = self.analysis_win[i];
            self.complex_buf[i << 1] = self.in_ring[0][idx] * w;
            self.complex_buf[(i << 1) + 1] = self.in_ring[1][idx] * w;
        }
        self.fft.complex_fft(&mut self.complex_buf, n, true);

        // Untangle Hermitian-symmetric spectra for L and R
        self.bins_re[0][0] = self.complex_buf[0];
        self.bins_im[0][0] = 0.0;
        self.bins_re[1][0] = self.complex_buf[1];
        self.bins_im[1][0] = 0.0;

        self.bins_re[0][half] = self.complex_buf[half << 1];
        self.bins_im[0][half] = 0.0;
        self.bins_re[1][half] = self.complex_buf[(half << 1) + 1];
        self.bins_im[1][half] = 0.0;

        for k in 1..half {
            let zr = self.complex_buf[k << 1];
            let zi = self.complex_buf[(k << 1) + 1];
            let cr = self.complex_buf[(n - k) << 1];
            let ci = self.complex_buf[((n - k) << 1) + 1];

            // L = 0.5 * (Z[k] + conj(Z[N-k]))
            self.bins_re[0][k] = 0.5 * (zr + cr);
            self.bins_im[0][k] = 0.5 * (zi - ci);
            // R = -0.5i * (Z[k] - conj(Z[N-k]))
            self.bins_re[1][k] = 0.5 * (zi + ci);
            self.bins_im[1][k] = 0.5 * (cr - zr);
        }

        // Spectral processing callback
        on_frame(&mut self.bins_re, &mut self.bins_im, n, self.hop_size);

        // Repack Z[k] = L[k] + i*R[k] for a single N-point complex inverse FFT (2x faster, exact!)
        self.complex_buf[0] = self.bins_re[0][0];
        self.complex_buf[1] = self.bins_re[1][0];
        self.complex_buf[half << 1] = self.bins_re[0][half];
        self.complex_buf[(half << 1) + 1] = self.bins_re[1][half];

        for k in 1..half {
            let lr = self.bins_re[0][k];
            let li = self.bins_im[0][k];
            let rr = self.bins_re[1][k];
            let ri = self.bins_im[1][k];

            // Z[k] = L[k] + i*R[k] = (lr - ri) + i*(li + rr)
            self.complex_buf[k << 1] = lr - ri;
            self.complex_buf[(k << 1) + 1] = li + rr;
            // Z[N-k] = conj(L[k]) + i*conj(R[k]) = (lr + ri) + i*(rr - li)
            self.complex_buf[(n - k) << 1] = lr + ri;
            self.complex_buf[((n - k) << 1) + 1] = rr - li;
        }

        self.fft.complex_fft(&mut self.complex_buf, n, false);

        for i in 0..n {
            let idx = (self.out_write + i) & RING_MASK;
            let w = self.synthesis_win[i];
            self.out_ring[0][idx] += self.complex_buf[i << 1] * w;
            self.out_ring[1][idx] += self.complex_buf[(i << 1) + 1] * w;
        }

        self.out_write = (self.out_write + self.hop_size) & RING_MASK;
    }
}
