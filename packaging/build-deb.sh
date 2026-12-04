#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid package version" >&2; exit 1; }
arch="$(dpkg --print-architecture)"
cargo build --release
mkdir -p dist
pkg="$(mktemp -d)"
trap 'rm -rf "$pkg"' EXIT
install -Dm755 target/release/voice-studio "$pkg/usr/bin/voice-studio"
install -Dm644 packaging/voice-studio.desktop "$pkg/usr/share/applications/voice-studio.desktop"
install -Dm644 packaging/voice-studio.svg "$pkg/usr/share/icons/hicolor/scalable/apps/voice-studio.svg"
install -Dm644 README.md "$pkg/usr/share/doc/voice-studio/README.md"
mkdir -p "$pkg/DEBIAN"
cat > "$pkg/DEBIAN/control" <<EOF
Package: voice-studio
Version: $version
Section: sound
Priority: optional
Architecture: $arch
Maintainer: Voice Studio contributors
Depends: libc6, libgcc-s1, libasound2t64, libgl1, libegl1, libxkbcommon0, libwayland-client0, libx11-6, libxcursor1, libxi6, libxrandr2
Recommends: ffmpeg, xdg-desktop-portal
Description: Native Rust voice synthesis workstation
 Google Colab CLI must be installed and authenticated separately.
EOF
dpkg-deb --root-owner-group --build "$pkg" "dist/voice-studio_${version}_${arch}.deb"
dpkg-deb --info "dist/voice-studio_${version}_${arch}.deb"
