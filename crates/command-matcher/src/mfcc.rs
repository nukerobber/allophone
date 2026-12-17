use std::f32::consts::PI;

use allophone_protocol::TARGET_SAMPLE_RATE;
use rustfft::{num_complex::Complex, FftPlanner};

use crate::{AcousticEmbedder, FrameSequence};

/// Pure-Rust MFCC + Delta + Delta-Delta acoustic feature extractor (39-dim per 10ms frame).
///
/// Designed for speaker-dependent atypical speech matching:
/// - Applies pre-emphasis to boost weak consonants/fricatives.
/// - Applies utterance-level Cepstral Mean & Variance Normalization (CMVN) so volume
///   and microphone distance changes do not degrade matching.
#[derive(Debug, Clone)]
pub struct MfccEmbedder {
    pub sample_rate: u32,
    pub frame_len: usize,
    pub hop_len: usize,
    pub fft_size: usize,
    pub num_mel_bins: usize,
    pub num_ceps: usize,
}

impl Default for MfccEmbedder {
    fn default() -> Self {
        Self {
            sample_rate: TARGET_SAMPLE_RATE,
            frame_len: 400, // 25ms @ 16kHz
            hop_len: 160,   // 10ms @ 16kHz
            fft_size: 512,
            num_mel_bins: 26,
            num_ceps: 13,
        }
    }
}

impl AcousticEmbedder for MfccEmbedder {
    fn extract(&self, samples_16k: &[f32]) -> FrameSequence {
        if samples_16k.len() < self.frame_len {
            return Vec::new();
        }

        // 1. Pre-emphasis (y[n] = x[n] - 0.97 * x[n-1])
        let mut pre = Vec::with_capacity(samples_16k.len());
        pre.push(samples_16k[0]);
        for i in 1..samples_16k.len() {
            pre.push(samples_16k[i] - 0.97 * samples_16k[i - 1]);
        }

        // 2. Build Hamming window & Mel filterbank
        let window: Vec<f32> = (0..self.frame_len)
            .map(|n| 0.54 - 0.46 * (2.0 * PI * n as f32 / (self.frame_len - 1) as f32).cos())
            .collect();
        let mel_filters = build_mel_filterbank(
            self.sample_rate,
            self.fft_size,
            self.num_mel_bins,
            80.0,
            (self.sample_rate as f32 / 2.0).min(7_600.0),
        );

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(self.fft_size);
        let n_bins = self.fft_size / 2 + 1;

        let mut static_mfccs: Vec<Vec<f32>> = Vec::new();
        let mut start = 0;
        while start + self.frame_len <= pre.len() {
            let mut buf = vec![Complex::new(0.0_f32, 0.0_f32); self.fft_size];
            for i in 0..self.frame_len {
                buf[i].re = pre[start + i] * window[i];
            }
            fft.process(&mut buf);

            let mut power = Vec::with_capacity(n_bins);
            for c in buf.iter().take(n_bins) {
                power.push((c.re * c.re + c.im * c.im) / self.fft_size as f32);
            }

            // Mel energies + log compression
            let mut log_mel = Vec::with_capacity(self.num_mel_bins);
            for filter in &mel_filters {
                let energy: f32 = filter.iter().zip(&power).map(|(w, p)| w * p).sum();
                log_mel.push((energy.max(1e-10)).ln());
            }

            // Type-II DCT -> num_ceps coefficients
            let mut ceps = Vec::with_capacity(self.num_ceps);
            let m = self.num_mel_bins as f32;
            for k in 0..self.num_ceps {
                let mut sum = 0.0_f32;
                for (n, &lm) in log_mel.iter().enumerate() {
                    sum += lm * (PI * k as f32 * (n as f32 + 0.5) / m).cos();
                }
                ceps.push(sum);
            }

            static_mfccs.push(ceps);
            start += self.hop_len;
        }

        if static_mfccs.is_empty() {
            return Vec::new();
        }

        // 3. Compute Delta and Delta-Delta trajectories (captures articulation motion)
        let deltas = compute_deltas(&static_mfccs, 2);
        let delta2 = compute_deltas(&deltas, 2);

        let mut combined: Vec<Vec<f32>> = static_mfccs
            .into_iter()
            .zip(deltas)
            .zip(delta2)
            .map(|((mut c, d), d2)| {
                c.extend(d);
                c.extend(d2);
                c
            })
            .collect();

        // 4. Utterance-level CMVN + L2 normalization per frame
        apply_cmvn_and_l2(&mut combined);
        combined
    }
}

fn hz_to_mel(hz: f32) -> f32 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f32) -> f32 {
    700.0 * (10.0_f32.powf(mel / 2595.0) - 1.0)
}

fn build_mel_filterbank(
    sample_rate: u32,
    fft_size: usize,
    num_mel_bins: usize,
    low_hz: f32,
    high_hz: f32,
) -> Vec<Vec<f32>> {
    let low_mel = hz_to_mel(low_hz);
    let high_mel = hz_to_mel(high_hz);
    let n_points = num_mel_bins + 2;

    let bin_points: Vec<usize> = (0..n_points)
        .map(|i| {
            let mel = low_mel + (high_mel - low_mel) * (i as f32 / (n_points - 1) as f32);
            let hz = mel_to_hz(mel);
            ((fft_size as f32 + 1.0) * hz / sample_rate as f32).floor() as usize
        })
        .collect();

    let n_bins = fft_size / 2 + 1;
    let mut filters = vec![vec![0.0_f32; n_bins]; num_mel_bins];

    for m in 1..=num_mel_bins {
        let left = bin_points[m - 1];
        let center = bin_points[m];
        let right = bin_points[m + 1];

        for k in left..center.min(n_bins) {
            if center > left {
                filters[m - 1][k] = (k - left) as f32 / (center - left) as f32;
            }
        }
        for k in center..right.min(n_bins) {
            if right > center {
                filters[m - 1][k] = (right - k) as f32 / (right - center) as f32;
            }
        }
    }
    filters
}

fn compute_deltas(frames: &[Vec<f32>], n: usize) -> Vec<Vec<f32>> {
    let t_len = frames.len();
    let dim = frames[0].len();
    let denom: f32 = 2.0 * (1..=n).map(|i| (i * i) as f32).sum::<f32>();

    let mut out = vec![vec![0.0_f32; dim]; t_len];
    for t in 0..t_len {
        for d in 0..dim {
            let mut num = 0.0_f32;
            for step in 1..=n {
                let next = (t + step).min(t_len - 1);
                let prev = t.saturating_sub(step);
                num += step as f32 * (frames[next][d] - frames[prev][d]);
            }
            out[t][d] = if denom > 0.0 { num / denom } else { 0.0 };
        }
    }
    out
}

fn apply_cmvn_and_l2(frames: &mut [Vec<f32>]) {
    if frames.is_empty() {
        return;
    }
    let t = frames.len() as f32;
    let dim = frames[0].len();

    for d in 0..dim {
        let mean: f32 = frames.iter().map(|f| f[d]).sum::<f32>() / t;
        let var: f32 = frames
            .iter()
            .map(|f| {
                let diff = f[d] - mean;
                diff * diff
            })
            .sum::<f32>()
            / t;
        let std = var.sqrt().max(1e-5);
        for f in frames.iter_mut() {
            f[d] = (f[d] - mean) / std;
        }
    }

    for f in frames.iter_mut() {
        let norm = f.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-8);
        for v in f.iter_mut() {
            *v /= norm;
        }
    }
}
