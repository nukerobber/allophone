export type ActivationMode = 'hands_free' | 'push_to_talk' | 'toggle_to_talk';

export interface VadConfig {
  pause_tolerance_ms: number;
  min_speech_ms: number;
  max_utterance_ms: number;
  pre_roll_ms: number;
  energy_ratio_threshold: number;
  min_rms_floor: number;
  activation_mode: ActivationMode;
}

export interface MatcherConfig {
  confidence_threshold: number;
  min_margin: number;
}

export type KeyModifier = 'ctrl' | 'alt' | 'shift' | 'win';

export type DesktopAction =
  | { type: 'left_click' }
  | { type: 'double_click' }
  | { type: 'right_click' }
  | { type: 'scroll'; delta_y: number }
  | { type: 'key_press'; key: string }
  | { type: 'key_combo'; modifiers: KeyModifier[]; key: string }
  | { type: 'type_text'; text: string }
  | { type: 'undo_last' }
  | { type: 'pause_listening' }
  | { type: 'confirm_pending' }
  | { type: 'cancel_pending' };

export interface VoiceCommand {
  id: string;
  label: string;
  description: string;
  action: DesktopAction;
  requires_confirmation: boolean;
  enabled: boolean;
  sample_ids: string[];
}

export interface CandidateScore {
  command_id: string;
  label: string;
  confidence: number;
}

export interface MatchResult {
  command_id: string;
  label: string;
  confidence: number;
  runner_up_margin: number;
  accepted: boolean;
  executed: boolean;
  needs_confirmation: boolean;
  practice_mode: boolean;
  timestamp: string;
  candidates: CandidateScore[];
  reject_reason: string | null;
}

export type ListeningState = 'idle' | 'listening' | 'recording_sample' | 'paused';

export interface AudioDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
}

export interface FeedbackConfig {
  hud_enabled: boolean;
  sound_cues_enabled: boolean;
}

export type HudKind =
  | 'executed'
  | 'practice'
  | 'waiting_confirm'
  | 'confirmed'
  | 'cancelled'
  | 'ignored'
  | 'paused';

export interface HudNotification {
  kind: HudKind;
  title: string;
  detail: string;
  expires_at: string | null;
  auto_hide_ms: number;
}

export type InputMode = 'command_only' | 'hybrid' | 'dictation_only';

export type BaseWhisperModel = 'tiny' | 'base' | 'small';

export type TrainingJobStatus =
  | 'awaiting_dataset'
  | 'queued'
  | 'training'
  | 'converting'
  | 'ready'
  | 'failed'
  | 'shredded';

export interface DictationPhrase {
  id: string;
  category: string;
  text: string;
  recorded: boolean;
  duration_ms: number | null;
  is_custom?: boolean;
}

export interface LastDictationRecord {
  raw_text: string;
  final_text: string;
  duration_ms: number;
  timestamp: string;
}

export interface WhisperRuntimeStatus {
  found: boolean;
  resolved_path: string | null;
  managed_dir: string;
}

export interface DictationModelInfo {
  model_id: string;
  label: string;
  base_model: BaseWhisperModel;
  file_path: string;
  size_bytes: number;
  eval_wer: number | null;
  eval_cer: number | null;
  installed_at: string;
}

export interface TrainingMetrics {
  eval_wer: number;
  eval_cer: number;
  train_seconds: number;
  artifact_bytes: number;
}

export interface TrainingJobRecord {
  job_id: string;
  device_fingerprint: string;
  base_model: BaseWhisperModel;
  language: string;
  clip_count: number;
  status: TrainingJobStatus;
  progress_pct: number;
  message: string | null;
  metrics: TrainingMetrics | null;
  created_at: string;
  updated_at: string;
  audio_shredded_at: string | null;
  artifact_expires_at: string | null;
}

export interface DictationState {
  input_mode: InputMode;
  device_fingerprint: string;
  whisper_cli_path: string | null;
  whisper_cli_detected: string | null;
  punctuation_enabled: boolean;
  phrases: DictationPhrase[];
  active_model: DictationModelInfo | null;
  active_job: TrainingJobRecord | null;
  last_dictation: LastDictationRecord | null;
}

export interface AppStateSnapshot {
  listening_state: ListeningState;
  practice_mode: boolean;
  manual_talk_active: boolean;
  selected_device: string | null;
  vad_config: VadConfig;
  matcher_config: MatcherConfig;
  feedback_config: FeedbackConfig;
  commands: VoiceCommand[];
  pending_confirmation: MatchResult | null;
  recent_matches: MatchResult[];
  control_plane_url: string;
  dictation: DictationState;
}

export interface AudioLevelPayload {
  rms: number;
  is_speaking: boolean;
}
