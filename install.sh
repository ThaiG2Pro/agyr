#!/usr/bin/env bash
set -euo pipefail

REPO="${AGYR_REPO:-ThaiG2Pro/agyr}"
INSTALL_DIR="${AGYR_INSTALL_DIR:-$HOME/.local/bin}"
BIN_NAME="agyr"

mkdir -p "$INSTALL_DIR"

detect_target() {
  local os arch
  os="$(uname -s)"
  arch="$(uname -m)"
  case "$os" in
    Linux)  os="unknown-linux-gnu" ;;
    Darwin) os="apple-darwin" ;;
    *)
      echo "Unsupported OS: $os" >&2
      exit 1
      ;;
  esac
  case "$arch" in
    x86_64|amd64)   arch="x86_64" ;;
    aarch64|arm64)  arch="aarch64" ;;
    *)
      echo "Unsupported architecture: $arch" >&2
      exit 1
      ;;
  esac
  echo "${arch}-${os}"
}

# If run inside a local clone with Cargo.toml, build locally
if [[ -f "./Cargo.toml" ]] && grep -q '^name = "agyr"' ./Cargo.toml && command -v cargo >/dev/null 2>&1; then
  echo "Building agyr from local source..."
  cargo build --release
  cp -f "./target/release/$BIN_NAME" "$INSTALL_DIR/$BIN_NAME"
  chmod +x "$INSTALL_DIR/$BIN_NAME"
  echo "Installed $INSTALL_DIR/$BIN_NAME"
  exit 0
fi

TARGET="$(detect_target)"
ASSET="${BIN_NAME}-${TARGET}.tar.gz"
URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"

TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT

echo "Downloading ${URL}..."
if curl -fsSL "$URL" -o "$TMPDIR/$ASSET"; then
  tar -xzf "$TMPDIR/$ASSET" -C "$TMPDIR"
  install -m 755 "$TMPDIR/$BIN_NAME" "$INSTALL_DIR/$BIN_NAME"
  echo "Installed $INSTALL_DIR/$BIN_NAME"
else
  echo "Prebuilt binary not found at $URL." >&2
  if command -v cargo >/dev/null 2>&1; then
    echo "Falling back to cargo install..."
    cargo install --git "https://github.com/${REPO}.git" --locked
    exit 0
  fi
  echo "Please install Rust (https://rustup.rs) or download a release manually." >&2
  exit 1
fi

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *)
    echo ""
    echo "NOTE: $INSTALL_DIR is not in your PATH. Add it to your shell profile:"
    echo "  export PATH=\"$INSTALL_DIR:\$PATH\""
    ;;
esac
