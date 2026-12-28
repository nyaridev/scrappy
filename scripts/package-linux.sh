#!/bin/sh
# Package for Linux: puts the built programs in release/ as an AppImage and a Debian package, the two files every Scrappy
# since 0.2.0 updates from (ADR-0044). The release workflow runs it after `cargo build --release`.
# scrappy-host stays beside the app, where the browsers connected by an earlier version look for it (ADR-0014).
# The package needs only what the Tauri versions' packages brought: updating runs `dpkg -i`, which installs nothing else.
# Usage: scripts/package-linux.sh <appimagetool> <the AppImage runtime>
set -eu
tool=$(realpath "$1")
runtime=$(realpath "$2")
cd "$(dirname "$0")/.."

id=com.nyaridev.scrappy
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out=target/bundle
deb=$out/deb
image=$out/Scrappy.AppDir
mkdir -p release "$deb/DEBIAN" "$image"

for program in scrappy scrappy-host; do
  install -Dm755 "target/release/$program" "$deb/usr/bin/$program"
done
install -Dm644 "build/linux/$id.desktop" "$deb/usr/share/applications/$id.desktop"
install -Dm644 build/icon.png "$deb/usr/share/icons/hicolor/512x512/apps/$id.png"
# The NSFW model inside the program has to come with its license (ADR-0046).
install -Dm644 crates/scrappy-nsfw/LICENSE-MODEL.txt "$deb/usr/share/doc/scrappy/LICENSE-nsfw-model.txt"
size=$(du -sk "$deb/usr" | cut -f1)
sed "s/@VERSION@/$version/; s/@SIZE@/$size/" build/linux/control > "$deb/DEBIAN/control"
dpkg-deb --root-owner-group --build "$deb" "release/Scrappy_${version}_amd64.deb"

cp -R "$deb/usr" "$image/"
ln -sf usr/bin/scrappy "$image/AppRun"
cp "build/linux/$id.desktop" "$image/$id.desktop"
cp build/icon.png "$image/$id.png"
# GitHub's machines have no FUSE, which the tool would mount itself with.
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --runtime-file "$runtime" "$image" \
  "release/Scrappy_${version}_amd64.AppImage"
