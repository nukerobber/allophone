<script lang="ts">
  import type { VoiceCommand } from '../types';

  interface Props {
    command: VoiceCommand;
    isRecording: boolean;
    audioRms: number;
    errorMessage: string | null;
    onStartRecord: () => void;
    onStopRecord: () => void;
    onPlaySample: (sampleId: string) => Promise<void>;
    onDeleteSample: (sampleId: string) => void;
    onClose: () => void;
  }

  let {
    command,
    isRecording,
    audioRms,
    errorMessage,
    onStartRecord,
    onStopRecord,
    onPlaySample,
    onDeleteSample,
    onClose,
  }: Props = $props();

  let playingSampleId = $state<string | null>(null);
  let playbackError = $state<string | null>(null);
  let meterPct = $derived(Math.min(100, Math.round(audioRms * 320)));

  async function handlePlay(sampleId: string) {
    if (playingSampleId || isRecording) return;
    playbackError = null;
    playingSampleId = sampleId;
    try {
      await onPlaySample(sampleId);
    } catch (err) {
      playbackError = `Unable to play sample: ${String(err)}`;
    } finally {
      playingSampleId = null;
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !isRecording) {
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="modal-backdrop" role="presentation">
  <div
    class="modal card"
    role="dialog"
    aria-modal="true"
    aria-labelledby="record-modal-title"
  >
    <div class="modal-header">
      <div>
        <h2 id="record-modal-title">Voice Samples — {command.label}</h2>
        <p class="subtitle">
          Speak the command in whatever way is most comfortable for your voice. Consistent words,
          short syllables, or personal sounds all work. Leading and trailing silence is trimmed
          automatically, and every sample saves immediately so you can rest at any time.
        </p>
      </div>
      <button
        type="button"
        class="btn"
        disabled={isRecording}
        onclick={onClose}
      >
        Close
      </button>
    </div>

    <div class="recorder-box">
      <div class="meter-track" aria-hidden="true">
        <div class="meter-fill" style="width: {meterPct}%"></div>
      </div>

      <div class="recorder-controls">
        {#if !isRecording}
          <button
            type="button"
            class="btn btn-primary record-btn"
            onclick={onStartRecord}
          >
            Start Recording Sample
          </button>
        {:else}
          <button
            type="button"
            class="btn btn-danger record-btn"
            onclick={onStopRecord}
          >
            Stop &amp; Save Sample
          </button>
        {/if}
      </div>

      <p class="recorder-hint" role="status" aria-live="polite">
        {#if isRecording}
          Recording now — speak at your natural pace, then select "Stop &amp; Save Sample".
        {:else}
          Recommended: 3 to 5 samples recorded at a relaxed pace.
        {/if}
      </p>

      {#if errorMessage || playbackError}
        <div class="error-banner" role="alert">
          {errorMessage ?? playbackError}
        </div>
      {/if}
    </div>

    <section aria-labelledby="saved-samples-heading">
      <h3 id="saved-samples-heading">
        Saved Samples ({command.sample_ids.length})
      </h3>
      {#if command.sample_ids.length === 0}
        <p class="empty-note">No samples saved yet for "{command.label}".</p>
      {:else}
        <ul class="sample-list">
          {#each command.sample_ids as sampleId, index}
            <li class="sample-item">
              <span>Sample #{index + 1} <code class="sample-id">{sampleId}</code></span>
              <div class="sample-item-actions">
                <button
                  type="button"
                  class="btn"
                  disabled={isRecording || playingSampleId !== null}
                  onclick={() => handlePlay(sampleId)}
                  aria-label="Play sample {index + 1} for {command.label}"
                >
                  {playingSampleId === sampleId ? 'Playing…' : 'Play'}
                </button>
                <button
                  type="button"
                  class="btn btn-danger"
                  disabled={isRecording || playingSampleId === sampleId}
                  onclick={() => onDeleteSample(sampleId)}
                  aria-label="Remove sample {index + 1} for {command.label}"
                >
                  Remove
                </button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(15, 23, 42, 0.65);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
    z-index: 100;
  }

  .modal {
    width: 100%;
    max-width: 640px;
    max-height: 90vh;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .modal-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
  }

  h2 {
    margin: 0 0 8px 0;
    font-size: 1.35rem;
  }

  h3 {
    margin: 0 0 12px 0;
    font-size: 1.05rem;
  }

  .subtitle {
    margin: 0;
    color: var(--text-secondary);
    font-size: 0.95rem;
  }

  .recorder-box {
    background: var(--bg-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .meter-track {
    height: 14px;
    background: var(--bg-surface);
    border: 1px solid var(--border-strong);
    border-radius: 999px;
    overflow: hidden;
  }

  .meter-fill {
    height: 100%;
    background: var(--accent-primary);
    transition: width 80ms linear;
  }

  .recorder-controls {
    display: flex;
    justify-content: center;
  }

  .record-btn {
    min-width: 240px;
    min-height: 54px;
    font-size: 1.05rem;
  }

  .recorder-hint {
    margin: 0;
    text-align: center;
    color: var(--text-secondary);
    font-weight: 500;
  }

  .error-banner {
    background: var(--status-danger-bg);
    color: var(--status-danger);
    border: 1px solid var(--status-danger);
    border-radius: var(--radius-sm);
    padding: 12px 14px;
    font-weight: 600;
  }

  .sample-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sample-item {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
  }

  .sample-item-actions {
    display: flex;
    gap: 8px;
  }

  .sample-id {
    font-family: var(--font-mono);
    font-size: 0.85rem;
    color: var(--text-muted);
    margin-left: 8px;
  }

  .empty-note {
    margin: 0;
    color: var(--text-muted);
  }
</style>
