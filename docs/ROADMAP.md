# Native development checklist

## Current implementation
- [x] Native desktop entrypoint using Rust and egui
- [x] Manual T4 allocation, owned runtime marker, stop and reconnect
- [x] Embedded Python model engine, no public tunnel
- [x] SQLite voice library and generation history
- [x] WAV playback, waveform, seek and export
- [x] Background CLI worker with command timeouts
- [ ] Verify native compilation on Ubuntu and Windows
- [ ] Live test with an explicitly enabled T4 (requires account and CU)
- [ ] Benchmark cold start, warm inference, transfer time, VRAM and RTF
- [ ] Stable synthetic preset identities and preview clips
- [ ] Recording, MP3 export, audio validation and long-form segment editor
- [ ] Expired session recovery, cancellation and detailed progress reporting
- [ ] Accessibility, responsive layout and installation packages

No release publishing until the live GPU and native validation gates pass. CI does not create Colab sessions.
