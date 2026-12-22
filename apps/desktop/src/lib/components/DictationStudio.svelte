<script lang="ts">
  import type { BaseWhisperModel, DictationState, InputMode } from '../types';

  interface Props {
    dictation: DictationState;
    controlPlaneUrl: string;
    isRecording: boolean;
    audioRms: number;
    onSaveUrl: (url: string) => void;
    onSetInputMode: (mode: InputMode) => Promise<void>;
    onSetPunctuation: (enabled: boolean) => Promise<void>;
    onSetWhisperCliPath: (path: string | null) => Promise<void>;
    onInstallWhisperCli: () => Promise<void>;
    onAddCustomPhrase: (category: string, text: string) => Promise<void>;
    onRemoveCustomPhrase: (phraseId: string) => Promise<void>;
    onSaveCorrection: (correctedText: string) => Promise<void>;
    onStartRecordPhrase: (phraseId: string) => Promise<void>;
    onStopRecordPhrase: () => Promise<void>;
    onPlayPhrase: (phraseId: string) => Promise<void>;
    onDeletePhrase: (phraseId: string) => Promise<void>;
    onSubmitTraining: (baseModel: BaseWhisperModel, language: string) => Promise<void>;
    onPollTraining: () => Promise<void>;
    onDownloadModel: () => Promise<void>;
    onImportLocalModel: (filePath: string, label: string | null) => Promise<void>;
  }

  let {
    dictation,
    controlPlaneUrl,
    isRecording,
    audioRms,
    onSaveUrl,
    onSetInputMode,
    onSetPunctuation,
    onSetWhisperCliPath,
    onInstallWhisperCli,
    onAddCustomPhrase,
    onRemoveCustomPhrase,
    onSaveCorrection,
    onStartRecordPhrase,
    onStopRecordPhrase,
    onPlayPhrase,
    onDeletePhrase,
    onSubmitTraining,
    onPollTraining,
    onDownloadModel,
    onImportLocalModel,
  }: Props = $props();

  let selectedPhraseId = $state('phr-01');
  let showOnlyUnrecorded = $state(false);
  let urlInput = $state('http://127.0.0.1:8787');
  let cliPathInput = $state('');
  let localModelPath = $state('');
  let customCategory = $state('Names');
  let customText = $state('');
  let correctionInput = $state('');
  let baseModel = $state<BaseWhisperModel>('small');
  let language = $state('en');
  let healthStatus = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let busyLabel = $state<string | null>(null);
  let playingPhraseId = $state<string | null>(null);

  $effect(() => {
    urlInput = controlPlaneUrl;
  });

  $effect(() => {
    cliPathInput = dictation.whisper_cli_path ?? '';
  });

  $effect(() => {
    if (dictation.last_dictation) {
      correctionInput = dictation.last_dictation.final_text;
    }
  });

  // Auto-poll active Control Plane training jobs every 3 seconds while queued/training.
  $effect(() => {
    const status = dictation.active_job?.status;
    if (status === 'queued' || status === 'training' || status === 'converting') {
      const timer = window.setInterval(() => {
        void onPollTraining().catch(() => {});
      }, 3000);
      return () => window.clearInterval(timer);
    }
  });

  let recordedCount = $derived(dictation.phrases.filter((p) => p.recorded).length);
  let totalCount = $derived(dictation.phrases.length);
  let progressPct = $derived(totalCount > 0 ? Math.round((recordedCount / totalCount) * 100) : 0);
  let visiblePhrases = $derived(
    showOnlyUnrecorded ? dictation.phrases.filter((p) => !p.recorded) : dictation.phrases,
  );
  let currentPhrase = $derived(
    dictation.phrases.find((p) => p.id === selectedPhraseId) ?? dictation.phrases[0] ?? null,
  );
  let meterPct = $derived(Math.min(100, Math.round(audioRms * 320)));

  function selectRelative(delta: number) {
    if (dictation.phrases.length === 0 || isRecording) return;
    const idx = dictation.phrases.findIndex((p) => p.id === currentPhrase?.id);
    const nextIdx = (idx + delta + dictation.phrases.length) % dictation.phrases.length;
    selectedPhraseId = dictation.phrases[nextIdx].id;
  }

  async function runAction(label: string, fn: () => Promise<void>) {
    actionError = null;
    busyLabel = label;
    try {
      await fn();
    } catch (err) {
      actionError = String(err);
    } finally {
      busyLabel = null;
    }
  }

  async function checkServer() {
    healthStatus = null;
    const normalized = urlInput.replace(/\/+$/, '');
    onSaveUrl(normalized);
    try {
      const res = await fetch(`${normalized}/health`);
      healthStatus = res.ok
        ? 'Connected to Allophone Control Plane (zero-retention audio shredding active).'
        : `Server responded with HTTP ${res.status}.`;
    } catch {
      healthStatus =
        'Control Plane unreachable. Start it locally with: cargo run -p allophone-control-plane';
    }
  }

  function formatBytes(bytes: number): string {
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${bytes} B`;
  }
</script>

<div class="studio-layout">
  {#if actionError}
    <div class="error-banner" role="alert">{actionError}</div>
  {/if}

  <!-- 1. Speech Routing Mode & Active Offline Model -->
  <section class="card" aria-labelledby="routing-heading">
    <div class="row-between">
      <h2 id="routing-heading">Speech Input Mode &amp; Active Offline Model</h2>
      {#if dictation.active_model}
        <span class="badge badge-ok">Offline Model Ready</span>
      {:else}
        <span class="badge badge-neutral">No Dictation Model Yet</span>
      {/if}
    </div>

    <div class="mode-row" role="radiogroup" aria-label="Speech routing mode">
      <button
        type="button"
        class={dictation.input_mode === 'command_only' ? 'btn btn-primary' : 'btn'}
        aria-pressed={dictation.input_mode === 'command_only'}
        onclick={() => runAction('Switching mode…', () => onSetInputMode('command_only'))}
      >
        Commands Only (v0.1)
      </button>
      <button
        type="button"
        class={dictation.input_mode === 'hybrid' ? 'btn btn-primary' : 'btn'}
        aria-pressed={dictation.input_mode === 'hybrid'}
        disabled={!dictation.active_model}
        onclick={() => runAction('Switching mode…', () => onSetInputMode('hybrid'))}
      >
        Hybrid (Commands + Dictation)
      </button>
      <button
        type="button"
        class={dictation.input_mode === 'dictation_only' ? 'btn btn-primary' : 'btn'}
        aria-pressed={dictation.input_mode === 'dictation_only'}
        disabled={!dictation.active_model}
        onclick={() => runAction('Switching mode…', () => onSetInputMode('dictation_only'))}
      >
        Dictation Only
      </button>
    </div>

    {#if dictation.active_model}
      <div class="model-summary">
        <strong>{dictation.active_model.label}</strong>
        <span>({formatBytes(dictation.active_model.size_bytes)})</span>
        {#if dictation.active_model.eval_wer !== null}
          <span class="badge badge-ok">
            WER {(dictation.active_model.eval_wer * 100).toFixed(1)}%
          </span>
        {/if}
        <code class="path-code">{dictation.active_model.file_path}</code>
      </div>
    {:else}
      <p class="desc">
        Record 5+ phrases below and train your personal Whisper LoRA model—or import a local
        <code>ggml-*.bin</code> model—to unlock <strong>Hybrid</strong> and
        <strong>Dictation Only</strong> modes offline.
      </p>
    {/if}

    <div class="punct-row">
      <button
        type="button"
        class="btn"
        aria-pressed={dictation.punctuation_enabled}
        onclick={() =>
          runAction('Updating punctuation…', () =>
            onSetPunctuation(!dictation.punctuation_enabled),
          )}
      >
        {dictation.punctuation_enabled
          ? 'Spoken Punctuation: On'
          : 'Spoken Punctuation: Off'}
      </button>
      <span class="punct-cheat">
        Say <code>"period"</code>, <code>"comma"</code>, <code>"question mark"</code>,
        <code>"exclamation mark"</code>, <code>"new line"</code>, or
        <code>"new paragraph"</code> while dictating.
      </span>
    </div>

    {#if dictation.last_dictation}
      <div class="correction-box">
        <div class="row-between">
          <strong>Incremental Correction Loop — Fix Last Dictated Clip</strong>
          <span class="badge badge-warn">
            {(dictation.last_dictation.duration_ms / 1000).toFixed(1)}s clip saved locally
          </span>
        </div>
        <p class="desc">
          If Allophone misheard a word, type what you actually meant below. The audio clip and
          corrected text will be added to your dataset so your next LoRA training run fixes it.
        </p>
        <div class="form-row">
          <input
            type="text"
            class="text-input grow-input"
            aria-label="Corrected text for last dictated clip"
            bind:value={correctionInput}
          />
          <button
            type="button"
            class="btn btn-primary"
            disabled={!correctionInput.trim() || busyLabel !== null}
            onclick={() =>
              runAction('Saving correction…', () => onSaveCorrection(correctionInput.trim()))}
          >
            Save Correction to Training Deck
          </button>
        </div>
      </div>
    {/if}
  </section>

  <!-- 2. Low-Fatigue Guided Phrase Deck -->
  <section class="card" aria-labelledby="deck-heading">
    <div class="row-between">
      <div>
        <h2 id="deck-heading">Low-Fatigue Phrase Recording Deck</h2>
        <p class="desc">
          Record 5–10 phrases per session across several days so you never strain your voice. Every
          recording is auto-trimmed and saved locally right away.
        </p>
      </div>
      <span class="badge badge-ok">{recordedCount} / {totalCount} recorded ({progressPct}%)</span>
    </div>

    <div class="progress-track" aria-hidden="true">
      <div class="progress-fill" style="width: {progressPct}%"></div>
    </div>

    {#if currentPhrase}
      <div class="recorder-stage">
        <div class="stage-meta">
          <span class="badge badge-neutral">{currentPhrase.category}</span>
          <span class="phrase-id">{currentPhrase.id}</span>
          {#if currentPhrase.recorded}
            <span class="badge badge-ok">
              Recorded ({((currentPhrase.duration_ms ?? 0) / 1000).toFixed(1)}s)
            </span>
          {/if}
        </div>

        <blockquote class="phrase-prompt">{currentPhrase.text}</blockquote>

        <div class="meter-track" aria-hidden="true">
          <div class="meter-fill" style="width: {meterPct}%"></div>
        </div>

        <div class="stage-controls">
          <button
            type="button"
            class="btn"
            disabled={isRecording}
            onclick={() => selectRelative(-1)}
          >
            Previous
          </button>

          {#if !isRecording}
            <button
              type="button"
              class="btn btn-primary record-main-btn"
              onclick={() =>
                runAction('Starting mic…', () => onStartRecordPhrase(currentPhrase.id))}
            >
              {currentPhrase.recorded ? 'Re-Record Phrase' : 'Start Recording Phrase'}
            </button>
          {:else}
            <button
              type="button"
              class="btn btn-danger record-main-btn"
              onclick={() => runAction('Saving clip…', () => onStopRecordPhrase())}
            >
              Stop &amp; Save Clip
            </button>
          {/if}

          {#if currentPhrase.recorded}
            <button
              type="button"
              class="btn"
              disabled={isRecording || playingPhraseId !== null}
              onclick={async () => {
                playingPhraseId = currentPhrase.id;
                try {
                  await onPlayPhrase(currentPhrase.id);
                } finally {
                  playingPhraseId = null;
                }
              }}
            >
              {playingPhraseId === currentPhrase.id ? 'Playing…' : 'Play'}
            </button>
            <button
              type="button"
              class="btn btn-danger"
              disabled={isRecording}
              onclick={() =>
                runAction('Removing clip…', () => onDeletePhrase(currentPhrase.id))}
            >
              Clear Audio
            </button>
          {/if}

          {#if currentPhrase.is_custom}
            <button
              type="button"
              class="btn btn-danger"
              disabled={isRecording}
              onclick={() =>
                runAction('Deleting custom phrase…', () => onRemoveCustomPhrase(currentPhrase.id))}
            >
              Delete Custom Phrase
            </button>
          {/if}

          <button
            type="button"
            class="btn"
            disabled={isRecording}
            onclick={() => selectRelative(1)}
          >
            Next
          </button>
        </div>
      </div>
    {/if}

    <div class="custom-phrase-box">
      <h3>Add Custom Vocabulary or Personal Phrase</h3>
      <p class="desc">
        Teach your personal Whisper model names, medical terms, emails, or phrases you use often.
      </p>
      <div class="form-row">
        <label class="cat-field">
          <strong>Category</strong>
          <select class="select-input" bind:value={customCategory}>
            <option value="Names">Names</option>
            <option value="Medical">Medical</option>
            <option value="Email">Email</option>
            <option value="Work">Work</option>
            <option value="Custom">Custom</option>
          </select>
        </label>
        <label class="grow-field">
          <strong>Phrase to Record</strong>
          <input
            type="text"
            class="text-input"
            bind:value={customText}
            placeholder="e.g., Please email Dr. Ramirez at clinic@example.org."
          />
        </label>
        <button
          type="button"
          class="btn btn-primary align-end"
          disabled={!customText.trim() || busyLabel !== null}
          onclick={() =>
            runAction('Adding custom phrase…', async () => {
              await onAddCustomPhrase(customCategory, customText.trim());
              customText = '';
            })}
        >
          + Add to Deck
        </button>
      </div>
    </div>

    <div class="deck-filter-row">
      <button
        type="button"
        class="btn small-btn"
        aria-pressed={showOnlyUnrecorded}
        onclick={() => (showOnlyUnrecorded = !showOnlyUnrecorded)}
      >
        {showOnlyUnrecorded ? 'Showing Unrecorded Only' : 'Filter: Unrecorded Only'}
      </button>
    </div>

    <div class="phrase-chips" role="list" aria-label="All dictation phrases">
      {#each visiblePhrases as p (p.id)}
        <button
          type="button"
          class="phrase-chip"
          class:phrase-chip-active={p.id === currentPhrase?.id}
          class:phrase-chip-done={p.recorded}
          disabled={isRecording}
          onclick={() => (selectedPhraseId = p.id)}
        >
          <span>{p.id}</span>
          <span>{p.recorded ? 'Saved' : p.category}</span>
        </button>
      {/each}
    </div>
  </section>

  <!-- 3. Self-Hosted Control Plane & Personal LoRA Training -->
  <section class="card" aria-labelledby="train-heading">
    <div class="row-between">
      <h2 id="train-heading">Train Personal Whisper LoRA Model</h2>
      <span class="badge badge-neutral">Anonymous ID: {dictation.device_fingerprint}</span>
    </div>

    <div class="privacy-box">
      <strong>Zero-Retention Voice Privacy:</strong> Audio clips are sent only when you click
      <em>Submit Training Job</em> and are permanently shredded on the Control Plane the moment
      training completes or fails.
    </div>

    <div class="form-row">
      <label class="grow-field">
        <strong>Control Plane Endpoint</strong>
        <input
          type="url"
          class="text-input mono"
          bind:value={urlInput}
          placeholder="http://127.0.0.1:8787"
        />
      </label>
      <button type="button" class="btn align-end" onclick={checkServer}>
        Save &amp; Test Connection
      </button>
    </div>
    {#if healthStatus}
      <p class="status-note" role="status" aria-live="polite">{healthStatus}</p>
    {/if}

    <div class="form-row">
      <label class="grow-field">
        <strong>Base Whisper Model</strong>
        <select class="select-input" bind:value={baseModel}>
          <option value="tiny">Whisper Tiny (Fast CPU testing)</option>
          <option value="base">Whisper Base (Balanced speed &amp; accuracy)</option>
          <option value="small">Whisper Small (Recommended for RX 7600 8GB VRAM)</option>
        </select>
      </label>
      <label class="lang-field">
        <strong>Language</strong>
        <input type="text" class="text-input mono" bind:value={language} maxlength="8" />
      </label>
      <button
        type="button"
        class="btn btn-primary align-end"
        disabled={recordedCount < 5 || busyLabel !== null}
        onclick={() =>
          runAction('Uploading dataset…', () => onSubmitTraining(baseModel, language))}
      >
        {busyLabel ?? `Submit Training Job (${recordedCount} clips)`}
      </button>
    </div>

    {#if dictation.active_job}
      {@const job = dictation.active_job}
      <div class="job-card" role="status" aria-live="polite">
        <div class="row-between">
          <strong>Job {job.job_id}</strong>
          <span class={job.status === 'ready' ? 'badge badge-ok' : 'badge badge-warn'}>
            {job.status.toUpperCase()} ({job.progress_pct}%)
          </span>
        </div>
        {#if job.message}
          <p class="job-msg">{job.message}</p>
        {/if}
        <div class="job-meta-row">
          {#if job.metrics}
            <span>WER: <strong>{(job.metrics.eval_wer * 100).toFixed(1)}%</strong></span>
            <span>CER: <strong>{(job.metrics.eval_cer * 100).toFixed(1)}%</strong></span>
            <span>Size: <strong>{formatBytes(job.metrics.artifact_bytes)}</strong></span>
          {/if}
          {#if job.audio_shredded_at}
            <span class="badge badge-ok">Raw Audio Shredded ✓</span>
          {/if}
          {#if job.artifact_expires_at}
            <span class="badge badge-neutral">24h Artifact TTL Active</span>
          {/if}
        </div>
        <div class="job-actions">
          <button
            type="button"
            class="btn"
            disabled={busyLabel !== null}
            onclick={() => runAction('Refreshing status…', () => onPollTraining())}
          >
            Refresh Status
          </button>
          {#if job.status === 'ready'}
            <button
              type="button"
              class="btn btn-ok"
              disabled={busyLabel !== null}
              onclick={() =>
                runAction('Downloading personal model…', () => onDownloadModel())}
            >
              Download &amp; Activate Offline Model
            </button>
          {/if}
        </div>
      </div>
    {/if}
  </section>

  <!-- 4. Offline whisper-cli & Direct Local Model Import -->
  <section class="card" aria-labelledby="offline-engine-heading">
    <div class="row-between">
      <h2 id="offline-engine-heading">Offline Runtime Configuration (whisper-cli.exe)</h2>
      {#if dictation.whisper_cli_detected}
        <span class="badge badge-ok">Runtime Detected ✓</span>
      {:else}
        <span class="badge badge-warn">Runtime Not Found</span>
      {/if}
    </div>

    {#if dictation.whisper_cli_detected}
      <p class="desc">
        Active binary: <code class="path-code">{dictation.whisper_cli_detected}</code>
      </p>
    {:else}
      <p class="desc">
        Allophone runs your personal GGML model offline via official <code>whisper-cli.exe</code>
        (from <code>ggml-org/whisper.cpp</code>). Install it in one click below or specify a custom
        path.
      </p>
    {/if}

    <div class="runtime-actions">
      <button
        type="button"
        class="btn btn-primary"
        disabled={busyLabel !== null}
        onclick={() =>
          runAction('Downloading official whisper-cli.exe…', () => onInstallWhisperCli())}
      >
        {busyLabel === 'Downloading official whisper-cli.exe…'
          ? 'Downloading whisper-cli.exe…'
          : dictation.whisper_cli_detected
            ? 'Reinstall / Update whisper-cli.exe'
            : 'One-Click Install whisper-cli.exe'}
      </button>
    </div>

    <div class="form-row">
      <label class="grow-field">
        <strong>Custom whisper-cli.exe Path (optional override)</strong>
        <input
          type="text"
          class="text-input mono"
          bind:value={cliPathInput}
          placeholder="Leave blank to use auto-detected or one-click runtime"
        />
      </label>
      <button
        type="button"
        class="btn align-end"
        onclick={() =>
          runAction('Saving path…', () =>
            onSetWhisperCliPath(cliPathInput.trim() ? cliPathInput.trim() : null),
          )}
      >
        Save Path
      </button>
    </div>

    <div class="form-row">
      <label class="grow-field">
        <strong>Import Existing Local GGML Model (.bin)</strong>
        <input
          type="text"
          class="text-input mono"
          bind:value={localModelPath}
          placeholder="C:\models\ggml-small-q5_0.bin"
        />
      </label>
      <button
        type="button"
        class="btn align-end"
        disabled={!localModelPath.trim() || busyLabel !== null}
        onclick={() =>
          runAction('Validating GGML model…', async () => {
            await onImportLocalModel(localModelPath.trim(), null);
            localModelPath = '';
          })}
      >
        Import &amp; Activate
      </button>
    </div>
  </section>
</div>

<style>
  .studio-layout {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .row-between {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
  }

  h2 {
    margin: 0;
    font-size: 1.2rem;
  }

  .desc {
    margin: 6px 0 12px 0;
    color: var(--text-secondary);
    font-size: 0.94rem;
  }

  .mode-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin: 12px 0;
  }

  .model-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 12px;
    background: var(--bg-subtle);
    border-radius: var(--radius-sm);
  }

  .path-code {
    font-family: var(--font-mono);
    font-size: 0.84rem;
    color: var(--text-muted);
    word-break: break-all;
  }

  .progress-track,
  .meter-track {
    height: 12px;
    background: var(--bg-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    overflow: hidden;
    margin-bottom: 16px;
  }

  .progress-fill {
    height: 100%;
    background: var(--status-ok);
  }

  .meter-fill {
    height: 100%;
    background: var(--accent-primary);
    transition: width 80ms linear;
  }

  .recorder-stage {
    background: var(--bg-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 18px;
    margin-bottom: 16px;
  }

  .stage-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin-bottom: 12px;
  }

  .phrase-id {
    font-family: var(--font-mono);
    font-size: 0.86rem;
    color: var(--text-muted);
  }

  .phrase-prompt {
    margin: 0 0 16px 0;
    padding: 14px 18px;
    border-left: 4px solid var(--accent-primary);
    background: var(--bg-surface);
    border-radius: var(--radius-sm);
    font-size: 1.22rem;
    font-weight: 600;
    line-height: 1.5;
  }

  .stage-controls {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
  }

  .record-main-btn {
    min-width: 220px;
  }

  .deck-filter-row {
    margin-bottom: 10px;
  }

  .small-btn {
    min-height: 38px;
    padding: 6px 12px;
    font-size: 0.88rem;
  }

  .phrase-chips {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(135px, 1fr));
    gap: 8px;
    max-height: 220px;
    overflow-y: auto;
    padding: 2px;
  }

  .phrase-chip {
    display: flex;
    justify-content: space-between;
    align-items: center;
    min-height: 40px;
    padding: 6px 10px;
    border: 2px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--text-primary);
    font-size: 0.84rem;
    font-weight: 600;
    cursor: pointer;
  }

  .phrase-chip-done {
    border-color: var(--status-ok);
    background: var(--status-ok-bg);
    color: var(--status-ok);
  }

  .phrase-chip-active {
    border-color: var(--accent-primary);
    box-shadow: 0 0 0 2px var(--focus-ring);
  }

  .privacy-box {
    background: var(--status-ok-bg);
    color: var(--status-ok);
    border: 1px solid var(--status-ok);
    border-radius: var(--radius-sm);
    padding: 12px 14px;
    margin-bottom: 16px;
    font-size: 0.92rem;
  }

  .form-row {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    margin-bottom: 14px;
  }

  .grow-field {
    flex: 1 1 260px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .lang-field {
    flex: 0 0 110px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .align-end {
    align-self: flex-end;
  }

  .text-input,
  .select-input {
    min-height: 46px;
    padding: 8px 12px;
    border: 2px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--text-primary);
  }

  .mono {
    font-family: var(--font-mono);
  }

  .status-note {
    margin: -4px 0 14px 0;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .job-card {
    background: var(--bg-subtle);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-md);
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .job-msg {
    margin: 0;
    color: var(--text-secondary);
  }

  .job-meta-row,
  .job-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }

  .error-banner {
    background: var(--status-danger-bg);
    color: var(--status-danger);
    border: 2px solid var(--status-danger);
    border-radius: var(--radius-sm);
    padding: 12px 16px;
    font-weight: 600;
  }

  .punct-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    margin-top: 14px;
    padding-top: 14px;
    border-top: 1px solid var(--border-subtle);
  }

  .punct-cheat {
    font-size: 0.9rem;
    color: var(--text-secondary);
  }

  .correction-box,
  .custom-phrase-box {
    margin-top: 14px;
    padding: 14px 16px;
    background: var(--bg-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .custom-phrase-box {
    margin-bottom: 14px;
  }

  .custom-phrase-box h3 {
    margin: 0 0 4px 0;
    font-size: 1rem;
  }

  .cat-field {
    flex: 0 0 140px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .grow-input {
    flex: 1 1 280px;
  }

  .runtime-actions {
    margin-bottom: 14px;
  }
</style>
