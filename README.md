# Voice Studio — development preview

Vietnamese text-to-speech with OmniVoice on Google Colab. The GPU is OFF by default. A runtime is provisioned only when explicitly requested, always T4 in the initial release. No automatic upgrade or public tunnel.

## Architecture
- Local controller: Python standard library, calls the official Colab CLI with argument arrays.
- Remote engine: persistent Colab kernel, OmniVoice FP16, reusable reference prompts.
- Local outputs: WAV PCM16. Audio and requests are cleaned from temporary remote storage after inference where possible.
- Only use your own voice or recordings with explicit permission. Do not impersonate or deceive others. Presets are synthetic designs, not verified regional accents or fixed speaker identities yet.

## Development
Install the official CLI with `uv tool install google-colab-cli` or `pip install google-colab-cli`. Complete its interactive Google authentication in a terminal using its documented login flow. Use a Colab account eligible for this usage; runtime availability and CU rates vary.

Run tests without allocating GPU:
```sh
python -m unittest discover -s tests
```

The controller and remote engine are the initial implementation. Real GPU integration and desktop packaging need validation before a release. If a runtime remains after an app interruption, inspect `colab sessions` and stop the app-owned session with `colab stop -s NAME`; do not stop unrelated sessions.
