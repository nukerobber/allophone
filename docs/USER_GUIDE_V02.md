# Allophone v0.2 User Guide

Allophone helps people with speech disabilities use a Windows PC by voice. It is made for dysarthria, slurred speech, slow pacing, quiet voices, stuttering, or any voice that normal speech software struggles with.

Allophone learns from your own recordings. Once set up, it works offline on your PC.

---

## What Allophone Can Do

You can use Allophone in three ways:

| Mode | What it does | What you need |
|---|---|---|
| **Commands Only (v0.1)** | Runs clicks, scrolling, shortcuts, and short text macros. | 3 to 5 recordings per command. No server needed. |
| **Hybrid (v0.2)** | Checks for a voice command first. If none matches, it types what you said. | A personal Whisper model (5 to 30+ recorded phrases). |
| **Dictation Only (v0.2)** | Types everything you say as text. Good for long emails or notes. | Same personal Whisper model. |

---

## Safety Controls

Allophone starts in a safe state so nothing breaks while you learn it:

- **Practice Mode starts ON.** Allophone shows what it heard without clicking or typing for real. Turn it off when you are ready for live control.
- **Instant pause key.** Press `Ctrl + Shift + Esc` from any window to pause Allophone right away.
- **Private by default.** Daily voice recognition stays on your PC. If you train a v0.2 dictation model on a server, no account is needed and your raw audio clips are deleted right after training finishes.

---

## Part 1: Voice Commands (v0.1)

![Allophone Voice Commands home screen](images/01-commands-home.png)

### 1. Record Your Voice Samples

1. Open Allophone and go to the **Voice Commands** tab.
2. Pick a command like **Click** or **Scroll Down**, then click **Record Samples**.
3. Click **Start Recording Sample**, make your sound, and click **Stop & Save Sample**.

You do not need clear dictionary speech. Short syllables, slurred words, or personal sounds all work as long as you can repeat them. Allophone trims silence from the start and end for you.

![Voice Samples recording modal with Play and Remove buttons](images/02-record-sample-modal.png)

Record **3 to 5 samples** per command. Click **Play** to check each clip. If there was loud room noise or a cough, click **Remove** and record again. Every clip saves right away, so you can stop and rest anytime.

### 2. Test in Practice Mode

1. Keep **Practice Mode: On (Safe)** turned on.
2. Click **Start Listening** and try saying a trained command.
3. Check the **Top Candidate Scores** bars under the mic meter:
   - A **green bar** means Allophone matched your command.
   - An **amber message** means it skipped the sound and explains why (too low confidence, or too close to another command).
4. When your commands match well, click **Practice Mode: On (Safe)** to switch to **Live OS Control: Active**.

### 3. Guarded Mode (Confirm and Cancel by Voice)

Risky commands like **Close Window (`Alt + F4`)** can use **Guarded: On**.

When a guarded command triggers, Allophone waits instead of running it right away. It does not steal focus from the window you are using.

- Say your **Confirm Action** command to run it.
- Say your **Cancel Action** command to cancel it.
- Stay quiet for **15 seconds** and it cancels on its own.

Before turning Guarded mode on, Allophone checks that both **Confirm Action** and **Cancel Action** have at least one sample recorded.

### 4. Add Custom Commands

Click **+ New Custom Command** to make your own voice triggers. You can bind them to:

- Keyboard shortcuts (like `Ctrl + Tab` or `Alt + Left`)
- Single keys (like `Space`, `Escape`, or `PageDown`)
- Saved text phrases (like your email address or a short reply)
- Mouse clicks, scrolling, or **Pause Listening**

---

## Part 2: Personal Dictation (v0.2)

Personal Dictation lets you type full sentences using a Whisper model trained on your own voice.

![Personal Dictation tab showing speech modes, spoken punctuation, and the phrase deck](images/03-dictation-studio-deck.png)

### Step 1: Record Phrases at Your Own Pace

1. Open the **Personal Dictation (v0.2)** tab.
2. Go to **Low-Fatigue Phrase Recording Deck**. There are 30 everyday sentences ready to use.
3. Click **Start Recording Phrase**, read the sentence naturally, and click **Stop & Save Clip**.
4. Use **Play** to check the clip, or **Next** / **Previous** to move along.

Do not force all 30 phrases in one day. Every clip saves right away. Recording 5 to 10 phrases a day works well and saves your voice. You need at least **5 clips** to run training, and 20 to 30 clips gives better accuracy.

### Step 2: Add Custom Words

Standard voice tools often miss names, medical words, or emails.

1. In the **Add Custom Vocabulary or Personal Phrase** box, pick a category (**Names**, **Medical**, **Email**, **Work**, or **Custom**).
2. Type a short sentence using the word you want Allophone to learn.
3. Click **+ Add to Deck**, then record it like any other phrase.

### Step 3: Train and Download Your Personal Model

![Personal Whisper LoRA training job status and one-click whisper-cli runtime setup](images/04-dictation-training-and-runtime.png)

1. Start your local training server:
   - If you downloaded **Allophone_0.2.0_User_SelfHost_Kit.zip**, unzip it and double-click **Start-Allophone-User.bat**.
   - If you are using a remote server, paste its `http://` or `https://` address into **Control Plane Endpoint** and click **Save & Test Connection**.
2. Pick a **Base Whisper Model**:
   - **Whisper Tiny** is fastest for CPU testing.
   - **Whisper Base** is a good middle option for older PCs.
   - **Whisper Small** gives the best accuracy and fits on 8 GB GPUs (like an AMD RX 7600 on Ubuntu ROCm or an NVIDIA GPU).
3. Click **Submit Training Job**. Allophone uploads your clips and checks progress every 3 seconds.
4. When the job says **READY**:
   - **Raw Audio Shredded** means your uploaded voice clips were deleted from the server.
   - **WER** (Word Error Rate) shows roughly how many words had errors on test clips. Lower is better (10% WER means about 9 out of 10 words were right).
5. Click **Download & Activate Offline Model**. Your `.bin` model is now stored on your PC.

### Step 4: Install `whisper-cli.exe`

Scroll down to **Offline Runtime Configuration (whisper-cli.exe)**:

- If it says **Runtime Detected**, you are done.
- If it says **Runtime Not Found**, click **One-Click Install whisper-cli.exe**. Allophone downloads the official `whisper.cpp` Windows runtime and sets it up for you.

You can also load any local `ggml-*.bin` model directly with **Import Existing Local GGML Model**.

### Step 5: Pick Your Dictation Mode

Scroll to the top of **Personal Dictation (v0.2)**:

- Pick **Hybrid (Commands + Dictation)** to use both commands and typing together.
- Pick **Dictation Only** when you just want to write text without triggering commands.

---

## Part 3: Punctuation and Fixing Mistakes

### Spoken Punctuation

With **Spoken Punctuation: On**, you can say punctuation out loud while dictating:

| What you say | What gets typed |
|---|---|
| `period` or `full stop` | `.` (capitalizes the next word) |
| `comma` | `,` |
| `question mark` | `?` (capitalizes the next word) |
| `exclamation mark` or `exclamation point` | `!` (capitalizes the next word) |
| `colon` / `semicolon` | `:` / `;` |
| `new line` | Presses Enter once |
| `new paragraph` | Presses Enter twice |
| `open quote` / `close quote` | `"` |
| `open parenthesis` / `close parenthesis` | `(` / `)` |

**Example:**

> You say: `"hi sam comma new line i will call at three period"`
>
> Allophone types:
> ```text
> hi sam,
> I will call at three.
> ```

### Teach Allophone When It Mishears a Word

When Allophone gets a sentence wrong, you can turn that clip into a training example:

1. Click **Fix & Teach Allophone** in the Live Monitor, or look at the **Incremental Correction Loop** box at the top of **Personal Dictation (v0.2)**.
2. Fix the text in the box so it matches what you actually said.
3. Click **Save Correction to Training Deck**.

Allophone saves that audio clip with your fixed text under **Correction**. Your next training run will learn from it.

---

## Part 4: Settings for Your Voice and Eyes

Open the **Speech & Accessibility Settings** tab to adjust how Allophone behaves.

![Speech and Accessibility Settings tab](images/05-settings-accessibility.png)

- **Pause Tolerance (0.4s to 2.5s):** How long Allophone waits before deciding you finished speaking. Raise this to `1.8s–2.5s` if you take breaths or pause mid-sentence.
- **Match Strictness (50% to 90%):** Raise it if background noise triggers commands. Lower it a bit on days when your voice feels tired.
- **Activation Mode:**
  - **Hands-Free:** Speak anytime.
  - **Push-to-Talk:** Hold `Ctrl + Shift + Space` (or the on-screen **Hold to Talk** button) while speaking, then let go.
  - **Toggle-to-Talk:** Press `Ctrl + Shift + Space` (or **Start Talk**) once to start, and press again when done.
- **Microphone Input:** Pick another mic or click **Refresh** after plugging in a headset.
- **Floating HUD Overlay:** Shows a small corner status pill over other apps. Mouse clicks pass right through it, and it never steals focus.
- **Gentle Audio Cues:** Plays soft chimes for matches, confirmations, and cancels. Turn it off anytime if you prefer silence.
- **High-Contrast Dark Mode:** Switches the app to a dark high-contrast theme with clear focus outlines.

![Allophone in High-Contrast Dark Mode with Hybrid dictation active](images/06-high-contrast-mode.png)

---

## Extra Help

Check [Troubleshooting, FAQ & Quick Reference](TROUBLESHOOTING_AND_FAQ.md) for common Windows issues, microphone tips, and a 1-page hotkey cheat sheet.
