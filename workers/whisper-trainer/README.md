# Allophone Whisper LoRA Training Worker (`v0.2`)

Pull-based training worker that connects to `services/control-plane`, fine-tunes a personal **Whisper LoRA** model on a user's recorded atypical/dysarthric speech clips, converts it to a quantized `whisper.cpp` GGML binary (`q5_0`), uploads it, and shreds all temporary audio.

## 1. Instant End-to-End Integration Test (Windows, No GPU Needed)
1. Terminal 1 — Start the Rust Control Plane (optionally with shared-secret worker auth):
   ```powershell
   $env:ALLOPHONE_WORKER_TOKEN = "my-local-secret"
   cargo run -p allophone-control-plane
   ```
2. Terminal 2 — Run the automated end-to-end verifier (tests SQLite jobs, HTTP 401 auth guard, TAR upload, raw audio shredding, and 24h TTL):
   ```powershell
   $env:ALLOPHONE_WORKER_TOKEN = "my-local-secret"
   python workers\whisper-trainer\verify_pipeline.py
   ```
   Or start the worker loop in dry-run validation mode (uses Python stdlib only, no `pip install` needed):
   ```powershell
   python workers\whisper-trainer\worker.py --dry-run
   ```
3. In the Allophone Desktop app → **Personal Dictation (v0.2)** tab:
   Record 5+ phrases → click **Submit Training Job** → watch it transition `Queued → Training → Ready` with `Raw Audio Shredded ✓` → click **Download & Activate Model**.

## 2. Real GPU Training on AMD Radeon RX 7600 (`gfx1102`, 8GB VRAM)
Run on **native Ubuntu 22.04 / 24.04 + ROCm 6.x** (native Windows/WSL2 PyTorch-ROCm is unstable on `gfx1102`):
```bash
# 1. Install PyTorch ROCm + trainer requirements
pip install torch --index-url https://download.pytorch.org/whl/rocm6.2
pip install -r workers/whisper-trainer/requirements.txt

# 2. Verify real PyTorch PEFT LoRA backward + merge on your GPU
export HSA_OVERRIDE_GFX_VERSION=11.0.0
python3 workers/whisper-trainer/verify_pipeline.py --gpu-smoke

# 3. Clone whisper.cpp & openai/whisper for GGML conversion + quantization
git clone https://github.com/ggml-org/whisper.cpp.git ~/whisper.cpp
cmake -B ~/whisper.cpp/build ~/whisper.cpp && cmake --build ~/whisper.cpp/build --target whisper-quantize -j
git clone https://github.com/openai/whisper.git ~/whisper

# 4. Start authenticated worker pointed at your Rust Control Plane (HTTPS supported via Cloudflare Tunnel/Tailscale)
export WHISPER_CPP_DIR=~/whisper.cpp
export OPENAI_WHISPER_DIR=~/whisper
export ALLOPHONE_CONTROL_PLANE=https://<your-control-plane-domain>
export ALLOPHONE_WORKER_TOKEN="your-shared-secret"
python3 workers/whisper-trainer/worker.py
```
`whisper-base` and `whisper-small` with LoRA (`r=16`, `fp16`, gradient checkpointing, `batch_size=2`) fit comfortably in 8GB VRAM.
