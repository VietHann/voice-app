# Voice Studio — development preview

Vietnamese text-to-speech with OmniVoice on Google Colab. The GPU is OFF by default. A runtime is provisioned only when explicitly requested, always T4 in the initial release. No automatic upgrade or public tunnel.

## Run from source (Ubuntu)
```sh
git clone https://github.com/VietHann/voice-app.git
cd voice-app
python3 -m venv .venv
source .venv/bin/activate
pip install -r requirements-desktop.txt google-colab-cli
python -m voice_studio.app
```
Complete the official Colab CLI interactive authentication in your terminal before opening the app. GUI applications need the CLI on PATH. Colab availability, eligible usage and CU consumption vary; no fixed price is assumed. The GPU switch is manual. Stop the runtime after use.

## Implemented in this preview
- PySide6 desktop prototype: Studio, voice library, history, GPU controls; dark theme.
- Local SQLite and reference audio storage; WAV playback and export.
- Python controller invoking official Colab CLI with argument arrays.
- Remote persistent OmniVoice FP16 kernel and limited prompt cache; no public HTTP service.
- Synthetic voice-design presets (not verified regional accents or persistent fixed speaker identities).
- Use only your own recordings or those with explicit permission. Do not impersonate or deceive others.

## Tests
```sh
python -m unittest discover -s tests
```
Unit tests use mocked Colab calls and temporary SQLite databases. They do not allocate GPU. Real T4 inference, CLI authentication, voice design quality, recovery after expired runtimes and desktop packaging still need live validation. Tauri/Rust, MP3 export, recording and waveform editor are future milestones, not implemented in this preview.

If a runtime remains after an app interruption, inspect `colab sessions` and stop the app-owned session with `colab stop -s NAME`; do not stop unrelated sessions. If that session is confirmed absent, remove the app data session.json marker manually to allow a fresh allocation.
