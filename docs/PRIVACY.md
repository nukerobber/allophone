# Allophone Privacy & Voice Data Contract

The voice of a person with a speech disability is deeply sensitive biometric and health-adjacent data.

## Core Guarantees
1. **100% Offline Inference:** Both v0.1 (few-shot acoustic command matching) and v0.2 (downloaded personal GGML Whisper model) run completely offline on the user's Windows PC. Audio never leaves the device during everyday use.
2. **No Accounts or PII:** The Control Plane uses anonymous client-generated device fingerprints—no email, real name, or medical profile is collected.
3. **Zero-Retention Training:** When a user opts in to upload training clips to a Control Plane for v0.2 LoRA fine-tuning, raw audio files are overwritten and permanently deleted (`shred_dataset`) immediately upon job completion or failure.
4. **Self-Hostable by Default:** Users, families, and Speech-Language Pathologists (SLPs) can point Allophone at their own local PC or clinic server via a single URL setting.
