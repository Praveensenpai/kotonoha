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

Run `kotonoha` to open the Home Hub. Use `1` through `9` to launch a workflow,
or press `D` to check your setup. CLI flags are available for scripts and shortcuts.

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
# Open the Home Hub
kotonoha

# Mine cards from an episode
kotonoha "Heya Camp - 01.mkv"

# Browse sentences by difficulty first
kotonoha --explore "Heya Camp - 01.mkv"

# Save a tiny portable archive (~14 MB)
kotonoha --bundle "Heya Camp - 01.mkv"
```

---

## Check your setup

Run `kotonoha --doctor` or `kotonoha doctor` for a read-only checklist. In the
Home Hub, press `D`, use the arrow keys or Page Up and Page Down to scroll,
press `R` to refresh, and press `Esc` to return.

Doctor checks media tools, the mpv helper, Japanese dictionaries, storage,
SQLite integrity, AI configuration and Anki compatibility. When sync is enabled,
it asks the configured AnkiConnect endpoint for its version and note fields.
AI checks stay local and use no quota. The command skips automatic updates,
downloads, setup and database migrations.

Use `kotonoha --doctor --json` in scripts. The result includes `version`, `ready`,
and `checks`. Each check has an `id`, `status`, `message`, and a suggested
`fix` when applicable. Status values are `ok`, `warning`, `error`, and `skipped`.
Exit code `0` means no mining blockers, `1` means at least one blocker, and
`2` means invalid arguments. Anki being offline is a warning. You can save
cards locally and sync later.

## Review flagged cards

Press `B` on a mining card to flag it without skipping it. Open `8` in the
Home Hub to browse reports, newest first. Each report includes the source,
timestamp, dialogue, dictionary entry, and any available review or AI notes.

| Key | Action |
| --- | --- |
| `↑` / `↓` or `j` / `k` | Move through reports or scroll the focused details |
| `/` then `Enter` | Filter by word, reading, sentence, definition, or episode |
| `Tab` | Switch panes |
| `Page Up` / `Page Down` | Scroll details |
| `d` then `y` | Permanently delete the selected report. The default is Cancel. |
| `Esc` | Clear the search or return home |
| `q` | Return home when outside search |

Deleting a report leaves the card and its media intact. The CLI still supports
`--reports`, `--reports --json`, and `--reports --clear` for all reports.

## Card Quality Workflow (v0.8.0)

- **Local example switching**: Kotonoha keeps up to 5 distinct local examples per target word without increasing your card limit. Press `Tab` / `Shift+Tab` to switch examples. Draft edits, readings, dictionary choices, and audio trims stay separate for each example.
- **Nadeshiko online search**: Press `S` from any card to search Nadeshiko on demand. Results are tokenized and ranked locally using your known and ignored words (`Recommended`, `i+1`, `i+2`, `i+3+`, `All`). Media downloads lazily and converts to valid Opus audio and JPEG images. Kotonoha never uploads your vocabulary database, local subtitles, or viewing history.
- **Nadeshiko setup**: Create an API key on [nadeshiko.co/user/developer](https://nadeshiko.co/user/developer), then add it via `kotonoha --config` (**Nadeshiko API Key**) or export `NADESHIKO_API_KEY`:

  ```bash
  export NADESHIKO_API_KEY="your_key_here"
  ```

  Environment keys take precedence and are never written back to `config.toml`. Cached search metadata remains usable offline (labeled `[cached offline]`).
- **Interactive card editor (`E`)**: Edit definition, natural/literal English, and Kannada translations inline with Unicode/grapheme-safe cursor movement and bracketed paste. `Tab` switches fields, `Ctrl+S` applies, `Ctrl+R` resets the current field, and `Esc` cancels. Manual edits are never overwritten by late AI responses and skip the sense picker when mining.
- **Precise audio trimming (`A`)**: Adjust start and end boundaries (`Left`/`Right` ±100 ms, `Shift+Left`/`Right` ±500 ms, `Tab` switches boundary, `Space` previews, `R` resets, `Enter` applies). Source videos and `.koto` bundles are never modified; downloaded sentence clips can be trimmed inside their available duration.
- **On-demand grammar breakdown (`G`)**: Generates a structured explanation using your configured card-analysis AI provider (never episode-review Codex quota) and caches it in SQLite. Opening a cached explanation works offline. Press `R` inside the view to regenerate.
- **Safe session undo (`Z`)**: Reverses the last 50 session actions (`Mine`, `Known`, `UnmarkKnown`, `Ignore`, `Skip`) using SQLite transactions, restoring prior vocabulary state and statistics. Undo never deletes synced Anki notes, previously existing cards for the same word, reports, or queue entries.
- **Offline behavior**: Disabling Nadeshiko or AI never blocks local mining, example switching, editing, trimming, or local SQLite saving.

## Subtitle review

When you open one or more episodes, Kotonoha checks whether each chosen episode
already has cached review corrections. Fully reviewed episodes reuse the cache
with no prompt. If any chosen episode still has unreviewed lines, Kotonoha asks
which reviewer to use for those episodes only (never the whole season):

| Provider | Model | Effort |
| --- | --- | --- |
| `codex` | GPT-6.3 Astra | High |
| `agy` | Gemini Helium High | High |

The selected provider receives the title, speaker labels, timestamps, subtitle
dialogue, neighboring context lines, and Sudachi analysis for only the chosen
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
concurrent Codex runs with `codex.lock` in the same folder.

`agy` is independent from Codex quota management. It defaults to two concurrent
batches and accepts values from 1 through 4 under `[preparation]` in
`~/.config/kotonoha/config.toml`. Use 1 for sequential review.

```toml
[preparation]
parallelism = 2
```

The progress bar counts saved lines and shows the ranges currently under review.
Batches can finish in any order. If review pauses, Kotonoha lets active requests
finish and saves successful results. Reopening the episode resumes from the
saved lines, including results cached by earlier 100-line versions.

Chosen episodes run in the foreground in episode order, with no background
season worker. Kotonoha saves each validated batch of up to 50 lines (with 5
lines of read-only context on each side) under
`~/.local/share/kotonoha/corrections/`. Skipping at the provider prompt (or
pressing `Esc`) leaves completed lines intact and continues to mining. The card
analysis AI shown at startup is a separate setting.

For agy reviews, use a CLI version with streaming JSON support. A malformed or
timed-out 50-line review automatically splits into two 25-line batches (minimum
24 lines per half). The final batch may be shorter. Login, quota and storage
errors pause review without retrying smaller batches.

Each sentence counts a repeated word once, even when it appears in different
conjugations. Dialogue context stops at episode boundaries when mining multiple files.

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
| `Shift+M` | Mine card to Anki (or local queue) |
| `N` / `Space` | Skip sentence |
| `K` / `U` | Mark word as known / Unmark known |
| `I` | Ignore word or name |
| `Tab` / `Shift+Tab` | Cycle next / previous local example (or return from online) |
| `S` | Search Nadeshiko online examples (on demand) |
| `E` | Edit definition and translations (draft preserved per example) |
| `A` | Trim audio clip boundaries |
| `G` | Request on-demand AI grammar breakdown (cached offline) |
| `C` / `F` | Select dictionary candidate / Edit target reading |
| `Z` | Undo previous action (last 50 session actions; synced cards protected) |
| `R` | Replay current audio clip |
| `B` | Report card to `~/.local/share/kotonoha/reports.jsonl` (stays on card) |
| `?` | Open contextual keyboard help |
| `Q` / `Esc` | Quit session or close active modal |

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

The installer and normal startup install the mpv helper. Restart mpv after
setup. If Doctor reports a missing helper, you can copy it from the source checkout.

```bash
mkdir -p ~/.config/mpv/scripts
cp scripts/kotonoha-queue.lua ~/.config/mpv/scripts/
```

Press `Shift+Q` while watching in `mpv`, then review your saved moments anytime:

```bash
kotonoha --queue
```

Queued episodes run through the same episode-only subtitle review (`Codex` /
`agy`) and cache reuse before opening an interactive `±10s` split-pane browser.
Use `-` / `+` to resize the window (`±5s` to `±60s`), `Tab` to switch between
lines and words (showing both unknown `[U]` and known `[K]` words with spoken
surface and lemma), `t` to toggle non-content tokens, `Space` to play audio,
`Enter` to mine a word, `n`/`p` to move between timestamps, and `d` to remove a
timestamp once you are done. Mining never auto-removes queued entries.

</details>

<details>
<summary><img src="https://api.iconify.design/lucide/terminal.svg?color=%23a6e3a1" width="16" height="16" align="absmiddle" /> All commands</summary>

<br />

| Command | Description |
| :--- | :--- |
| `kotonoha` | Open the Home Hub |
| `kotonoha <FILE>` | Mine cards from a video, subtitle, or `.koto` bundle |
| `kotonoha --explore <FILE>` | Browse sentences by difficulty and pick cards |
| `kotonoha --inspect <FILE>` | Search subtitle lines and play audio |
| `kotonoha --bundle <FILE>` | Save a compact `.koto` archive |
| `kotonoha --bundles` | View and manage saved `.koto` bundles |
| `kotonoha --clean-bundled` | Remove original videos after bundling |
| `kotonoha --queue` | Review moments saved from `mpv` |
| `kotonoha --doctor [--json]` | Check setup and show fixes |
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

Run `kotonoha --config` to edit every setting (including Anki, AI, Nadeshiko, Grammar, Audio Editor, and storage) in one place, stored in `~/.config/kotonoha/config.toml`:

```toml
default_card_limit = 25
bundle_storage = "colocated"

[ai]
enable_ai = true
enable_agy = true
agy_model = "gemini-helium-medium"
agy_effort = "medium"
enable_opencode = true
opencode_model = "opencode/deepseek-v4.1-flash-free"
gemini_api_key = "AIzaSy..."
gemini_model = "gemini-3.5-flash-lite"

[anki]
enable_sync = true
connect_url = "http://127.0.0.1:8765"
deck_name = "日本語::Mining"
model_name = "Japanese sentences+"

[mining]
max_alternatives = 5

[nadeshiko]
enabled = true
page_size = 20
cache_ttl_hours = 24
request_timeout_seconds = 10
prefer_i1 = true

[grammar]
enabled = true
language = "English"
cache_enabled = true

[audio_editor]
step_ms = 100
large_step_ms = 500
minimum_duration_ms = 300
```

If Kotonoha cannot determine which files belong to unsynced cards, it skips
media cleanup and shows a warning.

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
