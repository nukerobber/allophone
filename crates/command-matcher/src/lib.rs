pub mod dtw;
pub mod mfcc;

use std::collections::HashMap;

use allophone_protocol::MatcherConfig;
use serde::{Deserialize, Serialize};

pub use dtw::dtw_cosine_distance;
pub use mfcc::MfccEmbedder;

/// Sequence of L2-normalized frame-level acoustic embedding vectors.
pub type FrameSequence = Vec<Vec<f32>>;

/// Pluggable acoustic feature extractor trait.
///
/// v0.1 ships with [`MfccEmbedder`] (pure Rust, zero external downloads).
/// v0.1.5+ can implement this trait with `ort` (frozen Whisper-tiny / WavLM ONNX encoder)
/// without changing the matcher or desktop application.
pub trait AcousticEmbedder: Send + Sync {
    fn extract(&self, samples_16k: &[f32]) -> FrameSequence;
}

/// Stored voice prototype for one recorded sample of a command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrolledSample {
    pub sample_id: String,
    pub command_id: String,
    pub frames: FrameSequence,
}

/// Evaluation result returned by [`CommandMatcher::match_audio`].
#[derive(Debug, Clone)]
pub struct MatchEvaluation {
    pub command_id: String,
    pub confidence: f32,
    pub runner_up_margin: f32,
    pub accepted: bool,
    /// Top candidate `(command_id, confidence)` pairs sorted highest-first (up to 3).
    pub top_candidates: Vec<(String, f32)>,
    /// Human-readable explanation when `accepted == false`.
    pub reject_reason: Option<String>,
}

/// Offline few-shot command recognizer tailored for speaker-specific atypical speech.
pub struct CommandMatcher<E: AcousticEmbedder = MfccEmbedder> {
    embedder: E,
    /// Map of command_id -> enrolled acoustic prototypes (typically 3–5 per command).
    prototypes: HashMap<String, Vec<EnrolledSample>>,
}

impl Default for CommandMatcher<MfccEmbedder> {
    fn default() -> Self {
        Self::new(MfccEmbedder::default())
    }
}

impl<E: AcousticEmbedder> CommandMatcher<E> {
    pub fn new(embedder: E) -> Self {
        Self {
            embedder,
            prototypes: HashMap::new(),
        }
    }

    /// Enroll a new raw 16kHz audio sample for `command_id` and return the stored prototype.
    pub fn enroll_audio(
        &mut self,
        command_id: impl Into<String>,
        sample_id: impl Into<String>,
        samples_16k: &[f32],
    ) -> Option<EnrolledSample> {
        let frames = self.embedder.extract(samples_16k);
        if frames.is_empty() {
            return None;
        }
        let sample = EnrolledSample {
            sample_id: sample_id.into(),
            command_id: command_id.into(),
            frames,
        };
        self.insert_prototype(sample.clone());
        Some(sample)
    }

    pub fn insert_prototype(&mut self, sample: EnrolledSample) {
        self.prototypes
            .entry(sample.command_id.clone())
            .or_default()
            .push(sample);
    }

    pub fn remove_sample(&mut self, command_id: &str, sample_id: &str) -> bool {
        if let Some(list) = self.prototypes.get_mut(command_id) {
            let before = list.len();
            list.retain(|s| s.sample_id != sample_id);
            return list.len() != before;
        }
        false
    }

    pub fn remove_command(&mut self, command_id: &str) {
        self.prototypes.remove(command_id);
    }

    pub fn sample_count(&self, command_id: &str) -> usize {
        self.prototypes.get(command_id).map_or(0, Vec::len)
    }

    /// Match a live 16kHz utterance against all enabled enrolled commands.
    pub fn match_audio(
        &self,
        samples_16k: &[f32],
        enabled_commands: &[String],
        config: &MatcherConfig,
    ) -> Option<MatchEvaluation> {
        let query = self.embedder.extract(samples_16k);
        if query.is_empty() {
            return None;
        }

        // Compute best similarity score per command using top-2 prototype average
        // (robust to a single fatigued or noisy sample).
        let mut command_scores: Vec<(String, f32)> = Vec::new();
        for cmd_id in enabled_commands {
            let Some(samples) = self.prototypes.get(cmd_id) else {
                continue;
            };
            if samples.is_empty() {
                continue;
            }

            let mut sims: Vec<f32> = samples
                .iter()
                .map(|proto| {
                    let dist = dtw_cosine_distance(&query, &proto.frames);
                    // Convert cosine DTW distance (0..=2) into calibrated confidence (0..=1).
                    (1.0 - (dist * 0.75)).clamp(0.0, 1.0)
                })
                .collect();
            sims.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));

            let score = if sims.len() >= 2 {
                0.65 * sims[0] + 0.35 * sims[1]
            } else {
                sims[0]
            };
            command_scores.push((cmd_id.clone(), score));
        }

        if command_scores.is_empty() {
            return None;
        }

        command_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let (best_cmd, best_score) = &command_scores[0];
        let runner_up = command_scores.get(1).map_or(0.0, |(_, s)| *s);
        let margin = (best_score - runner_up).max(0.0);

        let confidence_ok = *best_score >= config.confidence_threshold;
        let margin_ok = command_scores.len() == 1 || margin >= config.min_margin;
        let accepted = confidence_ok && margin_ok;

        let reject_reason = if accepted {
            None
        } else if !confidence_ok {
            Some(format!(
                "Below confidence threshold ({}% < {}%)",
                (best_score * 100.0).round() as i32,
                (config.confidence_threshold * 100.0).round() as i32
            ))
        } else {
            Some(format!(
                "Too close to runner-up (margin {}% < {}%)",
                (margin * 100.0).round() as i32,
                (config.min_margin * 100.0).round() as i32
            ))
        };

        let top_candidates = command_scores.iter().take(3).cloned().collect();

        Some(MatchEvaluation {
            command_id: best_cmd.clone(),
            confidence: *best_score,
            runner_up_margin: margin,
            accepted,
            top_candidates,
            reject_reason,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    /// Generate a synthetic multi-formant voiced burst with a configurable pitch trajectory.
    fn synth_vocalization(f1: f32, f2: f32, duration_sec: f32) -> Vec<f32> {
        let len = (16_000.0 * duration_sec) as usize;
        (0..len)
            .map(|i| {
                let t = i as f32 / 16_000.0;
                let env = (PI * t / duration_sec).sin().max(0.0);
                let s1 = (2.0 * PI * f1 * t).sin();
                let s2 = 0.6 * (2.0 * PI * f2 * t).sin();
                let s3 = 0.25 * (2.0 * PI * (f2 * 1.5) * t).sin();
                env * (s1 + s2 + s3) * 0.35
            })
            .collect()
    }

    #[test]
    fn matches_tempo_stretched_atypical_vocalization_correctly() {
        let mut matcher = CommandMatcher::default();

        // Enroll two distinct user sounds ("Click" vs "Scroll")
        let click_a = synth_vocalization(420.0, 1_900.0, 0.35);
        let click_b = synth_vocalization(430.0, 1_860.0, 0.42);
        let scroll_a = synth_vocalization(750.0, 1_150.0, 0.45);
        let scroll_b = synth_vocalization(780.0, 1_180.0, 0.50);

        matcher.enroll_audio("cmd-click", "s1", &click_a).unwrap();
        matcher.enroll_audio("cmd-click", "s2", &click_b).unwrap();
        matcher.enroll_audio("cmd-scroll", "s3", &scroll_a).unwrap();
        matcher.enroll_audio("cmd-scroll", "s4", &scroll_b).unwrap();

        // Speak "Click" 1.5x slower (simulating fatigued / stretched dysarthric articulation)
        let slow_click = synth_vocalization(425.0, 1_880.0, 0.58);
        let enabled = vec!["cmd-click".into(), "cmd-scroll".into()];
        let cfg = MatcherConfig {
            confidence_threshold: 0.65,
            min_margin: 0.05,
        };

        let result = matcher
            .match_audio(&slow_click, &enabled, &cfg)
            .expect("Expected a match evaluation");

        assert_eq!(result.command_id, "cmd-click");
        assert!(result.accepted, "Expected match to pass confidence & margin gates: {result:?}");
        assert!(result.reject_reason.is_none());
        assert_eq!(result.top_candidates.len(), 2);
        assert_eq!(result.top_candidates[0].0, "cmd-click");
    }

    #[test]
    fn reports_clear_reject_reason_when_confidence_below_threshold() {
        let mut matcher = CommandMatcher::default();
        let click = synth_vocalization(420.0, 1_900.0, 0.35);
        matcher.enroll_audio("cmd-click", "s1", &click).unwrap();

        let different = synth_vocalization(1_100.0, 2_800.0, 0.35);
        let enabled = vec!["cmd-click".into()];
        let cfg = MatcherConfig {
            confidence_threshold: 0.99,
            min_margin: 0.06,
        };

        let result = matcher.match_audio(&different, &enabled, &cfg).unwrap();
        assert!(!result.accepted);
        assert!(
            result
                .reject_reason
                .as_deref()
                .unwrap_or("")
                .contains("Below confidence threshold"),
            "Unexpected reject reason: {:?}",
            result.reject_reason
        );
    }
}
