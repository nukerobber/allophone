use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use allophone_command_matcher::{CommandMatcher, MfccEmbedder};
use allophone_core_audio::{
    compute_rms, read_wav_16k_mono, trim_silence, write_wav_16k_mono, AdaptiveVad,
    AudioCaptureHandle, VadEvent,
};
use allophone_dictation_engine::{
    apply_spoken_punctuation, detect_whisper_cli, WhisperCliTranscriber,
};
use allophone_protocol::{
    ActivationMode, AppStateSnapshot, CandidateScore, DesktopAction, DictationModelInfo,
    DictationPhrase, DictationState, FeedbackConfig, HudKind, HudNotification, InputMode,
    LastDictationRecord, ListeningState, MatchResult, MatcherConfig, TrainingJobRecord, VadConfig,
    VoiceCommand, CONFIRMATION_TIMEOUT_SECS, TARGET_SAMPLE_RATE,
};
use allophone_win_executor::{platform_executor, ActionExecutor, DryRunExecutor};
use anyhow::{anyhow, Result};
use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, UserAttentionType};
use uuid::Uuid;

use crate::hud;
use crate::storage::ProfileStore;

#[derive(Debug, Clone, Serialize)]
pub struct AudioLevelPayload {
    pub rms: f32,
    pub is_speaking: bool,
}

/// Core runtime state managed by Tauri across IPC commands and the audio worker thread.
pub struct EngineState {
    pub store: ProfileStore,
    pub matcher: CommandMatcher<MfccEmbedder>,
    pub listening_state: ListeningState,
    pub practice_mode: bool,
    pub manual_talk_active: bool,
    pub selected_device: Option<String>,
    pub vad_config: VadConfig,
    pub matcher_config: MatcherConfig,
    pub feedback_config: FeedbackConfig,
    pub commands: Vec<VoiceCommand>,
    pub pending_confirmation: Option<MatchResult>,
    pub recent_matches: Vec<MatchResult>,
    pub control_plane_url: String,
    pub input_mode: InputMode,
    pub device_fingerprint: String,
    pub whisper_cli_path: Option<String>,
    pub punctuation_enabled: bool,
    pub dictation_phrases: Vec<DictationPhrase>,
    pub active_model: Option<DictationModelInfo>,
    pub active_job: Option<TrainingJobRecord>,
    pub last_dictation: Option<LastDictationRecord>,
    pub recording_target_command: Option<String>,
    pub recording_dictation_phrase: Option<String>,
    pub recording_buffer: Vec<f32>,
    pub manual_talk_buffer: Vec<f32>,
    capture_handle: Option<AudioCaptureHandle>,
    vad_reset_tx: Option<mpsc::Sender<VadConfig>>,
}

impl EngineState {
    pub fn initialize(data_dir: &std::path::Path) -> Result<Self> {
        let store = ProfileStore::open(data_dir)?;
        let commands = store.load_commands()?;
        let vad_config = store.load_vad_config();
        let matcher_config = store.load_matcher_config();
        let feedback_config = store.load_feedback_config();
        let selected_device = store.load_selected_device();
        let control_plane_url = store.load_control_plane_url();
        let input_mode = store.load_input_mode();
        let device_fingerprint = store.load_or_create_device_fingerprint()?;
        let whisper_cli_path = store.load_whisper_cli_path();
        let punctuation_enabled = store.load_punctuation_enabled();
        let dictation_phrases = store.load_dictation_phrases()?;
        let active_model = store.load_active_model();
        let active_job = store.load_active_job();

        let mut matcher = CommandMatcher::default();
        for cmd in &commands {
            for sample_id in &cmd.sample_ids {
                let path = store.sample_wav_path(sample_id);
                if let Ok(samples) = read_wav_16k_mono(&path) {
                    let trimmed = trim_silence(&samples, vad_config.min_rms_floor, 80);
                    matcher.enroll_audio(cmd.id.clone(), sample_id.clone(), &trimmed);
                }
            }
        }

        Ok(Self {
            store,
            matcher,
            listening_state: ListeningState::Idle,
            practice_mode: true, // Safe Practice Mode ON by default for first-time users!
            manual_talk_active: false,
            selected_device,
            vad_config,
            matcher_config,
            feedback_config,
            commands,
            pending_confirmation: None,
            recent_matches: Vec::new(),
            control_plane_url,
            input_mode,
            device_fingerprint,
            whisper_cli_path,
            punctuation_enabled,
            dictation_phrases,
            active_model,
            active_job,
            last_dictation: None,
            recording_target_command: None,
            recording_dictation_phrase: None,
            recording_buffer: Vec::new(),
            manual_talk_buffer: Vec::new(),
            capture_handle: None,
            vad_reset_tx: None,
        })
    }

    pub fn snapshot(&self) -> AppStateSnapshot {
        AppStateSnapshot {
            listening_state: self.listening_state,
            practice_mode: self.practice_mode,
            manual_talk_active: self.manual_talk_active,
            selected_device: self.selected_device.clone(),
            vad_config: self.vad_config.clone(),
            matcher_config: self.matcher_config.clone(),
            feedback_config: self.feedback_config.clone(),
            commands: self.commands.clone(),
            pending_confirmation: self.pending_confirmation.clone(),
            recent_matches: self.recent_matches.clone(),
            control_plane_url: self.control_plane_url.clone(),
            dictation: DictationState {
                input_mode: self.input_mode,
                device_fingerprint: self.device_fingerprint.clone(),
                whisper_cli_path: self.whisper_cli_path.clone(),
                whisper_cli_detected: detect_whisper_cli(
                    self.whisper_cli_path.as_deref(),
                    self.store.runtime_dir(),
                )
                .map(|p| p.to_string_lossy().to_string()),
                punctuation_enabled: self.punctuation_enabled,
                phrases: self.dictation_phrases.clone(),
                active_model: self.active_model.clone(),
                active_job: self.active_job.clone(),
                last_dictation: self.last_dictation.clone(),
            },
        }
    }

    pub fn start_audio_pipeline(state_arc: Arc<Mutex<Self>>, app: AppHandle) -> Result<()> {
        let (device, vad_cfg) = {
            let guard = state_arc.lock().unwrap();
            if guard.capture_handle.is_some() {
                return Ok(());
            }
            (guard.selected_device.clone(), guard.vad_config.clone())
        };

        let (chunk_tx, chunk_rx) = mpsc::channel::<Vec<f32>>();
        let (vad_cfg_tx, vad_cfg_rx) = mpsc::channel::<VadConfig>();
        let handle = AudioCaptureHandle::start(device.as_deref(), chunk_tx)?;

        {
            let mut guard = state_arc.lock().unwrap();
            guard.capture_handle = Some(handle);
            guard.vad_reset_tx = Some(vad_cfg_tx);
        }

        let worker_state = Arc::clone(&state_arc);
        thread::spawn(move || {
            let mut vad = AdaptiveVad::new(vad_cfg);
            let real_exec = platform_executor();
            let dry_exec = DryRunExecutor;

            while let Ok(chunk) = chunk_rx.recv() {
                while let Ok(new_cfg) = vad_cfg_rx.try_recv() {
                    vad.update_config(new_cfg);
                }

                let (mode, activation, manual_active) = {
                    let mut guard = worker_state.lock().unwrap();
                    if guard.listening_state == ListeningState::RecordingSample {
                        guard.recording_buffer.extend_from_slice(&chunk);
                        let rms = compute_rms(&chunk);
                        let _ = app.emit(
                            "audio-level",
                            AudioLevelPayload {
                                rms,
                                is_speaking: rms > 0.015,
                            },
                        );
                        continue;
                    }
                    if guard.listening_state == ListeningState::Listening
                        && guard.vad_config.activation_mode != ActivationMode::HandsFree
                        && guard.manual_talk_active
                    {
                        guard.manual_talk_buffer.extend_from_slice(&chunk);
                        let rms = compute_rms(&chunk);
                        let _ = app.emit(
                            "audio-level",
                            AudioLevelPayload {
                                rms,
                                is_speaking: rms > 0.015,
                            },
                        );
                        continue;
                    }
                    (
                        guard.listening_state,
                        guard.vad_config.activation_mode,
                        guard.manual_talk_active,
                    )
                };

                if mode != ListeningState::Listening {
                    continue;
                }

                // In Push-to-Talk or Toggle-to-Talk mode, wait until manual_talk_active is engaged.
                if activation != ActivationMode::HandsFree {
                    if !manual_active {
                        let _ = app.emit(
                            "audio-level",
                            AudioLevelPayload {
                                rms: 0.0,
                                is_speaking: false,
                            },
                        );
                    }
                    continue;
                }

                for event in vad.process_chunk(&chunk) {
                    match event {
                        VadEvent::Level { rms, is_speaking } => {
                            let _ = app.emit(
                                "audio-level",
                                AudioLevelPayload { rms, is_speaking },
                            );
                        }
                        VadEvent::SpeechStart => {}
                        VadEvent::UtteranceComplete { samples, .. } => {
                            handle_utterance(
                                &worker_state,
                                &app,
                                &samples,
                                real_exec.as_ref(),
                                &dry_exec,
                            );
                        }
                    }
                }
            }
        });

        Ok(())
    }

    /// Stop the current WASAPI capture stream (if running) and restart it on the new microphone.
    pub fn switch_audio_device(
        state_arc: Arc<Mutex<Self>>,
        app: AppHandle,
        device_id: Option<String>,
    ) -> Result<AppStateSnapshot> {
        let was_running = {
            let mut guard = state_arc.lock().unwrap();
            let normalized = device_id.filter(|s| !s.trim().is_empty());
            guard.store.save_selected_device(&normalized)?;
            guard.selected_device = normalized;
            guard.manual_talk_active = false;
            guard.manual_talk_buffer.clear();
            let running = guard.capture_handle.is_some();
            // Dropping capture_handle stops the old WASAPI thread cleanly.
            guard.capture_handle = None;
            guard.vad_reset_tx = None;
            running
        };

        if was_running {
            Self::start_audio_pipeline(Arc::clone(&state_arc), app)?;
        }

        Ok(state_arc.lock().unwrap().snapshot())
    }

    /// Start or stop a manual Push-to-Talk / Toggle-to-Talk utterance capture.
    pub fn set_manual_talk(
        state_arc: Arc<Mutex<Self>>,
        app: AppHandle,
        active: bool,
    ) -> Result<AppStateSnapshot> {
        if active {
            Self::start_audio_pipeline(Arc::clone(&state_arc), app.clone())?;
            let (snapshot, hud_on, mode) = {
                let mut guard = state_arc.lock().unwrap();
                if guard.listening_state == ListeningState::RecordingSample {
                    return Ok(guard.snapshot());
                }
                guard.listening_state = ListeningState::Listening;
                guard.manual_talk_buffer.clear();
                guard.manual_talk_active = true;
                (
                    guard.snapshot(),
                    guard.feedback_config.hud_enabled,
                    guard.vad_config.activation_mode,
                )
            };
            let _ = app.emit("state-changed", &snapshot);
            hud::dispatch_hud_notification(
                &app,
                hud_on,
                HudNotification {
                    kind: HudKind::Practice,
                    title: if mode == ActivationMode::ToggleToTalk {
                        "Listening (Toggle-to-Talk)".into()
                    } else {
                        "Listening (Push-to-Talk)".into()
                    },
                    detail: if mode == ActivationMode::ToggleToTalk {
                        "Speak now · press Ctrl+Shift+Space again when done".into()
                    } else {
                        "Speak now · release Ctrl+Shift+Space to run".into()
                    },
                    expires_at: None,
                    auto_hide_ms: 0,
                },
            );
            return Ok(snapshot);
        }

        // Stop manual capture, trim silence, and evaluate utterance on a worker thread.
        let (raw_samples, min_floor, snapshot) = {
            let mut guard = state_arc.lock().unwrap();
            if !guard.manual_talk_active {
                return Ok(guard.snapshot());
            }
            guard.manual_talk_active = false;
            let buf = std::mem::take(&mut guard.manual_talk_buffer);
            (buf, guard.vad_config.min_rms_floor, guard.snapshot())
        };
        let _ = app.emit("state-changed", &snapshot);

        let trimmed = trim_silence(&raw_samples, min_floor, 80);
        if trimmed.len() >= 1_600 {
            let worker_state = Arc::clone(&state_arc);
            let worker_app = app.clone();
            thread::spawn(move || {
                let real_exec = platform_executor();
                let dry_exec = DryRunExecutor;
                handle_utterance(
                    &worker_state,
                    &worker_app,
                    &trimmed,
                    real_exec.as_ref(),
                    &dry_exec,
                );
            });
        } else {
            hud::hide_hud(&app);
        }

        Ok(snapshot)
    }

    /// Returns true only when BOTH Confirm Action and Cancel Action are enabled
    /// and have at least one enrolled voice sample.
    pub fn is_voice_confirmation_configured(&self) -> bool {
        let confirm_ready = self.commands.iter().any(|c| {
            c.action == DesktopAction::ConfirmPending && c.enabled && !c.sample_ids.is_empty()
        });
        let cancel_ready = self.commands.iter().any(|c| {
            c.action == DesktopAction::CancelPending && c.enabled && !c.sample_ids.is_empty()
        });
        confirm_ready && cancel_ready
    }

    /// Clear `pending_confirmation` if it has exceeded [`CONFIRMATION_TIMEOUT_SECS`].
    pub fn expire_stale_confirmation(&mut self) -> bool {
        let is_expired = self.pending_confirmation.as_ref().is_some_and(|pending| {
            Utc::now()
                .signed_duration_since(pending.timestamp)
                .num_seconds()
                >= CONFIRMATION_TIMEOUT_SECS
        });
        if is_expired {
            self.pending_confirmation = None;
            return true;
        }
        false
    }

    pub fn push_vad_update(&self) {
        if let Some(tx) = &self.vad_reset_tx {
            let _ = tx.send(self.vad_config.clone());
        }
    }

    pub fn finalize_recording(&mut self) -> Result<String> {
        let command_id = self
            .recording_target_command
            .take()
            .ok_or_else(|| anyhow!("No active sample recording session"))?;
        let raw_samples = std::mem::take(&mut self.recording_buffer);
        self.listening_state = ListeningState::Idle;

        let samples = trim_silence(&raw_samples, self.vad_config.min_rms_floor, 80);
        if samples.len() < 1_600 {
            return Err(anyhow!(
                "No clear voice detected (trimmed audio was <100ms). Please check your microphone and try speaking slightly longer."
            ));
        }

        let sample_id = format!("smp-{}", Uuid::new_v4().simple());
        let wav_path = self.store.sample_wav_path(&sample_id);
        write_wav_16k_mono(&wav_path, &samples)?;
        self.store.record_sample_entry(&sample_id, &command_id)?;

        self.matcher
            .enroll_audio(command_id.clone(), sample_id.clone(), &samples)
            .ok_or_else(|| anyhow!("Could not extract acoustic features from recording"))?;

        if let Some(cmd) = self.commands.iter_mut().find(|c| c.id == command_id) {
            cmd.sample_ids.push(sample_id.clone());
        }
        Ok(sample_id)
    }

    pub fn finalize_dictation_recording(&mut self) -> Result<u32> {
        let phrase_id = self
            .recording_dictation_phrase
            .take()
            .ok_or_else(|| anyhow!("No active dictation phrase recording session"))?;
        let raw_samples = std::mem::take(&mut self.recording_buffer);
        self.listening_state = ListeningState::Idle;

        let samples = trim_silence(&raw_samples, self.vad_config.min_rms_floor, 120);
        if samples.len() < 3_200 {
            return Err(anyhow!(
                "Recording was too short (<200ms). Please speak the full phrase at your natural pace."
            ));
        }

        let duration_ms = ((samples.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64) as u32;
        let wav_path = self.store.dictation_clip_path(&phrase_id);
        write_wav_16k_mono(&wav_path, &samples)?;
        self.store
            .save_dictation_clip_entry(&phrase_id, duration_ms)?;

        if let Some(phrase) = self.dictation_phrases.iter_mut().find(|p| p.id == phrase_id) {
            phrase.recorded = true;
            phrase.duration_ms = Some(duration_ms);
        }
        Ok(duration_ms)
    }
}

fn run_dictation_transcribe(
    state_arc: &Arc<Mutex<EngineState>>,
    app: &AppHandle,
    samples: &[f32],
    real_exec: &dyn ActionExecutor,
    dry_exec: &dyn ActionExecutor,
) {
    let setup = {
        let guard = state_arc.lock().unwrap();
        let Some(model) = guard.active_model.clone() else {
            return;
        };
        let resolved_cli = detect_whisper_cli(
            guard.whisper_cli_path.as_deref(),
            guard.store.runtime_dir(),
        )
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| guard.whisper_cli_path.clone());
        (
            model,
            resolved_cli,
            guard.punctuation_enabled,
            guard.practice_mode,
            guard.feedback_config.hud_enabled,
            guard.store.last_dictation_wav_path(),
        )
    };

    let (model, cli_path, punctuation_enabled, practice_mode, hud_enabled, last_wav_path) = setup;
    let transcriber = WhisperCliTranscriber::new(cli_path.as_deref(), &model.file_path, "en");

    match transcriber.transcribe(samples) {
        Ok(tx) => {
            if tx.clean_text.is_empty() {
                return;
            }
            let final_text = if punctuation_enabled {
                apply_spoken_punctuation(&tx.clean_text)
            } else {
                tx.clean_text.clone()
            };
            if final_text.is_empty() {
                return;
            }

            // Persist the latest dictated clip locally so the user can correct mistakes
            // and feed them back into their next Whisper LoRA fine-tuning dataset.
            let _ = write_wav_16k_mono(&last_wav_path, samples);
            let duration_ms = ((samples.len() as u64 * 1000) / TARGET_SAMPLE_RATE as u64) as u32;

            let trailing = if final_text.ends_with('\n') { "" } else { " " };
            let action = DesktopAction::TypeText {
                text: format!("{final_text}{trailing}"),
            };
            let exec: &dyn ActionExecutor = if practice_mode { dry_exec } else { real_exec };
            let executed = exec.execute(&action).is_ok();

            let now = Utc::now();
            let result = MatchResult {
                command_id: "dictation".into(),
                label: format!("Dictated: {final_text}"),
                confidence: 1.0,
                runner_up_margin: 1.0,
                accepted: true,
                executed,
                needs_confirmation: false,
                practice_mode,
                timestamp: now,
                candidates: Vec::new(),
                reject_reason: None,
            };

            let snapshot = {
                let mut guard = state_arc.lock().unwrap();
                guard.last_dictation = Some(LastDictationRecord {
                    raw_text: tx.clean_text,
                    final_text: final_text.clone(),
                    duration_ms,
                    timestamp: now,
                });
                guard.recent_matches.insert(0, result.clone());
                guard.recent_matches.truncate(15);
                guard.snapshot()
            };

            let _ = app.emit("command-matched", &result);
            let _ = app.emit("state-changed", &snapshot);
            hud::dispatch_hud_notification(
                app,
                hud_enabled,
                HudNotification {
                    kind: if practice_mode {
                        HudKind::Practice
                    } else {
                        HudKind::Executed
                    },
                    title: final_text,
                    detail: if practice_mode {
                        "Dictation simulated (Practice Mode)".into()
                    } else {
                        "Typed offline via Personal Whisper Model".into()
                    },
                    expires_at: None,
                    auto_hide_ms: 3_000,
                },
            );
        }
        Err(err) => {
            tracing::warn!(error = %err, "Offline dictation transcription failed");
            hud::dispatch_hud_notification(
                app,
                hud_enabled,
                HudNotification {
                    kind: HudKind::Ignored,
                    title: "Dictation Engine Unavailable".into(),
                    detail: err.to_string(),
                    expires_at: None,
                    auto_hide_ms: 3_500,
                },
            );
        }
    }
}

fn handle_utterance(
    state_arc: &Arc<Mutex<EngineState>>,
    app: &AppHandle,
    samples: &[f32],
    real_exec: &dyn ActionExecutor,
    dry_exec: &dyn ActionExecutor,
) {
    let input_mode = state_arc.lock().unwrap().input_mode;
    if input_mode == InputMode::DictationOnly {
        run_dictation_transcribe(state_arc, app, samples, real_exec, dry_exec);
        return;
    }

    let eval_info = {
        let guard = state_arc.lock().unwrap();
        let enabled_ids: Vec<String> = guard
            .commands
            .iter()
            .filter(|c| c.enabled && !c.sample_ids.is_empty())
            .map(|c| c.id.clone())
            .collect();

        let eval = guard
            .matcher
            .match_audio(samples, &enabled_ids, &guard.matcher_config);
        eval.and_then(|e| {
            let cmd = guard.commands.iter().find(|c| c.id == e.command_id)?.clone();
            let candidates: Vec<CandidateScore> = e
                .top_candidates
                .iter()
                .map(|(cid, score)| {
                    let lbl = guard
                        .commands
                        .iter()
                        .find(|c| &c.id == cid)
                        .map(|c| c.label.clone())
                        .unwrap_or_else(|| cid.clone());
                    CandidateScore {
                        command_id: cid.clone(),
                        label: lbl,
                        confidence: *score,
                    }
                })
                .collect();
            Some((
                e,
                cmd,
                candidates,
                guard.practice_mode,
                guard.feedback_config.hud_enabled,
            ))
        })
    };

    // In Hybrid mode, if no enrolled command matched with sufficient confidence,
    // fall through seamlessly to personal offline Whisper dictation.
    if input_mode == InputMode::Hybrid {
        let command_accepted = eval_info.as_ref().is_some_and(|(e, ..)| e.accepted);
        if !command_accepted {
            run_dictation_transcribe(state_arc, app, samples, real_exec, dry_exec);
            return;
        }
    }

    let Some((eval, cmd, candidates, practice_mode, hud_enabled)) = eval_info else {
        return;
    };

    let mut executed = false;
    let mut needs_confirmation = false;
    let mut result_label = cmd.label.clone();

    if eval.accepted {
        if cmd.action == DesktopAction::PauseListening {
            let mut guard = state_arc.lock().unwrap();
            guard.listening_state = ListeningState::Paused;
            guard.pending_confirmation = None;
            executed = true;
        } else if cmd.action == DesktopAction::ConfirmPending {
            let pending_action = {
                let mut guard = state_arc.lock().unwrap();
                guard.expire_stale_confirmation();
                guard.pending_confirmation.take().and_then(|pending| {
                    guard
                        .commands
                        .iter()
                        .find(|c| c.id == pending.command_id)
                        .map(|c| (pending.label, c.action.clone()))
                })
            };

            if let Some((pending_label, target_action)) = pending_action {
                let exec: &dyn ActionExecutor = if practice_mode { dry_exec } else { real_exec };
                if let Err(err) = exec.execute(&target_action) {
                    tracing::warn!(
                        error = %err,
                        command = %pending_label,
                        "Failed to execute confirmed desktop action"
                    );
                } else {
                    executed = true;
                    result_label = format!("Confirmed: {pending_label}");
                }
            } else {
                result_label = format!("{} (no pending action)", cmd.label);
            }
        } else if cmd.action == DesktopAction::CancelPending {
            let cancelled_label = {
                let mut guard = state_arc.lock().unwrap();
                guard.expire_stale_confirmation();
                guard.pending_confirmation.take().map(|p| p.label)
            };

            if let Some(label) = cancelled_label {
                executed = true;
                result_label = format!("Cancelled: {label}");
            } else {
                result_label = format!("{} (no pending action)", cmd.label);
            }
        } else if cmd.requires_confirmation {
            needs_confirmation = true;
            // Alert the user via the taskbar without stealing focus from the target window,
            // so confirming by voice executes the action in the right application.
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.request_user_attention(Some(UserAttentionType::Informational));
            }
        } else {
            let exec: &dyn ActionExecutor = if practice_mode { dry_exec } else { real_exec };
            if let Err(err) = exec.execute(&cmd.action) {
                tracing::warn!(error = %err, command = %cmd.label, "Failed to execute desktop action");
            } else {
                executed = true;
            }
        }
    }

    let result = MatchResult {
        command_id: cmd.id.clone(),
        label: result_label,
        confidence: eval.confidence,
        runner_up_margin: eval.runner_up_margin,
        accepted: eval.accepted,
        executed,
        needs_confirmation,
        practice_mode,
        timestamp: Utc::now(),
        candidates,
        reject_reason: eval.reject_reason,
    };

    let snapshot = {
        let mut guard = state_arc.lock().unwrap();
        if needs_confirmation {
            guard.pending_confirmation = Some(result.clone());
        }
        guard.recent_matches.insert(0, result.clone());
        guard.recent_matches.truncate(15);
        guard.snapshot()
    };

    let _ = app.emit("command-matched", &result);
    let _ = app.emit("state-changed", &snapshot);

    // Emit floating HUD & optional audio cue notification.
    let pct = (result.confidence * 100.0).round() as i32;
    let hud_notif = if !result.accepted {
        if practice_mode {
            Some(HudNotification {
                kind: HudKind::Ignored,
                title: format!("Ignored: {}", result.label),
                detail: result
                    .reject_reason
                    .clone()
                    .unwrap_or_else(|| format!("{pct}% confidence")),
                expires_at: None,
                auto_hide_ms: 2_400,
            })
        } else {
            None
        }
    } else if cmd.action == DesktopAction::PauseListening {
        Some(HudNotification {
            kind: HudKind::Paused,
            title: "Allophone Paused".into(),
            detail: "Listening paused by voice command".into(),
            expires_at: None,
            auto_hide_ms: 2_200,
        })
    } else if cmd.action == DesktopAction::ConfirmPending && result.executed {
        Some(HudNotification {
            kind: HudKind::Confirmed,
            title: result.label.clone(),
            detail: if practice_mode {
                format!("Simulated in Practice Mode · {pct}%")
            } else {
                format!("Executed · {pct}%")
            },
            expires_at: None,
            auto_hide_ms: 2_500,
        })
    } else if cmd.action == DesktopAction::CancelPending && result.executed {
        Some(HudNotification {
            kind: HudKind::Cancelled,
            title: result.label.clone(),
            detail: "Guarded action dismissed".into(),
            expires_at: None,
            auto_hide_ms: 2_400,
        })
    } else if result.needs_confirmation {
        Some(HudNotification {
            kind: HudKind::WaitingConfirm,
            title: format!("Confirm {}?", result.label),
            detail: "Say Confirm Action or Cancel Action".into(),
            expires_at: Some(
                result.timestamp + chrono::Duration::seconds(CONFIRMATION_TIMEOUT_SECS),
            ),
            auto_hide_ms: 0,
        })
    } else if result.executed {
        Some(HudNotification {
            kind: if practice_mode {
                HudKind::Practice
            } else {
                HudKind::Executed
            },
            title: result.label.clone(),
            detail: if practice_mode {
                format!("Practice Mode · {pct}% confidence")
            } else {
                format!("Executed · {pct}% confidence")
            },
            expires_at: None,
            auto_hide_ms: 2_800,
        })
    } else {
        None
    };

    if let Some(notif) = hud_notif {
        hud::dispatch_hud_notification(app, hud_enabled, notif);
    }

    // Fallback safety timer: auto-cancel unconfirmed guarded actions after CONFIRMATION_TIMEOUT_SECS.
    if needs_confirmation {
        let pending_ts = result.timestamp;
        let pending_label = result.label.clone();
        let timeout_state = Arc::clone(state_arc);
        let timeout_app = app.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(CONFIRMATION_TIMEOUT_SECS as u64));
            let expired = {
                let mut guard = timeout_state.lock().unwrap();
                let matches_this_pending = guard
                    .pending_confirmation
                    .as_ref()
                    .is_some_and(|p| p.timestamp == pending_ts);
                if matches_this_pending {
                    let practice = guard.practice_mode;
                    let hud_on = guard.feedback_config.hud_enabled;
                    guard.pending_confirmation = None;
                    guard.recent_matches.insert(
                        0,
                        MatchResult {
                            command_id: "cmd-cancel".into(),
                            label: format!("Auto-cancelled (timed out): {pending_label}"),
                            confidence: 1.0,
                            runner_up_margin: 1.0,
                            accepted: true,
                            executed: false,
                            needs_confirmation: false,
                            practice_mode: practice,
                            timestamp: Utc::now(),
                            candidates: Vec::new(),
                            reject_reason: None,
                        },
                    );
                    guard.recent_matches.truncate(15);
                    Some((guard.snapshot(), hud_on))
                } else {
                    None
                }
            };
            if let Some((snap, hud_on)) = expired {
                let _ = timeout_app.emit("state-changed", &snap);
                hud::dispatch_hud_notification(
                    &timeout_app,
                    hud_on,
                    HudNotification {
                        kind: HudKind::Cancelled,
                        title: format!("Auto-cancelled: {pending_label}"),
                        detail: "No confirmation received within 15s".into(),
                        expires_at: None,
                        auto_hide_ms: 2_400,
                    },
                );
            }
        });
    }
}
