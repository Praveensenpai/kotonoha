#!/usr/bin/env bash
set -e

REPO="Praveensenpai/kotonoha"
BINARY_NAME="kotonoha"
INSTALL_DIR="$HOME/.local/bin"
CONFIG_DIR="$HOME/.config/kotonoha"

echo "🌸 Installing kotonoha (言の葉)..."

OS="$(uname -s)"
ARCH="$(uname -m)"

if [ "$OS" != "Linux" ]; then
    echo "❌ Currently only Linux is supported by this installer."
    exit 1
fi

if [ "$ARCH" != "x86_64" ]; then
    echo "❌ Currently only x86_64 architecture is supported."
    exit 1
fi

# Deploy default config.toml if missing
mkdir -p "$CONFIG_DIR"
if [ ! -f "$CONFIG_DIR/config.toml" ]; then
    echo "⚙️  Deploying default config to $CONFIG_DIR/config.toml..."
    curl -sSL "https://raw.githubusercontent.com/$REPO/main/config.toml.example" -o "$CONFIG_DIR/config.toml" || true
fi

TAG=$(curl -sSL "https://api.github.com/repos/$REPO/releases/latest" | grep '"tag_name":' | sed -E 's/.*"([^"]+)".*/\1/')

if [ -z "$TAG" ]; then
    echo "⚠️  No official release tag found. Building from source via Cargo..."
    if command -v cargo >/dev/null 2>&1; then
        cargo install --git "https://github.com/$REPO.git" --root "$HOME/.local"
        rm -f "$HOME/.cargo/bin/kotonoha"
        echo "✔ Installed kotonoha to $INSTALL_DIR/kotonoha via cargo!"
        exit 0
    else
        echo "❌ Cargo is not installed. Please install Rust/Cargo or wait for binary release."
        exit 1
    fi
fi

DOWNLOAD_URL="https://github.com/$REPO/releases/download/$TAG/kotonoha-x86_64-unknown-linux-gnu.tar.gz"

mkdir -p "$INSTALL_DIR"
rm -f "$HOME/.cargo/bin/kotonoha"
TMP_DIR=$(mktemp -d)
trap 'rm -rf "$TMP_DIR"' EXIT

echo "📥 Downloading kotonoha $TAG..."
curl -sSL "$DOWNLOAD_URL" | tar -xz -C "$TMP_DIR"

install -m 755 "$TMP_DIR/kotonoha" "$INSTALL_DIR/kotonoha"

# Install Bash completion to XDG standard user directory
COMPLETION_DIR="$HOME/.local/share/bash-completion/completions"
mkdir -p "$COMPLETION_DIR"
if [ -f "$TMP_DIR/completions/kotonoha.bash" ]; then
    install -m 644 "$TMP_DIR/completions/kotonoha.bash" "$COMPLETION_DIR/kotonoha"
    echo "✨ Installed Bash completion to $COMPLETION_DIR/kotonoha"
else
    curl -sSL "https://raw.githubusercontent.com/$REPO/main/completions/kotonoha.bash" -o "$COMPLETION_DIR/kotonoha" || true
    if [ -f "$COMPLETION_DIR/kotonoha" ]; then
        echo "✨ Installed Bash completion to $COMPLETION_DIR/kotonoha"
    fi
fi

# Install mpv companion script for Shift+Q timestamp queueing
MPV_SCRIPTS_DIR="$HOME/.config/mpv/scripts"
mkdir -p "$MPV_SCRIPTS_DIR"
if [ -f "$TMP_DIR/scripts/kotonoha-queue.lua" ]; then
    install -m 644 "$TMP_DIR/scripts/kotonoha-queue.lua" "$MPV_SCRIPTS_DIR/kotonoha-queue.lua"
    echo "🎬 Installed mpv companion script to $MPV_SCRIPTS_DIR/kotonoha-queue.lua (Shift+Q to queue)"
else
    curl -sSL "https://raw.githubusercontent.com/$REPO/main/scripts/kotonoha-queue.lua" -o "$MPV_SCRIPTS_DIR/kotonoha-queue.lua" || true
    if [ -f "$MPV_SCRIPTS_DIR/kotonoha-queue.lua" ]; then
        echo "🎬 Installed mpv companion script to $MPV_SCRIPTS_DIR/kotonoha-queue.lua (Shift+Q to queue)"
    fi
fi

# Install desktop launcher and icon
APPS_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$APPS_DIR" "$ICON_DIR"
if [ -f "$TMP_DIR/assets/logo.svg" ]; then
    install -m 644 "$TMP_DIR/assets/logo.svg" "$ICON_DIR/kotonoha.svg"
else
    curl -sSL "https://raw.githubusercontent.com/$REPO/main/assets/logo.svg" -o "$ICON_DIR/kotonoha.svg" || true
fi
if [ -f "$TMP_DIR/assets/kotonoha.desktop" ]; then
    install -m 644 "$TMP_DIR/assets/kotonoha.desktop" "$APPS_DIR/kotonoha.desktop"
else
    curl -sSL "https://raw.githubusercontent.com/$REPO/main/assets/kotonoha.desktop" -o "$APPS_DIR/kotonoha.desktop" || true
fi
if [ -f "$APPS_DIR/kotonoha.desktop" ]; then
    sed -i "s|^Exec=kotonoha |Exec=\"$INSTALL_DIR/kotonoha\" |" "$APPS_DIR/kotonoha.desktop"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
    echo "Installed desktop launcher to $APPS_DIR/kotonoha.desktop"
fi

echo "✔ Successfully installed kotonoha to $INSTALL_DIR/kotonoha!"

if [[ ":$PATH:" != *":$INSTALL_DIR:"* ]]; then
    echo "⚠️  Note: $INSTALL_DIR is not in your PATH."
    echo "   Add it to your shell config (~/.bashrc or ~/.zshrc):"
    echo "   export PATH=\"\$HOME/.local/bin:\$PATH\""
fi
