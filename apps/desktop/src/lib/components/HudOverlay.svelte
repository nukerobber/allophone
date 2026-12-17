<script lang="ts">
  import { onMount } from 'svelte';
  import * as api from '../api';
  import type { HudNotification } from '../types';

  let notification = $state<HudNotification | null>(null);
  let secondsLeft = $state<number | null>(null);

  onMount(() => {
    document.documentElement.classList.add('hud-mode');
    document.body.classList.add('hud-mode');

    let unlisten: (() => void) | undefined;
    (async () => {
      unlisten = await api.onHudEvent((payload) => {
        notification = payload;
      });
    })();

    return () => {
      unlisten?.();
    };
  });

  $effect(() => {
    const expiresAt = notification?.expires_at;
    if (!expiresAt) {
      secondsLeft = null;
      return;
    }
    const tick = () => {
      const diff = Math.ceil((Date.parse(expiresAt) - Date.now()) / 1000);
      secondsLeft = Math.max(0, diff);
    };
    tick();
    const timer = window.setInterval(tick, 250);
    return () => window.clearInterval(timer);
  });

  function badgeText(n: HudNotification): string {
    switch (n.kind) {
      case 'executed':
        return 'Live';
      case 'practice':
        return 'Practice';
      case 'waiting_confirm':
        return secondsLeft !== null ? `Confirm · ${secondsLeft}s` : 'Confirm';
      case 'confirmed':
        return 'Confirmed';
      case 'cancelled':
        return 'Cancelled';
      case 'ignored':
        return 'Ignored';
      case 'paused':
        return 'Paused';
    }
  }
</script>

{#if notification}
  <div
    class="hud-pill hud-{notification.kind}"
    role="status"
    aria-live="polite"
    aria-atomic="true"
  >
    <div class="hud-top">
      <span class="hud-brand">Allophone</span>
      <span class="hud-badge">{badgeText(notification)}</span>
    </div>
    <div class="hud-title">{notification.title}</div>
    <div class="hud-detail">{notification.detail}</div>
  </div>
{/if}

<style>
  :global(html.hud-mode),
  :global(body.hud-mode) {
    background: transparent !important;
    margin: 0;
    padding: 0;
    overflow: hidden;
    user-select: none;
    pointer-events: none;
  }

  .hud-pill {
    width: 100%;
    height: 100vh;
    padding: 14px 18px 14px 20px;
    border-radius: 12px;
    background: rgba(15, 23, 42, 0.94);
    color: #f8fafc;
    border: 2px solid #475569;
    border-left: 6px solid #94a3b8;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    font-family: "Segoe UI", system-ui, sans-serif;
  }

  .hud-executed,
  .hud-confirmed {
    border-left-color: #4ade80;
  }

  .hud-waiting_confirm {
    border-color: #facc15;
    border-left-color: #facc15;
  }

  .hud-cancelled,
  .hud-paused {
    border-left-color: #f87171;
  }

  .hud-practice {
    border-left-color: #7dd3fc;
  }

  .hud-ignored {
    border-left-color: #94a3b8;
  }

  .hud-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }

  .hud-brand {
    font-size: 0.78rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: #cbd5e1;
  }

  .hud-badge {
    font-size: 0.78rem;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
  }

  .hud-title {
    font-size: 1.05rem;
    font-weight: 700;
    color: #ffffff;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hud-detail {
    font-size: 0.86rem;
    color: #e2e8f0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
