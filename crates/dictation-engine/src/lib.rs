pub mod clean;
pub mod punctuation;
pub mod tar_pack;

use std::path::{Path, PathBuf};
use std::process::Command;

use allophone_core_audio::write_wav_16k_mono;
use anyhow::{anyhow, Context, Result};
use uuid::Uuid;

pub use clean::clean_whisper_transcript;
pub use punctuation::apply_spoken_punctuation;
pub use tar_pack::build_dataset_tar;

/// Auto-detect `whisper-cli.exe` (or `whisper-cli`) by searching the explicit user setting,
/// Allophone's managed runtime folder, system `PATH`, and common Windows install folders.
pub fn detect_whisper_cli(configured: Option<&str>, managed_dir: &Path) -> Option<PathBuf> {
    if let Some(explicit) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    let exe_names: &[&str] = if cfg!(windows) {
        &["whisper-cli.exe", "main.exe"]
    } else {
        &["whisper-cli", "main"]
    };

    // 1. Check Allophone's managed runtime folder (including nested zip extraction subdirs).
    for name in exe_names {
        let direct = managed_dir.join(name);
        if direct.is_file() {
            return Some(direct);
        }
    }
    if let Ok(entries) = std::fs::read_dir(managed_dir) {
        for entry in entries.flatten() {
            let sub = entry.path();
            if sub.is_dir() {
                for name in exe_names {
                    let nested = sub.join(name);
                    if nested.is_file() {
                        return Some(nested);
                    }
                }
            }
        }
    }

    // 2. Check PATH directories.
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in exe_names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    // 3. Common Windows tool locations.
    #[cfg(windows)]
    {
        let common = [
            r"C:\tools\whisper.cpp\whisper-cli.exe",
            r"C:\tools\whisper.cpp\build\bin\Release\whisper-cli.exe",
            r"C:\Program Files\whisper.cpp\whisper-cli.exe",
        ];
        for path in common {
            let p = PathBuf::from(path);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    None
}

/// Result of transcribing a 16kHz mono speech segment via an offline Whisper GGML model.
#[derive(Debug, Clone)]
pub struct TranscriptionResult {
    pub raw_text: String,
    pub clean_text: String,
}

/// Validate a local GGML/GGUF Whisper model binary before activating it.
pub fn validate_ggml_model(path: &Path) -> Result<u64> {
    let meta = std::fs::metadata(path)
        .with_context(|| format!("Model file not found at {}", path.display()))?;
    if meta.len() < 16 {
        return Err(anyhow!("Model file is too small to be a valid GGML binary"));
    }

    let mut header = [0_u8; 16];
    {
        use std::io::Read;
        let mut f = std::fs::File::open(path)?;
        f.read_exact(&mut header)?;
    }

    // Standard whisper.cpp GGML magic ("lmgg" / "ggml" / "ggjt" / "GGUF")
    // or dry-run integration marker ("ALLOPHONE_GGML_").
    let is_ggml = &header[..4] == b"lmgg"
        || &header[..4] == b"ggml"
        || &header[..4] == b"ggjt"
        || &header[..4] == b"GGUF"
        || header.starts_with(b"ALLOPHONE_GGML_");

    if !is_ggml {
        return Err(anyhow!(
            "File does not appear to be a valid whisper.cpp GGML/GGUF model"
        ));
    }

    Ok(meta.len())
}

/// Offline dictation transcriber backed by `whisper-cli` (from `whisper.cpp`),
/// keeping the desktop build free of CMake/LLVM requirements while running 100% offline.
#[derive(Debug, Clone)]
pub struct WhisperCliTranscriber {
    pub cli_path: PathBuf,
    pub model_path: PathBuf,
    pub language: String,
}

impl WhisperCliTranscriber {
    pub fn new(cli_path: Option<&str>, model_path: impl Into<PathBuf>, language: &str) -> Self {
        let resolved_cli = cli_path
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("whisper-cli"));
        Self {
            cli_path: resolved_cli,
            model_path: model_path.into(),
            language: language.to_string(),
        }
    }

    pub fn transcribe(&self, samples_16k: &[f32]) -> Result<TranscriptionResult> {
        if samples_16k.len() < 1_600 {
            return Ok(TranscriptionResult {
                raw_text: String::new(),
                clean_text: String::new(),
            });
        }

        let tmp_wav = std::env::temp_dir()
            .join(format!("allophone_dict_{}.wav", Uuid::new_v4().simple()));
        write_wav_16k_mono(&tmp_wav, samples_16k)?;

        let output_res = Command::new(&self.cli_path)
            .arg("-m")
            .arg(&self.model_path)
            .arg("-f")
            .arg(&tmp_wav)
            .arg("-l")
            .arg(&self.language)
            .arg("--no-timestamps")
            .output();

        // Always shred temporary speech clip immediately after transcription.
        let _ = std::fs::remove_file(&tmp_wav);

        let output = output_res.with_context(|| {
            format!(
                "Failed to execute '{}'. Configure your whisper-cli.exe path in Personal Dictation settings.",
                self.cli_path.display()
            )
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!("whisper-cli exited with error: {stderr}"));
        }

        let raw_text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let clean_text = clean_whisper_transcript(&raw_text);
        Ok(TranscriptionResult {
            raw_text,
            clean_text,
        })
    }
}
