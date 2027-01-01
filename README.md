<div align="center">

<img src="assets/logo.svg" width="76" height="76" alt="kotonoha logo" />

# kotonoha

**Turn the anime you watch into clean Anki flashcards with audio, screenshots, definitions, and pitch accents.**

[![Download Latest](https://img.shields.io/badge/Download-Latest_Release-5e6ad2?style=for-the-badge&logo=github&logoColor=ffffff)](https://github.com/Praveensenpai/kotonoha/releases/latest)
[![Quick Start](https://img.shields.io/badge/Quick_Start-Install-27a644?style=for-the-badge&logo=linux&logoColor=ffffff)](#quick-start)
[![Usage](https://img.shields.io/badge/Usage-Commands-828fff?style=for-the-badge&logo=gnubash&logoColor=010102)](#usage)
[![Report Issue](https://img.shields.io/badge/Support-Issues-34343a?style=for-the-badge&logo=github&logoColor=f7f8f8)](https://github.com/Praveensenpai/kotonoha/issues)

![Release](https://img.shields.io/github/v/release/Praveensenpai/kotonoha?style=flat-square&color=5e6ad2)
![Platform](https://img.shields.io/badge/Platform-Linux-34343a?style=flat-square&logo=linux&logoColor=f7f8f8)
![UI](https://img.shields.io/badge/GUI-Slint_Native-5e6ad2?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-34343a?style=flat-square)

<br />

<img src="assets/mine.png" width="100%" alt="kotonoha mining view" />

</div>

---

## <img src="https://api.iconify.design/lucide/layout-grid.svg?color=%23828fff" width="18" height="18" align="absmiddle" /> Showcase

| Home Hub | Mining View |
| :---: | :---: |
| <img src="assets/home.png" width="100%" alt="kotonoha Home Hub" /> | <img src="assets/mine.png" width="100%" alt="kotonoha Mining View with waveform trim bar" /> |
| **Explore Subtitles** | **Settings** |
| <img src="assets/explore.png" width="100%" alt="kotonoha Explore Subtitles view" /> | <img src="assets/settings.png" width="100%" alt="kotonoha Settings view" /> |

---

## <img src="https://api.iconify.design/lucide/sparkles.svg?color=%23828fff" width="18" height="18" align="absmiddle" /> Features

| | Feature | What it does |
| :---: | :--- | :--- |
| <img src="https://api.iconify.design/lucide/monitor.svg?color=%23828fff" width="16" height="16" /> | **Native Low-RAM GUI** | Built with Slint (no Electron or browser engine). Opens straight to a quiet Home Hub at ~99 MiB RSS and loads NLP only when mining. |
| <img src="https://api.iconify.design/lucide/layers.svg?color=%23828fff" width="16" height="16" /> | **Smart `i+1` Mining** | Pairs episode screenshots, highlighted Japanese sentences, pitch-accent drop contours, dictionary entries, and surrounding dialogue. |
| <img src="https://api.iconify.design/lucide/audio-waveform.svg?color=%23828fff" width="16" height="16" /> | **Waveform Trim Bar** | Preview audio and drag Start/End handles over compact waveform peaks before saving a card. |
| <img src="https://api.iconify.design/lucide/search.svg?color=%23828fff" width="16" height="16" /> | **Explore & Online Search** | Browse subtitles sorted `i+0` to `i+3+`, filter by difficulty, or pull alternative examples from Nadeshiko. |
| <img src="https://api.iconify.design/lucide/bookmark.svg?color=%23828fff" width="16" height="16" /> | **MPV Queue & Bundles** | Review `Shift+Q` moments saved from `mpv`, manage `.koto` archives, vocabulary lists, reports, settings, and setup checks in one window. |
| <img src="https://api.iconify.design/lucide/activity.svg?color=%23828fff" width="16" height="16" /> | **Live Progress & Review** | Shows step-by-step progress across every view and opens a GUI `agy`/`codex` subtitle review prompt without needing a terminal. |

---

## <img src="https://api.iconify.design/lucide/download.svg?color=%23828fff" width="18" height="18" align="absmiddle" /> Quick Start

```bash
curl -fsSL https://raw.githubusercontent.com/Praveensenpai/kotonoha/main/install.sh | bash
```

Installs the binary, desktop launcher entry, app icon, bash completion, and `mpv` script.

Update anytime:

```bash
kotonoha update
```

<details>
<summary>Build from source (Linux)</summary>

System dependencies (Debian/Ubuntu): `pkg-config libssl-dev libsqlite3-dev libgtk-3-dev libxkbcommon-dev libwayland-dev libfontconfig1-dev libfreetype6-dev libgl1-mesa-dev clang`.

```bash
git clone https://github.com/Praveensenpai/kotonoha.git
cd kotonoha && cargo build --release
install -Dm 755 target/release/kotonoha ~/.local/bin/kotonoha
```

</details>

---

## <img src="https://api.iconify.design/lucide/terminal.svg?color=%23828fff" width="18" height="18" align="absmiddle" /> Usage

### Desktop GUI

The selected tab slides into place. Play turns into Stop while a preview is active. The Anki status in the header refers to AnkiConnect only.

```bash
kotonoha                        # Open the Home Hub
kotonoha "Episode 01.mkv"       # Open directly in Mining mode
kotonoha --explore "Ep 01.mkv"  # Open in subtitle Explore mode
kotonoha --queue                # Open in MPV Queue browser
kotonoha --bundles              # Open in Bundle Manager
kotonoha --config               # Open in Settings
```

In Queue, select a saved moment to see nearby dialogue. If the video is missing, restore it at the displayed path. For missing or unreadable subtitles, place a matching `.ja.srt` next to the video and click **Refresh Queue**. Widen the time window for a gap in dialogue.

Turn on **Auto audio** in Mine, Queue or Explore to hear the current clip and each new card or selected line. The switch is shared across these views and saved between sessions. It defaults to off. Turn it off to stop playback. Manual Play remains available.

Click **Play** in Queue, Explore, Mine, or Nadeshiko. Click again to stop, or choose another line to switch previews. Mine plays the range between the waveform handles. A moving line shows approximate playback progress. Drag a handle to stop playback and adjust the clip. Install mpv or ffplay for local clips.

### Headless CLI

```bash
kotonoha --bundle "Ep 01.mkv"   # Save a compact .koto archive
kotonoha --sync                 # Push locally mined cards to Anki
kotonoha --doctor [--json]      # Check tools, dictionaries, and Anki
kotonoha --reports [--json]     # Inspect or clear reported cards
kotonoha --show-config          # Print active configuration
```

<details>
<summary>Mining keyboard shortcuts</summary>

- `Shift+M` mine card, `Space` skip, `K` mark/unmark known, `I` ignore
- `Tab` cycle local examples, `S` open Nadeshiko search, `E` edit fields
- `G` toggle grammar breakdown, `R` play/stop audio preview, `Z` undo, `B` report, `Esc` return home

</details>

---

## License

MIT License · [Praveensenpai](https://github.com/Praveensenpai)
