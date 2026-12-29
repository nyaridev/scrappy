#!/bin/sh
# Package for macOS: joins the built programs for both kinds of Mac into Scrappy.app, and puts it in release/ as the
# disk image people download and the archive every Scrappy since 0.2.0 updates from (ADR-0044). The release workflow
# runs it after `cargo build --release` for both targets.
# scrappy-host stays beside the app, where the browsers connected by an earlier version look for it (ADR-0014).
# Usage: scripts/package-mac.sh
set -eu
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out=target/bundle
app=$out/Scrappy.app
mkdir -p release "$app/Contents/MacOS" "$app/Contents/Resources"

for program in scrappy scrappy-host; do
  lipo -create -output "$app/Contents/MacOS/$program" \
    "target/aarch64-apple-darwin/release/$program" "target/x86_64-apple-darwin/release/$program"
done
sed "s/@VERSION@/$version/" build/mac/Info.plist > "$app/Contents/Info.plist"
cp build/icon.icns "$app/Contents/Resources/icon.icns"
# The NSFW model inside the program has to come with its license (ADR-0046).
cp crates/scrappy-nsfw/LICENSE-MODEL.txt "$app/Contents/Resources/LICENSE-nsfw-model.txt"

# No Apple certificate: signed with none ("ad hoc"), which Apple silicon needs to start it at all.
codesign --force --sign - "$app/Contents/MacOS/scrappy-host"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

COPYFILE_DISABLE=1 tar -C "$out" -czf release/Scrappy_universal.app.tar.gz Scrappy.app

mkdir -p "$out/image"
cp -R "$app" "$out/image/"
ln -sfn /Applications "$out/image/Applications"
# Left to itself, hdiutil can guess too little room for the app.
size=$(($(du -sm "$out/image" | cut -f1) + 100))
hdiutil create -volname Scrappy -srcfolder "$out/image" -size "${size}m" -ov -format UDZO "release/Scrappy_${version}_universal.dmg"
