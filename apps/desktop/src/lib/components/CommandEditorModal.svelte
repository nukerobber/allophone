<script lang="ts">
  import type { DesktopAction, KeyModifier, VoiceCommand } from '../types';

  interface Props {
    editingCommand: VoiceCommand | null;
    isVoiceGuardReady: boolean;
    onSave: (cmd: VoiceCommand) => Promise<void>;
    onClose: () => void;
  }

  let { editingCommand, isVoiceGuardReady, onSave, onClose }: Props = $props();

  type ActionKind =
    | 'key_combo'
    | 'key_press'
    | 'type_text'
    | 'left_click'
    | 'double_click'
    | 'right_click'
    | 'scroll_down'
    | 'scroll_up'
    | 'pause_listening';

  const KEY_OPTIONS = [
    'Tab',
    'Enter',
    'Space',
    'Backspace',
    'Delete',
    'Escape',
    'Up',
    'Down',
    'Left',
    'Right',
    'Home',
    'End',
    'PageUp',
    'PageDown',
    'A',
    'B',
    'C',
    'D',
    'E',
    'F',
    'G',
    'H',
    'I',
    'J',
    'K',
    'L',
    'M',
    'N',
    'O',
    'P',
    'Q',
    'R',
    'S',
    'T',
    'U',
    'V',
    'W',
    'X',
    'Y',
    'Z',
    '0',
    '1',
    '2',
    '3',
    '4',
    '5',
    '6',
    '7',
    '8',
    '9',
    'F1',
    'F2',
    'F3',
    'F4',
    'F5',
    'F6',
    'F7',
    'F8',
    'F9',
    'F10',
    'F11',
    'F12',
  ];

  function inferKind(action?: DesktopAction): ActionKind {
    if (!action) return 'key_combo';
    switch (action.type) {
      case 'key_combo':
        return 'key_combo';
      case 'key_press':
        return 'key_press';
      case 'type_text':
        return 'type_text';
      case 'left_click':
        return 'left_click';
      case 'double_click':
        return 'double_click';
      case 'right_click':
        return 'right_click';
      case 'scroll':
        return action.delta_y < 0 ? 'scroll_down' : 'scroll_up';
      case 'pause_listening':
        return 'pause_listening';
      default:
        return 'key_combo';
    }
  }

  let label = $state('');
  let description = $state('');
  let kind = $state<ActionKind>('key_combo');
  let selectedKey = $state('Tab');
  let modCtrl = $state(true);
  let modAlt = $state(false);
  let modShift = $state(false);
  let modWin = $state(false);
  let typeText = $state('');
  let requiresConfirmation = $state(false);
  let error = $state<string | null>(null);
  let saving = $state(false);

  $effect(() => {
    const cmd = editingCommand;
    label = cmd?.label ?? '';
    description = cmd?.description ?? '';
    kind = inferKind(cmd?.action);
    requiresConfirmation = cmd?.requires_confirmation ?? false;
    error = null;

    if (cmd?.action.type === 'key_combo') {
      selectedKey = cmd.action.key;
      modCtrl = cmd.action.modifiers.includes('ctrl');
      modAlt = cmd.action.modifiers.includes('alt');
      modShift = cmd.action.modifiers.includes('shift');
      modWin = cmd.action.modifiers.includes('win');
      typeText = '';
    } else if (cmd?.action.type === 'key_press') {
      selectedKey = cmd.action.key;
      modCtrl = false;
      modAlt = false;
      modShift = false;
      modWin = false;
      typeText = '';
    } else if (cmd?.action.type === 'type_text') {
      typeText = cmd.action.text;
    } else {
      selectedKey = 'Tab';
      modCtrl = true;
      modAlt = false;
      modShift = false;
      modWin = false;
      typeText = '';
    }
  });

  function buildAction(): DesktopAction | null {
    switch (kind) {
      case 'key_combo': {
        const modifiers: KeyModifier[] = [];
        if (modCtrl) modifiers.push('ctrl');
        if (modAlt) modifiers.push('alt');
        if (modShift) modifiers.push('shift');
        if (modWin) modifiers.push('win');
        if (modifiers.length === 0) {
          error = 'Select at least one modifier key (Ctrl, Alt, Shift, or Win) or choose Single Key Press.';
          return null;
        }
        return { type: 'key_combo', modifiers, key: selectedKey };
      }
      case 'key_press':
        return { type: 'key_press', key: selectedKey };
      case 'type_text':
        if (!typeText.trim()) {
          error = 'Enter the text phrase to type when this command matches.';
          return null;
        }
        return { type: 'type_text', text: typeText };
      case 'left_click':
        return { type: 'left_click' };
      case 'double_click':
        return { type: 'double_click' };
      case 'right_click':
        return { type: 'right_click' };
      case 'scroll_down':
        return { type: 'scroll', delta_y: -360 };
      case 'scroll_up':
        return { type: 'scroll', delta_y: 360 };
      case 'pause_listening':
        return { type: 'pause_listening' };
    }
  }

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    error = null;

    const cleanLabel = label.trim();
    if (!cleanLabel) {
      error = 'Please enter a short name for this command (e.g., "Next Tab").';
      return;
    }

    const action = buildAction();
    if (!action) return;

    const command: VoiceCommand = {
      id: editingCommand?.id ?? `cmd-custom-${Date.now()}`,
      label: cleanLabel,
      description: description.trim() || `Custom voice command: ${cleanLabel}`,
      action,
      requires_confirmation: requiresConfirmation,
      enabled: editingCommand?.enabled ?? true,
      sample_ids: editingCommand?.sample_ids ?? [],
    };

    saving = true;
    try {
      await onSave(command);
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !saving) {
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
    aria-labelledby="editor-modal-title"
  >
    <div class="modal-header">
      <h2 id="editor-modal-title">
        {editingCommand ? `Edit Command — ${editingCommand.label}` : 'New Custom Voice Command'}
      </h2>
      <button type="button" class="btn" disabled={saving} onclick={onClose}>
        Close
      </button>
    </div>

    <form class="editor-form" onsubmit={handleSubmit}>
      <div class="field">
        <label for="cmd-label"><strong>Command Name</strong></label>
        <input
          id="cmd-label"
          type="text"
          class="text-input"
          bind:value={label}
          placeholder="e.g., Next Tab, My Email, Mute Mic"
          required
        />
      </div>

      <div class="field">
        <label for="cmd-desc"><strong>Description (optional)</strong></label>
        <input
          id="cmd-desc"
          type="text"
          class="text-input"
          bind:value={description}
          placeholder="Short reminder of what this command does"
        />
      </div>

      <div class="field">
        <label for="cmd-kind"><strong>Action Type</strong></label>
        <select id="cmd-kind" class="select-input" bind:value={kind}>
          <option value="key_combo">Keyboard Shortcut (e.g., Ctrl + Tab)</option>
          <option value="key_press">Single Key Press (e.g., Space, Escape)</option>
          <option value="type_text">Type Text Phrase (e.g., email or greeting)</option>
          <option value="left_click">Mouse Left Click</option>
          <option value="double_click">Mouse Double Click</option>
          <option value="right_click">Mouse Right Click</option>
          <option value="scroll_down">Scroll Down</option>
          <option value="scroll_up">Scroll Up</option>
          <option value="pause_listening">Pause Allophone Listening</option>
        </select>
      </div>

      {#if kind === 'key_combo'}
        <fieldset class="field">
          <legend><strong>Modifier Keys</strong></legend>
          <div class="mod-row">
            <label class="check-pill">
              <input type="checkbox" bind:checked={modCtrl} />
              <span>Ctrl</span>
            </label>
            <label class="check-pill">
              <input type="checkbox" bind:checked={modAlt} />
              <span>Alt</span>
            </label>
            <label class="check-pill">
              <input type="checkbox" bind:checked={modShift} />
              <span>Shift</span>
            </label>
            <label class="check-pill">
              <input type="checkbox" bind:checked={modWin} />
              <span>Win</span>
            </label>
          </div>
        </fieldset>
      {/if}

      {#if kind === 'key_combo' || kind === 'key_press'}
        <div class="field">
          <label for="cmd-key"><strong>Key</strong></label>
          <select id="cmd-key" class="select-input" bind:value={selectedKey}>
            {#each KEY_OPTIONS as k}
              <option value={k}>{k}</option>
            {/each}
          </select>
        </div>
      {/if}

      {#if kind === 'type_text'}
        <div class="field">
          <label for="cmd-text"><strong>Text to Type</strong></label>
          <input
            id="cmd-text"
            type="text"
            class="text-input"
            bind:value={typeText}
            placeholder="e.g., Thank you, I will reply shortly."
          />
        </div>
      {/if}

      <label class="guard-check">
        <input
          type="checkbox"
          bind:checked={requiresConfirmation}
          disabled={!requiresConfirmation && !isVoiceGuardReady}
        />
        <span>
          <strong>Require voice confirmation (Guarded Mode)</strong>
          {#if !isVoiceGuardReady && !requiresConfirmation}
            <span class="guard-note">
              — Configure both Confirm Action and Cancel Action first to enable.
            </span>
          {/if}
        </span>
      </label>

      {#if error}
        <div class="error-banner" role="alert">{error}</div>
      {/if}

      <div class="form-actions">
        <button type="submit" class="btn btn-primary" disabled={saving}>
          {saving ? 'Saving…' : editingCommand ? 'Save Changes' : 'Create Command'}
        </button>
        <button type="button" class="btn" disabled={saving} onclick={onClose}>
          Cancel
        </button>
      </div>
    </form>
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
    max-width: 600px;
    max-height: 92vh;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .modal-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  h2 {
    margin: 0;
    font-size: 1.3rem;
  }

  .editor-form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    border: none;
    padding: 0;
    margin: 0;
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

  .mod-row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 4px;
  }

  .check-pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 42px;
    padding: 6px 14px;
    border: 2px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    font-weight: 600;
    cursor: pointer;
  }

  .guard-check {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    cursor: pointer;
  }

  .guard-note {
    color: var(--text-muted);
    font-size: 0.9rem;
  }

  .error-banner {
    background: var(--status-danger-bg);
    color: var(--status-danger);
    border: 1px solid var(--status-danger);
    border-radius: var(--radius-sm);
    padding: 12px 14px;
    font-weight: 600;
  }

  .form-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    justify-content: flex-end;
  }
</style>
