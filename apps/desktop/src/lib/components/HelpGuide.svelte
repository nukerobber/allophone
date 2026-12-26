<script lang="ts">
  interface Props {
    onNavigateTab: (tab: 'commands' | 'dictation' | 'settings') => void;
  }

  let { onNavigateTab }: Props = $props();

  type HelpSection = 'quickstart' | 'guide' | 'faq';
  let section = $state<HelpSection>('quickstart');
  let faqQuery = $state('');

  interface FaqItem {
    group: string;
    question: string;
    answer: string;
  }

  const faqItems: FaqItem[] = [
    {
      group: 'Installing',
      question: 'Windows says "Windows protected your PC" when I run the installer.',
      answer:
        'Early open-source builds are not code-signed yet. Click "More info", then "Run anyway". You can also check the file hash against SHA256SUMS.txt on GitHub Releases, or build it yourself with cargo tauri build.',
    },
    {
      group: 'Installing',
      question: 'Do I need Rust, Node.js, or Python?',
      answer:
        'No for v0.1 Voice Commands. Just run the installer and open Allophone from the Start Menu. For local v0.2 self-hosting, unzip Allophone_0.2.0_User_SelfHost_Kit.zip and double-click Start-Allophone-User.bat. Python 3 is only needed if you run the local trainer worker.',
    },
    {
      group: 'Voice & Mic',
      question: 'Allophone cuts me off before I finish speaking.',
      answer:
        'Open Speech & Accessibility Settings and raise Pause Tolerance to 1.8s–2.5s so Allophone waits through breaths and pauses.',
    },
    {
      group: 'Voice & Mic',
      question: 'TV or room noise keeps triggering commands.',
      answer:
        'Raise Match Strictness in Settings (for example, from 72% to 80%), or switch Activation Mode to Toggle-to-Talk or Push-to-Talk (Ctrl + Shift + Space). You can also open Manage Samples, click Play on each clip, and remove any noisy take.',
    },
    {
      group: 'Voice & Mic',
      question: 'Allophone keeps ignoring my command.',
      answer:
        'Check Top Candidate Scores under the mic meter. If it says "Below confidence threshold", lower Match Strictness slightly or add 1–2 samples recorded when your voice feels normal or tired. If it says "Too close to runner-up", record a more distinct sound for one of the two commands.',
    },
    {
      group: 'Voice & Mic',
      question: 'I plugged in a USB headset and Allophone does not hear it.',
      answer:
        'Go to Speech & Accessibility Settings, click Refresh next to Microphone Input, and pick your headset.',
    },
    {
      group: 'Safety & Windows',
      question: 'Why can I not turn Guarded mode on for a command?',
      answer:
        'Guarded mode needs both Confirm Action (yes) and Cancel Action (no) to be enabled with at least one sample each so you can always answer hands-free. Click the setup button at the top of the Voice Commands tab to record them.',
    },
    {
      group: 'Safety & Windows',
      question: 'Allophone works in Chrome and Notepad, but not in Task Manager or Admin windows.',
      answer:
        'Windows blocks normal apps from clicking or typing inside Administrator windows. If you need voice control there, close Allophone, right-click Allophone in the Start Menu, and pick Run as administrator.',
    },
    {
      group: 'Dictation (v0.2)',
      question: 'My voice gets tired recording phrases. Do I have to finish all 30?',
      answer:
        'No. Stop whenever you need a break. Every clip saves right away. Recording 5 phrases a day across several days works well. Training works starting at 5 clips.',
    },
    {
      group: 'Dictation (v0.2)',
      question: 'It says "Runtime Not Found" for whisper-cli.exe.',
      answer:
        'Open Personal Dictation (v0.2), scroll to Offline Runtime Configuration, and click One-Click Install whisper-cli.exe.',
    },
    {
      group: 'Dictation (v0.2)',
      question: 'Dictation keeps mishearing a name or repeating a word.',
      answer:
        'Allophone already strips blank-audio tags and repetition loops. For names, emails, or terms it misses, click Fix & Teach Allophone right after a bad sentence and save the corrected text, or add the word under Add Custom Vocabulary or Personal Phrase and re-train.',
    },
    {
      group: 'Dictation (v0.2)',
      question: 'It says "Control Plane unreachable".',
      answer:
        'That only means the optional training server is not running right now. Your v0.1 commands and any downloaded offline Whisper model still work fine without it. Start Start-Allophone-User.bat when you want to train a new model.',
    },
  ];

  let filteredFaq = $derived.by(() => {
    const q = faqQuery.trim().toLowerCase();
    if (!q) return faqItems;
    return faqItems.filter(
      (item) =>
        item.question.toLowerCase().includes(q) ||
        item.answer.toLowerCase().includes(q) ||
        item.group.toLowerCase().includes(q),
    );
  });
</script>

<div class="help-layout">
  <div class="card help-nav-bar">
    <div class="subtab-row" role="tablist" aria-label="Help sections">
      <button
        type="button"
        role="tab"
        aria-selected={section === 'quickstart'}
        class={section === 'quickstart' ? 'btn btn-primary' : 'btn'}
        onclick={() => (section = 'quickstart')}
      >
        Quick Cheat Sheet
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={section === 'guide'}
        class={section === 'guide' ? 'btn btn-primary' : 'btn'}
        onclick={() => (section = 'guide')}
      >
        v0.2 Step-by-Step Guide
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={section === 'faq'}
        class={section === 'faq' ? 'btn btn-primary' : 'btn'}
        onclick={() => (section = 'faq')}
      >
        Troubleshooting &amp; FAQ
      </button>
    </div>
    <p class="help-intro">
      Built-in offline help. Short, plain steps for Voice Commands (v0.1) and Personal Dictation
      (v0.2).
    </p>
  </div>

  {#if section === 'quickstart'}
    <section class="card" aria-labelledby="modes-heading">
      <h2 id="modes-heading">Three Ways to Use Allophone</h2>
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Mode</th>
              <th>What it does</th>
              <th>What you need</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><strong>Commands Only (v0.1)</strong></td>
              <td>Runs clicks, scrolling, shortcuts, and short text macros.</td>
              <td>3 to 5 recordings per command. No server needed.</td>
            </tr>
            <tr>
              <td><strong>Hybrid (v0.2)</strong></td>
              <td>Checks for a voice command first. If none matches, types what you said.</td>
              <td>A personal Whisper model (5 to 30+ recorded phrases).</td>
            </tr>
            <tr>
              <td><strong>Dictation Only (v0.2)</strong></td>
              <td>Types everything you say as text. Good for emails or notes.</td>
              <td>Same personal Whisper model.</td>
            </tr>
          </tbody>
        </table>
      </div>
      <div class="jump-row">
        <button type="button" class="btn" onclick={() => onNavigateTab('commands')}>
          Go to Voice Commands
        </button>
        <button type="button" class="btn" onclick={() => onNavigateTab('dictation')}>
          Go to Personal Dictation (v0.2)
        </button>
        <button type="button" class="btn" onclick={() => onNavigateTab('settings')}>
          Go to Settings
        </button>
      </div>
    </section>

    <div class="two-col">
      <section class="card" aria-labelledby="hotkeys-heading">
        <h2 id="hotkeys-heading">Global Hotkeys (Work in Any App)</h2>
        <ul class="clean-list">
          <li>
            <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Esc</kbd> — Pause Allophone right away and
            cancel any pending action.
          </li>
          <li>
            <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Space</kbd> — Hold (Push-to-Talk) or press
            (Toggle-to-Talk) to speak.
          </li>
          <li><kbd>Tab</kbd> / <kbd>Shift</kbd> + <kbd>Tab</kbd> — Move through all controls.</li>
          <li><kbd>Esc</kbd> — Close an open popup window.</li>
        </ul>
      </section>

      <section class="card" aria-labelledby="safety-heading">
        <h2 id="safety-heading">Safety Controls</h2>
        <ul class="clean-list">
          <li>
            <strong>Practice Mode starts ON.</strong> Allophone shows what it heard without real
            clicks or typing until you switch to Live OS Control.
          </li>
          <li>
            <strong>Guarded Mode.</strong> Risky actions wait for your <em>Confirm Action</em>
            (yes) or <em>Cancel Action</em> (no) voice command, and cancel automatically after 15
            seconds.
          </li>
          <li>
            <strong>Private by default.</strong> Daily voice recognition stays offline on your PC.
          </li>
        </ul>
      </section>
    </div>

    <section class="card" aria-labelledby="punct-sheet-heading">
      <h2 id="punct-sheet-heading">Spoken Punctuation (v0.2 Dictation)</h2>
      <p class="desc">
        With <strong>Spoken Punctuation: On</strong>, say these words out loud while dictating:
      </p>
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Say</th>
              <th>Types</th>
              <th>Say</th>
              <th>Types</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td><code>period</code> / <code>full stop</code></td>
              <td><code>.</code> (capitalizes next word)</td>
              <td><code>new line</code></td>
              <td>Enter (once)</td>
            </tr>
            <tr>
              <td><code>comma</code></td>
              <td><code>,</code></td>
              <td><code>new paragraph</code></td>
              <td>Enter (twice)</td>
            </tr>
            <tr>
              <td><code>question mark</code></td>
              <td><code>?</code> (capitalizes next word)</td>
              <td><code>open quote</code> / <code>close quote</code></td>
              <td><code>"</code></td>
            </tr>
            <tr>
              <td><code>exclamation mark</code></td>
              <td><code>!</code> (capitalizes next word)</td>
              <td><code>open parenthesis</code> / <code>close parenthesis</code></td>
              <td><code>(</code> / <code>)</code></td>
            </tr>
            <tr>
              <td><code>colon</code> / <code>semicolon</code></td>
              <td><code>:</code> / <code>;</code></td>
              <td></td>
              <td></td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>
  {:else if section === 'guide'}
    <section class="card guide-section" aria-labelledby="part1-heading">
      <h2 id="part1-heading">Part 1: Voice Commands (v0.1)</h2>
      <figure class="guide-figure">
        <img src="/guide/01-commands-home.png" alt="Allophone Voice Commands home screen" />
        <figcaption>The Voice Commands tab with Practice Mode, live monitor, and Confirm/Cancel commands.</figcaption>
      </figure>

      <h3>1. Record Your Voice Samples</h3>
      <ol class="step-list">
        <li>Go to the <strong>Voice Commands</strong> tab and click <strong>Record Samples</strong> on a command like <strong>Click</strong> or <strong>Scroll Down</strong>.</li>
        <li>Click <strong>Start Recording Sample</strong>, make your sound, then click <strong>Stop &amp; Save Sample</strong>.</li>
        <li>Record <strong>3 to 5 samples</strong> per command. Click <strong>Play</strong> to check each clip and <strong>Remove</strong> any noisy take.</li>
      </ol>
      <p class="desc">
        You do not need clear dictionary speech. Short syllables, slurred words, or personal sounds
        all work as long as you can repeat them. Silence at the start and end is trimmed for you.
      </p>

      <figure class="guide-figure">
        <img
          src="/guide/02-record-sample-modal.png"
          alt="Voice Samples modal showing Play and Remove buttons"
        />
        <figcaption>Recording and checking saved samples. Every clip saves right away so you can rest anytime.</figcaption>
      </figure>

      <h3>2. Test Safely &amp; Use Guarded Mode</h3>
      <ul class="clean-list">
        <li>Keep <strong>Practice Mode: On (Safe)</strong> while testing. Green bars mean a good match; amber messages explain why a sound was skipped.</li>
        <li>For risky commands like <strong>Close Window (Alt+F4)</strong>, turn <strong>Guarded: On</strong> after recording at least one sample for both <strong>Confirm Action</strong> and <strong>Cancel Action</strong>.</li>
        <li>Click <strong>+ New Custom Command</strong> to add your own keyboard shortcuts or saved text phrases.</li>
      </ul>
    </section>

    <section class="card guide-section" aria-labelledby="part2-heading">
      <h2 id="part2-heading">Part 2: Personal Dictation (v0.2)</h2>
      <figure class="guide-figure">
        <img
          src="/guide/03-dictation-studio-deck.png"
          alt="Personal Dictation tab with speech modes, spoken punctuation, and phrase deck"
        />
        <figcaption>Low-Fatigue Phrase Recording Deck and Spoken Punctuation controls.</figcaption>
      </figure>

      <h3>Step 1: Record Phrases at Your Own Pace</h3>
      <p class="desc">
        Open <strong>Personal Dictation (v0.2)</strong> and record phrases from the 30-phrase deck.
        Do not force all 30 in one day. Every clip saves right away, so 5 to 10 phrases a day works
        great. You need at least <strong>5 clips</strong> to train (20–30 gives better accuracy).
      </p>
      <p class="desc">
        Use <strong>Add Custom Vocabulary or Personal Phrase</strong> to add names, medical terms,
        or emails you want your personal model to learn.
      </p>

      <h3>Step 2: Train, Download &amp; Install whisper-cli.exe</h3>
      <figure class="guide-figure">
        <img
          src="/guide/04-dictation-training-and-runtime.png"
          alt="Personal Whisper LoRA training job status and one-click whisper-cli runtime setup"
        />
        <figcaption>Completed training job with Raw Audio Shredded indicator and one-click runtime setup.</figcaption>
      </figure>
      <ol class="step-list">
        <li>Start your local server (double-click <code>Start-Allophone-User.bat</code> from the User Self-Host Kit) or enter your remote <code>https://</code> Control Plane URL.</li>
        <li>Pick a base model (<strong>Whisper Small</strong> is recommended for 8 GB GPUs; <strong>Tiny</strong> is fastest for CPU testing) and click <strong>Submit Training Job</strong>.</li>
        <li>When it says <strong>READY</strong>, check your WER score (lower is better: 10% WER is about 9 out of 10 words right) and click <strong>Download &amp; Activate Offline Model</strong>.</li>
        <li>Under <strong>Offline Runtime Configuration</strong>, click <strong>One-Click Install whisper-cli.exe</strong> if it says Runtime Not Found.</li>
        <li>Switch the top mode selector to <strong>Hybrid (Commands + Dictation)</strong> or <strong>Dictation Only</strong>.</li>
      </ol>

      <h3>Step 3: Teach Allophone When It Mishears a Word</h3>
      <p class="desc">
        Right after Allophone mishears a dictated sentence, click <strong>Fix &amp; Teach Allophone</strong>,
        type what you actually meant, and click <strong>Save Correction to Training Deck</strong>.
        Your next training run learns directly from that clip.
      </p>
    </section>

    <section class="card guide-section" aria-labelledby="part3-heading">
      <h2 id="part3-heading">Part 3: Settings for Your Voice and Eyes</h2>
      <figure class="guide-figure">
        <img src="/guide/05-settings-accessibility.png" alt="Speech and Accessibility Settings tab" />
        <figcaption>Pause Tolerance, Match Strictness, Activation Mode, HUD, Audio Cues, and High-Contrast theme.</figcaption>
      </figure>
      <ul class="clean-list">
        <li><strong>Pause Tolerance (0.4s–2.5s):</strong> Raise to 1.8s–2.5s if you pause or breathe mid-sentence.</li>
        <li><strong>Activation Mode:</strong> Pick Hands-Free, Push-to-Talk, or Toggle-to-Talk (<code>Ctrl+Shift+Space</code>).</li>
        <li><strong>Floating HUD &amp; Gentle Audio Cues:</strong> See and hear what Allophone recognized even when working in other apps.</li>
        <li><strong>High-Contrast Dark Mode:</strong> Turn on for dark, glare-free WCAG AAA readability.</li>
      </ul>
      <figure class="guide-figure">
        <img
          src="/guide/06-high-contrast-mode.png"
          alt="Allophone in High-Contrast Dark Mode with Hybrid dictation active"
        />
        <figcaption>WCAG AAA High-Contrast Dark Mode with an active offline model in Hybrid mode.</figcaption>
      </figure>
    </section>
  {:else}
    <section class="card" aria-labelledby="faq-heading">
      <h2 id="faq-heading">Troubleshooting &amp; FAQ</h2>
      <div class="search-row">
        <label for="faq-search"><strong>Search help topics</strong></label>
        <input
          id="faq-search"
          type="search"
          class="text-input"
          bind:value={faqQuery}
          placeholder="Type a keyword (e.g., noise, pause, guarded, admin, tired, whisper)…"
        />
      </div>

      {#if filteredFaq.length === 0}
        <p class="desc">No help topics matched "{faqQuery}". Try a shorter keyword.</p>
      {:else}
        <div class="faq-list">
          {#each filteredFaq as item (item.question)}
            <details class="faq-item">
              <summary>
                <span class="badge badge-neutral">{item.group}</span>
                <span>{item.question}</span>
              </summary>
              <p class="faq-answer">{item.answer}</p>
            </details>
          {/each}
        </div>
      {/if}
    </section>

    <section class="card" aria-labelledby="data-heading">
      <h2 id="data-heading">Where Your Files Live &amp; How to Delete Everything</h2>
      <p class="desc">All your local voice data stays in one folder on your Windows PC:</p>
      <pre class="path-pre">%APPDATA%\org.allophone.desktop\
├── allophone_profile.sqlite   (commands, settings, phrase list)
├── samples\                   (v0.1 command WAV clips)
├── dictation_clips\           (v0.2 phrase and correction WAV clips)
├── models\                    (downloaded offline Whisper .bin models)
└── runtime\                   (one-click installed whisper-cli.exe)</pre>
      <ul class="clean-list">
        <li><strong>To back up:</strong> Copy that folder to a USB drive.</li>
        <li><strong>To erase everything:</strong> Close Allophone and delete that folder. Nothing stays on a server because uploaded training audio is shredded right after training.</li>
      </ul>
    </section>
  {/if}
</div>

<style>
  .help-layout {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .help-nav-bar {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .subtab-row,
  .jump-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .jump-row {
    margin-top: 14px;
  }

  .help-intro,
  .desc {
    margin: 0 0 12px 0;
    color: var(--text-secondary);
  }

  .help-intro {
    margin-bottom: 0;
  }

  h2 {
    margin: 0 0 12px 0;
    font-size: 1.25rem;
  }

  h3 {
    margin: 18px 0 8px 0;
    font-size: 1.05rem;
  }

  .two-col {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 20px;
  }

  .table-wrap {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.94rem;
  }

  th,
  td {
    text-align: left;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  th {
    background: var(--bg-subtle);
    font-weight: 700;
  }

  .clean-list,
  .step-list {
    margin: 0 0 12px 0;
    padding-left: 22px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  kbd,
  code {
    font-family: var(--font-mono);
    font-size: 0.88rem;
  }

  kbd {
    padding: 2px 6px;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    background: var(--bg-subtle);
  }

  .guide-figure {
    margin: 14px 0 18px 0;
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--bg-subtle);
  }

  .guide-figure img {
    display: block;
    width: 100%;
    height: auto;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
  }

  .guide-figure figcaption {
    margin-top: 8px;
    font-size: 0.88rem;
    color: var(--text-muted);
  }

  .search-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 16px;
  }

  .text-input {
    min-height: 46px;
    padding: 8px 12px;
    border: 2px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--text-primary);
  }

  .faq-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .faq-item {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    padding: 12px 14px;
  }

  .faq-item summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    font-weight: 700;
    cursor: pointer;
    list-style: none;
  }

  .faq-answer {
    margin: 10px 0 0 0;
    color: var(--text-secondary);
  }

  .path-pre {
    margin: 0 0 14px 0;
    padding: 12px 14px;
    background: var(--bg-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    font-family: var(--font-mono);
    font-size: 0.88rem;
    overflow-x: auto;
  }
</style>
