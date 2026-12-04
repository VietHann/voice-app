"""Shared OmniVoice engine; Colab kernel or private local worker."""
import hashlib
import inspect
import json
import re
import time
from pathlib import Path

import numpy as np
import soundfile as sf
import torch
import transformers as tf

# Compatibility with the original Colab script; avoid replacing working APIs.
if not hasattr(torch, "_utils"):
    torch._utils = torch._C._utils
if not hasattr(tf, "AutoFeatureExtractor"):
    class SafeAutoFeatureExtractor:
        @staticmethod
        def from_pretrained(model_name, **kwargs):
            cfg = tf.AutoConfig.from_pretrained(model_name, **kwargs)
            return type("FeatureExtractor", (), {"sampling_rate": getattr(cfg, "sampling_rate", 24000)})()
    tf.AutoFeatureExtractor = SafeAutoFeatureExtractor

from omnivoice import OmniVoice, OmniVoiceGenerationConfig

LOCAL_ROOT = globals().get("VOICE_STUDIO_LOCAL_ROOT")
ROOT = Path(LOCAL_ROOT) if LOCAL_ROOT else Path("/content/voice-studio")
ROOT.mkdir(parents=True, exist_ok=True)
PRESETS = {
    "female-soft": "female, young adult, moderate pitch",
    "female-bright": "female, young adult, high pitch",
    "male-warm": "male, young adult, low pitch",
    "male-clear": "male, young adult, moderate pitch",
}
if not torch.cuda.is_available():
    raise RuntimeError("CUDA GPU unavailable; refusing CPU fallback")
if not LOCAL_ROOT and "T4" not in torch.cuda.get_device_name(0):
    raise RuntimeError("Expected NVIDIA T4; stop the runtime")
if globals().get("MODEL") is not None:
    del MODEL
    globals().pop("PROMPTS", None)
    torch.cuda.empty_cache()
MODEL = OmniVoice.from_pretrained("k2-fsa/OmniVoice", device_map="cuda", dtype=torch.float16, load_asr=True)
SR = MODEL.sampling_rate
PROMPTS = {}

def synthesize_request():
    start = time.monotonic()
    request_file = ROOT / "request.json"
    output = ROOT / "output.wav"
    output.unlink(missing_ok=True)
    try:
        req = json.loads(request_file.read_text(encoding="utf-8"))
        text = req["text"].strip()
        if not text or len(text) > 12000:
            raise ValueError("Text must contain 1–12000 characters")
        steps = int(req.get("steps", 32))
        speed = float(req.get("speed", 1))
        if steps not in (16, 32, 48) or not 0.5 <= speed <= 2:
            raise ValueError("Invalid generation settings")
        settings = dict(num_step=steps, guidance_scale=2.0, denoise=True,
                        preprocess_prompt=True, postprocess_output=True,
                        position_temperature=5.0, class_temperature=0.0,
                        pad_duration=0.1, fade_duration=0.1)
        supported = inspect.signature(OmniVoiceGenerationConfig).parameters
        cfg = OmniVoiceGenerationConfig(**{k:v for k,v in settings.items() if k in supported})
        voice = req["voice"]
        args = {}
        if voice == "custom":
            if req.get("consent") is not True:
                raise ValueError("Explicit voice permission is required")
            suffix = req.get("reference_suffix")
            if suffix not in (".wav", ".mp3", ".flac", ".m4a", ".ogg"):
                raise ValueError("Invalid reference format")
            ref = ROOT / ("reference" + suffix)
            ref_text = req.get("ref_text", "").strip() or None
            key = hashlib.sha256(ref.read_bytes() + b"\\0" + (ref_text or "").encode()).hexdigest()
            if key not in PROMPTS:
                if len(PROMPTS) >= 8:
                    PROMPTS.pop(next(iter(PROMPTS)))
                PROMPTS[key] = MODEL.create_voice_clone_prompt(ref_audio=str(ref), ref_text=ref_text)
            args["voice_clone_prompt"] = PROMPTS[key]
        elif voice in PRESETS:
            args["instruct"] = PRESETS[voice]
        elif voice != "auto":
            raise ValueError("Unknown voice")
        # Built-in long-text chunking avoids independently choosing a voice per paragraph.
        audio = MODEL.generate(text=text, language="vi", speed=speed, generation_config=cfg, **args)[0]
        audio = np.asarray(audio, dtype=np.float32).reshape(-1)
        if not audio.size or not np.isfinite(audio).all():
            raise RuntimeError("Invalid generated waveform")
        sf.write(str(output), np.clip(audio, -1, 1), SR, subtype="PCM_16")
        elapsed = time.monotonic() - start
        duration = len(audio) / SR
        print("VOICE_JOB_OK", json.dumps({"seconds":duration,"elapsed":elapsed,"rtf":elapsed/duration,
                                        "vram_allocated_mb":round(torch.cuda.memory_allocated()/1024**2,1),
                                        "vram_reserved_mb":round(torch.cuda.memory_reserved()/1024**2,1)}))
    finally:
        request_file.unlink(missing_ok=True)
        for suffix in (".wav", ".mp3", ".flac", ".m4a", ".ogg"):
            (ROOT / ("reference" + suffix)).unlink(missing_ok=True)

VOICE_ENGINE_VERSION = "3"
print("VOICE_MODEL_READY", torch.cuda.get_device_name(0))
