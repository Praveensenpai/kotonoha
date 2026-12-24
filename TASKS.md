# Kotonoha tasks

## One-time anime preparation

- [x] Detect a season when opening episode 1. Offer the entire season, the current episode or skip.
- [x] Let the user choose Codex with GPT-6.3 Astra High or agy with Gemini Helium High.
- [x] Review episode 1 first, then prepare the remaining episodes in the background.
- [x] Review Sudachi word boundaries, clipped dialogue, slang and dictionary forms. Preserve the original dialogue and Gemini reading disambiguation.
- [x] Save corrections under `~/.local/share/kotonoha/corrections/`, reuse finished batches and resume interrupted work.
- [x] Review 50-line batches with 5-line context overlap, keeping older 100-line caches compatible and splitting malformed or timed-out batches into two 25-line batches.
- [x] Scale Codex concurrency from 1 to 4 based on the lower remaining quota window, pause below 18%, hard stop at 10%, keep a 12% reserve, track in-flight/delayed quota, persist a smoothed cost estimate (starting at 3% per 50 lines), and lock across foreground/background processes.
- [x] Keep agy independent from Codex quota management with configurable parallelism from 1 to 4 (default 2).

## Future training

- [ ] Once enough corrections accumulate, evaluate them on unseen shows before deciding whether to train a new local model.
