use std::collections::VecDeque;

use allophone_protocol::{VadConfig, TARGET_SAMPLE_RATE};

/// Output events emitted by [`AdaptiveVad`] as 16kHz mono frames arrive.
#[derive(Debug, Clone)]
pub enum VadEvent {
    /// Periodic audio RMS energy level (0.0..=1.0) for live UI meters.
    Level { rms: f32, is_speaking: bool },
    /// Speech onset detected.
    SpeechStart,
    /// Complete utterance ready for recognition (includes pre-roll, trims trailing silence).
    UtteranceComplete { samples: Vec<f32>, duration_ms: u32 },
}

/// Pause-tolerant Voice Activity Detector designed for atypical and dysarthric speech.
///
/// Key differences from standard consumer VADs:
/// - Maintains a pre-roll ring buffer so soft initial phonemes or breaths are not clipped.
/// - Bridges internal hesitations up to `config.pause_tolerance_ms` (default 1200ms)
///   without prematurely slicing an utterance in half.
/// - Continuously adapts its background noise floor only during confirmed silence.
pub struct AdaptiveVad {
    config: VadConfig,
    frame_size: usize,
    noise_floor: f32,
    in_speech: bool,
    voiced_samples: usize,
    trailing_silence_samples: usize,
    pre_roll: VecDeque<f32>,
    pre_roll_cap: usize,
    utterance_buf: Vec<f32>,
}

impl AdaptiveVad {
    pub fn new(config: VadConfig) -> Self {
        let frame_size = (TARGET_SAMPLE_RATE as usize * 20) / 1000; // 20ms = 320 samples
        let pre_roll_cap =
            ((TARGET_SAMPLE_RATE as usize) * (config.pre_roll_ms as usize)) / 1000;
        let initial_floor = config.min_rms_floor;
        Self {
            config,
            frame_size,
            noise_floor: initial_floor,
            in_speech: false,
            voiced_samples: 0,
            trailing_silence_samples: 0,
            pre_roll: VecDeque::with_capacity(pre_roll_cap + frame_size),
            pre_roll_cap,
            utterance_buf: Vec::with_capacity(TARGET_SAMPLE_RATE as usize * 4),
        }
    }

    pub fn update_config(&mut self, config: VadConfig) {
        self.pre_roll_cap =
            ((TARGET_SAMPLE_RATE as usize) * (config.pre_roll_ms as usize)) / 1000;
        self.config = config;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.in_speech = false;
        self.voiced_samples = 0;
        self.trailing_silence_samples = 0;
        self.utterance_buf.clear();
        self.pre_roll.clear();
    }

    /// Force-finalize any active utterance (used when releasing Push-to-Talk or Toggle-to-Talk).
    pub fn flush(&mut self) -> Option<VadEvent> {
        if !self.in_speech {
            return None;
        }
        self.finalize_utterance()
    }

    /// Push a chunk of 16kHz mono float32 samples and collect any resulting VAD events.
    pub fn process_chunk(&mut self, samples: &[f32]) -> Vec<VadEvent> {
        let mut events = Vec::new();
        for frame in samples.chunks(self.frame_size) {
            if frame.is_empty() {
                continue;
            }
            let rms = compute_rms(frame);
            let threshold = (self.noise_floor * self.config.energy_ratio_threshold)
                .max(self.config.min_rms_floor);
            let frame_is_voiced = rms >= threshold;

            if !self.in_speech {
                // Adapt background noise floor slowly during silence.
                if !frame_is_voiced {
                    self.noise_floor = (self.noise_floor * 0.96) + (rms * 0.04);
                    self.noise_floor = self.noise_floor.max(self.config.min_rms_floor * 0.5);
                }

                // Maintain pre-roll ring buffer.
                for &s in frame {
                    if self.pre_roll.len() >= self.pre_roll_cap {
                        self.pre_roll.pop_front();
                    }
                    self.pre_roll.push_back(s);
                }

                if frame_is_voiced {
                    self.in_speech = true;
                    self.voiced_samples = frame.len();
                    self.trailing_silence_samples = 0;
                    self.utterance_buf.clear();
                    self.utterance_buf.extend(self.pre_roll.iter().copied());
                    self.pre_roll.clear();
                    events.push(VadEvent::SpeechStart);
                }
            } else {
                self.utterance_buf.extend_from_slice(frame);

                if frame_is_voiced {
                    self.voiced_samples += frame.len();
                    self.trailing_silence_samples = 0;
                } else {
                    self.trailing_silence_samples += frame.len();
                }

                let pause_limit = ((TARGET_SAMPLE_RATE as usize)
                    * (self.config.pause_tolerance_ms as usize))
                    / 1000;
                let max_samples = ((TARGET_SAMPLE_RATE as usize)
                    * (self.config.max_utterance_ms as usize))
                    / 1000;

                if self.trailing_silence_samples >= pause_limit
                    || self.utterance_buf.len() >= max_samples
                {
                    if let Some(done) = self.finalize_utterance() {
                        events.push(done);
                    }
                }
            }

            events.push(VadEvent::Level {
                rms: rms.min(1.0),
                is_speaking: self.in_speech,
            });
        }
        events
    }

    fn finalize_utterance(&mut self) -> Option<VadEvent> {
        let min_voiced =
            ((TARGET_SAMPLE_RATE as usize) * (self.config.min_speech_ms as usize)) / 1000;
        let is_valid = self.voiced_samples >= min_voiced;

        // Trim most trailing silence while keeping a 100ms tail cushion.
        let cushion = (TARGET_SAMPLE_RATE as usize * 100) / 1000;
        let trim_amount = self.trailing_silence_samples.saturating_sub(cushion);
        let keep_len = self.utterance_buf.len().saturating_sub(trim_amount);
        let samples = if is_valid {
            self.utterance_buf[..keep_len].to_vec()
        } else {
            Vec::new()
        };

        self.reset();

        if !is_valid || samples.is_empty() {
            return None;
        }

        let duration_ms = ((samples.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64) as u32;
        Some(VadEvent::UtteranceComplete {
            samples,
            duration_ms,
        })
    }
}

pub fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

/// Auto-trim leading and trailing silence from a manually recorded 16kHz sample while
/// preserving a gentle `pad_ms` cushion (typically 80ms) on both ends so soft vocal
/// onsets and trailing breaths are not clipped.
///
/// Uses an adaptive threshold derived from the recording's own peak RMS (12% of peak,
/// clamped by `min_rms_floor`), so soft/quiet dysarthric voices are preserved cleanly.
pub fn trim_silence(samples_16k: &[f32], min_rms_floor: f32, pad_ms: u32) -> Vec<f32> {
    let frame_size = (TARGET_SAMPLE_RATE as usize * 10) / 1000; // 10ms = 160 samples
    if samples_16k.len() <= frame_size * 2 {
        return samples_16k.to_vec();
    }

    let frame_rms: Vec<f32> = samples_16k.chunks(frame_size).map(compute_rms).collect();
    let peak_rms = frame_rms.iter().copied().fold(0.0_f32, f32::max);
    if peak_rms <= 1e-6 {
        return samples_16k.to_vec();
    }

    // Dynamic threshold adapts to both loud and quiet speakers.
    let threshold = (peak_rms * 0.12).max(min_rms_floor * 0.85).min(peak_rms * 0.5);

    let first_voiced = frame_rms.iter().position(|&r| r >= threshold);
    let last_voiced = frame_rms.iter().rposition(|&r| r >= threshold);

    let (Some(first), Some(last)) = (first_voiced, last_voiced) else {
        return samples_16k.to_vec();
    };

    let pad_samples = ((TARGET_SAMPLE_RATE as usize) * (pad_ms as usize)) / 1000;
    let start = (first * frame_size).saturating_sub(pad_samples);
    let end = (((last + 1) * frame_size) + pad_samples).min(samples_16k.len());

    if end <= start {
        return samples_16k.to_vec();
    }
    samples_16k[start..end].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridges_internal_dysarthric_pause_within_tolerance() {
        let config = VadConfig {
            pause_tolerance_ms: 1_000,
            min_speech_ms: 100,
            pre_roll_ms: 100,
            min_rms_floor: 0.02,
            energy_ratio_threshold: 2.0,
            ..VadConfig::default()
        };
        let mut vad = AdaptiveVad::new(config);

        // 200ms silence -> 200ms speech -> 500ms pause (should NOT cut!) -> 200ms speech -> 1100ms silence
        let mut signal = vec![0.001_f32; 3_200];
        signal.extend(vec![0.25_f32; 3_200]);
        signal.extend(vec![0.001_f32; 8_000]); // 500ms pause
        signal.extend(vec![0.25_f32; 3_200]);
        signal.extend(vec![0.001_f32; 17_600]); // 1100ms end silence

        let events = vad.process_chunk(&signal);
        let utterances: Vec<_> = events
            .into_iter()
            .filter_map(|e| match e {
                VadEvent::UtteranceComplete { duration_ms, .. } => Some(duration_ms),
                _ => None,
            })
            .collect();

        assert_eq!(
            utterances.len(),
            1,
            "Internal 500ms pause should be bridged into a single utterance"
        );
        assert!(
            utterances[0] >= 800,
            "Bridged utterance duration should cover both speech segments and pause"
        );
    }

    #[test]
    fn ignores_brief_click_noise_below_min_speech_ms() {
        let config = VadConfig {
            pause_tolerance_ms: 300,
            min_speech_ms: 150,
            ..VadConfig::default()
        };
        let mut vad = AdaptiveVad::new(config);

        // 40ms pop + 400ms silence
        let mut signal = vec![0.3_f32; 640];
        signal.extend(vec![0.0_f32; 6_400]);

        let events = vad.process_chunk(&signal);
        let has_utterance = events
            .iter()
            .any(|e| matches!(e, VadEvent::UtteranceComplete { .. }));
        assert!(!has_utterance);
    }

    #[test]
    fn trims_leading_and_trailing_silence_while_keeping_padding() {
        // 500ms silence + 300ms voiced + 500ms silence = 1300ms (20,800 samples)
        let mut raw = vec![0.0005_f32; 8_000];
        raw.extend(vec![0.20_f32; 4_800]);
        raw.extend(vec![0.0005_f32; 8_000]);

        let trimmed = trim_silence(&raw, 0.012, 80);
        // Expected: ~300ms + 2 * 80ms = ~460ms (7,360 samples)
        assert!(
            trimmed.len() >= 6_800 && trimmed.len() <= 8_000,
            "Unexpected trimmed length: {}",
            trimmed.len()
        );
    }

    #[test]
    fn preserves_quiet_dysarthric_voice_during_trim() {
        // Very quiet speech (0.015 RMS) surrounded by near-silence
        let mut raw = vec![0.0002_f32; 6_400];
        raw.extend(vec![0.015_f32; 4_800]);
        raw.extend(vec![0.0002_f32; 6_400]);

        let trimmed = trim_silence(&raw, 0.012, 80);
        assert!(trimmed.len() >= 4_800 && trimmed.len() <= 8_000);
        let peak = trimmed.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        assert!(peak >= 0.014, "Quiet speech peak must be preserved");
    }
}
