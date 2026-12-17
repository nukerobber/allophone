# Allophone Accessibility Contract

Allophone is assistive software; its own interface must meet strict accessibility standards before any feature is merged.

## Mandatory PR Checklist
1. **Keyboard & Switch Navigation:** Every button, slider, tab, and modal must be fully operable using `Tab`, `Shift+Tab`, `Enter`, `Space`, and `Escape` with visible 3px `:focus-visible` rings.
2. **Screen Readers (NVDA / Windows Narrator):**
   - Use semantic HTML (`<main>`, `<nav>`, `<header>`, `<section>`, `<button>`, `<fieldset>`).
   - Announce state changes and recognized commands via `aria-live="polite"`.
   - Announce errors and confirmation prompts via `role="alert"` / `role="alertdialog"`.
3. **Motor Accessibility:** Minimum interactive target height of `46px`; no drag-only or hover-only interactions.
4. **Vocal Fatigue Respect:** Recording sessions must auto-save after *every single clip* so users can pause or stop at any time without losing progress.
5. **Visual Comfort:** Maintain WCAG AAA contrast (`>= 7:1` in High-Contrast mode), support `200%` text zoom without horizontal scroll, and respect `prefers-reduced-motion`.
6. **Hardware Escape Hatch:** `Ctrl + Shift + Esc` must always pause listening and cancel any pending guarded action immediately.
