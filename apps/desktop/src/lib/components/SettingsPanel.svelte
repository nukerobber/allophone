<script lang="ts">
  import type {
    ActivationMode,
    AudioDeviceInfo,
    FeedbackConfig,
    MatcherConfig,
    VadConfig,
  } from '../types';

  interface Props {
    vadConfig: VadConfig;
    matcherConfig: MatcherConfig;
    feedbackConfig: FeedbackConfig;
    devices: AudioDeviceInfo[];
    selectedDevice: string | null;
    highContrast: boolean;
    onSaveVad: (cfg: VadConfig) => void;
    onSaveMatcher: (cfg: MatcherConfig) => void;
    onSaveFeedback: (cfg: FeedbackConfig) => void;
    onSelectDevice: (deviceId: string | null) => Promise<void>;
    onRefreshDevices: () => Promise<void>;
    onTestHud: () => void;
    onTestSound: () => void;
    onToggleHighContrast: () => void;
  }

  let {
    vadConfig,
    matcherConfig,
    feedbackConfig,
    devices,
    selectedDevice,
    highContrast,
    onSaveVad,
    onSaveMatcher,
    onSaveFeedback,
    onSelectDevice,
    onRefreshDevices,
    onTestHud,
    onTestSound,
    onToggleHighContrast,
  }: Props = $props();

  let pauseMs = $state(1200);
  let confidencePct = $state(72);
  let activationMode = $state<ActivationMode>('hands_free');
  let micSelection = $state('');
  let micError = $state<string | null>(null);

  $effect(() => {
    micSelection = selectedDevice ?? '';
  });

  async function handleDeviceChange() {
    micError = null;
    try {
      await onSelectDevice(micSelection === '' ? null : micSelection);
    } catch (err) {
      micError = `Could not switch microphone: ${String(err)}`;
    }
  }

  $effect(() => {
    pauseMs = vadConfig.pause_tolerance_ms;
    activationMode = vadConfig.activation_mode;
  });

  $effect(() => {
    confidencePct = Math.round(matcherConfig.confidence_threshold * 100);
  });

  function commitVad() {
    onSaveVad({
      ...vadConfig,
      pause_tolerance_ms: pauseMs,
      activation_mode: activationMode,
    });
  }

  function commitMatcher() {
    onSaveMatcher({
      ...matcherConfig,
      confidence_threshold: confidencePct / 100,
    });
  }
</script>

<div class="settings-grid">
  <section class="card" aria-labelledby="speech-pacing-heading">
    <h2 id="speech-pacing-heading">Adaptive Speech Pacing</h2>
    <p class="hint">
      Standard voice assistants cut speakers off after a short breath. Adjust pause tolerance to
      match your natural speaking rhythm.
    </p>

    <div class="field">
      <label for="pause-slider">
        <strong>Pause Tolerance:</strong> {pauseMs} ms ({(pauseMs / 1000).toFixed(1)} seconds)
      </label>
      <input
        id="pause-slider"
        type="range"
        min="400"
        max="2500"
        step="100"
        bind:value={pauseMs}
        onchange={commitVad}
      />
      <div class="range-labels">
        <span>0.4s (Faster)</span>
        <span>1.2s (Balanced)</span>
        <span>2.5s (Generous pauses)</span>
      </div>
    </div>

    <div class="field">
      <label for="confidence-slider">
        <strong>Match Strictness:</strong> {confidencePct}% minimum confidence
      </label>
      <input
        id="confidence-slider"
        type="range"
        min="50"
        max="90"
        step="2"
        bind:value={confidencePct}
        onchange={commitMatcher}
      />
      <p class="field-help">
        Raise if background noise causes accidental triggers; lower if commands require repeating
        when fatigued.
      </p>
    </div>

    <fieldset class="field">
      <legend><strong>Activation Mode</strong></legend>
      <div class="radio-group">
        <label class="radio-option">
          <input
            type="radio"
            name="activation"
            value="hands_free"
            bind:group={activationMode}
            onchange={commitVad}
          />
          <span>Hands-Free (Adaptive VAD)</span>
        </label>
        <label class="radio-option">
          <input
            type="radio"
            name="activation"
            value="push_to_talk"
            bind:group={activationMode}
            onchange={commitVad}
          />
          <span>Push-to-Talk (Hold <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd>)</span>
        </label>
        <label class="radio-option">
          <input
            type="radio"
            name="activation"
            value="toggle_to_talk"
            bind:group={activationMode}
            onchange={commitVad}
          />
          <span>Toggle-to-Talk (Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd> to start/stop)</span>
        </label>
      </div>
    </fieldset>
  </section>

  <section class="card" aria-labelledby="system-display-heading">
    <h2 id="system-display-heading">Audio &amp; Visual Accessibility</h2>

    <div class="field">
      <label for="mic-select"><strong>Microphone Input</strong></label>
      <div class="mic-row">
        <select
          id="mic-select"
          class="select-input mic-select"
          bind:value={micSelection}
          onchange={handleDeviceChange}
        >
          <option value="">System Default Microphone</option>
          {#each devices as dev}
            <option value={dev.id}>
              {dev.name}{dev.is_default ? ' (System Default)' : ''}
            </option>
          {/each}
        </select>
        <button type="button" class="btn" onclick={() => onRefreshDevices()}>
          Refresh
        </button>
      </div>
      {#if micError}
        <p class="mic-error" role="alert">{micError}</p>
      {/if}
    </div>

    <div class="field">
      <strong>Floating HUD Overlay (Outside App)</strong>
      <p class="field-help">
        Shows a click-through, non-focus-stealing status pill in the bottom-right corner when
        commands fire or wait for voice confirmation.
      </p>
      <div class="btn-row">
        <button
          type="button"
          class="btn"
          aria-pressed={feedbackConfig.hud_enabled}
          onclick={() =>
            onSaveFeedback({ ...feedbackConfig, hud_enabled: !feedbackConfig.hud_enabled })}
        >
          {feedbackConfig.hud_enabled ? 'Floating HUD: On' : 'Floating HUD: Off'}
        </button>
        <button
          type="button"
          class="btn"
          disabled={!feedbackConfig.hud_enabled}
          onclick={onTestHud}
        >
          Preview HUD
        </button>
      </div>
    </div>

    <div class="field">
      <strong>Gentle Audio Cues</strong>
      <p class="field-help">
        Plays soft, low-volume tones for recognized commands, confirmation prompts, and
        cancellations so you don't have to look at Allophone.
      </p>
      <div class="btn-row">
        <button
          type="button"
          class="btn"
          aria-pressed={feedbackConfig.sound_cues_enabled}
          onclick={() =>
            onSaveFeedback({
              ...feedbackConfig,
              sound_cues_enabled: !feedbackConfig.sound_cues_enabled,
            })}
        >
          {feedbackConfig.sound_cues_enabled ? 'Audio Cues: On' : 'Audio Cues: Off'}
        </button>
        <button type="button" class="btn" onclick={onTestSound}>
          Test Chime
        </button>
      </div>
    </div>

    <div class="field">
      <strong>Display Theme</strong>
      <p class="field-help">
        Switch to WCAG AAA High-Contrast Dark Mode for photophobia or low-vision comfort.
      </p>
      <button
        type="button"
        class="btn"
        aria-pressed={highContrast}
        onclick={onToggleHighContrast}
      >
        {highContrast ? 'High-Contrast Dark: On' : 'High-Contrast Dark: Off'}
      </button>
    </div>

    <div class="safety-box">
      <h3>Global Hotkeys</h3>
      <p>
        <strong>Pause / Panic:</strong> <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Esc</kbd> from
        any application.<br />
        <strong>Push / Toggle Talk:</strong> <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Space</kbd>
        when using Push-to-Talk or Toggle-to-Talk mode.
      </p>
    </div>
  </section>
</div>

<style>
  .settings-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 20px;
  }

  h2 {
    margin: 0 0 8px 0;
    font-size: 1.2rem;
  }

  h3 {
    margin: 0 0 6px 0;
    font-size: 1rem;
  }

  .hint,
  .field-help {
    margin: 0 0 14px 0;
    color: var(--text-secondary);
    font-size: 0.92rem;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 20px;
    border: none;
    padding: 0;
  }

  input[type='range'] {
    width: 100%;
    height: 28px;
    accent-color: var(--accent-primary);
  }

  .range-labels {
    display: flex;
    justify-content: space-between;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .radio-group {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 6px;
  }

  .radio-option {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 40px;
    cursor: pointer;
  }

  .select-input {
    min-height: 46px;
    padding: 8px 12px;
    border: 2px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--text-primary);
  }

  .btn-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .mic-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .mic-select {
    flex: 1 1 220px;
    min-width: 0;
  }

  .mic-error {
    margin: 4px 0 0 0;
    color: var(--status-danger);
    font-weight: 600;
    font-size: 0.9rem;
  }

  .safety-box {
    background: var(--bg-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 14px;
  }

  .safety-box p {
    margin: 0;
    font-size: 0.92rem;
    color: var(--text-secondary);
  }

  kbd {
    font-family: var(--font-mono);
    font-size: 0.85rem;
    padding: 2px 6px;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    background: var(--bg-surface);
  }
</style>
