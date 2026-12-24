# Kotonoha tasks

## One-time anime preparation

- [x] Detect a season when opening episode 1. Offer the entire season, the current episode or skip.
- [x] Let the user choose Codex with GPT-6.3 Astra High or agy with Gemini Helium High.
- [x] Review episode 1 first, then prepare the remaining episodes in the background.
- [x] Review Sudachi word boundaries, clipped dialogue, slang and dictionary forms. Preserve the original dialogue and Gemini reading disambiguation.
- [x] Save corrections under `~/.local/share/kotonoha/corrections/`, reuse finished batches and resume interrupted work.
- [x] Review two batches concurrently by default and resume only missing lines after interruption.
- [x] Pause Codex review at 10% remaining quota.

## Future training

- [ ] Once enough corrections accumulate, evaluate them on unseen shows before deciding whether to train a new local model.
