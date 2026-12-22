import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppStateSnapshot,
  AudioDeviceInfo,
  AudioLevelPayload,
  BaseWhisperModel,
  FeedbackConfig,
  HudNotification,
  InputMode,
  MatchResult,
  MatcherConfig,
  VadConfig,
  VoiceCommand,
  WhisperRuntimeStatus,
} from './types';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

// ---------------------------------------------------------------------------
// Interactive Browser Preview Fallback (used only when running `npm run dev`
// outside Tauri so contributors can inspect and test the UI in any browser).
// ---------------------------------------------------------------------------
let previewState: AppStateSnapshot = {
  listening_state: 'idle',
  practice_mode: true,
  manual_talk_active: false,
  selected_device: null,
  vad_config: {
    pause_tolerance_ms: 1200,
    min_speech_ms: 140,
    max_utterance_ms: 4500,
    pre_roll_ms: 220,
    energy_ratio_threshold: 2.6,
    min_rms_floor: 0.012,
    activation_mode: 'hands_free',
  },
  matcher_config: {
    confidence_threshold: 0.72,
    min_margin: 0.06,
  },
  feedback_config: {
    hud_enabled: true,
    sound_cues_enabled: true,
  },
  commands: [
    {
      id: 'cmd-confirm',
      label: 'Confirm Action',
      description: 'Confirm and execute a pending guarded command hands-free by voice',
      action: { type: 'confirm_pending' },
      requires_confirmation: false,
      enabled: true,
      sample_ids: [],
    },
    {
      id: 'cmd-cancel',
      label: 'Cancel Action',
      description: 'Cancel and dismiss a pending guarded command hands-free by voice',
      action: { type: 'cancel_pending' },
      requires_confirmation: false,
      enabled: true,
      sample_ids: [],
    },
    {
      id: 'cmd-click',
      label: 'Click',
      description: 'Press left mouse button at current cursor position',
      action: { type: 'left_click' },
      requires_confirmation: false,
      enabled: true,
      sample_ids: ['smp-demo-1', 'smp-demo-2', 'smp-demo-3'],
    },
    {
      id: 'cmd-scroll-down',
      label: 'Scroll Down',
      description: 'Scroll active window downward',
      action: { type: 'scroll', delta_y: -360 },
      requires_confirmation: false,
      enabled: true,
      sample_ids: ['smp-demo-4', 'smp-demo-5'],
    },
    {
      id: 'cmd-scroll-up',
      label: 'Scroll Up',
      description: 'Scroll active window upward',
      action: { type: 'scroll', delta_y: 360 },
      requires_confirmation: false,
      enabled: true,
      sample_ids: [],
    },
    {
      id: 'cmd-enter',
      label: 'Enter',
      description: 'Press the Enter key',
      action: { type: 'key_press', key: 'Enter' },
      requires_confirmation: false,
      enabled: true,
      sample_ids: [],
    },
    {
      id: 'cmd-undo',
      label: 'Undo',
      description: 'Undo last action (Ctrl+Z)',
      action: { type: 'undo_last' },
      requires_confirmation: false,
      enabled: true,
      sample_ids: [],
    },
    {
      id: 'cmd-close-window',
      label: 'Close Window',
      description: 'Close active window (Alt+F4) — guarded by confirmation',
      action: { type: 'key_combo', modifiers: ['alt'], key: 'F4' },
      requires_confirmation: true,
      enabled: true,
      sample_ids: ['smp-demo-6', 'smp-demo-7', 'smp-demo-8'],
    },
  ],
  pending_confirmation: null,
  recent_matches: [],
  control_plane_url: 'http://127.0.0.1:8787',
  dictation: {
    input_mode: 'command_only',
    device_fingerprint: 'anon-browser-preview',
    whisper_cli_path: null,
    whisper_cli_detected: null,
    punctuation_enabled: true,
    phrases: [
      {
        id: 'phr-01',
        category: 'Everyday',
        text: 'Hello, thank you for taking the time to speak with me today.',
        recorded: false,
        duration_ms: null,
        is_custom: false,
      },
      {
        id: 'phr-02',
        category: 'Everyday',
        text: 'Please give me a moment while I finish writing my reply.',
        recorded: false,
        duration_ms: null,
        is_custom: false,
      },
      {
        id: 'phr-03',
        category: 'Scheduling',
        text: 'Let us schedule our next meeting for Tuesday morning at ten.',
        recorded: false,
        duration_ms: null,
        is_custom: false,
      },
      {
        id: 'phr-04',
        category: 'Computer',
        text: 'Open the browser and search for the latest accessibility notes.',
        recorded: false,
        duration_ms: null,
        is_custom: false,
      },
      {
        id: 'phr-05',
        category: 'Phonetics',
        text: 'Bright blue clouds drifted quietly above the silver bridge.',
        recorded: false,
        duration_ms: null,
        is_custom: false,
      },
    ],
    active_model: null,
    active_job: null,
    last_dictation: null,
  },
};

let previewRecordingTarget: string | null = null;
let previewRecordingPhrase: string | null = null;
const previewListeners: Array<(s: AppStateSnapshot) => void> = [];
const previewHudListeners: Array<(h: HudNotification) => void> = [];

function notifyPreview(): AppStateSnapshot {
  const clone = structuredClone(previewState);
  previewListeners.forEach((cb) => cb(clone));
  return clone;
}

export async function getState(): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('get_state');
  return structuredClone(previewState);
}

export async function listAudioDevices(): Promise<AudioDeviceInfo[]> {
  if (isTauriRuntime()) return invoke<AudioDeviceInfo[]>('list_audio_devices');
  return [{ id: 'default', name: 'System Default Microphone (Browser Preview)', is_default: true }];
}

export async function setAudioDevice(deviceId: string | null): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('set_audio_device', { deviceId });
  previewState.selected_device = deviceId;
  return notifyPreview();
}

export async function setManualTalk(active: boolean): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('set_manual_talk', { active });
  previewState.manual_talk_active = active;
  if (active) previewState.listening_state = 'listening';
  return notifyPreview();
}

export async function setListening(enabled: boolean): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('set_listening', { enabled });
  previewState.listening_state = enabled ? 'listening' : 'paused';
  return notifyPreview();
}

export async function setPracticeMode(enabled: boolean): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('set_practice_mode', { enabled });
  previewState.practice_mode = enabled;
  return notifyPreview();
}

export async function updateVadConfig(config: VadConfig): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('update_vad_config', { config });
  previewState.vad_config = config;
  return notifyPreview();
}

export async function updateMatcherConfig(config: MatcherConfig): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('update_matcher_config', { config });
  previewState.matcher_config = config;
  return notifyPreview();
}

export async function updateFeedbackConfig(config: FeedbackConfig): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('update_feedback_config', { config });
  previewState.feedback_config = config;
  return notifyPreview();
}

export async function testHudNotification(): Promise<void> {
  if (isTauriRuntime()) {
    await invoke<void>('test_hud_notification');
    return;
  }
  const notif: HudNotification = {
    kind: 'practice',
    title: 'Allophone HUD Preview',
    detail: 'Non-focus-stealing overlay active · clicks pass through',
    expires_at: null,
    auto_hide_ms: 3000,
  };
  previewHudListeners.forEach((cb) => cb(notif));
}

export async function updateControlPlaneUrl(url: string): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('update_control_plane_url', { url });
  previewState.control_plane_url = url;
  return notifyPreview();
}

export async function upsertCommand(command: VoiceCommand): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('upsert_command', { command });
  const isSystemGuardCmd =
    command.action.type === 'confirm_pending' || command.action.type === 'cancel_pending';
  const normalized: VoiceCommand = isSystemGuardCmd
    ? { ...command, requires_confirmation: false }
    : command;
  const idx = previewState.commands.findIndex((c) => c.id === normalized.id);
  const wasGuarded = idx >= 0 ? previewState.commands[idx].requires_confirmation : false;
  const confirmReady = previewState.commands.some(
    (c) => c.action.type === 'confirm_pending' && c.enabled && c.sample_ids.length > 0,
  );
  const cancelReady = previewState.commands.some(
    (c) => c.action.type === 'cancel_pending' && c.enabled && c.sample_ids.length > 0,
  );
  if (normalized.requires_confirmation && !wasGuarded && !(confirmReady && cancelReady)) {
    throw new Error(
      'Both "Confirm Action" and "Cancel Action" must be enabled with at least one recorded sample before turning on Guarded mode.',
    );
  }
  if (idx >= 0) {
    previewState.commands[idx] = {
      ...normalized,
      sample_ids: previewState.commands[idx].sample_ids,
    };
  } else {
    previewState.commands.push(normalized);
  }
  return notifyPreview();
}

export async function deleteCommand(commandId: string): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('delete_command', { commandId });
  previewState.commands = previewState.commands.filter((c) => c.id !== commandId);
  return notifyPreview();
}

export async function startRecordingSample(commandId: string): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('start_recording_sample', { commandId });
  previewRecordingTarget = commandId;
  previewState.listening_state = 'recording_sample';
  return notifyPreview();
}

export async function stopRecordingSample(): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('stop_recording_sample');
  if (previewRecordingTarget) {
    const cmd = previewState.commands.find((c) => c.id === previewRecordingTarget);
    if (cmd) {
      cmd.sample_ids.push(`smp-${Date.now()}`);
    }
  }
  previewRecordingTarget = null;
  previewState.listening_state = 'idle';
  return notifyPreview();
}

export async function playSampleAudio(sampleId: string): Promise<void> {
  const ctx = new AudioContext();
  try {
    if (isTauriRuntime()) {
      const raw = await invoke<ArrayBuffer>('get_sample_wav', { sampleId });
      const bufferCopy = raw instanceof ArrayBuffer ? raw.slice(0) : new Uint8Array(raw).buffer;
      const audioBuffer = await ctx.decodeAudioData(bufferCopy);
      await new Promise<void>((resolve) => {
        const src = ctx.createBufferSource();
        src.buffer = audioBuffer;
        src.connect(ctx.destination);
        src.onended = () => resolve();
        src.start();
      });
    } else {
      // Soft preview chime when running in browser preview mode.
      await new Promise<void>((resolve) => {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = 'sine';
        osc.frequency.value = 440;
        gain.gain.setValueAtTime(0.08, ctx.currentTime);
        gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.22);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.onended = () => resolve();
        osc.start();
        osc.stop(ctx.currentTime + 0.22);
      });
    }
  } finally {
    await ctx.close();
  }
}

export async function deleteSample(
  commandId: string,
  sampleId: string,
): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('delete_sample', { commandId, sampleId });
  const cmd = previewState.commands.find((c) => c.id === commandId);
  if (cmd) {
    cmd.sample_ids = cmd.sample_ids.filter((id) => id !== sampleId);
  }
  return notifyPreview();
}

export async function setInputMode(mode: InputMode): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('set_input_mode', { mode });
  if (mode !== 'command_only' && !previewState.dictation.active_model) {
    throw new Error('Activate a personal or local GGML model first.');
  }
  previewState.dictation.input_mode = mode;
  return notifyPreview();
}

export async function setWhisperCliPath(path: string | null): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('set_whisper_cli_path', { path });
  previewState.dictation.whisper_cli_path = path;
  return notifyPreview();
}

export async function startRecordingDictationPhrase(phraseId: string): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) {
    return invoke<AppStateSnapshot>('start_recording_dictation_phrase', { phraseId });
  }
  previewRecordingPhrase = phraseId;
  previewState.listening_state = 'recording_sample';
  return notifyPreview();
}

export async function stopRecordingDictationPhrase(): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('stop_recording_dictation_phrase');
  if (previewRecordingPhrase) {
    const phrase = previewState.dictation.phrases.find((p) => p.id === previewRecordingPhrase);
    if (phrase) {
      phrase.recorded = true;
      phrase.duration_ms = 2400;
    }
  }
  previewRecordingPhrase = null;
  previewState.listening_state = 'idle';
  return notifyPreview();
}

export async function playDictationPhrase(phraseId: string): Promise<void> {
  const ctx = new AudioContext();
  try {
    if (isTauriRuntime()) {
      const raw = await invoke<ArrayBuffer>('get_dictation_clip_wav', { phraseId });
      const bufferCopy = raw instanceof ArrayBuffer ? raw.slice(0) : new Uint8Array(raw).buffer;
      const audioBuffer = await ctx.decodeAudioData(bufferCopy);
      await new Promise<void>((resolve) => {
        const src = ctx.createBufferSource();
        src.buffer = audioBuffer;
        src.connect(ctx.destination);
        src.onended = () => resolve();
        src.start();
      });
    } else {
      await new Promise<void>((resolve) => {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.frequency.value = 523.25;
        gain.gain.setValueAtTime(0.06, ctx.currentTime);
        gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.2);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.onended = () => resolve();
        osc.start();
        osc.stop(ctx.currentTime + 0.2);
      });
    }
  } finally {
    await ctx.close();
  }
}

export async function deleteDictationPhrase(phraseId: string): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('delete_dictation_phrase', { phraseId });
  const phrase = previewState.dictation.phrases.find((p) => p.id === phraseId);
  if (phrase) {
    phrase.recorded = false;
    phrase.duration_ms = null;
  }
  return notifyPreview();
}

export async function submitTrainingJob(
  baseModel: BaseWhisperModel,
  language: string,
): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) {
    return invoke<AppStateSnapshot>('submit_training_job', { baseModel, language });
  }
  const recordedCount = previewState.dictation.phrases.filter((p) => p.recorded).length;
  if (recordedCount < 5) {
    throw new Error(`Record at least 5 phrases first (currently ${recordedCount} recorded).`);
  }
  const now = new Date().toISOString();
  previewState.dictation.active_job = {
    job_id: 'preview-job-001',
    device_fingerprint: previewState.dictation.device_fingerprint,
    base_model: baseModel,
    language,
    clip_count: recordedCount,
    status: 'ready',
    progress_pct: 100,
    message: 'Preview personal GGML model ready. Raw audio shredded.',
    metrics: { eval_wer: 0.11, eval_cer: 0.04, train_seconds: 95, artifact_bytes: 58_000_000 },
    created_at: now,
    updated_at: now,
    audio_shredded_at: now,
    artifact_expires_at: new Date(Date.now() + 24 * 3600 * 1000).toISOString(),
  };
  return notifyPreview();
}

export async function setPunctuationEnabled(enabled: boolean): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('set_punctuation_enabled', { enabled });
  previewState.dictation.punctuation_enabled = enabled;
  return notifyPreview();
}

export async function addCustomDictationPhrase(
  category: string,
  text: string,
): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) {
    return invoke<AppStateSnapshot>('add_custom_dictation_phrase', { category, text });
  }
  previewState.dictation.phrases.unshift({
    id: `cst-${Date.now().toString().slice(-6)}`,
    category: category || 'Custom',
    text,
    recorded: false,
    duration_ms: null,
    is_custom: true,
  });
  return notifyPreview();
}

export async function removeCustomDictationPhrase(phraseId: string): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) {
    return invoke<AppStateSnapshot>('remove_custom_dictation_phrase', { phraseId });
  }
  previewState.dictation.phrases = previewState.dictation.phrases.filter((p) => p.id !== phraseId);
  return notifyPreview();
}

export async function saveDictationCorrection(correctedText: string): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) {
    return invoke<AppStateSnapshot>('save_dictation_correction', { correctedText });
  }
  previewState.dictation.phrases.unshift({
    id: `cor-${Date.now().toString().slice(-6)}`,
    category: 'Correction',
    text: correctedText,
    recorded: true,
    duration_ms: previewState.dictation.last_dictation?.duration_ms ?? 1800,
    is_custom: true,
  });
  previewState.dictation.last_dictation = null;
  return notifyPreview();
}

export async function checkWhisperRuntime(): Promise<WhisperRuntimeStatus> {
  if (isTauriRuntime()) return invoke<WhisperRuntimeStatus>('check_whisper_runtime');
  return {
    found: Boolean(previewState.dictation.whisper_cli_detected),
    resolved_path: previewState.dictation.whisper_cli_detected,
    managed_dir: 'AppData/runtime',
  };
}

export async function installWhisperCli(): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('install_whisper_cli');
  previewState.dictation.whisper_cli_path = 'AppData/runtime/whisper-cli.exe';
  previewState.dictation.whisper_cli_detected = 'AppData/runtime/whisper-cli.exe';
  return notifyPreview();
}

export async function pollTrainingJob(): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('poll_training_job');
  return notifyPreview();
}

export async function downloadAndActivateModel(): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('download_and_activate_model');
  const job = previewState.dictation.active_job;
  previewState.dictation.active_model = {
    model_id: job?.job_id ?? 'preview-model',
    label: `Personal Whisper (${job?.base_model ?? 'base'})`,
    base_model: job?.base_model ?? 'base',
    file_path: 'AppData/models/preview-ggml-q5_0.bin',
    size_bytes: 58_000_000,
    eval_wer: job?.metrics?.eval_wer ?? 0.11,
    eval_cer: job?.metrics?.eval_cer ?? 0.04,
    installed_at: new Date().toISOString(),
  };
  return notifyPreview();
}

export async function importLocalGgmlModel(
  filePath: string,
  label: string | null,
): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) {
    return invoke<AppStateSnapshot>('import_local_ggml_model', { filePath, label });
  }
  previewState.dictation.active_model = {
    model_id: `local-${Date.now()}`,
    label: label || 'Imported Local GGML Model',
    base_model: 'small',
    file_path: filePath,
    size_bytes: 185_000_000,
    eval_wer: null,
    eval_cer: null,
    installed_at: new Date().toISOString(),
  };
  return notifyPreview();
}

export async function confirmPendingAction(): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('confirm_pending_action');
  previewState.pending_confirmation = null;
  return notifyPreview();
}

export async function cancelPendingAction(): Promise<AppStateSnapshot> {
  if (isTauriRuntime()) return invoke<AppStateSnapshot>('cancel_pending_action');
  previewState.pending_confirmation = null;
  return notifyPreview();
}

export async function onStateChanged(cb: (state: AppStateSnapshot) => void): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<AppStateSnapshot>('state-changed', (e) => cb(e.payload));
  }
  previewListeners.push(cb);
  return () => {
    const idx = previewListeners.indexOf(cb);
    if (idx >= 0) previewListeners.splice(idx, 1);
  };
}

export async function onAudioLevel(cb: (lvl: AudioLevelPayload) => void): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<AudioLevelPayload>('audio-level', (e) => cb(e.payload));
  }
  const timer = window.setInterval(() => {
    const active =
      previewState.listening_state === 'listening' ||
      previewState.listening_state === 'recording_sample';
    cb({
      rms: active ? 0.04 + Math.random() * 0.16 : 0,
      is_speaking: active && Math.random() > 0.65,
    });
  }, 180);
  return () => window.clearInterval(timer);
}

export async function onCommandMatched(cb: (m: MatchResult) => void): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<MatchResult>('command-matched', (e) => cb(e.payload));
  }
  return () => {};
}

export async function onHudEvent(cb: (h: HudNotification) => void): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<HudNotification>('hud-event', (e) => cb(e.payload));
  }
  previewHudListeners.push(cb);
  return () => {
    const idx = previewHudListeners.indexOf(cb);
    if (idx >= 0) previewHudListeners.splice(idx, 1);
  };
}
