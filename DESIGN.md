# Voice Studio / design system

Source: [Definitive UX](https://github.com/SergioRibera/definitive-ux), desktop / operate register; adapted to egui 0.31 (upstream map targets 0.32). Rust source in src/theme.rs owns the semantic palette.

Identity: a quiet, focused native audio workstation for laptop users, keyboard and pointer; not a marketing dashboard. Dark by explicit user preference. Graphite layers, one periwinkle accent, colors for functional state only. Body 15, labels 12, buttons 14, headings 26. 4/8-point rhythm, 16 padding, 36-40 controls, 12 panel radius. Keep native file dialogs and window chrome.

Motion: frequent navigation and keyboard shortcuts are instant. Hover/press uses 120ms toolkit timing, GPU readiness color retargets over 180ms, no animated waveform data or decorative blur. Reduce motion switches state color to 100ms and replaces the processing spinner with text. Repaint only while playback, recording, work or a state transition requires it. No measured frame-rate claim.

Keyboard: Alt+1 Studio, Alt+2 Voices, Alt+3 History, Alt+4 GPU. Native focus traversal retained. More keyboard paths, screen-reader validation, resizing and screenshots must be tested before release. No graph-index tool or live render available in this review; source-based audit only.

Coverage: Studio empty/input/disabled/busy/output; Voices empty/filled/import/recording/permission; History empty/list/merge; GPU off/owned/ready/busy/error. Native confirmation dialogs and file selectors are separate OS layers. Existing layout still needs visual stress testing at minimum size.

Contrast ink/ground: 16.39:1.
Contrast muted/surface: 7.85:1.
Contrast action_ink/accent: 10.52:1.