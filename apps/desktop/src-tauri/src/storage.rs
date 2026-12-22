use std::collections::HashMap;
use std::path::{Path, PathBuf};

use allophone_protocol::{
    default_cancel_command, default_commands, default_confirm_command, default_dictation_phrases,
    DesktopAction, DictationModelInfo, DictationPhrase, FeedbackConfig, InputMode, MatcherConfig,
    TrainingJobRecord, VadConfig, VoiceCommand,
};
use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use uuid::Uuid;

/// Local SQLite profile and sample-file store (100% private, stored on user's machine).
pub struct ProfileStore {
    conn: Connection,
    samples_dir: PathBuf,
    dictation_dir: PathBuf,
    models_dir: PathBuf,
    runtime_dir: PathBuf,
}

impl ProfileStore {
    pub fn open(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        let samples_dir = data_dir.join("samples");
        let dictation_dir = data_dir.join("dictation_clips");
        let models_dir = data_dir.join("models");
        let runtime_dir = data_dir.join("runtime");
        std::fs::create_dir_all(&samples_dir)?;
        std::fs::create_dir_all(&dictation_dir)?;
        std::fs::create_dir_all(&models_dir)?;
        std::fs::create_dir_all(&runtime_dir)?;

        let db_path = data_dir.join("allophone_profile.sqlite");
        let conn = Connection::open(&db_path)
            .with_context(|| format!("Failed to open profile DB at {}", db_path.display()))?;

        let store = Self {
            conn,
            samples_dir,
            dictation_dir,
            models_dir,
            runtime_dir,
        };
        store.init_schema()?;
        store.seed_defaults_if_empty()?;
        store.ensure_confirmation_commands()?;
        Ok(store)
    }

    pub fn sample_wav_path(&self, sample_id: &str) -> PathBuf {
        self.samples_dir.join(format!("{sample_id}.wav"))
    }

    pub fn dictation_clip_path(&self, phrase_id: &str) -> PathBuf {
        self.dictation_dir.join(format!("{phrase_id}.wav"))
    }

    pub fn last_dictation_wav_path(&self) -> PathBuf {
        self.dictation_dir.join("_last_dictation.wav")
    }

    pub fn model_file_path(&self, filename: &str) -> PathBuf {
        self.models_dir.join(filename)
    }

    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS commands (
                id TEXT PRIMARY KEY,
                sort_order INTEGER NOT NULL DEFAULT 0,
                command_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS samples (
                sample_id TEXT PRIMARY KEY,
                command_id TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS dictation_clips (
                phrase_id TEXT PRIMARY KEY,
                duration_ms INTEGER NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS custom_phrases (
                id TEXT PRIMARY KEY,
                category TEXT NOT NULL,
                text TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    fn seed_defaults_if_empty(&self) -> Result<()> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM commands", [], |r| r.get(0))?;
        if count == 0 {
            for (idx, cmd) in default_commands().into_iter().enumerate() {
                self.upsert_command(&cmd, idx as i64)?;
            }
        }
        Ok(())
    }

    /// Ensure existing profiles created before ConfirmPending/CancelPending were added
    /// automatically receive both hands-free voice confirmation commands.
    fn ensure_confirmation_commands(&self) -> Result<()> {
        let commands = self.load_commands()?;
        if !commands
            .iter()
            .any(|c| c.action == DesktopAction::ConfirmPending)
        {
            self.upsert_command(&default_confirm_command(), -2)?;
        }
        if !commands
            .iter()
            .any(|c| c.action == DesktopAction::CancelPending)
        {
            self.upsert_command(&default_cancel_command(), -1)?;
        }
        Ok(())
    }

    pub fn load_commands(&self) -> Result<Vec<VoiceCommand>> {
        let mut stmt = self
            .conn
            .prepare("SELECT command_json FROM commands ORDER BY sort_order ASC, id ASC")?;
        let mut commands: Vec<VoiceCommand> = stmt
            .query_map([], |row| {
                let raw: String = row.get(0)?;
                Ok(raw)
            })?
            .filter_map(|res| res.ok())
            .filter_map(|raw| serde_json::from_str::<VoiceCommand>(&raw).ok())
            .collect();

        for cmd in &mut commands {
            cmd.sample_ids = self.load_sample_ids_for_command(&cmd.id)?;
        }
        Ok(commands)
    }

    pub fn load_sample_ids_for_command(&self, command_id: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT sample_id FROM samples WHERE command_id = ?1 ORDER BY created_at ASC")?;
        let ids = stmt
            .query_map(params![command_id], |row| row.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .collect();
        Ok(ids)
    }

    pub fn upsert_command(&self, command: &VoiceCommand, sort_order: i64) -> Result<()> {
        let json = serde_json::to_string(command)?;
        self.conn.execute(
            "INSERT INTO commands (id, sort_order, command_json) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET command_json = excluded.command_json",
            params![command.id, sort_order, json],
        )?;
        Ok(())
    }

    pub fn delete_command(&self, command_id: &str) -> Result<()> {
        let sample_ids = self.load_sample_ids_for_command(command_id)?;
        for sid in sample_ids {
            let _ = std::fs::remove_file(self.sample_wav_path(&sid));
        }
        self.conn
            .execute("DELETE FROM samples WHERE command_id = ?1", params![command_id])?;
        self.conn
            .execute("DELETE FROM commands WHERE id = ?1", params![command_id])?;
        Ok(())
    }

    pub fn record_sample_entry(&self, sample_id: &str, command_id: &str) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO samples (sample_id, command_id, created_at) VALUES (?1, ?2, ?3)",
            params![sample_id, command_id, now],
        )?;
        Ok(())
    }

    pub fn delete_sample_entry(&self, sample_id: &str) -> Result<()> {
        let _ = std::fs::remove_file(self.sample_wav_path(sample_id));
        self.conn
            .execute("DELETE FROM samples WHERE sample_id = ?1", params![sample_id])?;
        Ok(())
    }

    pub fn load_vad_config(&self) -> VadConfig {
        self.load_setting("vad_config").unwrap_or_default()
    }

    pub fn save_vad_config(&self, cfg: &VadConfig) -> Result<()> {
        self.save_setting("vad_config", cfg)
    }

    pub fn load_matcher_config(&self) -> MatcherConfig {
        self.load_setting("matcher_config").unwrap_or_default()
    }

    pub fn save_matcher_config(&self, cfg: &MatcherConfig) -> Result<()> {
        self.save_setting("matcher_config", cfg)
    }

    pub fn load_feedback_config(&self) -> FeedbackConfig {
        self.load_setting("feedback_config").unwrap_or_default()
    }

    pub fn save_feedback_config(&self, cfg: &FeedbackConfig) -> Result<()> {
        self.save_setting("feedback_config", cfg)
    }

    pub fn load_selected_device(&self) -> Option<String> {
        self.load_setting::<Option<String>>("selected_device")
            .flatten()
    }

    pub fn save_selected_device(&self, device_id: &Option<String>) -> Result<()> {
        self.save_setting("selected_device", device_id)
    }

    pub fn load_dictation_phrases(&self) -> Result<Vec<DictationPhrase>> {
        let mut stmt = self
            .conn
            .prepare("SELECT phrase_id, duration_ms FROM dictation_clips")?;
        let recorded_map: HashMap<String, u32> = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?))
            })?
            .filter_map(|r| r.ok())
            .collect();

        let mut cstmt = self.conn.prepare(
            "SELECT id, category, text FROM custom_phrases ORDER BY created_at DESC",
        )?;
        let mut phrases: Vec<DictationPhrase> = cstmt
            .query_map([], |row| {
                Ok(DictationPhrase {
                    id: row.get(0)?,
                    category: row.get(1)?,
                    text: row.get(2)?,
                    recorded: false,
                    duration_ms: None,
                    is_custom: true,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        phrases.extend(default_dictation_phrases());

        for p in &mut phrases {
            if let Some(&dur) = recorded_map.get(&p.id) {
                if self.dictation_clip_path(&p.id).exists() {
                    p.recorded = true;
                    p.duration_ms = Some(dur);
                }
            }
        }
        Ok(phrases)
    }

    pub fn add_custom_phrase(&self, id: &str, category: &str, text: &str) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO custom_phrases (id, category, text, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, category, text, now],
        )?;
        Ok(())
    }

    pub fn remove_custom_phrase(&self, phrase_id: &str) -> Result<()> {
        self.delete_dictation_clip_entry(phrase_id)?;
        self.conn.execute(
            "DELETE FROM custom_phrases WHERE id = ?1",
            params![phrase_id],
        )?;
        Ok(())
    }

    pub fn load_punctuation_enabled(&self) -> bool {
        self.load_setting("punctuation_enabled").unwrap_or(true)
    }

    pub fn save_punctuation_enabled(&self, enabled: bool) -> Result<()> {
        self.save_setting("punctuation_enabled", &enabled)
    }

    pub fn save_dictation_clip_entry(&self, phrase_id: &str, duration_ms: u32) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO dictation_clips (phrase_id, duration_ms, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(phrase_id) DO UPDATE SET duration_ms = excluded.duration_ms, created_at = excluded.created_at",
            params![phrase_id, duration_ms, now],
        )?;
        Ok(())
    }

    pub fn delete_dictation_clip_entry(&self, phrase_id: &str) -> Result<()> {
        let _ = std::fs::remove_file(self.dictation_clip_path(phrase_id));
        self.conn.execute(
            "DELETE FROM dictation_clips WHERE phrase_id = ?1",
            params![phrase_id],
        )?;
        Ok(())
    }

    pub fn load_or_create_device_fingerprint(&self) -> Result<String> {
        if let Some(existing) = self.load_setting::<String>("device_fingerprint") {
            return Ok(existing);
        }
        let fp = format!("anon-{}", Uuid::new_v4().simple());
        self.save_setting("device_fingerprint", &fp)?;
        Ok(fp)
    }

    pub fn load_input_mode(&self) -> InputMode {
        self.load_setting("input_mode").unwrap_or_default()
    }

    pub fn save_input_mode(&self, mode: InputMode) -> Result<()> {
        self.save_setting("input_mode", &mode)
    }

    pub fn load_whisper_cli_path(&self) -> Option<String> {
        self.load_setting::<Option<String>>("whisper_cli_path")
            .flatten()
    }

    pub fn save_whisper_cli_path(&self, path: &Option<String>) -> Result<()> {
        self.save_setting("whisper_cli_path", path)
    }

    pub fn load_active_model(&self) -> Option<DictationModelInfo> {
        let model: DictationModelInfo = self.load_setting("active_model")?;
        if Path::new(&model.file_path).exists() {
            Some(model)
        } else {
            None
        }
    }

    pub fn save_active_model(&self, model: &Option<DictationModelInfo>) -> Result<()> {
        self.save_setting("active_model", model)
    }

    pub fn load_active_job(&self) -> Option<TrainingJobRecord> {
        self.load_setting("active_job")
    }

    pub fn save_active_job(&self, job: &Option<TrainingJobRecord>) -> Result<()> {
        self.save_setting("active_job", job)
    }

    pub fn load_control_plane_url(&self) -> String {
        self.load_setting("control_plane_url")
            .unwrap_or_else(|| "http://127.0.0.1:8787".to_string())
    }

    pub fn save_control_plane_url(&self, url: &str) -> Result<()> {
        self.save_setting("control_plane_url", &url.to_string())
    }

    fn load_setting<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        let raw: String = self
            .conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .ok()?;
        serde_json::from_str(&raw).ok()
    }

    fn save_setting<T: serde::Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        self.conn.execute(
            "INSERT INTO settings (key, value_json) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![key, json],
        )?;
        Ok(())
    }
}
