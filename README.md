<div align="center">

<img src="assets/logo.svg" width="76" height="76" alt="kotonoha logo" />

# 言の葉 (kotonoha)

Turn the anime you watch into clean, ready-to-study Anki flashcards — with audio, screenshots, dictionary meanings, and pitch accents.

[![Download Latest](https://img.shields.io/badge/Download-Latest_Release-89b4fa?style=for-the-badge&logo=github&logoColor=1e1e2e)](https://github.com/Praveensenpai/kotonoha/releases/latest)
[![Showcase](https://img.shields.io/badge/Preview-Showcase-cba6f7?style=for-the-badge&logo=eye&logoColor=1e1e2e)](#showcase)
[![Quick Start](https://img.shields.io/badge/Get_Started-Install-a6e3a1?style=for-the-badge&logo=rocket&logoColor=1e1e2e)](#quick-start)
[![Report Issue](https://img.shields.io/badge/Support-Report_Bug-f38ba8?style=for-the-badge&logo=githubactions&logoColor=1e1e2e)](https://github.com/Praveensenpai/kotonoha/issues)

[![Latest Version](https://img.shields.io/github/v/release/Praveensenpai/kotonoha?style=flat-square&color=cba6f7&label=version)](https://github.com/Praveensenpai/kotonoha/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Linux-FCC624?style=flat-square&logo=linux&logoColor=black)](https://github.com/Praveensenpai/kotonoha/releases/latest)
[![License](https://img.shields.io/badge/license-MIT-89b4fa?style=flat-square)](LICENSE)

</div>

---

## Showcase

### Card Mining Dashboard
Review one new word at a time, surrounded by real dialogue context, pitch accent, and instant dictionary definitions.

<p align="center">
  <img src="assets/dashboard.png" width="100%" alt="kotonoha Card Mining Dashboard" />
</p>

| Sentence Explorer | Subtitle Inspector |
| :---: | :---: |
| <img src="assets/explore.png" width="100%" alt="Sentence Explorer sorted by difficulty" /> | <img src="assets/inspect.png" width="100%" alt="Subtitle Inspector with live search" /> |
| Browse an episode by difficulty and pick exact `i+1` sentences. | Search every line and press `Space` to hear it instantly. |

---

## What It Does

| | Feature | Why you'll like it |
| :---: | :--- | :--- |
| <img src="https://api.iconify.design/lucide/list-checks.svg?color=%23a6e3a1" width="18" height="18" /> | **Season preparation** | Have Codex or agy review Japanese vocabulary once, then reuse the corrections offline. |
| <img src="https://api.iconify.design/lucide/sparkles.svg?color=%23cba6f7" width="18" height="18" /> | **Smart Sentence Picking** | Skips messy cut-off fragments and separates standalone single-word unknowns from full `i+1` sentences. |
| <img src="https://api.iconify.design/lucide/message-circle.svg?color=%2389b4fa" width="18" height="18" /> | **Built for Real Anime Speech** | Handles casual slang, stretched vowels, sound effects, and noisy subtitle cues offline with progress tracking. |
| <img src="https://api.iconify.design/lucide/users.svg?color=%23f5c2e7" width="18" height="18" /> | **Automatic Character Names** | Fetches cast names from AniList and caches them locally so anime character readings and nicknames tokenize properly. |
| <img src="https://api.iconify.design/lucide/zap.svg?color=%23f9e2af" width="18" height="18" /> | **Fast Multi-Provider AI** | Uses `agy` first, then automatically races `OpenCode` and `Gemini API` on fallback so you don't wait on rate limits. |
| <img src="https://api.iconify.design/lucide/headphones.svg?color=%23a6e3a1" width="18" height="18" /> | **Audio & Screenshots Included** | Plays lines smoothly and attaches clip audio and a screenshot to every Anki card. |
| <img src="https://api.iconify.design/lucide/book-open.svg?color=%23f9e2af" width="18" height="18" /> | **Offline Dictionary & Pitch** | Shows meanings and pitch accents instantly without waiting on the internet. |
| <img src="https://api.iconify.design/lucide/package.svg?color=%23f5c2e7" width="18" height="18" /> | **Tiny `.koto` Archives** | Shrinks a 1.4 GB episode into a portable ~14 MB study bundle you can keep anywhere. |
| <img src="https://api.iconify.design/lucide/bookmark.svg?color=%2394e2d5" width="18" height="18" /> | **Save Moments While Watching** | Tap `Shift+Q` in `mpv` to bookmark a line and turn it into a card after the episode. |
| <img src="https://api.iconify.design/lucide/subtitles.svg?color=%23fab387" width="18" height="18" /> | **Any Subtitle Format** | Works with `.srt`, `.ass`, and Blu-ray `.sup` image subtitles out of the box. |

---

## Quick Start

Install or update with one command:

```bash
curl -sSL https://raw.githubusercontent.com/Praveensenpai/kotonoha/main/install.sh | bash
```

Then just point it at an episode:

```bash
# Open the file picker
kotonoha

# Mine cards from an episode
kotonoha "Heya Camp - 01.mkv"

# Browse sentences by difficulty first
kotonoha --explore "Heya Camp - 01.mkv"

# Save a tiny portable archive (~14 MB)
kotonoha --bundle "Heya Camp - 01.mkv"
```

---

## Prepare an anime

Open any episode to choose the whole season, just that episode, or skip. Kotonoha
groups numbered videos with matching subtitles and `.koto` bundles in the same
folder by title and season. Names like `Show - 01.mkv` and `Show S01E01.koto`
work. When you later add unreviewed episodes to a prepared season, Kotonoha
asks whether to review them with Codex or agy and adds them to the saved plan.
To change an earlier choice or re-select episode versions, run
`kotonoha --prepare "Show - 03.mkv"`.

For review, sign in to one of the two CLIs and choose it in the second prompt.

| Provider | Model | Effort |
| --- | --- | --- |
| `codex` | GPT-6.3 Astra | High |
| `agy` | Gemini Helium High | High |

The selected provider receives the title, speaker labels, timestamps, subtitle
dialogue, neighboring context lines, and Sudachi analysis for the chosen
episodes. Review uses your account quota.
Codex checks both quota windows before starting and after every completed
batch, using the lower remaining percentage. It scales concurrency automatically
and pauses if usage is unavailable. Kotonoha never switches reviewers
automatically.

| Codex remaining quota | Concurrent batches |
| --- | --- |
| 50% or higher | 4 |
| 35–49% | 3 |
| 25–34% | 2 |
| 18–24% | 1 |
| Below 18% | Pause |
| 10% or lower | Hard stop |

Codex starts with an estimated cost of 3 percentage points per 50 lines and
keeps a 12% safety reserve. It accounts for in-flight batches and delayed quota
reporting, updates a smoothed cost estimate in
`~/.local/share/kotonoha/corrections/codex-cost.json`, and serializes
foreground and background episodes with `codex.lock` in the same folder.

`agy` is independent from Codex quota management. It defaults to two concurrent
batches and accepts values from 1 through 4 under `[preparation]` in
`~/.config/kotonoha/config.toml`. Use 1 for sequential review.

```toml
[preparation]
parallelism = 2
```

The progress bar counts saved lines and shows the ranges currently under review.
Batches can finish in any order. If preparation pauses, Kotonoha lets active
requests finish and saves successful results. Resuming skips every saved line,
including results cached by earlier 100-line versions.

All selected episodes run first in the foreground in episode order. Any
unselected approved episodes run in the background, even after you exit. Reopen
the season to resume interrupted work. Kotonoha saves
each validated batch of up to 50 lines (with 5 lines of read-only context on
each side) under `~/.local/share/kotonoha/corrections/`. Each season folder
includes the saved choice in `plan.json` and background progress in
`background.log` when applicable.
When unfinished work remains, Kotonoha asks once per launch which reviewer to use.
Choose Codex, agy, or skip this time. Skipping at the provider prompt leaves
your saved plan and completed lines intact. The selected reviewer also handles
background work started by that launch. Fully reviewed episodes reuse the cache.
The card analysis AI shown at startup is a separate setting.

Selected files take priority over other releases of the same episode. Choose
one release per episode. If a saved plan conflicts with your choice, use
`--prepare` to replace it. For agy reviews, use a CLI version with streaming JSON
support. A malformed or timed-out 50-line review automatically splits into two
25-line batches (minimum 24 lines per half). The final batch may be shorter.
Login, quota and storage errors pause preparation without retrying smaller
batches.

Corrections affect word boundaries and dictionary forms before vocabulary
filtering. The original dialogue, timing and card reading workflow stay intact.
Fully reviewed episodes bypass the T5 cleanup model when mining.

## Everything Else

<details>
<summary><img src="https://api.iconify.design/lucide/keyboard.svg?color=%2389b4fa" width="16" height="16" align="absmiddle" /> Everyday shortcuts</summary>

<br />

**Card Mining Dashboard**

| Key | Action |
| :--- | :--- |
| `M` | Mine card to Anki (or local queue) |
| `N` / `Space` | Skip sentence |
| `K` | Mark word as already known |
| `R` | Replay audio clip |
| `B` | Report card to `~/.local/share/kotonoha/reports.jsonl` (stays on card) |
| `I` | Ignore word or name |
| `Q` | Quit session |

**Sentence Explorer (`--explore`)**

| Key | Action |
| :--- | :--- |
| `↑` / `↓` or `j` | Browse sentences and auto-play audio |
| `k` / `K` | Mark target word (or all in line) as known |
| `Space` / `x` | Select or unselect a sentence |
| `f` | Filter by difficulty (`All`, `i+0`, `i+1`, `i+2`, `i+3+`) |
| `s` | Switch between difficulty and episode order |
| `/` | Search Japanese text or vocabulary |
| `Enter` | Review selected cards |

**Subtitle Inspector (`--inspect`)**

| Key | Action |
| :--- | :--- |
| `↑` / `↓` | Move between lines |
| `Space` | Play selected line |
| Type | Filter lines live |

</details>

<details>
<summary><img src="https://api.iconify.design/lucide/bookmark.svg?color=%2394e2d5" width="16" height="16" align="absmiddle" /> Save moments from mpv</summary>

<br />

Copy the helper script once:

```bash
mkdir -p ~/.config/mpv/scripts
cp scripts/kotonoha-queue.lua ~/.config/mpv/scripts/
```

Press `Shift+Q` while watching in `mpv`, then review your saved moments anytime:

```bash
kotonoha --queue
```

</details>

<details>
<summary><img src="https://api.iconify.design/lucide/terminal.svg?color=%23a6e3a1" width="16" height="16" align="absmiddle" /> All commands</summary>

<br />

| Command | Description |
| :--- | :--- |
| `kotonoha` | Open the interactive file picker |
| `kotonoha <FILE>` | Mine cards from a video, subtitle, or `.koto` bundle |
| `kotonoha --prepare [FILE]` | Choose which episodes to prepare and which reviewer to use |
| `kotonoha --explore <FILE>` | Browse sentences by difficulty and pick cards |
| `kotonoha --inspect <FILE>` | Search subtitle lines and play audio |
| `kotonoha --bundle <FILE>` | Save a compact `.koto` archive |
| `kotonoha --bundles` | View and manage saved `.koto` bundles |
| `kotonoha --clean-bundled` | Remove original videos after bundling |
| `kotonoha --queue` | Review moments saved from `mpv` |
| `kotonoha --reports [--json \| --clear]` | Inspect or clear reported mining cards |
| `kotonoha --sync` | Push new or updated cards to Anki with live progress |
| `kotonoha --config` | Edit Anki, storage, and AI settings |
| `kotonoha --manage-known` | Manage your known words list |
| `kotonoha --manage-mined` | Manage your mined words list |
| `kotonoha --manage-ignored` | Manage your ignored words list |
| `kotonoha update` | Install the latest release |

</details>

<details>
<summary><img src="https://api.iconify.design/lucide/settings.svg?color=%23f9e2af" width="16" height="16" align="absmiddle" /> Optional setup & settings</summary>

<br />

Run `kotonoha --config` for an interactive editor, or edit `~/.config/kotonoha/config.toml`:

```toml
default_card_limit = 25
bundle_storage = "colocated"

[ai]
enable_ai = true
enable_agy = true
agy_model = "gemini-helium-high"
agy_effort = "high"
enable_opencode = true
opencode_model = "opencode/deepseek-v4.1-flash-free"
gemini_api_key = "AIzaSy..."
gemini_model = "gemini-3.5-flash-lite"

[anki]
enable_sync = true
connect_url = "http://127.0.0.1:8765"
deck_name = "日本語::Mining"
model_name = "Japanese sentences+"
```

Optional environment switches:

```bash
export KOTONOHA_NO_AGY=1         # Skip agy and race OpenCode + Gemini directly
export KOTONOHA_NO_OPENCODE=1    # Disable OpenCode fallback
export KOTONOHA_NO_NORMALIZER=1  # Skip offline subtitle cleanup
```

When offline cleanup is enabled, Kotonoha downloads the pretrained model to `~/.local/share/kotonoha/normalizer/` on first use and caches processed lines locally.

</details>

<details>
<summary><img src="https://api.iconify.design/lucide/wrench.svg?color=%23cba6f7" width="16" height="16" align="absmiddle" /> Build from source (developers)</summary>

<br />

```bash
git clone https://github.com/Praveensenpai/kotonoha.git
cd kotonoha
cargo build --release
install -Dm 755 target/release/kotonoha ~/.local/bin/kotonoha
install -Dm 644 completions/kotonoha.bash ~/.local/share/bash-completion/completions/kotonoha
```

</details>

---

<div align="center">

MIT License — © [Praveensenpai](https://github.com/Praveensenpai)

</div>
