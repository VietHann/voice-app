"""Local Colab CLI adapter. No GPU allocation on import or construction."""
from pathlib import Path
import json
import subprocess
import tempfile
import uuid

ENGINE = Path(__file__).resolve().parents[1] / "backend" / "engine.py"
REMOTE = "/content/voice-studio"

class ColabError(RuntimeError):
    pass

class Colab:
    def __init__(self, data, runner=subprocess.run):
        self.data = Path(data)
        self.data.mkdir(parents=True, exist_ok=True)
        self.marker = self.data / "session.json"
        self.runner = runner
        self.ready = False

    def _run(self, *args, input=None, timeout=120):
        result = self.runner(["colab", *args], input=input, text=True,
                             capture_output=True, timeout=timeout, check=False)
        if result.returncode:
            raise ColabError((result.stderr or result.stdout or "Colab command failed").strip()[-3000:])
        return result.stdout

    @property
    def session(self):
        if self.marker.exists():
            return json.loads(self.marker.read_text())["session"]
        return None

    def _session_run(self, command, *args, **kwargs):
        if not self.session:
            raise ColabError("GPU is off")
        return self._run(command, "-s", self.session, *args, **kwargs)

    def start(self):
        if self.ready:
            return
        if self.session:
            # Existing owned runtime: never silently allocate another one.
            self._session_run("status")
        else:
            name = "voice-studio-" + uuid.uuid4().hex[:12]
            self.marker.write_text(json.dumps({"session":name,"gpu":"T4"}))
            try:
                self._session_run("new", "--gpu", "T4", timeout=300)
            except Exception:
                # Preserve marker: provisioning may have succeeded before the connection failed.
                raise
        self._session_run("install", "omnivoice", "soundfile", timeout=900)
        out = self._session_run("exec", "-f", str(ENGINE), timeout=900)
        if "VOICE_MODEL_READY" not in out:
            raise ColabError("Model readiness not confirmed")
        self.ready = True
        return out

    def status(self):
        if not self.session:
            return "GPU OFF"
        return self._session_run("status")

    def usage(self):
        return self._run("usage")

    def stop(self):
        self.ready = False
        if not self.session:
            return
        self._session_run("stop", timeout=180)
        self.marker.unlink(missing_ok=True)

    def generate(self, request, reference=None):
        if not self.ready or not self.session:
            raise ColabError("Turn on GPU first")
        if request.get("voice") == "custom" and (not reference or request.get("consent") is not True):
            raise ValueError("Custom voice requires a permitted reference recording")
        outputs = self.data / "outputs"
        outputs.mkdir(exist_ok=True)
        target = outputs / (uuid.uuid4().hex + ".wav")
        try:
            with tempfile.TemporaryDirectory() as tmp:
                local = Path(tmp) / "request.json"
                request = dict(request)
                if reference and request.get("voice") == "custom":
                    ref = Path(reference)
                    if not ref.is_file() or not 0 < ref.stat().st_size <= 25*1024*1024:
                        raise ValueError("Reference must be a nonempty audio file up to 25 MB")
                    suffix = ref.suffix.lower()
                    if suffix not in (".wav", ".mp3", ".flac", ".m4a", ".ogg"):
                        raise ValueError("Unsupported reference format")
                    request["reference_suffix"] = suffix
                    self._session_run("upload", str(ref.resolve()), REMOTE + "/reference" + suffix)
                local.write_text(json.dumps(request, ensure_ascii=False), encoding="utf-8")
                self._session_run("upload", str(local), REMOTE + "/request.json")
                out = self._session_run("exec", input="synthesize_request()\n", timeout=900)
                if "VOICE_JOB_OK" not in out:
                    raise ColabError("Generation did not finish")
                self._session_run("download", REMOTE + "/output.wav", str(target))
                if not target.is_file() or target.stat().st_size <= 44:
                    raise ColabError("Audio download failed")
                return target, out
        except Exception:
            target.unlink(missing_ok=True)
            raise
        finally:
            # Best effort cleanup, not a new runtime.
            try:
                self._session_run("exec", input="[(ROOT / f).unlink(missing_ok=True) for f in ('request.json','reference.wav','reference.mp3','reference.flac','reference.m4a','reference.ogg','output.wav')]\n")
            except Exception:
                pass
