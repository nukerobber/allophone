<script lang="ts">
  import { onMount } from 'svelte';
  import * as api from './lib/api';
  import { playFeedbackCue } from './lib/sound';
  import type {
    AppStateSnapshot,
    AudioDeviceInfo,
    AudioLevelPayload,
    MatchResult,
    VoiceCommand,
  } from './lib/types';
  import CommandCard from './lib/components/CommandCard.svelte';
  import CommandEditorModal from './lib/components/CommandEditorModal.svelte';
  import RecordModal from './lib/components/RecordModal.svelte';
  import SettingsPanel from './lib/components/SettingsPanel.svelte';
  import DictationStudio from './lib/components/DictationStudio.svelte';
  import HelpGuide from './lib/components/HelpGuide.svelte';

  type TabId = 'commands' | 'dictation' | 'settings' | 'help';

  let appState = $state<AppStateSnapshot | null>(null);
  let devices = $state<AudioDeviceInfo[]>([]);
  let activeTab = $state<TabId>('commands');
  let highContrast = $state(false);
  let audioLevel = $state<AudioLevelPayload>({ rms: 0, is_speaking: false });
  let activeRecordCommandId = $state<string | null>(null);
  let recordError = $state<string | null>(null);
  let announcement = $state<string>('');
  let guardedSetupPrompt = $state<{ commandId: string; label: string } | null>(null);
  let pendingGuardCommandId = $state<string | null>(null);
  let confirmSecondsLeft = $state<number>(15);
  let showDiagnostics = $state<boolean>(true);
  let showEditorModal = $state<boolean>(false);
  let editingCommand = $state<VoiceCommand | null>(null);

  const CONFIRM_TIMEOUT_SECS = 15;
  const isBrowserPreview = !api.isTauriRuntime();

  let activeRecordCommand = $derived(
    appState?.commands.find((c) => c.id === activeRecordCommandId) ?? null,
  );

  let confirmCommand = $derived(
    appState?.commands.find((c) => c.action.type === 'confirm_pending') ?? null,
  );

  let cancelCommand = $derived(
    appState?.commands.find((c) => c.action.type === 'cancel_pending') ?? null,
  );

  let isConfirmReady = $derived(
    Boolean(confirmCommand && confirmCommand.enabled && confirmCommand.sample_ids.length > 0),
  );

  let isCancelReady = $derived(
    Boolean(cancelCommand && cancelCommand.enabled && cancelCommand.sample_ids.length > 0),
  );

  let isVoiceGuardReady = $derived(isConfirmReady && isCancelReady);

  let hasActiveGuardedCommands = $derived(
    appState?.commands.some((c) => c.enabled && c.requires_confirmation) ?? false,
  );

  $effect(() => {
    const pending = appState?.pending_confirmation;
    if (!pending) {
      confirmSecondsLeft = CONFIRM_TIMEOUT_SECS;
      return;
    }
    const updateRemaining = () => {
      const elapsed = Math.floor((Date.now() - Date.parse(pending.timestamp)) / 1000);
      confirmSecondsLeft = Math.max(0, CONFIRM_TIMEOUT_SECS - elapsed);
    };
    updateRemaining();
    const timer = window.setInterval(updateRemaining, 500);
    return () => window.clearInterval(timer);
  });

  let enrolledCommandCount = $derived(
    appState?.commands.filter((c) => c.sample_ids.length > 0).length ?? 0,
  );

  let isListening = $derived(appState?.listening_state === 'listening');
  let isRecording = $derived(appState?.listening_state === 'recording_sample');

  onMount(() => {
    const cleanups: Array<() => void> = [];

    (async () => {
      appState = await api.getState();
      devices = await api.listAudioDevices();

      cleanups.push(
        await api.onStateChanged((next) => {
          appState = next;
        }),
      );
      cleanups.push(
        await api.onAudioLevel((lvl) => {
          audioLevel = lvl;
        }),
      );
      cleanups.push(
        await api.onCommandMatched((match: MatchResult) => {
          const pct = Math.round(match.confidence * 100);
          announcement = match.accepted
            ? `Recognized ${match.label} (${pct}% confidence)`
            : `Ignored low-confidence match for ${match.label} (${pct}%)`;
        }),
      );
      cleanups.push(
        await api.onHudEvent((notif) => {
          if (appState?.feedback_config.sound_cues_enabled) {
            playFeedbackCue(notif.kind);
          }
        }),
      );
    })();

    return () => {
      cleanups.forEach((fn) => fn());
    };
  });

  function toggleHighContrast() {
    highContrast = !highContrast;
    document.documentElement.setAttribute(
      'data-theme',
      highContrast ? 'high-contrast' : 'default',
    );
  }

  async function toggleListening() {
    if (!appState) return;
    try {
      appState = await api.setListening(!isListening);
      announcement = !isListening ? 'Listening started' : 'Listening paused';
    } catch (err) {
      announcement = `Unable to start microphone: ${String(err)}`;
    }
  }

  async function togglePracticeMode() {
    if (!appState) return;
    appState = await api.setPracticeMode(!appState.practice_mode);
  }

  async function handleStartRecord() {
    if (!activeRecordCommandId) return;
    recordError = null;
    try {
      appState = await api.startRecordingSample(activeRecordCommandId);
    } catch (err) {
      recordError = String(err);
    }
  }

  async function handleStopRecord() {
    recordError = null;
    try {
      appState = await api.stopRecordingSample();
      announcement = 'Voice sample saved locally.';
      await maybeFinalizePendingGuard();
    } catch (err) {
      recordError = String(err);
    }
  }

  async function maybeFinalizePendingGuard() {
    if (!pendingGuardCommandId || !appState) return;
    const confirmNowReady = appState.commands.some(
      (c) => c.action.type === 'confirm_pending' && c.enabled && c.sample_ids.length > 0,
    );
    const cancelNowReady = appState.commands.some(
      (c) => c.action.type === 'cancel_pending' && c.enabled && c.sample_ids.length > 0,
    );
    if (confirmNowReady && cancelNowReady) {
      const target = appState.commands.find((c) => c.id === pendingGuardCommandId);
      if (target && !target.requires_confirmation) {
        appState = await api.upsertCommand({ ...target, requires_confirmation: true });
        announcement = `Voice confirmation and cancellation configured. Guarded mode is now enabled for ${target.label}.`;
      }
      pendingGuardCommandId = null;
      guardedSetupPrompt = null;
    }
  }

  function handleCloseRecordModal() {
    activeRecordCommandId = null;
    // If the user was setting up Guarded mode and one of Confirm/Cancel is still missing,
    // keep the guided prompt visible so they can jump straight into the second command.
    if (pendingGuardCommandId && appState && !isVoiceGuardReady) {
      const target = appState.commands.find((c) => c.id === pendingGuardCommandId);
      if (target) {
        guardedSetupPrompt = { commandId: target.id, label: target.label };
      }
    }
  }

  async function handleDeleteSample(sampleId: string) {
    if (!activeRecordCommandId) return;
    appState = await api.deleteSample(activeRecordCommandId, sampleId);
  }

  async function handleToggleEnabled(cmd: VoiceCommand) {
    appState = await api.upsertCommand({ ...cmd, enabled: !cmd.enabled });
  }

  async function handleSaveCustomCommand(cmd: VoiceCommand) {
    const isNew = !editingCommand;
    appState = await api.upsertCommand(cmd);
    showEditorModal = false;
    editingCommand = null;
    announcement = isNew
      ? `Created custom command ${cmd.label}. You can now record voice samples for it.`
      : `Saved changes to ${cmd.label}.`;
    if (isNew) {
      recordError = null;
      activeRecordCommandId = cmd.id;
    }
  }

  async function handleDeleteCommand(cmd: VoiceCommand) {
    try {
      appState = await api.deleteCommand(cmd.id);
      announcement = `Deleted custom command ${cmd.label}.`;
    } catch (err) {
      announcement = String(err);
    }
  }

  async function handleToggleConfirmation(cmd: VoiceCommand) {
    if (cmd.action.type === 'confirm_pending' || cmd.action.type === 'cancel_pending') return;

    const turningOn = !cmd.requires_confirmation;
    if (turningOn && !isVoiceGuardReady) {
      guardedSetupPrompt = { commandId: cmd.id, label: cmd.label };
      announcement = `Both Confirm Action and Cancel Action must be configured before enabling Guarded mode for ${cmd.label}.`;
      return;
    }

    try {
      appState = await api.upsertCommand({
        ...cmd,
        requires_confirmation: turningOn,
      });
      guardedSetupPrompt = null;
    } catch (err) {
      guardedSetupPrompt = { commandId: cmd.id, label: cmd.label };
      announcement = String(err);
    }
  }

  async function openNextGuardSetup(targetCommandId?: string) {
    if (!appState) return;
    guardedSetupPrompt = null;
    if (targetCommandId) {
      pendingGuardCommandId = targetCommandId;
    }

    // Re-enable Confirm Action and/or Cancel Action if disabled.
    if (confirmCommand && !confirmCommand.enabled) {
      appState = await api.upsertCommand({ ...confirmCommand, enabled: true });
    }
    if (cancelCommand && !cancelCommand.enabled) {
      appState = await api.upsertCommand({ ...cancelCommand, enabled: true });
    }

    // Open the recorder for whichever command still has 0 samples.
    const latestConfirm = appState.commands.find((c) => c.action.type === 'confirm_pending');
    const latestCancel = appState.commands.find((c) => c.action.type === 'cancel_pending');

    if (latestConfirm && latestConfirm.sample_ids.length === 0) {
      recordError = null;
      activeRecordCommandId = latestConfirm.id;
      return;
    }
    if (latestCancel && latestCancel.sample_ids.length === 0) {
      recordError = null;
      activeRecordCommandId = latestCancel.id;
      return;
    }

    // Both already have samples and are now enabled—finish guarding immediately.
    await maybeFinalizePendingGuard();
  }

  function missingGuardSummary(): string {
    const missing: string[] = [];
    if (!isConfirmReady) {
      missing.push(
        confirmCommand && !confirmCommand.enabled
          ? 'Confirm Action (disabled)'
          : 'Confirm Action (needs samples)',
      );
    }
    if (!isCancelReady) {
      missing.push(
        cancelCommand && !cancelCommand.enabled
          ? 'Cancel Action (disabled)'
          : 'Cancel Action (needs samples)',
      );
    }
    return missing.join(' and ');
  }
</script>

<a class="skip-link" href="#main-content">Skip to main content</a>

<div class="sr-only" role="status" aria-live="polite" aria-atomic="true">
  {announcement}
</div>

<div class="app-shell">
  <header class="top-bar">
    <div class="brand">
      <h1>Allophone</h1>
      <span class="tagline">Personal Voice Access · Offline Local Engine</span>
      {#if isBrowserPreview}
        <span class="badge badge-warn">Browser UI Preview</span>
      {/if}
    </div>

    {#if appState}
      <div class="top-controls">
        <button
          type="button"
          class="btn"
          aria-pressed={appState.practice_mode}
          onclick={togglePracticeMode}
          title="When Practice Mode is On, commands are recognized and shown without sending real OS clicks or keystrokes"
        >
          {appState.practice_mode ? 'Practice Mode: On (Safe)' : 'Live OS Control: Active'}
        </button>

        <button
          type="button"
          class={isListening ? 'btn btn-danger' : 'btn btn-primary'}
          disabled={isRecording}
          onclick={toggleListening}
        >
          {isListening ? 'Pause Listening (Ctrl+Shift+Esc)' : 'Start Listening'}
        </button>
      </div>
    {/if}
  </header>

  {#if appState?.pending_confirmation}
    <div class="confirm-banner" role="alertdialog" aria-labelledby="confirm-title">
      <div>
        <h2 id="confirm-title">
          Confirm guarded action: {appState.pending_confirmation.label}
        </h2>
        <p>
          Confidence: {Math.round(appState.pending_confirmation.confidence * 100)}%. Say
          <strong>Confirm Action</strong> to proceed or <strong>Cancel Action</strong> to say no
          (auto-cancels in <strong>{confirmSecondsLeft}s</strong>).
        </p>
      </div>
      <div class="confirm-actions">
        <button
          type="button"
          class="btn btn-ok"
          onclick={async () => (appState = await api.confirmPendingAction())}
        >
          Confirm Action
        </button>
        <button
          type="button"
          class="btn"
          onclick={async () => (appState = await api.cancelPendingAction())}
        >
          Cancel
        </button>
      </div>
    </div>
  {/if}

  <nav class="tab-nav" aria-label="Primary sections">
    <button
      type="button"
      class="tab-btn"
      class:tab-active={activeTab === 'commands'}
      aria-current={activeTab === 'commands' ? 'page' : undefined}
      onclick={() => (activeTab = 'commands')}
    >
      Voice Commands ({enrolledCommandCount}/{appState?.commands.length ?? 0} trained)
    </button>
    <button
      type="button"
      class="tab-btn"
      class:tab-active={activeTab === 'dictation'}
      aria-current={activeTab === 'dictation' ? 'page' : undefined}
      onclick={() => (activeTab = 'dictation')}
    >
      Personal Dictation (v0.2)
    </button>
    <button
      type="button"
      class="tab-btn"
      class:tab-active={activeTab === 'settings'}
      aria-current={activeTab === 'settings' ? 'page' : undefined}
      onclick={() => (activeTab = 'settings')}
    >
      Speech &amp; Accessibility Settings
    </button>
    <button
      type="button"
      class="tab-btn"
      class:tab-active={activeTab === 'help'}
      aria-current={activeTab === 'help' ? 'page' : undefined}
      onclick={() => (activeTab = 'help')}
    >
      Help &amp; Guide
    </button>
  </nav>

  <main id="main-content" class="main-content">
    {#if !appState}
      <p>Loading Allophone profile…</p>
    {:else if activeTab === 'commands'}
      <section class="card monitor-strip" aria-label="Live microphone monitor">
        <div class="monitor-meta">
          <div class="monitor-badges">
            <span class={isListening ? 'badge badge-ok' : 'badge badge-neutral'}>
              {#if appState.manual_talk_active}
                Capturing Speech…
              {:else if isListening && appState.vad_config.activation_mode === 'hands_free'}
                Listening Offline (Hands-Free)
              {:else if isListening && appState.vad_config.activation_mode === 'push_to_talk'}
                Armed (Hold Ctrl+Shift+Space)
              {:else if isListening && appState.vad_config.activation_mode === 'toggle_to_talk'}
                Armed (Toggle Ctrl+Shift+Space)
              {:else}
                Paused
              {/if}
            </span>
            <span class="monitor-note">
              Pause tolerance: {(appState.vad_config.pause_tolerance_ms / 1000).toFixed(1)}s ·
              Min confidence: {Math.round(appState.matcher_config.confidence_threshold * 100)}% ·
              Min margin: {Math.round(appState.matcher_config.min_margin * 100)}%
            </span>
          </div>
          <div class="monitor-actions">
            {#if appState.vad_config.activation_mode === 'push_to_talk'}
              <button
                type="button"
                class={appState.manual_talk_active ? 'btn btn-danger diag-toggle' : 'btn btn-primary diag-toggle'}
                onpointerdown={() => api.setManualTalk(true)}
                onpointerup={() => api.setManualTalk(false)}
                onpointerleave={() => {
                  if (appState?.manual_talk_active) void api.setManualTalk(false);
                }}
              >
                {appState.manual_talk_active ? 'Release to Run' : 'Hold to Talk'}
              </button>
            {:else if appState.vad_config.activation_mode === 'toggle_to_talk'}
              <button
                type="button"
                class={appState.manual_talk_active ? 'btn btn-danger diag-toggle' : 'btn btn-primary diag-toggle'}
                onclick={() => api.setManualTalk(!appState?.manual_talk_active)}
              >
                {appState.manual_talk_active ? 'Stop & Match' : 'Start Talk'}
              </button>
            {/if}
            <button
              type="button"
              class="btn diag-toggle"
              aria-pressed={showDiagnostics}
              onclick={() => (showDiagnostics = !showDiagnostics)}
            >
              {showDiagnostics ? 'Diagnostics: Shown' : 'Diagnostics: Hidden'}
            </button>
          </div>
        </div>

        <div class="meter-bar" aria-hidden="true">
          <div
            class="meter-level"
            class:meter-speaking={audioLevel.is_speaking}
            style="width: {Math.min(100, Math.round(audioLevel.rms * 320))}%"
          ></div>
        </div>

        {#if appState.recent_matches.length > 0}
          {@const latest = appState.recent_matches[0]}
          <div class="recent-match" role="status" aria-live="polite">
            Last heard: <strong>{latest.label}</strong>
            ({Math.round(latest.confidence * 100)}%) —
            {#if !latest.accepted}
              <span class="diag-rejected">
                Ignored{latest.reject_reason ? `: ${latest.reject_reason}` : ''}
              </span>
            {:else if latest.needs_confirmation}
              Waiting for Confirm / Cancel
            {:else if latest.practice_mode}
              Simulated in Practice Mode
            {:else if latest.executed}
              Executed
            {:else}
              No action taken
            {/if}
            {#if appState.dictation.last_dictation && latest.command_id === 'dictation'}
              <button
                type="button"
                class="btn diag-toggle fix-dict-btn"
                onclick={() => (activeTab = 'dictation')}
              >
                Fix &amp; Teach Allophone
              </button>
            {/if}
          </div>

          {#if showDiagnostics && latest.candidates && latest.candidates.length > 0}
            <div class="diagnostics-box" aria-label="Live match candidate scores">
              <div class="diag-header">
                <strong>Top Candidate Scores</strong>
                <span class="diag-meta">
                  Margin vs #2: {Math.round(latest.runner_up_margin * 100)}%
                  (required: {Math.round(appState.matcher_config.min_margin * 100)}%)
                </span>
              </div>

              <div class="diag-rows">
                {#each latest.candidates as cand, idx}
                  {@const pct = Math.round(cand.confidence * 100)}
                  {@const thresholdPct = Math.round(
                    appState.matcher_config.confidence_threshold * 100,
                  )}
                  <div class="diag-row">
                    <span class="diag-label">
                      #{idx + 1} {cand.label}
                    </span>
                    <div class="diag-track" aria-hidden="true">
                      <div
                        class="diag-fill"
                        class:diag-fill-pass={idx === 0 && latest.accepted}
                        class:diag-fill-warn={idx === 0 && !latest.accepted}
                        style="width: {pct}%"
                      ></div>
                      <div
                        class="diag-threshold"
                        style="left: {thresholdPct}%"
                        title="Confidence threshold ({thresholdPct}%)"
                      ></div>
                    </div>
                    <span class="diag-pct">{pct}%</span>
                  </div>
                {/each}
              </div>
            </div>
          {/if}
        {:else if showDiagnostics}
          <p class="diag-empty">
            Speak a trained command while listening to see live top-3 confidence scores and
            runner-up margin diagnostics here.
          </p>
        {/if}
      </section>

      <section class="commands-list" aria-label="Enrolled voice commands">
        <div class="commands-toolbar">
          <p class="toolbar-hint">
            Record 3–5 samples per command in your natural voice, or create custom keyboard
            shortcuts and text phrases.
          </p>
          <button
            type="button"
            class="btn btn-primary"
            onclick={() => {
              editingCommand = null;
              showEditorModal = true;
            }}
          >
            + New Custom Command
          </button>
        </div>

        {#if guardedSetupPrompt}
          <div class="confirm-banner" role="alertdialog" aria-labelledby="guarded-check-title">
            <div>
              <h2 id="guarded-check-title">
                Configure voice confirmation before guarding "{guardedSetupPrompt.label}"
              </h2>
              <p>
                Guarded mode requires both <strong>Confirm Action</strong> (yes) and
                <strong>Cancel Action</strong> (no) to be configured so you stay in full hands-free
                control from any window. Still needed: <strong>{missingGuardSummary()}</strong>.
                (Pending prompts also auto-cancel after 15 seconds as a safety fallback.)
              </p>
            </div>
            <div class="confirm-actions">
              <button
                type="button"
                class="btn btn-primary"
                onclick={() => openNextGuardSetup(guardedSetupPrompt?.commandId)}
              >
                {!isConfirmReady
                  ? 'Set Up "Confirm Action"'
                  : !isCancelReady
                    ? 'Set Up "Cancel Action"'
                    : 'Enable Guarded Mode'}
              </button>
              <button
                type="button"
                class="btn"
                onclick={() => {
                  guardedSetupPrompt = null;
                  pendingGuardCommandId = null;
                }}
              >
                Cancel
              </button>
            </div>
          </div>
        {:else if hasActiveGuardedCommands && !isVoiceGuardReady && (confirmCommand || cancelCommand)}
          <div class="card setup-hint-banner" role="status" aria-live="polite">
            <div>
              <strong>Hands-free guarded control incomplete.</strong>
              Still needed: <strong>{missingGuardSummary()}</strong>. (Unconfirmed actions also
              auto-cancel after 15 seconds.)
            </div>
            <button
              type="button"
              class="btn btn-primary"
              onclick={() => openNextGuardSetup()}
            >
              {!isConfirmReady ? 'Set Up "Confirm Action"' : 'Set Up "Cancel Action"'}
            </button>
          </div>
        {/if}

        {#each appState.commands as cmd (cmd.id)}
          <CommandCard
            command={cmd}
            onRecord={(c) => {
              recordError = null;
              activeRecordCommandId = c.id;
            }}
            onEdit={(c) => {
              editingCommand = c;
              showEditorModal = true;
            }}
            onDelete={handleDeleteCommand}
            onToggleEnabled={handleToggleEnabled}
            onToggleConfirmation={handleToggleConfirmation}
          />
        {/each}
      </section>
    {:else if activeTab === 'dictation'}
      <DictationStudio
        dictation={appState.dictation}
        controlPlaneUrl={appState.control_plane_url}
        {isRecording}
        audioRms={audioLevel.rms}
        onSaveUrl={async (url) => (appState = await api.updateControlPlaneUrl(url))}
        onSetInputMode={async (mode) => {
          appState = await api.setInputMode(mode);
          announcement = `Speech input mode changed to ${mode.replace('_', ' ')}.`;
        }}
        onSetPunctuation={async (enabled) => {
          appState = await api.setPunctuationEnabled(enabled);
          announcement = enabled ? 'Spoken punctuation enabled.' : 'Spoken punctuation disabled.';
        }}
        onSetWhisperCliPath={async (path) => {
          appState = await api.setWhisperCliPath(path);
          announcement = 'Saved offline whisper-cli path.';
        }}
        onInstallWhisperCli={async () => {
          appState = await api.installWhisperCli();
          announcement = 'Downloaded and configured official whisper-cli.exe runtime.';
        }}
        onAddCustomPhrase={async (category, text) => {
          appState = await api.addCustomDictationPhrase(category, text);
          announcement = `Added custom phrase under ${category}.`;
        }}
        onRemoveCustomPhrase={async (phraseId) => {
          appState = await api.removeCustomDictationPhrase(phraseId);
          announcement = 'Removed custom phrase from recording deck.';
        }}
        onSaveCorrection={async (correctedText) => {
          appState = await api.saveDictationCorrection(correctedText);
          announcement = 'Saved dictation correction clip to your local training deck.';
        }}
        onStartRecordPhrase={async (phraseId) => {
          appState = await api.startRecordingDictationPhrase(phraseId);
        }}
        onStopRecordPhrase={async () => {
          appState = await api.stopRecordingDictationPhrase();
          announcement = 'Dictation phrase clip saved locally.';
        }}
        onPlayPhrase={(phraseId) => api.playDictationPhrase(phraseId)}
        onDeletePhrase={async (phraseId) => {
          appState = await api.deleteDictationPhrase(phraseId);
          announcement = 'Removed recorded phrase clip.';
        }}
        onSubmitTraining={async (baseModel, language) => {
          appState = await api.submitTrainingJob(baseModel, language);
          announcement = 'Submitted personal Whisper LoRA training job to Control Plane.';
        }}
        onPollTraining={async () => {
          appState = await api.pollTrainingJob();
        }}
        onDownloadModel={async () => {
          appState = await api.downloadAndActivateModel();
          announcement = 'Downloaded and activated your personal offline Whisper model.';
        }}
        onImportLocalModel={async (filePath, label) => {
          appState = await api.importLocalGgmlModel(filePath, label);
          announcement = 'Imported and activated local GGML Whisper model.';
        }}
      />
    {:else if activeTab === 'settings'}
      <SettingsPanel
        vadConfig={appState.vad_config}
        matcherConfig={appState.matcher_config}
        feedbackConfig={appState.feedback_config}
        {devices}
        selectedDevice={appState.selected_device}
        {highContrast}
        onSaveVad={async (cfg) => (appState = await api.updateVadConfig(cfg))}
        onSaveMatcher={async (cfg) => (appState = await api.updateMatcherConfig(cfg))}
        onSaveFeedback={async (cfg) => (appState = await api.updateFeedbackConfig(cfg))}
        onSelectDevice={async (deviceId) => {
          appState = await api.setAudioDevice(deviceId);
          announcement = deviceId ? `Switched microphone to ${deviceId}` : 'Switched to system default microphone';
        }}
        onRefreshDevices={async () => {
          devices = await api.listAudioDevices();
          announcement = `Found ${devices.length} microphone device(s).`;
        }}
        onTestHud={() => api.testHudNotification()}
        onTestSound={() => playFeedbackCue('waiting_confirm')}
        onToggleHighContrast={toggleHighContrast}
      />
    {:else}
      <HelpGuide onNavigateTab={(tab) => (activeTab = tab)} />
    {/if}
  </main>
</div>

{#if activeRecordCommand}
  <RecordModal
    command={activeRecordCommand}
    {isRecording}
    audioRms={audioLevel.rms}
    errorMessage={recordError}
    onStartRecord={handleStartRecord}
    onStopRecord={handleStopRecord}
    onPlaySample={(sampleId) => api.playSampleAudio(sampleId)}
    onDeleteSample={handleDeleteSample}
    onClose={handleCloseRecordModal}
  />
{/if}

{#if showEditorModal}
  <CommandEditorModal
    {editingCommand}
    {isVoiceGuardReady}
    onSave={handleSaveCustomCommand}
    onClose={() => {
      showEditorModal = false;
      editingCommand = null;
    }}
  />
{/if}

<style>
  .app-shell {
    max-width: 1080px;
    margin: 0 auto;
    padding: 20px 24px 48px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .top-bar {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding-bottom: 16px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .brand {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 12px;
  }

  h1 {
    margin: 0;
    font-size: 1.65rem;
    font-weight: 700;
    letter-spacing: -0.01em;
  }

  .tagline {
    color: var(--text-muted);
    font-size: 0.95rem;
  }

  .top-controls {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .confirm-banner {
    background: var(--status-warn-bg);
    color: var(--status-warn);
    border: 2px solid var(--status-warn);
    border-radius: var(--radius-md);
    padding: 16px 20px;
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
  }

  .confirm-banner h2 {
    margin: 0 0 4px 0;
    font-size: 1.1rem;
  }

  .confirm-banner p {
    margin: 0;
  }

  .confirm-actions {
    display: flex;
    gap: 10px;
  }

  .tab-nav {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    border-bottom: 2px solid var(--border-subtle);
    padding-bottom: 8px;
  }

  .tab-btn {
    min-height: 46px;
    padding: 10px 18px;
    border: 2px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    font-weight: 600;
    cursor: pointer;
  }

  .tab-btn:hover {
    background: var(--bg-subtle);
    color: var(--text-primary);
  }

  .tab-active {
    background: var(--bg-surface);
    border-color: var(--accent-primary);
    color: var(--text-primary);
  }

  .main-content {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .monitor-strip {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .monitor-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .monitor-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }

  .monitor-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .commands-toolbar {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .toolbar-hint {
    margin: 0;
    color: var(--text-secondary);
    font-size: 0.94rem;
  }

  .diag-toggle {
    min-height: 38px;
    padding: 6px 12px;
    font-size: 0.88rem;
  }

  .monitor-note {
    font-size: 0.92rem;
    color: var(--text-secondary);
  }

  .diag-rejected {
    color: var(--status-warn);
    font-weight: 600;
  }

  .diagnostics-box {
    background: var(--bg-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .diag-header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 8px;
    font-size: 0.9rem;
  }

  .diag-meta {
    color: var(--text-secondary);
    font-family: var(--font-mono);
    font-size: 0.85rem;
  }

  .diag-rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .diag-row {
    display: grid;
    grid-template-columns: minmax(130px, 180px) 1fr 48px;
    align-items: center;
    gap: 12px;
    font-size: 0.9rem;
  }

  .diag-label {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .diag-track {
    position: relative;
    height: 12px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    overflow: hidden;
  }

  .diag-fill {
    height: 100%;
    background: var(--border-strong);
  }

  .diag-fill-pass {
    background: var(--status-ok);
  }

  .diag-fill-warn {
    background: var(--status-warn);
  }

  .diag-threshold {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--text-primary);
    opacity: 0.65;
  }

  .diag-pct {
    text-align: right;
    font-family: var(--font-mono);
    font-weight: 600;
  }

  .diag-empty {
    margin: 0;
    font-size: 0.9rem;
    color: var(--text-muted);
  }

  .meter-bar {
    height: 12px;
    background: var(--bg-subtle);
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    overflow: hidden;
  }

  .meter-level {
    height: 100%;
    background: var(--border-strong);
    transition: width 90ms linear;
  }

  .meter-speaking {
    background: var(--status-ok);
  }

  .recent-match {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    font-size: 0.95rem;
    color: var(--text-primary);
  }

  .fix-dict-btn {
    margin-left: auto;
  }

  .commands-list {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .setup-hint-banner {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 14px;
    border-color: var(--status-warn);
    background: var(--status-warn-bg);
    color: var(--status-warn);
  }
</style>
