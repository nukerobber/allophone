# Allophone

**Allophone** is an open-source, Windows-first personal voice access application built in **Rust** and **Tauri v2 (Svelte 5 + TypeScript)** for people with dysarthria, cerebral palsy, Parkinson's disease, stroke recovery, ALS, stuttering, or atypical speech.

Standard voice control software is trained on neurotypical speech and cuts users off during natural pauses. Allophone adapts to *your* voice—running inference **100% locally and offline**.

---

## Key Capabilities

- **Offline Few-Shot Voice Commands (v0.1):** Record 3–5 samples per command in whatever vocalization is most comfortable (slurred words, short syllables, or personal sounds). Pure-Rust MFCC + Delta + Delta² embeddings and Sakoe-Chiba DTW handle variable speaking speed and elongated syllables with zero external model downloads.
- **Adaptive Speech Pacing & Accuracy Diagnostics:** Pause-tolerant Voice Activity Detection (400–2500 ms) prevents mid-utterance cutoffs; leading/trailing silence is auto-trimmed on saved clips; live top-3 confidence bars and runner-up margin diagnostics make tuning transparent.
- **Hands-Free Safety & Guarded Mode:** Built-in **Confirm Action** ("yes") and **Cancel Action** ("no") voice commands plus a 15-second auto-cancel fallback let you guard destructive shortcuts (like `Alt+F4`) completely hands-free without stealing window focus. Hardware panic hotkey **`Ctrl + Shift + Esc`** pauses immediately from any window.
- **Outside-App Feedback:** Transparent, click-through, non-focus-stealing floating HUD pill and subtle, muteable Web Audio cues.
- **Flexible Input & Custom Macros:** Hands-Free VAD, Push-to-Talk, and Toggle-to-Talk (`Ctrl + Shift + Space` or on-screen switch buttons), live microphone switching, and a Custom Command Creator for shortcuts and typed text phrases.
- **Personal Whisper LoRA Dictation (v0.2):** Low-fatigue 30-phrase guided recording deck (auto-saves every clip locally), self-hosted Rust Control Plane with zero-retention audio shredding, pull-based Python PyTorch PEFT LoRA → `whisper.cpp` GGML worker (sized for 8 GB VRAM including AMD Radeon RX 7600 on Ubuntu ROCm 6.x), and offline **Hybrid** / **Dictation Only** typing with a dysarthric hallucination guard.

---

## Architecture Overview

| Component | Path | Stack | Role |
|---|---|---|---|
| **Protocol** | `crates/protocol` | Rust | Shared domain models, 30-phrase deck & Control Plane contracts |
| **Core Audio** | `crates/core-audio` | Rust (`cpal`, `hound`) | WASAPI mic capture, 16 kHz resampling, pause-tolerant VAD & silence trimming |
| **Command Matcher** | `crates/command-matcher` | Rust (`rustfft`) | Offline few-shot acoustic matching (39-dim MFCC+Δ+Δ² + DTW) |
| **Dictation Engine** | `crates/dictation-engine` | Rust | Offline `whisper-cli` GGML runner, hallucination filter & ustar TAR packager |
| **Windows Executor** | `crates/win-executor` | Rust (`windows`) | Native Win32 `SendInput` + safe Practice Mode dry-run layer |
| **Desktop App** | `apps/desktop` | Tauri v2 + Svelte 5 + TS | WCAG AAA accessible UI, click-through HUD, SQLite profiles & global hotkeys |
| **Control Plane** | `services/control-plane` | Rust (`axum`) | Self-hosted v0.2 training job queue with automatic zero-retention audio shredding |
| **GPU Trainer Worker** | `workers/whisper-trainer` | Python (PyTorch / PEFT) | Pull-based Whisper LoRA fine-tuning → GGML `q5_0` quantization + `--dry-run` mode |

---

## Getting Started (Windows)

### 1. Prerequisites
- **Node.js 20+**
- **Rust toolchain (`rustup`)** + **Visual Studio 2022 Desktop development with C++** (including Windows 10/11 SDK):
  ```powershell
  winget install Rustlang.Rustup
  ```
- **Tauri v2 CLI:**
  ```powershell
  cargo install tauri-cli --version "^2"
  ```

### 2. One-Click Launchers (All-in-One)
- **End Users (Self-Hosting v0.2 locally — no Rust/Node required):** Download **`Allophone_0.2.0_User_SelfHost_Kit.zip`** from [GitHub Releases](https://github.com/nukerobber/allophone/releases), unzip, and double-click **`Start-Allophone-User.bat`** (starts the local Control Plane, optional trainer worker, and installed Allophone Desktop app together).
- **Developers (Full Stack from Source):** Double-click **`scripts\dev\Start-Allophone-Dev.bat`** (or run `.\scripts\dev\Start-Allophone-Dev.ps1 -RunTests`) to run the Control Plane, trainer worker, and `cargo tauri dev` in one go and stop them cleanly on exit.

### 3. Manual CLI Commands (Developers)
```powershell
cargo test --workspace
cd apps\desktop
npm install
cargo tauri dev
```
- **Practice Mode** is ON by default so you can safely test commands before sending real OS clicks or keystrokes.
- Press **`Ctrl + Shift + Esc`** from any window to immediately pause listening.
- You can also preview the Svelte UI in a browser without Rust via `npm run dev` inside `apps\desktop`.

### 4. Manual v0.2 Training Pipeline Commands
1. Start the Rust Control Plane:
   ```powershell
   cargo run -p allophone-control-plane
   ```
2. Start the Python training worker (see [workers/whisper-trainer/README.md](workers/whisper-trainer/README.md) for AMD RX 7600 Ubuntu ROCm 6.x GPU setup or Windows `--dry-run` testing):
   ```powershell
   python workers\whisper-trainer\worker.py --dry-run
   ```

---

## Documentation & User Guides
- **[Allophone v0.2 User Guide](docs/USER_GUIDE_V02.md)** — Plain-language walkthrough for new users covering Voice Commands, Guarded Mode, Personal Dictation (v0.2), Spoken Punctuation, and the Correction Loop.
- **[Troubleshooting, FAQ & Printable Cheat Sheet](docs/TROUBLESHOOTING_AND_FAQ.md)** — Extra help, Windows tips, hotkeys, and local data backup/deletion instructions.
- **[Accessibility Contract](docs/ACCESSIBILITY.md)** — Screen-reader, keyboard, and vocal-fatigue UX standards.
- **[Privacy & Voice Data Contract](docs/PRIVACY.md)** — Offline-first and zero-retention voice data guarantees.

## License
Dual-licensed under **MIT** ([LICENSE-MIT](LICENSE-MIT)) or **Apache-2.0** at your option.
