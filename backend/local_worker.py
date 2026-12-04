"""Private child process: JSON lines over stdin/stdout. No HTTP or public port."""
import contextlib
import io
import json
import sys
import time
from pathlib import Path

PREFIX = "VOICE_IPC "
PROTOCOL = sys.stdout
# Third-party Python logs must never be interpreted as protocol messages.
sys.stdout = sys.stderr

def reply(ok, **fields):
    PROTOCOL.write(PREFIX + json.dumps(dict(ok=ok, **fields), ensure_ascii=True) + "\n")
    PROTOCOL.flush()

def gpu_info():
    import torch
    if not torch.cuda.is_available() or torch.version.cuda is None:
        raise RuntimeError("No supported NVIDIA CUDA device in this Python environment. Install a compatible CUDA PyTorch build; no CPU/Colab fallback.")
    p = torch.cuda.get_device_properties(0)
    return {"gpu":p.name,"vram_total_mb":round(p.total_memory / 1024**2,1),
            "torch":torch.__version__,"cuda":torch.version.cuda,
            "device_count":torch.cuda.device_count()}

def run():
    root = Path(sys.argv[1]).resolve()
    engine = Path(sys.argv[2]).resolve()
    probe = "--probe" in sys.argv[3:]
    info = gpu_info()
    if probe:
        reply(True, info=info, log=json.dumps(info, ensure_ascii=True))
        return
    started=time.monotonic()
    ns = {"__name__":"voice_studio_engine","VOICE_STUDIO_LOCAL_ROOT":str(root)}
    exec(compile(engine.read_text(encoding="utf-8"),str(engine),"exec"),ns)
    reply(True, info=info, log=f"Local GPU ready: {info['gpu']} / OmniVoice FP16 / load {time.monotonic()-started:.2f}s")
    for line in sys.stdin:
        try:
            msg = json.loads(line)
            op = msg.get("op")
            if op == "stop":
                reply(True,log="Local model stopped")
                return
            if op == "status":
                reply(True,log=f"Local GPU ready: {info['gpu']}")
            elif op == "metrics":
                import torch
                free,total=torch.cuda.mem_get_info(0)
                metrics={**info,"vram_free_mb":round(free/1024**2,1),
                         "vram_total_mb":round(total/1024**2,1),
                         "vram_allocated_mb":round(torch.cuda.memory_allocated()/1024**2,1),
                         "vram_reserved_mb":round(torch.cuda.memory_reserved()/1024**2,1),
                         "cached_prompts":len(ns["PROMPTS"])}
                reply(True,log=json.dumps(metrics,ensure_ascii=True))
            elif op == "clear_cache":
                import torch
                ns["PROMPTS"].clear()
                torch.cuda.empty_cache()
                reply(True,log="Voice prompt cache cleared")
            elif op == "generate":
                buf=io.StringIO()
                with contextlib.redirect_stdout(buf):
                    ns["synthesize_request"]()
                log=buf.getvalue()
                if not any(l.startswith("VOICE_JOB_OK ") for l in log.splitlines()):
                    raise RuntimeError("Generation was not confirmed")
                reply(True,log=log[-16000:])
            else:
                raise ValueError("Unknown worker operation")
        except Exception as exc:
            # Keep diagnostics bounded; no request transcript or audio in response.
            reply(False,error=f"{type(exc).__name__}: {str(exc)[:2000]}")
    # EOF means the parent app is gone. Exit without leaving a listening server.

if __name__ == "__main__":
    try:
        run()
    except Exception as exc:
        reply(False,error=f"{type(exc).__name__}: {str(exc)[:2000]}")
        sys.exit(1)
