# Voice Studio — Rust native desktop

Vietnamese text-to-speech / consent-based voice cloning with a persistent Python OmniVoice model in Google Colab.

## Architecture
- **Desktop:** Rust + egui/eframe, native OpenGL window (no React, WebView, Electron, or local Python GUI).
- **Local audio:** Rodio playback, Hound WAV validation/waveform, SQLite.
- **Remote engine:** Python / PyTorch / OmniVoice FP16 in the authenticated Colab kernel; engine source is embedded into the Rust binary.
- **Transport:** official Colab CLI, named runtime, no public HTTP server. Only explicit GPU On allocates T4; no auto-upgrade. After restart, reconnect or stop the known session, never silently allocate another.
- **Data:** local VoiceStudio directory; reference audio is only transmitted for synthesis and cleaned remotely on a best-effort basis. Use only your own voice or audio with explicit permission. Audio is synthetic; do not impersonate others.

## Ubuntu 24.04 development

Install Rust using the official Rust distribution, then:
```sh
sudo apt update
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
uv tool install google-colab-cli
colab version
colab usage
git clone https://github.com/VietHann/voice-app.git
cd voice-app
cargo run --release
```

Authenticate with the CLI interactively in terminal as needed before enabling GPU. The CLI must be available on PATH. Use an eligible Colab account; CU prices and availability vary. This does not provide a 24/7 hosted service.

## Tests and development status

```sh
cargo fmt --check
cargo test
cargo check
python -m unittest discover -s tests
```

Rust tests do not allocate GPU. The old Python desktop modules remain as a reference only; they are not required by the new GUI. Do not run both UIs concurrently against the same data directory. Live T4 inference, compilation, audio playback and packaging still require verification. Presets are synthetic design profiles, not fixed voice identities or verified Vietnamese regional accents. MP3 export, recording, fixed voice previews, recovery UX and installer packages remain future work.

If an interrupted provisioning left a marker, inspect `colab sessions` first. Stop only the app's named runtime with `colab stop -s NAME`. If confirmed absent, remove the app's local session.json marker to permit a new explicit allocation. Never delete a marker for a live runtime.

### Audio tools
The native app supports TXT/SRT text extraction (not timestamp-aligned synthesis), volume control, WAV and optional MP3 export via an installed FFmpeg binary, voice rename/search, history search, persisted preferences, on-demand GPU metrics, and prompt-cache clearing. Install FFmpeg separately for MP3. Generation logs include inference RTF and end-to-end transfer time. These new paths need CI and live validation.

Microphone recording uses native CPAL, explicit start confirmation, a 30-second maximum and a local temporary WAV. Leaving the library cancels recording. WAV references are checked for duration and silence. Other imported audio formats still receive basic size/extension checks only. Studio can synthesize one selected paragraph separated by blank lines; it does not yet implement a full segment timeline or merging.

Numbered fixed voice slots voice_1 through voice_8 support authorized local imports, preview playback and provenance/permission metadata. See data/voices/manifest.json. No third-party audio is bundled. MP3, WAV, FLAC, OGG are checked for duration and signal; M4A must be converted first. Fixed slots use the reference voice prompt instead of a generic voice design.

History supports selecting 2–100 compatible PCM16 WAV outputs, reordering them and merging with adjustable silence. This runs on the local CPU with no GPU allocation; original clips are retained. The resulting file is saved as a new history record. Full timestamp-aligned timelines remain future work.

UX design source: DESIGN.md, src/theme.rs and docs/ux-audit.md. Dark native UI follows selected Definitive UX desktop and motion principles. Alt+1–4 navigate; reduced motion is persisted. Actual visual review remains pending.

Studio now queues up to 30 jobs, snapshots settings at enqueue time, allows pause/resume or removal of pending jobs, and halts on errors. Active remote inference is not cancelled by pausing. Queue is session-local, not persisted. A conservative recovery action only forgets a marker after explicit confirmation and an unambiguous empty session-list response. The official Colab CLI currently supports Linux/macOS, not Windows; Windows desktop compilation does not establish GPU support on that OS. Ubuntu is the supported target for live testing.

Packaging preview: on Ubuntu 24.04, run `bash packaging/build-deb.sh` after installing Rust/native build dependencies. The manual GitHub Actions workflow `package-preview.yml` creates downloadable CI artifacts only (Ubuntu DEB and Windows UI-only EXE), not a release or GPU allocation. Windows GPU integration is unsupported by upstream Colab CLI. Native window icon and Linux desktop entry are included. AppImage and signed installers remain pending.

## Local NVIDIA GPU (optional)
The desktop supports a second, private Python child-process engine. Select Local GPU in GPU settings, choose the Python executable in your CUDA-enabled environment, and check compatibility before loading. NVIDIA CUDA is required; Intel integrated graphics, CPU and AMD/ROCm are not enabled in this initial implementation. Install a compatible PyTorch CUDA build following https://pytorch.org/get-started/locally/ and install OmniVoice and soundfile in the same environment. First load may download the model; the app retains the Hugging Face model cache locally. No voice, text or audio output is sent to Colab in local mode. Only one engine can be active at a time; the app never silently falls back to a cloud GPU or CPU. Local mode requires no Colab account or CU. GPU-specific compatibility needs live testing.

Open GPU / Cài đặt and select Local NVIDIA GPU only when the current engine is off and the queue empty. Enter the executable path (for a venv on Linux, e.g. `/home/user/voice-venv/bin/python`), click Kiểm tra GPU local, then Bật Local GPU. The app does not install CUDA or Python dependencies automatically. Tắt GPU stops the app-owned child process and releases its model; the model cache remains on disk. Colab T4 is the default on every launch.

Local inference may be cancelled while running. Cancellation terminates only the app-owned Python child, releases the model, pauses the pending queue and requires an explicit restart before continuing. A completed result may win a race against cancellation. Remote Colab cancellation is not implemented; the pending queue can still be paused.
