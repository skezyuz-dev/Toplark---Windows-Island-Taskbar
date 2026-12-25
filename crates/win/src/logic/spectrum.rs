//! Turns a stream of samples into 16 bars that look alive.
use std::f32::consts::PI;

pub const BANDS: usize = 16;
const N: usize = 2048;
const LOW_HZ: f32 = 50.;
const HIGH_HZ: f32 = 14_000.;

/// In-place radix-2 FFT; both slices must have the same power-of-two length.
pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    if n < 2 || !n.is_power_of_two() || im.len() != n {
        return;
    }
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-2. * PI / len as f32).sin_cos();
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1f32, 0f32);
            for k in start..start + len / 2 {
                let o = k + len / 2;
                let (tr, ti) = (re[o] * cr - im[o] * ci, re[o] * ci + im[o] * cr);
                re[o] = re[k] - tr;
                im[o] = im[k] - ti;
                re[k] += tr;
                im[k] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len *= 2;
    }
}

/// Log-spaced FFT bin ranges for a sample rate; every band has at least one bin and none overlap.
pub fn band_bins(rate: f32) -> [(usize, usize); BANDS] {
    let hz = rate.max(8000.) / N as f32;
    let high = HIGH_HZ.min(rate.max(8000.) * 0.45);
    let edge = |i: usize| LOW_HZ * (high / LOW_HZ).powf(i as f32 / BANDS as f32) / hz;
    let mut out = [(0, 0); BANDS];
    let mut from = (edge(0) as usize).max(1);
    for (i, o) in out.iter_mut().enumerate() {
        let to = (edge(i + 1) as usize).max(from + 1).min(N / 2);
        *o = (from.min(N / 2 - 1), to);
        from = to;
    }
    out
}

pub struct Analyzer {
    rate: f32,
    bins: [(usize, usize); BANDS],
    window: Vec<f32>,
    ring: Vec<f32>,
    at: usize,
    level: [f32; BANDS],
    /// Slowly falling loudness reference, so quiet music still moves the bars.
    peak: f32,
}
impl Analyzer {
    pub fn new(rate: f32) -> Analyzer {
        Analyzer {
            rate,
            bins: band_bins(rate),
            window: (0..N).map(|i| 0.5 - 0.5 * (2. * PI * i as f32 / N as f32).cos()).collect(),
            ring: vec![0.; N],
            at: 0,
            level: [0.; BANDS],
            peak: 0.05,
        }
    }
    pub fn rate(&self) -> f32 {
        self.rate
    }
    /// Mono samples, -1..=1.
    pub fn push(&mut self, samples: impl Iterator<Item = f32>) {
        for s in samples {
            self.ring[self.at] = if s.is_finite() { s } else { 0. };
            self.at = (self.at + 1) % N;
        }
    }
    /// The bars after `dt` seconds. All zeros once silent.
    pub fn bars(&mut self, dt: f32) -> [f32; BANDS] {
        let mut re: Vec<f32> = (0..N).map(|i| self.ring[(self.at + i) % N] * self.window[i]).collect();
        let mut im = vec![0.; N];
        fft(&mut re, &mut im);
        let mut raw = [0f32; BANDS];
        for (r, &(a, b)) in raw.iter_mut().zip(&self.bins) {
            let peak = (a..b).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).fold(0., f32::max);
            *r = peak * 4. / N as f32;
        }
        // Music has far more energy in the bass; tilt it so the right half moves too.
        for (i, r) in raw.iter_mut().enumerate() {
            *r *= 1. + i as f32 * 0.35;
        }
        let top = raw.iter().copied().fold(0., f32::max);
        self.peak = top.max(self.peak * (-dt / 4.).exp()).max(0.01);
        let (up, down) = (1. - (-dt / 0.02).exp(), 1. - (-dt / 0.14).exp());
        for (l, r) in self.level.iter_mut().zip(raw) {
            let want = if r < 0.0005 { 0. } else { (1. + (r / self.peak).max(1e-4).log10() / 1.8).clamp(0., 1.) };
            *l += (want - *l) * if want > *l { up } else { down };
            if *l < 0.004 {
                *l = 0.;
            }
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(hz: f32) -> [f32; BANDS] {
        let mut a = Analyzer::new(48000.);
        a.push((0..4096).map(|i| (2. * PI * hz * i as f32 / 48000.).sin() * 0.5));
        for _ in 0..20 {
            a.bars(0.033);
        }
        a.bars(0.033)
    }
    #[test]
    fn a_tone_lights_its_own_band() {
        let bins = band_bins(48000.);
        for hz in [120., 1000., 6000.] {
            let bars = tone(hz);
            let top = (0..BANDS).max_by(|&a, &b| bars[a].total_cmp(&bars[b])).unwrap();
            let k = hz / (48000. / N as f32);
            let (a, b) = bins[top];
            assert!(k >= a as f32 - 1.5 && k <= b as f32 + 1.5, "{hz} Hz landed in {top} {a}..{b}");
            assert!(bars[top] > 0.8);
        }
    }
    #[test]
    fn bands_are_ordered_at_any_rate() {
        for r in [0., 8000., 44100., 96000., 384000.] {
            let b = band_bins(r);
            assert!(b.iter().all(|(a, z)| a < z && *z <= N / 2));
            assert!(b.windows(2).all(|w| w[0].1 <= w[1].0 || w[1].0 == N / 2 - 1));
        }
    }
    #[test]
    fn silence_settles_at_zero() {
        let mut a = Analyzer::new(44100.);
        a.push((0..2048).map(|i| (i as f32 * 0.1).sin()));
        a.bars(0.033);
        a.push(std::iter::repeat_n(0., 2048));
        for _ in 0..60 {
            a.bars(0.033);
        }
        assert_eq!(a.bars(0.033), [0.; BANDS]);
    }
}
