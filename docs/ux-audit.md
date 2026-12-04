# UX source audit

Before: colors and dimensions scattered in main.rs, no named reduced-motion setting, text-only GPU state, navigation sized to label, empty output canvas without guidance, no page shortcuts.

After: shared theme and semantic colors, explicit dark style, larger navigation and primary controls, visible GPU state with short interruptible color change, empty waveform hint, persisted reduced motion and Alt+1–4 shortcuts. Frequently used navigation stays instant. No full-screen animation, no blur and no decorative waveform.

Still open: run native app, test minimum/default sizes, high DPI, keyboard focus, all dialogs and long data; complete menu and screen reader paths. No live screenshots or performance numbers were obtained. Release verdict: block until visual and GPU validation.
