import type { HudKind } from './types';

let sharedCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  if (!sharedCtx || sharedCtx.state === 'closed') {
    sharedCtx = new AudioContext();
  }
  if (sharedCtx.state === 'suspended') {
    void sharedCtx.resume();
  }
  return sharedCtx;
}

function playTone(
  ctx: AudioContext,
  freqHz: number,
  startOffsetSec: number,
  durationSec: number,
  volume = 0.06,
) {
  const now = ctx.currentTime + startOffsetSec;
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();

  osc.type = 'sine';
  osc.frequency.setValueAtTime(freqHz, now);

  // Soft envelope prevents clicks or startling spikes (hyperacusis-friendly).
  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.linearRampToValueAtTime(volume, now + 0.018);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + durationSec);

  osc.connect(gain);
  gain.connect(ctx.destination);

  osc.start(now);
  osc.stop(now + durationSec + 0.01);
}

/**
 * Play a subtle, non-startling auditory cue for hands-free feedback outside the app.
 */
export function playFeedbackCue(kind: HudKind): void {
  const ctx = getAudioContext();
  if (!ctx) return;

  switch (kind) {
    case 'executed':
      // Crisp soft chime
      playTone(ctx, 587.33, 0, 0.13, 0.055); // D5
      break;
    case 'practice':
      // Neutral soft note
      playTone(ctx, 523.25, 0, 0.12, 0.05); // C5
      break;
    case 'waiting_confirm':
      // Gentle two-note rising attention cue
      playTone(ctx, 523.25, 0, 0.14, 0.065); // C5
      playTone(ctx, 659.25, 0.13, 0.18, 0.065); // E5
      break;
    case 'confirmed':
      // Positive completion double chime
      playTone(ctx, 659.25, 0, 0.11, 0.06); // E5
      playTone(ctx, 880.0, 0.1, 0.16, 0.06); // A5
      break;
    case 'cancelled':
      // Calm descending resolution tone
      playTone(ctx, 440.0, 0, 0.12, 0.055); // A4
      playTone(ctx, 329.63, 0.11, 0.16, 0.055); // E4
      break;
    case 'paused':
      // Low muted tone
      playTone(ctx, 329.63, 0, 0.11, 0.05);
      playTone(ctx, 261.63, 0.1, 0.15, 0.05);
      break;
    case 'ignored':
      // Silent by default so false/low-confidence background speech never annoys the user.
      break;
  }
}
