<div align="center">

<img src="assets/logo.svg" width="76" height="76" alt="kotonoha logo" />

# kotonoha

**Turn the anime you watch into clean Anki flashcards with audio, screenshots, definitions, and pitch accents.**

[![Download Latest](https://img.shields.io/badge/Download-Latest_Release-89b4fa?style=for-the-badge&logo=github&logoColor=1e1e2e)](https://github.com/Praveensenpai/kotonoha/releases/latest)
[![Quick Start](https://img.shields.io/badge/Quick_Start-Install-a6e3a1?style=for-the-badge&logo=linux&logoColor=1e1e2e)](#quick-start)
[![Usage](https://img.shields.io/badge/Usage-Commands-cba6f7?style=for-the-badge&logo=gnubash&logoColor=1e1e2e)](#usage)
[![Report Issue](https://img.shields.io/badge/Support-Issues-f38ba8?style=for-the-badge&logo=github&logoColor=1e1e2e)](https://github.com/Praveensenpai/kotonoha/issues)

![Release](https://img.shields.io/github/v/release/Praveensenpai/kotonoha?style=flat-square&color=cba6f7)
![Platform](https://img.shields.io/badge/Platform-Linux-FCC624?style=flat-square&logo=linux&logoColor=black)
![License](https://img.shields.io/badge/License-MIT-89b4fa?style=flat-square)

</div>

---

## <img src="https://api.iconify.design/lucide/layout-panel-left.svg?color=%23cba6f7" width="18" height="18" align="absmiddle" /> Showcase

<div align="center">
  <img src="assets/dashboard.png" width="100%" alt="kotonoha dashboard" />
</div>

| Sentence Explorer | Subtitle Inspector |
| :---: | :---: |
| <img src="assets/explore.png" alt="Sentence explorer" width="420" /> | <img src="assets/inspect.png" alt="Subtitle inspector" width="420" /> |

---

## <img src="https://api.iconify.design/lucide/sparkles.svg?color=%23cba6f7" width="18" height="18" align="absmiddle" /> Features

| | Feature | What it does |
| :---: | :--- | :--- |
| <img src="https://api.iconify.design/lucide/layers.svg?color=%2389b4fa" width="16" height="16" /> | **Smart `i+1` Picking** | Finds sentences with one new word and includes audio and a screenshot. |
| <img src="https://api.iconify.design/lucide/book-open.svg?color=%23f9e2af" width="16" height="16" /> | **Offline Dictionary & Pitch** | Shows meanings and pitch accents instantly without waiting on the internet. |
| <img src="https://api.iconify.design/lucide/edit-3.svg?color=%23cba6f7" width="16" height="16" /> | **Edit, Trim & Undo** | Edit definitions, trim audio clips, switch examples, and undo recent actions. |
| <img src="https://api.iconify.design/lucide/package.svg?color=%23a6e3a1" width="16" height="16" /> | **Tiny `.koto` Bundles** | Shrinks a full episode into a portable ~14 MB study archive. |
| <img src="https://api.iconify.design/lucide/bookmark.svg?color=%2389b4fa" width="16" height="16" /> | **Save from `mpv`** | Tap `Shift+Q` while watching and turn saved lines into cards later. |

---

## <img src="https://api.iconify.design/lucide/download.svg?color=%2389b4fa" width="18" height="18" align="absmiddle" /> Quick Start

```bash
curl -fsSL https://raw.githubusercontent.com/Praveensenpai/kotonoha/main/install.sh | bash
```

Update anytime:

```bash
kotonoha update
```

<details>
<summary>Build from source</summary>

```bash
git clone https://github.com/Praveensenpai/kotonoha.git
cd kotonoha && cargo build --release
install -Dm 755 target/release/kotonoha ~/.local/bin/kotonoha
```

</details>

---

## <img src="https://api.iconify.design/lucide/terminal.svg?color=%23a6e3a1" width="18" height="18" align="absmiddle" /> Usage

```bash
kotonoha                        # Open the Home Hub
kotonoha "Episode 01.mkv"       # Mine cards from an episode
kotonoha --explore "Ep 01.mkv"  # Browse sentences by difficulty
kotonoha --bundle "Ep 01.mkv"   # Save a tiny .koto archive
kotonoha --queue                # Review lines saved from mpv
kotonoha --doctor               # Check tools, dictionaries, and Anki
```

<details>
<summary>Key shortcuts and settings</summary>

- **Mining**: `Shift+M` mine, `Space` skip, `K` known, `I` ignore, `Tab` switch example, `S` online search, `E` edit, `A` trim audio, `G` grammar, `Z` undo, `B` report, `Q` quit.
- **Settings**: Run `kotonoha --config` to edit Anki, AI, Nadeshiko, and storage options (`~/.config/kotonoha/config.toml`).
- **Offline safe**: Disabling AI or online search never blocks local mining or saving cards.

</details>

---

## License

MIT License · [Praveensenpai](https://github.com/Praveensenpai)
