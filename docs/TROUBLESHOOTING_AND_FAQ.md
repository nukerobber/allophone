# Allophone v0.2 Troubleshooting, FAQ & Quick Reference

Short answers to common problems, plus a 1-page cheat sheet you can keep handy.

---

## Quick Reference Cheat Sheet

### Global Hotkeys (Work in Any App)

| Keys | What it does |
|---|---|
| `Ctrl + Shift + Esc` | Pause Allophone right away and cancel any pending action |
| `Ctrl + Shift + Space` | Hold (Push-to-Talk) or press (Toggle-to-Talk) to speak |
| `Tab` / `Shift + Tab` | Move through buttons and controls with a keyboard |
| `Esc` | Close an open popup window |

### Spoken Punctuation (v0.2 Dictation)

| Say | Types | Say | Types |
|---|---|---|---|
| `period` / `full stop` | `.` | `new line` | Enter (once) |
| `comma` | `,` | `new paragraph` | Enter (twice) |
| `question mark` | `?` | `open quote` / `close quote` | `"` |
| `exclamation mark` | `!` | `open parenthesis` / `close parenthesis` | `(` / `)` |
| `colon` / `semicolon` | `:` / `;` | | |

---

## Common Questions

### Installing

**Windows says "Windows protected your PC" when I run the installer.**  
Early open-source builds are not code-signed yet. Click **More info**, then **Run anyway**. You can also check the file hash against `SHA256SUMS.txt` on the GitHub Release page, or build it yourself with `cargo tauri build`.

**Do I need Rust, Node.js, or Python?**  
No for v0.1 Voice Commands. Just run `Allophone_0.2.0_x64-setup.exe` and open Allophone from the Start Menu.  
For local v0.2 self-hosting, unzip `Allophone_0.2.0_User_SelfHost_Kit.zip` and double-click `Start-Allophone-User.bat`. Python 3 is only needed if you run the local trainer worker.

---

### Voice Commands & Microphone

**Allophone cuts me off before I finish speaking.**  
Open **Speech & Accessibility Settings** and raise **Pause Tolerance** to `1.8s–2.5s`.

**TV or room noise keeps triggering commands.**  
Try one of these:
1. Raise **Match Strictness** in Settings (for example, from `72%` to `80%`).
2. Switch **Activation Mode** to **Toggle-to-Talk** or **Push-to-Talk** (`Ctrl + Shift + Space`).
3. Open **Manage Samples**, click **Play** on each clip, and remove any noisy take.

**Allophone keeps ignoring my command.**  
Check **Top Candidate Scores** under the mic meter:
- If it says **Below confidence threshold**, lower **Match Strictness** a little, or add 1–2 samples recorded when your voice feels normal or tired.
- If it says **Too close to runner-up**, two commands sound too alike. Record a more distinct sound for one of them.

**I plugged in a USB headset and Allophone does not hear it.**  
Go to **Speech & Accessibility Settings**, click **Refresh** next to **Microphone Input**, and pick your headset.

---

### Guarded Mode & Windows Apps

**Why can't I turn Guarded mode on for a command?**  
Guarded mode needs both **Confirm Action** (yes) and **Cancel Action** (no) to be enabled with at least one sample each. That way you can always answer hands-free. Click the setup button at the top of the Commands tab to record them.

**Allophone works in Chrome and Notepad, but not in Task Manager or Admin windows.**  
Windows blocks normal apps from clicking or typing inside Administrator windows. If you need voice control there, close Allophone, right-click Allophone in the Start Menu, and pick **Run as administrator**.

---

### Personal Dictation (v0.2)

**My voice gets tired recording phrases. Do I have to finish all 30?**  
No. Stop whenever you need a break. Every clip saves right away. You can record 5 phrases a day across several days. Training works starting at **5 clips**.

**It says `Runtime Not Found` for `whisper-cli.exe`.**  
Open **Personal Dictation (v0.2)**, scroll to **Offline Runtime Configuration**, and click **One-Click Install whisper-cli.exe**.

**Dictation keeps mishearing a name or repeating a word.**  
Allophone already strips blank-audio tags and repetition loops. For names, emails, or terms it misses:
1. Click **Fix & Teach Allophone** right after a bad sentence and save the corrected text.
2. Or add the word under **Add Custom Vocabulary or Personal Phrase**, record it, and run **Submit Training Job** again.

**It says `Control Plane unreachable`.**  
That only means the optional training server is not running. Your v0.1 commands and any downloaded offline Whisper model still work fine without it. Start `Start-Allophone-User.bat` (or `cargo run -p allophone-control-plane`) when you want to train a model.

---

## Where Your Files Live & How to Delete Them

All your local voice data stays in one folder on your PC:

```text
%APPDATA%\org.allophone.desktop\
├── allophone_profile.sqlite   # Commands, settings, phrase list
├── samples\                   # v0.1 command WAV clips
├── dictation_clips\           # v0.2 phrase and correction WAV clips
├── models\                    # Downloaded offline Whisper .bin models
└── runtime\                   # One-click installed whisper-cli.exe
```

- **To back up:** Copy that folder to a USB drive.
- **To erase everything:** Close Allophone and delete `%APPDATA%\org.allophone.desktop\`. Nothing stays on a server because uploaded training audio is shredded right after training.
