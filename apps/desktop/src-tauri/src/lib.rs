mod engine;
mod hud;
mod storage;

use std::sync::{Arc, Mutex};

use allophone_core_audio::list_input_devices;
use allophone_dictation_engine::{build_dataset_tar, detect_whisper_cli, validate_ggml_model};
use allophone_protocol::{
    ActivationMode, AppStateSnapshot, AudioDeviceInfo, BaseWhisperModel, CreateTrainingJobRequest,
    DesktopAction, DictationModelInfo, FeedbackConfig, HudKind, HudNotification, InputMode,
    ListeningState, MatcherConfig, TrainingJobRecord, VadConfig, VoiceCommand,
    WhisperRuntimeStatus,
};
use allophone_win_executor::{platform_executor, ActionExecutor, DryRunExecutor};
use chrono::Utc;
use std::path::PathBuf;
use std::process::Command;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::engine::EngineState;

struct SharedEngine(Arc<Mutex<EngineState>>);

#[tauri::command]
fn get_state(state: State<'_, SharedEngine>) -> AppStateSnapshot {
    state.0.lock().unwrap().snapshot()
}

#[tauri::command]
fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    list_input_devices().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_audio_device(
    device_id: Option<String>,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = EngineState::switch_audio_device(Arc::clone(&state.0), app.clone(), device_id)
        .map_err(|e| e.to_string())?;
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn set_manual_talk(
    active: bool,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    EngineState::set_manual_talk(Arc::clone(&state.0), app, active).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_listening(
    enabled: bool,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    if enabled {
        EngineState::start_audio_pipeline(Arc::clone(&state.0), app.clone())
            .map_err(|e| e.to_string())?;
    }
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        if !enabled {
            guard.manual_talk_active = false;
            guard.manual_talk_buffer.clear();
        }
        guard.listening_state = if enabled {
            ListeningState::Listening
        } else {
            ListeningState::Paused
        };
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn set_practice_mode(
    enabled: bool,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> AppStateSnapshot {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard.practice_mode = enabled;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    snapshot
}

#[tauri::command]
fn update_vad_config(
    config: VadConfig,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_vad_config(&config)
            .map_err(|e| e.to_string())?;
        guard.vad_config = config;
        guard.push_vad_update();
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn update_matcher_config(
    config: MatcherConfig,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_matcher_config(&config)
            .map_err(|e| e.to_string())?;
        guard.matcher_config = config;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn update_feedback_config(
    config: FeedbackConfig,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let hud_enabled = config.hud_enabled;
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_feedback_config(&config)
            .map_err(|e| e.to_string())?;
        guard.feedback_config = config;
        guard.snapshot()
    };
    if !hud_enabled {
        hud::hide_hud(&app);
    }
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn test_hud_notification(state: State<'_, SharedEngine>, app: AppHandle) {
    let hud_enabled = state.0.lock().unwrap().feedback_config.hud_enabled;
    hud::dispatch_hud_notification(
        &app,
        hud_enabled,
        HudNotification {
            kind: HudKind::Practice,
            title: "Allophone HUD Preview".into(),
            detail: "Non-focus-stealing overlay active · clicks pass through".into(),
            expires_at: None,
            auto_hide_ms: 3_000,
        },
    );
}

#[tauri::command]
fn update_control_plane_url(
    url: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_control_plane_url(&url)
            .map_err(|e| e.to_string())?;
        guard.control_plane_url = url;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn upsert_command(
    mut command: VoiceCommand,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();

        // Guarding the confirmation or cancellation commands themselves would deadlock.
        if matches!(
            command.action,
            DesktopAction::ConfirmPending | DesktopAction::CancelPending
        ) {
            command.requires_confirmation = false;
        }

        // Check if user is turning Guarded mode ON when both voice confirmation commands aren't ready.
        let was_guarded = guard
            .commands
            .iter()
            .find(|c| c.id == command.id)
            .map(|c| c.requires_confirmation)
            .unwrap_or(false);

        if command.requires_confirmation && !was_guarded && !guard.is_voice_confirmation_configured()
        {
            return Err(
                "Both \"Confirm Action\" and \"Cancel Action\" must be enabled with at least one recorded sample before turning on Guarded mode."
                    .into(),
            );
        }

        let next_idx = guard.commands.len() as i64;
        guard
            .store
            .upsert_command(&command, next_idx)
            .map_err(|e| e.to_string())?;
        if let Some(existing) = guard.commands.iter_mut().find(|c| c.id == command.id) {
            let preserved_samples = existing.sample_ids.clone();
            *existing = command;
            existing.sample_ids = preserved_samples;
        } else {
            guard.commands.push(command);
        }
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn delete_command(
    command_id: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        let is_system_guard = guard.commands.iter().any(|c| {
            c.id == command_id
                && matches!(
                    c.action,
                    DesktopAction::ConfirmPending | DesktopAction::CancelPending
                )
        });
        if is_system_guard {
            return Err(
                "Built-in Confirm Action and Cancel Action commands cannot be deleted.".into(),
            );
        }
        guard
            .store
            .delete_command(&command_id)
            .map_err(|e| e.to_string())?;
        guard.matcher.remove_command(&command_id);
        guard.commands.retain(|c| c.id != command_id);
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn start_recording_sample(
    command_id: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    EngineState::start_audio_pipeline(Arc::clone(&state.0), app.clone())
        .map_err(|e| e.to_string())?;
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard.recording_buffer.clear();
        guard.recording_dictation_phrase = None;
        guard.recording_target_command = Some(command_id);
        guard.listening_state = ListeningState::RecordingSample;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn stop_recording_sample(
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard.finalize_recording().map_err(|e| e.to_string())?;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn set_input_mode(
    mode: InputMode,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        if mode != InputMode::CommandOnly && guard.active_model.is_none() {
            return Err(
                "No offline Whisper model is active yet. Download a trained personal model or import a local GGML model first."
                    .into(),
            );
        }
        guard
            .store
            .save_input_mode(mode)
            .map_err(|e| e.to_string())?;
        guard.input_mode = mode;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn set_whisper_cli_path(
    path: Option<String>,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        let normalized = path.filter(|s| !s.trim().is_empty());
        guard
            .store
            .save_whisper_cli_path(&normalized)
            .map_err(|e| e.to_string())?;
        guard.whisper_cli_path = normalized;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn start_recording_dictation_phrase(
    phrase_id: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    EngineState::start_audio_pipeline(Arc::clone(&state.0), app.clone())
        .map_err(|e| e.to_string())?;
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        if !guard.dictation_phrases.iter().any(|p| p.id == phrase_id) {
            return Err(format!("Unknown dictation phrase id: {phrase_id}"));
        }
        guard.recording_buffer.clear();
        guard.recording_target_command = None;
        guard.recording_dictation_phrase = Some(phrase_id);
        guard.listening_state = ListeningState::RecordingSample;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn stop_recording_dictation_phrase(
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .finalize_dictation_recording()
            .map_err(|e| e.to_string())?;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn get_dictation_clip_wav(
    phrase_id: String,
    state: State<'_, SharedEngine>,
) -> Result<tauri::ipc::Response, String> {
    let valid_prefix = phrase_id.starts_with("phr-")
        || phrase_id.starts_with("cst-")
        || phrase_id.starts_with("cor-");
    let valid_id = valid_prefix
        && phrase_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !valid_id {
        return Err("Invalid dictation phrase identifier".into());
    }
    let wav_path = {
        let guard = state.0.lock().unwrap();
        guard.store.dictation_clip_path(&phrase_id)
    };
    let bytes = std::fs::read(&wav_path)
        .map_err(|e| format!("Could not read recorded phrase audio: {e}"))?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
fn set_punctuation_enabled(
    enabled: bool,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_punctuation_enabled(enabled)
            .map_err(|e| e.to_string())?;
        guard.punctuation_enabled = enabled;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn add_custom_dictation_phrase(
    category: String,
    text: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let clean_text = text.trim().to_string();
    if clean_text.is_empty() {
        return Err("Please enter a phrase or vocabulary sentence to add.".into());
    }
    let clean_cat = {
        let c = category.trim();
        if c.is_empty() {
            "Custom".to_string()
        } else {
            c.to_string()
        }
    };
    let phrase_id = format!("cst-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);

    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .add_custom_phrase(&phrase_id, &clean_cat, &clean_text)
            .map_err(|e| e.to_string())?;
        guard.dictation_phrases = guard
            .store
            .load_dictation_phrases()
            .map_err(|e| e.to_string())?;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn remove_custom_dictation_phrase(
    phrase_id: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    if !(phrase_id.starts_with("cst-") || phrase_id.starts_with("cor-")) {
        return Err("Only custom phrases and saved corrections can be removed from the deck.".into());
    }
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .remove_custom_phrase(&phrase_id)
            .map_err(|e| e.to_string())?;
        guard.dictation_phrases = guard
            .store
            .load_dictation_phrases()
            .map_err(|e| e.to_string())?;
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn save_dictation_correction(
    corrected_text: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let clean = corrected_text.trim().to_string();
    if clean.is_empty() {
        return Err("Please enter the corrected text for the last dictated clip.".into());
    }

    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        let last = guard
            .last_dictation
            .clone()
            .ok_or_else(|| "No recent dictated audio clip is available to save.".to_string())?;
        let src_wav = guard.store.last_dictation_wav_path();
        if !src_wav.exists() {
            return Err("Recent dictated audio clip file is no longer available.".into());
        }

        let cor_id = format!("cor-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let dst_wav = guard.store.dictation_clip_path(&cor_id);
        std::fs::copy(&src_wav, &dst_wav)
            .map_err(|e| format!("Failed to save correction audio clip: {e}"))?;
        guard
            .store
            .add_custom_phrase(&cor_id, "Correction", &clean)
            .map_err(|e| e.to_string())?;
        guard
            .store
            .save_dictation_clip_entry(&cor_id, last.duration_ms)
            .map_err(|e| e.to_string())?;

        guard.last_dictation = None;
        guard.dictation_phrases = guard
            .store
            .load_dictation_phrases()
            .map_err(|e| e.to_string())?;
        guard.snapshot()
    };

    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn check_whisper_runtime(state: State<'_, SharedEngine>) -> WhisperRuntimeStatus {
    let guard = state.0.lock().unwrap();
    let managed = guard.store.runtime_dir().to_path_buf();
    let detected = detect_whisper_cli(guard.whisper_cli_path.as_deref(), &managed);
    WhisperRuntimeStatus {
        found: detected.is_some(),
        resolved_path: detected.map(|p| p.to_string_lossy().to_string()),
        managed_dir: managed.to_string_lossy().to_string(),
    }
}

/// One-click guided installer: downloads the official `whisper.cpp` Windows x64 binary zip
/// over HTTPS from GitHub Releases, extracts it into `AppData/runtime/`, and activates `whisper-cli.exe`.
#[tauri::command]
async fn install_whisper_cli(
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let runtime_dir = {
        let guard = state.0.lock().unwrap();
        guard.store.runtime_dir().to_path_buf()
    };
    std::fs::create_dir_all(&runtime_dir)
        .map_err(|e| format!("Could not prepare runtime folder: {e}"))?;

    let client = reqwest::Client::builder()
        .user_agent("Allophone-Desktop/0.2")
        .build()
        .map_err(|e| format!("Failed to initialize HTTPS client: {e}"))?;

    let release: serde_json::Value = client
        .get("https://api.github.com/repos/ggml-org/whisper.cpp/releases/latest")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub Releases API: {e}"))?
        .error_for_status()
        .map_err(|e| format!("GitHub Releases API error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    let asset_url = release["assets"]
        .as_array()
        .and_then(|assets| {
            assets.iter().find_map(|a| {
                let name = a["name"].as_str()?;
                if name.eq_ignore_ascii_case("whisper-bin-x64.zip")
                    || (name.to_ascii_lowercase().contains("bin-x64")
                        && name.to_ascii_lowercase().ends_with(".zip"))
                {
                    a["browser_download_url"].as_str().map(ToOwned::to_owned)
                } else {
                    None
                }
            })
        })
        .ok_or_else(|| {
            "Could not find whisper-bin-x64.zip in latest ggml-org/whisper.cpp release.".to_string()
        })?;

    let zip_bytes = client
        .get(&asset_url)
        .send()
        .await
        .map_err(|e| format!("Failed downloading whisper.cpp archive: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Download failed with HTTP error: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Failed reading downloaded zip bytes: {e}"))?;

    let zip_path = runtime_dir.join("whisper-bin-x64.zip");
    std::fs::write(&zip_path, &zip_bytes)
        .map_err(|e| format!("Failed saving whisper.cpp archive: {e}"))?;

    // Windows 10/11 includes `tar.exe` natively, which unpacks `.zip` cleanly with zero external deps.
    let extract_status = Command::new("tar")
        .arg("-xf")
        .arg(&zip_path)
        .arg("-C")
        .arg(&runtime_dir)
        .status()
        .map_err(|e| format!("Failed running tar extractor: {e}"))?;
    let _ = std::fs::remove_file(&zip_path);

    if !extract_status.success() {
        return Err("Failed to extract whisper-bin-x64.zip into runtime folder.".into());
    }

    let installed = detect_whisper_cli(None, &runtime_dir).ok_or_else(|| {
        "Extracted whisper.cpp archive, but could not locate whisper-cli.exe inside it.".to_string()
    })?;
    let installed_str = installed.to_string_lossy().to_string();

    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_whisper_cli_path(&Some(installed_str.clone()))
            .map_err(|e| e.to_string())?;
        guard.whisper_cli_path = Some(installed_str);
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn delete_dictation_phrase(
    phrase_id: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .delete_dictation_clip_entry(&phrase_id)
            .map_err(|e| e.to_string())?;
        if let Some(p) = guard
            .dictation_phrases
            .iter_mut()
            .find(|p| p.id == phrase_id)
        {
            p.recorded = false;
            p.duration_ms = None;
        }
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
async fn submit_training_job(
    base_model: BaseWhisperModel,
    language: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let (cp_url, fingerprint, clips) = {
        let guard = state.0.lock().unwrap();
        let mut collected = Vec::new();
        for p in &guard.dictation_phrases {
            if p.recorded {
                let path = guard.store.dictation_clip_path(&p.id);
                if let Ok(bytes) = std::fs::read(&path) {
                    collected.push((p.id.clone(), p.text.clone(), bytes));
                }
            }
        }
        if collected.len() < 5 {
            return Err(format!(
                "Record at least 5 phrases before starting training (currently {} recorded).",
                collected.len()
            ));
        }
        (
            guard.control_plane_url.trim_end_matches('/').to_string(),
            guard.device_fingerprint.clone(),
            collected,
        )
    };

    let clip_count = clips.len() as u32;
    let tar_bytes = build_dataset_tar(&clips).map_err(|e| e.to_string())?;

    let client = reqwest::Client::new();
    let create_req = CreateTrainingJobRequest {
        device_fingerprint: fingerprint,
        base_model,
        language,
        clip_count,
    };

    let created: TrainingJobRecord = client
        .post(format!("{cp_url}/v1/jobs"))
        .json(&create_req)
        .send()
        .await
        .map_err(|e| format!("Could not reach Control Plane at {cp_url}: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Control Plane rejected job creation: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid job response from Control Plane: {e}"))?;

    let queued: TrainingJobRecord = client
        .put(format!("{cp_url}/v1/jobs/{}/dataset", created.job_id))
        .body(tar_bytes)
        .send()
        .await
        .map_err(|e| format!("Failed to upload dataset archive: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Control Plane rejected dataset upload: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid upload response from Control Plane: {e}"))?;

    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_active_job(&Some(queued.clone()))
            .map_err(|e| e.to_string())?;
        guard.active_job = Some(queued);
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
async fn poll_training_job(
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let (cp_url, job_id) = {
        let guard = state.0.lock().unwrap();
        let Some(job) = &guard.active_job else {
            return Err("No active training job to poll.".into());
        };
        (
            guard.control_plane_url.trim_end_matches('/').to_string(),
            job.job_id,
        )
    };

    let client = reqwest::Client::new();
    let updated: TrainingJobRecord = client
        .get(format!("{cp_url}/v1/jobs/{job_id}"))
        .send()
        .await
        .map_err(|e| format!("Failed to reach Control Plane: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Control Plane error polling job: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid job status payload: {e}"))?;

    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_active_job(&Some(updated.clone()))
            .map_err(|e| e.to_string())?;
        guard.active_job = Some(updated);
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
async fn download_and_activate_model(
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let (cp_url, job, dest_path) = {
        let guard = state.0.lock().unwrap();
        let Some(job) = guard.active_job.clone() else {
            return Err("No active training job available.".into());
        };
        let filename = format!("{}-ggml-q5_0.bin", job.job_id);
        let path = guard.store.model_file_path(&filename);
        (
            guard.control_plane_url.trim_end_matches('/').to_string(),
            job,
            path,
        )
    };

    let client = reqwest::Client::new();
    let bytes = client
        .get(format!("{cp_url}/v1/jobs/{}/artifact", job.job_id))
        .send()
        .await
        .map_err(|e| format!("Failed to download personal model: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Model artifact not ready on Control Plane: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Failed reading downloaded artifact bytes: {e}"))?;

    std::fs::write(&dest_path, &bytes)
        .map_err(|e| format!("Failed to write personal model to disk: {e}"))?;
    let size_bytes = validate_ggml_model(&dest_path).map_err(|e| {
        let _ = std::fs::remove_file(&dest_path);
        e.to_string()
    })?;

    let model_info = DictationModelInfo {
        model_id: job.job_id.to_string(),
        label: format!("Personal Whisper ({:?})", job.base_model),
        base_model: job.base_model,
        file_path: dest_path.to_string_lossy().to_string(),
        size_bytes,
        eval_wer: job.metrics.as_ref().map(|m| m.eval_wer),
        eval_cer: job.metrics.as_ref().map(|m| m.eval_cer),
        installed_at: Utc::now(),
    };

    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_active_model(&Some(model_info.clone()))
            .map_err(|e| e.to_string())?;
        guard.active_model = Some(model_info);
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn import_local_ggml_model(
    file_path: String,
    label: Option<String>,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let path = PathBuf::from(file_path.trim());
    let size_bytes = validate_ggml_model(&path).map_err(|e| e.to_string())?;
    let display_label = label
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| "Local GGML Whisper Model".into());

    let model_info = DictationModelInfo {
        model_id: format!("local-{}", uuid::Uuid::new_v4().simple()),
        label: display_label,
        base_model: BaseWhisperModel::Small,
        file_path: path.to_string_lossy().to_string(),
        size_bytes,
        eval_wer: None,
        eval_cer: None,
        installed_at: Utc::now(),
    };

    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .save_active_model(&Some(model_info.clone()))
            .map_err(|e| e.to_string())?;
        guard.active_model = Some(model_info);
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn get_sample_wav(
    sample_id: String,
    state: State<'_, SharedEngine>,
) -> Result<tauri::ipc::Response, String> {
    let valid_id = sample_id.starts_with("smp-")
        && sample_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !valid_id {
        return Err("Invalid sample identifier".into());
    }

    let wav_path = {
        let guard = state.0.lock().unwrap();
        guard.store.sample_wav_path(&sample_id)
    };
    let bytes = std::fs::read(&wav_path)
        .map_err(|e| format!("Could not read sample audio file: {e}"))?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
fn delete_sample(
    command_id: String,
    sample_id: String,
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let snapshot = {
        let mut guard = state.0.lock().unwrap();
        guard
            .store
            .delete_sample_entry(&sample_id)
            .map_err(|e| e.to_string())?;
        guard.matcher.remove_sample(&command_id, &sample_id);
        if let Some(cmd) = guard.commands.iter_mut().find(|c| c.id == command_id) {
            cmd.sample_ids.retain(|id| id != &sample_id);
        }
        guard.snapshot()
    };
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn confirm_pending_action(
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> Result<AppStateSnapshot, String> {
    let (action_opt, label_opt, practice_mode, hud_enabled, snapshot) = {
        let mut guard = state.0.lock().unwrap();
        guard.expire_stale_confirmation();
        let practice = guard.practice_mode;
        let hud_on = guard.feedback_config.hud_enabled;
        let pending = guard.pending_confirmation.take();
        let label = pending.as_ref().map(|p| p.label.clone());
        let action = pending.and_then(|p| {
            guard
                .commands
                .iter()
                .find(|c| c.id == p.command_id)
                .map(|c| c.action.clone())
        });
        (action, label, practice, hud_on, guard.snapshot())
    };
    if let Some(action) = action_opt {
        if practice_mode {
            DryRunExecutor
                .execute(&action)
                .map_err(|e| e.to_string())?;
        } else {
            platform_executor()
                .execute(&action)
                .map_err(|e| e.to_string())?;
        }
        if let Some(lbl) = label_opt {
            hud::dispatch_hud_notification(
                &app,
                hud_enabled,
                HudNotification {
                    kind: HudKind::Confirmed,
                    title: format!("Confirmed: {lbl}"),
                    detail: if practice_mode {
                        "Simulated in Practice Mode".into()
                    } else {
                        "Executed".into()
                    },
                    expires_at: None,
                    auto_hide_ms: 2_400,
                },
            );
        }
    }
    let _ = app.emit("state-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn cancel_pending_action(
    state: State<'_, SharedEngine>,
    app: AppHandle,
) -> AppStateSnapshot {
    let (cancelled_label, hud_enabled, snapshot) = {
        let mut guard = state.0.lock().unwrap();
        let hud_on = guard.feedback_config.hud_enabled;
        let lbl = guard.pending_confirmation.take().map(|p| p.label);
        (lbl, hud_on, guard.snapshot())
    };
    if let Some(lbl) = cancelled_label {
        hud::dispatch_hud_notification(
            &app,
            hud_enabled,
            HudNotification {
                kind: HudKind::Cancelled,
                title: format!("Cancelled: {lbl}"),
                detail: "Guarded action dismissed".into(),
                expires_at: None,
                auto_hide_ms: 2_200,
            },
        );
    }
    let _ = app.emit("state-changed", &snapshot);
    snapshot
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("info,allophone=debug")
        .try_init();

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let panic_hotkey =
                        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Escape);
                    let talk_hotkey =
                        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);

                    if shortcut == &panic_hotkey && event.state() == ShortcutState::Pressed {
                        if let Some(shared) = app.try_state::<SharedEngine>() {
                            let (snapshot, hud_on) = {
                                let mut guard = shared.0.lock().unwrap();
                                guard.listening_state = ListeningState::Paused;
                                guard.manual_talk_active = false;
                                guard.manual_talk_buffer.clear();
                                guard.pending_confirmation = None;
                                (guard.snapshot(), guard.feedback_config.hud_enabled)
                            };
                            let _ = app.emit("state-changed", &snapshot);
                            hud::dispatch_hud_notification(
                                app,
                                hud_on,
                                HudNotification {
                                    kind: HudKind::Paused,
                                    title: "Allophone Paused".into(),
                                    detail: "Paused via Ctrl+Shift+Esc".into(),
                                    expires_at: None,
                                    auto_hide_ms: 2_200,
                                },
                            );
                        }
                    } else if shortcut == &talk_hotkey {
                        if let Some(shared) = app.try_state::<SharedEngine>() {
                            let (mode, currently_active) = {
                                let guard = shared.0.lock().unwrap();
                                (guard.vad_config.activation_mode, guard.manual_talk_active)
                            };
                            match (mode, event.state()) {
                                (ActivationMode::PushToTalk, ShortcutState::Pressed) => {
                                    if !currently_active {
                                        let _ = EngineState::set_manual_talk(
                                            Arc::clone(&shared.0),
                                            app.clone(),
                                            true,
                                        );
                                    }
                                }
                                (ActivationMode::PushToTalk, ShortcutState::Released) => {
                                    if currently_active {
                                        let _ = EngineState::set_manual_talk(
                                            Arc::clone(&shared.0),
                                            app.clone(),
                                            false,
                                        );
                                    }
                                }
                                (ActivationMode::ToggleToTalk, ShortcutState::Pressed) => {
                                    let _ = EngineState::set_manual_talk(
                                        Arc::clone(&shared.0),
                                        app.clone(),
                                        !currently_active,
                                    );
                                }
                                _ => {}
                            }
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("Failed to resolve OS app data directory");
            let engine = EngineState::initialize(&data_dir)?;
            let shared = SharedEngine(Arc::new(Mutex::new(engine)));
            app.manage(shared);

            // Configure transparent, click-through, non-focusable HUD window.
            hud::configure_hud_window(app.handle());

            // Register hardware Panic/Pause hotkey (Ctrl+Shift+Escape) and Talk hotkey (Ctrl+Shift+Space).
            let panic_shortcut =
                Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Escape);
            if let Err(err) = app.global_shortcut().register(panic_shortcut) {
                tracing::warn!(error = %err, "Could not register Ctrl+Shift+Escape global shortcut");
            }
            let talk_shortcut =
                Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);
            if let Err(err) = app.global_shortcut().register(talk_shortcut) {
                tracing::warn!(error = %err, "Could not register Ctrl+Shift+Space global shortcut");
            }

            // Accessible system tray with quick Pause/Show/Quit
            let show_item = MenuItem::with_id(app, "show", "Open Allophone", true, None::<&str>)?;
            let pause_item = MenuItem::with_id(
                app,
                "pause",
                "Pause Listening (Ctrl+Shift+Esc)",
                true,
                None::<&str>,
            )?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Allophone", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &pause_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .tooltip("Allophone — Personal Voice Access")
                .menu(&menu);
            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _tray = tray_builder
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "pause" => {
                        if let Some(shared) = app.try_state::<SharedEngine>() {
                            let (snapshot, hud_on) = {
                                let mut guard = shared.0.lock().unwrap();
                                guard.listening_state = ListeningState::Paused;
                                guard.pending_confirmation = None;
                                (guard.snapshot(), guard.feedback_config.hud_enabled)
                            };
                            let _ = app.emit("state-changed", &snapshot);
                            hud::dispatch_hud_notification(
                                app,
                                hud_on,
                                HudNotification {
                                    kind: HudKind::Paused,
                                    title: "Allophone Paused".into(),
                                    detail: "Paused from system tray".into(),
                                    expires_at: None,
                                    auto_hide_ms: 2_200,
                                },
                            );
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                // Ensure the hidden HUD overlay does not keep the process alive after main closes.
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            list_audio_devices,
            set_audio_device,
            set_manual_talk,
            set_listening,
            set_practice_mode,
            update_vad_config,
            update_matcher_config,
            update_feedback_config,
            test_hud_notification,
            update_control_plane_url,
            upsert_command,
            delete_command,
            start_recording_sample,
            stop_recording_sample,
            get_sample_wav,
            delete_sample,
            set_input_mode,
            set_whisper_cli_path,
            start_recording_dictation_phrase,
            stop_recording_dictation_phrase,
            get_dictation_clip_wav,
            delete_dictation_phrase,
            set_punctuation_enabled,
            add_custom_dictation_phrase,
            remove_custom_dictation_phrase,
            save_dictation_correction,
            check_whisper_runtime,
            install_whisper_cli,
            submit_training_job,
            poll_training_job,
            download_and_activate_model,
            import_local_ggml_model,
            confirm_pending_action,
            cancel_pending_action,
        ])
        .run(tauri::generate_context!())
        .expect("Error while running Allophone desktop application");
}
