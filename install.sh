#!/bin/sh
# Installs (or upgrades to) the latest rmagic release for this machine:
#   curl -fsSL https://github.com/dux/rmagic/releases/latest/download/install.sh | sh
# RMAGIC_INSTALL_DIR  where the binary goes (default ~/.local/bin)
# RMAGIC_NO_DEPS=1    do not install libvips
set -eu

base="https://github.com/dux/rmagic/releases/latest/download"
dir="${RMAGIC_INSTALL_DIR:-$HOME/.local/bin}"

say() { printf 'rmagic: %s\n' "$*"; }
die() {
  printf 'rmagic: %s\n' "$*" >&2
  exit 1
}
has() { command -v "$1" >/dev/null 2>&1; }

as_root() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  elif has sudo; then
    sudo "$@"
  else
    die "need root (or sudo) to run: $*"
  fi
}

fetch() {
  if has curl; then
    curl -fsSL -o "$2" "$1"
  elif has wget; then
    wget -qO "$2" "$1"
  else
    die "curl or wget is required"
  fi
}

sha256() {
  if has sha256sum; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

detect_target() {
  os=$(uname -s)
  arch=$(uname -m)
  case "$os/$arch" in
    Darwin/arm64) target=aarch64-apple-darwin ;;
    Linux/x86_64 | Linux/amd64) target=x86_64-unknown-linux-gnu ;;
    Linux/aarch64 | Linux/arm64) target=aarch64-unknown-linux-gnu ;;
    *) die "no prebuilt binary for $os/$arch (macOS arm64, Linux x86_64/arm64 and Windows x64 are built)" ;;
  esac
  if [ "$os" = Linux ]; then
    # built on Ubuntu 24.04: glibc 2.39 or newer, no musl
    glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null | cut -d' ' -f2) || true
    [ -n "$glibc" ] || die "needs glibc 2.39+ (musl, e.g. Alpine, is not supported)"
    major=${glibc%%.*}
    minor=${glibc#*.}
    minor=${minor%%.*}
    if [ "$major" -lt 2 ] || { [ "$major" -eq 2 ] && [ "$minor" -lt 39 ]; }; then
      die "needs glibc 2.39+, this system has $glibc (Debian 13, Ubuntu 24.04 or newer)"
    fi
  fi
}

install_deps() {
  case "$target" in
    *-apple-darwin)
      has brew || die "Homebrew is required for libvips: https://brew.sh"
      brew list vips >/dev/null 2>&1 || brew install vips
      ;;
    *-linux-gnu)
      if ! has apt-get; then
        say "install libvips >= 8.15 with libheif (aom, dav1d, libde265 plugins) using your package manager"
        return
      fi
      # libheif ships its codecs as plugins: aom encodes AVIF, dav1d decodes it, libde265 decodes HEIC
      missing=""
      for pkg in libvips42t64 libheif-plugin-aomenc libheif-plugin-dav1d libheif-plugin-libde265; do
        dpkg -s "$pkg" >/dev/null 2>&1 || missing="$missing $pkg"
      done
      if [ -n "$missing" ]; then
        say "installing$missing"
        as_root apt-get update -qq
        # shellcheck disable=SC2086
        as_root apt-get install -y -qq $missing
      fi
      ;;
  esac
}

detect_target
[ "${RMAGIC_NO_DEPS:-}" = 1 ] || install_deps

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
file="rmagic-$target.tar.gz"
say "downloading $file"
fetch "$base/$file" "$tmp/$file"
fetch "$base/$file.sha256" "$tmp/$file.sha256"
[ "$(cut -d' ' -f1 <"$tmp/$file.sha256")" = "$(sha256 "$tmp/$file")" ] || die "checksum mismatch for $file"
tar -xzf "$tmp/$file" -C "$tmp" rmagic

# a new file moved into place: overwriting a running or signed binary in place can break it
mkdir -p "$dir"
cp "$tmp/rmagic" "$dir/.rmagic.new"
chmod 755 "$dir/.rmagic.new"
mv -f "$dir/.rmagic.new" "$dir/rmagic"

"$dir/rmagic" doctor
say "installed $dir/rmagic"
case ":$PATH:" in
  *":$dir:"*) ;;
  *) say "add $dir to your PATH" ;;
esac
