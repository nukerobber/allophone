<script lang="ts">
  import type { VoiceCommand } from '../types';

  interface Props {
    command: VoiceCommand;
    onRecord: (cmd: VoiceCommand) => void;
    onEdit: (cmd: VoiceCommand) => void;
    onDelete: (cmd: VoiceCommand) => void;
    onToggleEnabled: (cmd: VoiceCommand) => void;
    onToggleConfirmation: (cmd: VoiceCommand) => void;
  }

  let {
    command,
    onRecord,
    onEdit,
    onDelete,
    onToggleEnabled,
    onToggleConfirmation,
  }: Props = $props();

  const RECOMMENDED_SAMPLES = 3;
  let sampleCount = $derived(command.sample_ids.length);
  let isReady = $derived(sampleCount >= RECOMMENDED_SAMPLES);
  let isConfirmCommand = $derived(command.action.type === 'confirm_pending');
  let isCancelCommand = $derived(command.action.type === 'cancel_pending');
  let isSystemGuardCommand = $derived(isConfirmCommand || isCancelCommand);
  let isCustomCommand = $derived(command.id.startsWith('cmd-custom-'));

  function describeAction(cmd: VoiceCommand): string {
    const a = cmd.action;
    switch (a.type) {
      case 'left_click':
        return 'Mouse Left Click';
      case 'double_click':
        return 'Mouse Double Click';
      case 'right_click':
        return 'Mouse Right Click';
      case 'scroll':
        return a.delta_y < 0 ? 'Scroll Down' : 'Scroll Up';
      case 'key_press':
        return `Key: ${a.key}`;
      case 'key_combo':
        return `Shortcut: ${[...a.modifiers.map((m) => m.toUpperCase()), a.key].join(' + ')}`;
      case 'type_text':
        return `Type: "${a.text}"`;
      case 'undo_last':
        return 'Undo (Ctrl + Z)';
      case 'pause_listening':
        return 'Pause Listening';
      case 'confirm_pending':
        return 'Voice Confirmation Trigger';
      case 'cancel_pending':
        return 'Voice Cancellation Trigger';
    }
  }
</script>

<article class="card command-card" class:command-disabled={!command.enabled}>
  <div class="command-main">
    <div class="command-header">
      <h3>{command.label}</h3>
      <span class="badge badge-neutral">{describeAction(command)}</span>
      {#if isConfirmCommand}
        <span class="badge badge-ok">Hands-free confirm</span>
      {:else if isCancelCommand}
        <span class="badge badge-ok">Hands-free cancel</span>
      {:else if command.requires_confirmation}
        <span class="badge badge-warn">Confirmation required</span>
      {/if}
    </div>
    <p class="command-desc">{command.description}</p>

    <div class="sample-status" aria-label="{sampleCount} of {RECOMMENDED_SAMPLES} recommended voice samples recorded">
      <div class="dots" aria-hidden="true">
        {#each Array(RECOMMENDED_SAMPLES) as _, idx}
          <span class="dot" class:dot-filled={idx < sampleCount}></span>
        {/each}
      </div>
      <span class="sample-label">
        {#if sampleCount === 0}
          No voice samples yet
        {:else if isReady}
          {sampleCount} samples recorded (Ready)
        {:else}
          {sampleCount} of {RECOMMENDED_SAMPLES} recommended samples
        {/if}
      </span>
    </div>
  </div>

  <div class="command-actions">
    <button
      type="button"
      class="btn btn-primary"
      onclick={() => onRecord(command)}
    >
      {sampleCount === 0 ? 'Record Samples' : 'Manage Samples'}
    </button>

    {#if !isSystemGuardCommand}
      <button
        type="button"
        class="btn"
        onclick={() => onEdit(command)}
      >
        Edit
      </button>

      <button
        type="button"
        class="btn"
        aria-pressed={command.requires_confirmation}
        onclick={() => onToggleConfirmation(command)}
        title="Ask before executing this command"
      >
        {command.requires_confirmation ? 'Guarded: On' : 'Guarded: Off'}
      </button>
    {/if}

    <button
      type="button"
      class="btn"
      aria-pressed={command.enabled}
      onclick={() => onToggleEnabled(command)}
    >
      {command.enabled ? 'Enabled' : 'Disabled'}
    </button>

    {#if isCustomCommand}
      <button
        type="button"
        class="btn btn-danger"
        onclick={() => onDelete(command)}
        aria-label="Delete custom command {command.label}"
      >
        Delete
      </button>
    {/if}
  </div>
</article>

<style>
  .command-card {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
  }

  .command-disabled {
    opacity: 0.72;
  }

  .command-main {
    flex: 1 1 320px;
    min-width: 0;
  }

  .command-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin-bottom: 6px;
  }

  h3 {
    margin: 0;
    font-size: 1.15rem;
    font-weight: 700;
  }

  .command-desc {
    margin: 0 0 12px 0;
    color: var(--text-secondary);
    font-size: 0.95rem;
  }

  .sample-status {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .dots {
    display: inline-flex;
    gap: 6px;
  }

  .dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    background: transparent;
  }

  .dot-filled {
    background: var(--status-ok);
    border-color: var(--status-ok);
  }

  .sample-label {
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--text-muted);
  }

  .command-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
</style>
