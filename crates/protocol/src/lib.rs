use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Standard sample rate used across all Allophone audio pipelines (16 kHz mono).
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Built-in command ID used to confirm pending guarded actions by voice.
pub const CONFIRM_COMMAND_ID: &str = "cmd-confirm";

/// Built-in command ID used to cancel pending guarded actions by voice.
pub const CANCEL_COMMAND_ID: &str = "cmd-cancel";

/// Fallback timeout (seconds) after which an unconfirmed guarded action automatically cancels.
pub const CONFIRMATION_TIMEOUT_SECS: i64 = 15;

/// Listening activation mode designed for varied motor and vocal fatigue needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivationMode {
    /// Continuous listening gated by adaptive pause-tolerant VAD.
    HandsFree,
    /// Active only while a designated key or switch is held.
    PushToTalk,
    /// Press once to begin speaking, press again when finished.
    ToggleToTalk,
}

impl Default for ActivationMode {
    fn default() -> Self {
        Self::HandsFree
    }
}

/// Adaptive Voice Activity Detection settings tuned for atypical & dysarthric speech.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VadConfig {
    /// How long (ms) to wait during silence before finalizing an utterance.
    /// Higher values (1000–2500ms) prevent cutting off speakers with pauses or breath breaks.
    pub pause_tolerance_ms: u32,
    /// Minimum duration (ms) of voiced audio required to be considered a real command.
    pub min_speech_ms: u32,
    /// Maximum utterance duration (ms) before automatically finalizing.
    pub max_utterance_ms: u32,
    /// Pre-roll buffer (ms) preserved before speech onset so soft initial sounds are kept.
    pub pre_roll_ms: u32,
    /// Multiplier above the estimated background noise floor to trigger speech onset.
    pub energy_ratio_threshold: f32,
    /// Minimum RMS floor so completely quiet rooms do not trigger on electrical hiss.
    pub min_rms_floor: f32,
    pub activation_mode: ActivationMode,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            pause_tolerance_ms: 1_200,
            min_speech_ms: 140,
            max_utterance_ms: 4_500,
            pre_roll_ms: 220,
            energy_ratio_threshold: 2.6,
            min_rms_floor: 0.012,
            activation_mode: ActivationMode::HandsFree,
        }
    }
}

/// Confidence thresholds governing command matching and safety.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatcherConfig {
    /// Minimum normalized similarity score (0.0..=1.0) required to accept a match.
    pub confidence_threshold: f32,
    /// Minimum score gap between the best and second-best command to prevent ambiguous triggers.
    pub min_margin: f32,
}

impl Default for MatcherConfig {
    fn default() -> Self {
        Self {
            confidence_threshold: 0.72,
            min_margin: 0.06,
        }
    }
}

/// Modifier keys for desktop shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyModifier {
    Ctrl,
    Alt,
    Shift,
    Win,
}

/// Concrete desktop OS action executed when a voice command matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DesktopAction {
    LeftClick,
    DoubleClick,
    RightClick,
    Scroll { delta_y: i32 },
    KeyPress { key: String },
    KeyCombo { modifiers: Vec<KeyModifier>, key: String },
    TypeText { text: String },
    UndoLast,
    PauseListening,
    /// Confirms and executes the currently pending guarded action hands-free by voice.
    ConfirmPending,
    /// Cancels and dismisses the currently pending guarded action hands-free by voice.
    CancelPending,
}

/// User-defined voice command bound to one or more personal audio samples.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceCommand {
    pub id: String,
    pub label: String,
    pub description: String,
    pub action: DesktopAction,
    /// If true, Allophone asks for confirmation before executing (useful for Delete/Close).
    pub requires_confirmation: bool,
    pub enabled: bool,
    pub sample_ids: Vec<String>,
}

/// Individual command candidate score returned for live match diagnostics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateScore {
    pub command_id: String,
    pub label: String,
    pub confidence: f32,
}

/// Result of matching a spoken utterance against enrolled command prototypes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchResult {
    pub command_id: String,
    pub label: String,
    pub confidence: f32,
    pub runner_up_margin: f32,
    pub accepted: bool,
    pub executed: bool,
    pub needs_confirmation: bool,
    pub practice_mode: bool,
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub candidates: Vec<CandidateScore>,
    #[serde(default)]
    pub reject_reason: Option<String>,
}

/// High-level state of the desktop voice controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListeningState {
    Idle,
    Listening,
    RecordingSample,
    Paused,
}

/// Audio input device descriptor for settings selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// User preferences for hands-free feedback outside the main application window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackConfig {
    /// Show a floating, click-through, non-focus-stealing HUD pill in the corner of the screen.
    pub hud_enabled: bool,
    /// Play subtle, low-volume audio chimes for recognized/guarded/cancelled events.
    pub sound_cues_enabled: bool,
}

impl Default for FeedbackConfig {
    fn default() -> Self {
        Self {
            hud_enabled: true,
            sound_cues_enabled: true,
        }
    }
}

/// Visual/auditory tone category for floating HUD notifications and sound cues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudKind {
    Executed,
    Practice,
    WaitingConfirm,
    Confirmed,
    Cancelled,
    Ignored,
    Paused,
}

/// Payload emitted to the floating HUD overlay window and audio cue listener.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudNotification {
    pub kind: HudKind,
    pub title: String,
    pub detail: String,
    /// Optional countdown timestamp (ISO-8601) when `kind == HudKind::WaitingConfirm`.
    pub expires_at: Option<DateTime<Utc>>,
    /// Duration (ms) before the HUD automatically hides (ignored while waiting for confirm).
    pub auto_hide_ms: u64,
}

/// High-level speech routing mode for Allophone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    /// v0.1 mode: match utterances strictly against enrolled voice commands.
    CommandOnly,
    /// v0.2 hybrid mode: run matching voice commands first; otherwise transcribe & type text.
    Hybrid,
    /// v0.2 dictation mode: transcribe all utterances with the active personal Whisper model.
    DictationOnly,
}

impl Default for InputMode {
    fn default() -> Self {
        Self::CommandOnly
    }
}

/// Guided low-fatigue training phrase used to build a personal Whisper LoRA dataset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictationPhrase {
    pub id: String,
    pub category: String,
    pub text: String,
    pub recorded: bool,
    pub duration_ms: Option<u32>,
    /// True for user-added custom phrases or incremental dictation corrections.
    #[serde(default)]
    pub is_custom: bool,
}

/// Snapshot of the most recent live dictation clip saved for the incremental correction loop.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastDictationRecord {
    pub raw_text: String,
    pub final_text: String,
    pub duration_ms: u32,
    pub timestamp: DateTime<Utc>,
}

/// Status of the local offline `whisper-cli.exe` runtime.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhisperRuntimeStatus {
    pub found: bool,
    pub resolved_path: Option<String>,
    pub managed_dir: String,
}

/// Locally installed offline GGML Whisper model (personal LoRA fine-tune or local import).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictationModelInfo {
    pub model_id: String,
    pub label: String,
    pub base_model: BaseWhisperModel,
    pub file_path: String,
    pub size_bytes: u64,
    pub eval_wer: Option<f32>,
    pub eval_cer: Option<f32>,
    pub installed_at: DateTime<Utc>,
}

/// Snapshot of v0.2 Personal Dictation state included in [`AppStateSnapshot`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictationState {
    pub input_mode: InputMode,
    pub device_fingerprint: String,
    pub whisper_cli_path: Option<String>,
    #[serde(default)]
    pub whisper_cli_detected: Option<String>,
    #[serde(default = "default_true")]
    pub punctuation_enabled: bool,
    pub phrases: Vec<DictationPhrase>,
    pub active_model: Option<DictationModelInfo>,
    pub active_job: Option<TrainingJobRecord>,
    #[serde(default)]
    pub last_dictation: Option<LastDictationRecord>,
}

fn default_true() -> bool {
    true
}

/// Complete desktop application state snapshot sent to the Svelte UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStateSnapshot {
    pub listening_state: ListeningState,
    pub practice_mode: bool,
    /// True while Push-to-Talk or Toggle-to-Talk is actively capturing a command utterance.
    #[serde(default)]
    pub manual_talk_active: bool,
    pub selected_device: Option<String>,
    pub vad_config: VadConfig,
    pub matcher_config: MatcherConfig,
    pub feedback_config: FeedbackConfig,
    pub commands: Vec<VoiceCommand>,
    pub pending_confirmation: Option<MatchResult>,
    pub recent_matches: Vec<MatchResult>,
    pub control_plane_url: String,
    pub dictation: DictationState,
}

// ---------------------------------------------------------------------------
// Control Plane (v0.2 Personal Whisper LoRA Training) Shared Protocol
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BaseWhisperModel {
    Tiny,
    Base,
    Small,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrainingJobStatus {
    AwaitingDataset,
    Queued,
    Training,
    Converting,
    Ready,
    Failed,
    Shredded,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTrainingJobRequest {
    /// Anonymous client-generated public key fingerprint (no email/account required).
    pub device_fingerprint: String,
    pub base_model: BaseWhisperModel,
    pub language: String,
    pub clip_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingMetrics {
    pub eval_wer: f32,
    pub eval_cer: f32,
    pub train_seconds: u64,
    pub artifact_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingJobRecord {
    pub job_id: Uuid,
    pub device_fingerprint: String,
    pub base_model: BaseWhisperModel,
    pub language: String,
    pub clip_count: u32,
    pub status: TrainingJobStatus,
    pub progress_pct: u8,
    pub message: Option<String>,
    pub metrics: Option<TrainingMetrics>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Timestamp when raw audio clips were permanently shredded.
    pub audio_shredded_at: Option<DateTime<Utc>>,
    /// Timestamp when the trained model artifact will expire and be purged (24h TTL).
    #[serde(default)]
    pub artifact_expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerClaimRequest {
    pub worker_id: String,
    pub backend: String,
    pub vram_gb: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerCompleteRequest {
    pub worker_id: String,
    pub success: bool,
    pub error_message: Option<String>,
    pub metrics: Option<TrainingMetrics>,
    pub artifact_filename: Option<String>,
}

pub fn default_confirm_command() -> VoiceCommand {
    VoiceCommand {
        id: CONFIRM_COMMAND_ID.into(),
        label: "Confirm Action".into(),
        description: "Confirm and execute a pending guarded command hands-free by voice".into(),
        action: DesktopAction::ConfirmPending,
        requires_confirmation: false,
        enabled: true,
        sample_ids: vec![],
    }
}

pub fn default_cancel_command() -> VoiceCommand {
    VoiceCommand {
        id: CANCEL_COMMAND_ID.into(),
        label: "Cancel Action".into(),
        description: "Cancel and dismiss a pending guarded command hands-free by voice".into(),
        action: DesktopAction::CancelPending,
        requires_confirmation: false,
        enabled: true,
        sample_ids: vec![],
    }
}

/// Returns the accessible default command set shipped with Allophone v0.1.
pub fn default_commands() -> Vec<VoiceCommand> {
    vec![
        default_confirm_command(),
        default_cancel_command(),
        VoiceCommand {
            id: "cmd-click".into(),
            label: "Click".into(),
            description: "Press left mouse button at current cursor position".into(),
            action: DesktopAction::LeftClick,
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-double-click".into(),
            label: "Double Click".into(),
            description: "Double-click left mouse button".into(),
            action: DesktopAction::DoubleClick,
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-right-click".into(),
            label: "Right Click".into(),
            description: "Open context menu at cursor".into(),
            action: DesktopAction::RightClick,
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-scroll-down".into(),
            label: "Scroll Down".into(),
            description: "Scroll active window downward".into(),
            action: DesktopAction::Scroll { delta_y: -360 },
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-scroll-up".into(),
            label: "Scroll Up".into(),
            description: "Scroll active window upward".into(),
            action: DesktopAction::Scroll { delta_y: 360 },
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-enter".into(),
            label: "Enter".into(),
            description: "Press the Enter key".into(),
            action: DesktopAction::KeyPress {
                key: "Enter".into(),
            },
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-backspace".into(),
            label: "Backspace".into(),
            description: "Delete one character backwards".into(),
            action: DesktopAction::KeyPress {
                key: "Backspace".into(),
            },
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-copy".into(),
            label: "Copy".into(),
            description: "Copy selected content (Ctrl+C)".into(),
            action: DesktopAction::KeyCombo {
                modifiers: vec![KeyModifier::Ctrl],
                key: "C".into(),
            },
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-paste".into(),
            label: "Paste".into(),
            description: "Paste clipboard content (Ctrl+V)".into(),
            action: DesktopAction::KeyCombo {
                modifiers: vec![KeyModifier::Ctrl],
                key: "V".into(),
            },
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-undo".into(),
            label: "Undo".into(),
            description: "Undo last action (Ctrl+Z)".into(),
            action: DesktopAction::UndoLast,
            requires_confirmation: false,
            enabled: true,
            sample_ids: vec![],
        },
        VoiceCommand {
            id: "cmd-close-window".into(),
            label: "Close Window".into(),
            description: "Close active window (Alt+F4) — guarded by confirmation".into(),
            action: DesktopAction::KeyCombo {
                modifiers: vec![KeyModifier::Alt],
                key: "F4".into(),
            },
            requires_confirmation: true,
            enabled: true,
            sample_ids: vec![],
        },
    ]
}

/// Phonetically varied, practical 30-phrase low-fatigue starter deck for v0.2 personal LoRA training.
/// Users are encouraged to record 5–10 phrases per session across several days.
pub fn default_dictation_phrases() -> Vec<DictationPhrase> {
    let entries: &[(&str, &str, &str)] = &[
        ("phr-01", "Everyday", "Hello, thank you for taking the time to speak with me today."),
        ("phr-02", "Everyday", "Please give me a moment while I finish writing my reply."),
        ("phr-03", "Everyday", "I will send you the updated document later this afternoon."),
        ("phr-04", "Everyday", "Could you please repeat that last question slowly?"),
        ("phr-05", "Everyday", "Everything looks good on my end, let us move forward."),
        ("phr-06", "Scheduling", "Let us schedule our next meeting for Tuesday morning at ten."),
        ("phr-07", "Scheduling", "Wednesday afternoon works much better for my schedule."),
        ("phr-08", "Scheduling", "Please cancel Friday's appointment and move it to next week."),
        ("phr-09", "Scheduling", "I need a short fifteen minute break before we continue."),
        ("phr-10", "Scheduling", "Can you share the calendar invite and meeting link?"),
        ("phr-11", "Computer", "Open the browser and search for the latest accessibility notes."),
        ("phr-12", "Computer", "Save this file in the documents folder and close the window."),
        ("phr-13", "Computer", "Scroll down to the bottom of the page and check the summary."),
        ("phr-14", "Computer", "Copy the selected paragraph and paste it into a new email."),
        ("phr-15", "Computer", "Mute the microphone and lower the speaker volume slightly."),
        ("phr-16", "Messages", "Hi everyone, sorry I am running five minutes behind."),
        ("phr-17", "Messages", "Thanks for your patience, I appreciate your help very much."),
        ("phr-18", "Messages", "I have attached the invoice and receipt to this message."),
        ("phr-19", "Messages", "Please check the numbers in row four and column seven."),
        ("phr-20", "Messages", "Let me know if anything is missing or needs correction."),
        ("phr-21", "Numbers", "My confirmation code is zero four nine two eight six."),
        ("phr-22", "Numbers", "The package should arrive between three and five o'clock."),
        ("phr-23", "Numbers", "We ordered twelve boxes and received eleven yesterday."),
        ("phr-24", "Numbers", "Please call back on the main office extension fifty three."),
        ("phr-25", "Numbers", "The total comes to forty seven dollars and eighty cents."),
        ("phr-26", "Phonetics", "Bright blue clouds drifted quietly above the silver bridge."),
        ("phr-27", "Phonetics", "Fresh warm bread and cold water sat on the kitchen table."),
        ("phr-28", "Phonetics", "She carefully checked the fragile glass jars on each shelf."),
        ("phr-29", "Phonetics", "Quick yellow taxis crossed the busy intersection near dusk."),
        ("phr-30", "Phonetics", "Gentle rain fell steadily across the quiet garden path."),
    ];

    entries
        .iter()
        .map(|(id, category, text)| DictationPhrase {
            id: (*id).into(),
            category: (*category).into(),
            text: (*text).into(),
            recorded: false,
            duration_ms: None,
            is_custom: false,
        })
        .collect()
}
