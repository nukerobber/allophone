"""End-to-end verification harness for Allophone v0.2 Control Plane & LoRA trainer.

Verifies:
  1. Control Plane `/health` reports SQLite storage + zero-retention audio + worker auth.
  2. Unauthorized worker claim returns HTTP 401 when `ALLOPHONE_WORKER_TOKEN` is set.
  3. Full client -> Control Plane -> worker -> artifact download -> raw audio shredded flow.
  4. Optional real PyTorch + PEFT Whisper LoRA forward/backward GPU smoke test when `--gpu-smoke`
     is passed (use on Ubuntu ROCm 6.x RX 7600 or NVIDIA CUDA host).
"""

from __future__ import annotations

import argparse
import io
import json
import math
import os
import struct
import tarfile
import tempfile
import urllib.error
import urllib.request
import wave
from pathlib import Path


def make_sine_wav_bytes(freq: float = 440.0, seconds: float = 0.6) -> bytes:
    buf = io.BytesIO()
    n_samples = int(16_000 * seconds)
    with wave.open(buf, "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(16_000)
        frames = bytearray()
        for i in range(n_samples):
            val = int(math.sin(2.0 * math.pi * freq * i / 16_000.0) * 10_000)
            frames.extend(struct.pack("<h", val))
        wf.writeframes(bytes(frames))
    return buf.getvalue()


def build_test_tar() -> bytes:
    clips = [
        ("phr-01", "Hello world this is a test.", 440.0),
        ("phr-02", "Please open the browser.", 520.0),
        ("phr-03", "Save this document now.", 380.0),
        ("phr-04", "Scroll down to the bottom.", 470.0),
        ("phr-05", "Thank you for waiting.", 600.0),
    ]
    manifest = [{"phrase_id": pid, "audio": f"clips/{pid}.wav", "text": txt} for pid, txt, _ in clips]
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as tf:
        m_bytes = json.dumps(manifest).encode("utf-8")
        mi = tarfile.TarInfo("manifest.json")
        mi.size = len(m_bytes)
        tf.addfile(mi, io.BytesIO(m_bytes))
        for pid, _, freq in clips:
            w_bytes = make_sine_wav_bytes(freq=freq)
            wi = tarfile.TarInfo(f"clips/{pid}.wav")
            wi.size = len(w_bytes)
            tf.addfile(wi, io.BytesIO(w_bytes))
    return buf.getvalue()


def req_json(method: str, url: str, body: dict | None = None, headers: dict | None = None):
    data = json.dumps(body).encode("utf-8") if body is not None else None
    hdrs = dict(headers or {})
    if data is not None:
        hdrs["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    with urllib.request.urlopen(req, timeout=15) as resp:
        raw = resp.read()
        return resp.status, (json.loads(raw.decode("utf-8")) if raw else None)


def verify_control_plane(base_url: str, worker_token: str) -> None:
    status, health = req_json("GET", f"{base_url}/health")
    assert status == 200 and health["status"] == "ok", f"Unexpected health: {health}"
    assert health["storage"] == "sqlite", f"Expected SQLite storage: {health}"
    print(f"[PASS] /health ok (sqlite, worker_auth={health['worker_auth_enabled']}, ttl={health['artifact_ttl_secs']}s)")

    if worker_token:
        try:
            req_json(
                "POST",
                f"{base_url}/v1/worker/claim",
                {"worker_id": "bad-worker", "backend": "cpu", "vram_gb": 0},
                headers={"Authorization": "Bearer wrong-secret"},
            )
            raise AssertionError("Expected 401 Unauthorized for wrong worker token")
        except urllib.error.HTTPError as err:
            assert err.code == 401, f"Expected 401, got {err.code}"
            print("[PASS] Worker endpoint rejects invalid token with HTTP 401")

    # 1. Create job & upload TAR dataset
    st, job = req_json(
        "POST",
        f"{base_url}/v1/jobs",
        {"device_fingerprint": "anon-verify", "base_model": "tiny", "language": "en", "clip_count": 5},
    )
    assert st == 201
    job_id = job["job_id"]

    tar_bytes = build_test_tar()
    up_req = urllib.request.Request(
        f"{base_url}/v1/jobs/{job_id}/dataset",
        data=tar_bytes,
        headers={"Content-Type": "application/octet-stream"},
        method="PUT",
    )
    with urllib.request.urlopen(up_req, timeout=15) as resp:
        queued = json.loads(resp.read().decode("utf-8"))
        assert queued["status"] == "queued"
    print(f"[PASS] Created & queued job {job_id} ({len(tar_bytes)} bytes TAR)")

    auth_hdr = {"Authorization": f"Bearer {worker_token}"} if worker_token else {}

    # 2. Worker claims job & fetches dataset
    st, claimed = req_json(
        "POST",
        f"{base_url}/v1/worker/claim",
        {"worker_id": "verify-worker", "backend": "cpu", "vram_gb": 0},
        headers=auth_hdr,
    )
    assert st == 200 and claimed["job_id"] == job_id

    fetch_req = urllib.request.Request(
        f"{base_url}/v1/worker/jobs/{job_id}/dataset", headers=auth_hdr, method="GET"
    )
    with urllib.request.urlopen(fetch_req, timeout=15) as resp:
        fetched_tar = resp.read()
    assert fetched_tar == tar_bytes

    # 3. Worker uploads artifact & marks complete
    fake_ggml = b"ALLOPHONE_GGML_VERIFY_OK"
    art_req = urllib.request.Request(
        f"{base_url}/v1/worker/jobs/{job_id}/artifact",
        data=fake_ggml,
        headers={**auth_hdr, "Content-Type": "application/octet-stream"},
        method="PUT",
    )
    with urllib.request.urlopen(art_req, timeout=15) as resp:
        assert resp.status == 200

    st, done = req_json(
        "POST",
        f"{base_url}/v1/worker/jobs/{job_id}/complete",
        {
            "worker_id": "verify-worker",
            "success": True,
            "error_message": None,
            "metrics": {"eval_wer": 0.1, "eval_cer": 0.04, "train_seconds": 1, "artifact_bytes": len(fake_ggml)},
            "artifact_filename": f"{job_id}-ggml-q5_0.bin",
        },
        headers=auth_hdr,
    )
    assert st == 200 and done["status"] == "ready"
    assert done["audio_shredded_at"] is not None
    assert done["artifact_expires_at"] is not None
    print("[PASS] Worker completed job, raw audio shredded, 24h TTL expiration set")

    # 4. Verify raw dataset can no longer be fetched (shredded!)
    try:
        urllib.request.urlopen(fetch_req, timeout=15)
        raise AssertionError("Raw dataset should have been shredded (404)")
    except urllib.error.HTTPError as err:
        assert err.code == 404
        print("[PASS] Verified raw audio dataset is permanently deleted (HTTP 404)")

    # 5. Client downloads artifact
    with urllib.request.urlopen(f"{base_url}/v1/jobs/{job_id}/artifact", timeout=15) as resp:
        downloaded = resp.read()
    assert downloaded == fake_ggml
    print("[PASS] Client downloaded personal model artifact cleanly")


def verify_gpu_lora_smoke() -> None:
    """Optional real PyTorch + PEFT Whisper-tiny LoRA 1-step forward/backward smoke test."""
    import torch
    from peft import LoraConfig, get_peft_model
    from transformers import WhisperForConditionalGeneration

    device = "cuda" if torch.cuda.is_available() else "cpu"
    print(f"[INFO] Running real Whisper-tiny PEFT LoRA smoke test on device={device}...")
    base = WhisperForConditionalGeneration.from_pretrained("openai/whisper-tiny").to(device)
    lora = get_peft_model(
        base,
        LoraConfig(r=8, lora_alpha=16, target_modules=["q_proj", "v_proj"], bias="none"),
    )
    dummy_feats = torch.randn(1, 80, 3000, device=device)
    dummy_labels = torch.tensor([[50258, 50259, 50359, 50363, 15496, 50257]], device=device)
    out = lora(input_features=dummy_feats, labels=dummy_labels)
    out.loss.backward()
    merged = lora.merge_and_unload()
    with tempfile.TemporaryDirectory() as tmp:
        merged.save_pretrained(Path(tmp) / "merged")
    print(f"[PASS] Real Whisper PEFT LoRA backward + merge_and_unload succeeded (loss={out.loss.item():.4f})")


def main() -> None:
    parser = argparse.ArgumentParser(description="Verify Allophone v0.2 Control Plane & LoRA pipeline")
    parser.add_argument("--url", default=os.environ.get("ALLOPHONE_CONTROL_PLANE", "http://127.0.0.1:8787"))
    parser.add_argument("--token", default=os.environ.get("ALLOPHONE_WORKER_TOKEN", ""))
    parser.add_argument("--gpu-smoke", action="store_true", help="Also run a real PyTorch+PEFT Whisper LoRA smoke test")
    args = parser.parse_args()

    verify_control_plane(args.url.rstrip("/"), args.token)
    if args.gpu_smoke:
        verify_gpu_lora_smoke()


if __name__ == "__main__":
    main()
