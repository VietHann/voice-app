# Native development checklist
- [x] Rust native GUI, SQLite, WAV playback, waveform and export
- [x] Manual T4 lifecycle, Python engine, authenticated CLI
- [x] Native CI passed on Ubuntu and Windows at cadbf55
- [x] Implement settings persistence, voice rename/search, history search
- [x] Implement TXT/SRT import (text only), volume and optional FFmpeg MP3 export
- [x] Implement on-demand GPU metrics, cache clearing and RTF/E2E logging
- [ ] Validate new changes in native CI
- [ ] Live T4 test, actual cold/warm benchmarks and audio quality evaluation
- [ ] Fixed preset voice identities and preview clips
- [ ] Microphone recording and reference audio validation beyond format/size
- [ ] Long-form segment editor, timestamp-aligned SRT synthesis
- [ ] Safe expired-runtime recovery, remote cancellation, detailed stages
- [ ] Accessibility, responsive polish and native installers

No release publishing until native and live GPU validation pass. CI must not allocate GPU.

- [x] Implement explicit native microphone capture (30 s), WAV reference duration/silence checks and selected-paragraph generation; CI/live checks pending.

- [x] Implement eight numbered reference-based preset slots, local preview, provenance/permission metadata and decoded MP3/FLAC/OGG checks; no bundled third-party recordings; live and CI verification pending.

- [x] Implement local ordered WAV merging with adjustable gaps and unit test; CI pending.

- [x] Shared native design tokens, navigation shortcuts, reduced motion, empty-state guidance and GPU status transition; visual/CI validation pending.

- [x] Implement in-memory queue, pause/resume, pending-job removal, elapsed status and conservative expired-session marker recovery; new CI pending.

- [x] Add native icon, Linux desktop entry, Ubuntu 24.04 DEB script and manual package preview workflow; package install validation pending; Windows artifact UI-only.

- [x] Implement optional local NVIDIA CUDA worker with private stdin/stdout IPC, shared Python engine and Rust routing; live CUDA tests pending.

- [x] Wire local GPU selector, Python path preference, CUDA probe, VRAM diagnostics and start/stop into native UI; CI/live tests pending.

- [x] Implement local inference cancellation and measured model-load duration in worker logs; CI/live testing pending. Remote cancellation remains open.
