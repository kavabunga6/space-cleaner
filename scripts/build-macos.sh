#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "$(uname -s)" != Darwin ]]; then
    echo "Для сборки .app нужны macOS и инструменты Xcode." >&2
    exit 1
fi

export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_TARGET_DIR="$PWD/target"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --locked --release --target aarch64-apple-darwin --target x86_64-apple-darwin

name="Space Cleaner"
version=$(awk -F '"' '/^version = /{print $2; exit}' Cargo.toml)
out="$PWD/dist"
work=$(mktemp -d "$CARGO_TARGET_DIR/mac-bundle.XXXXXXXX")
app="$work/$name.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out"
lipo -create target/{aarch64,x86_64}-apple-darwin/release/space-cleaner \
    -output "$app/Contents/MacOS/space-cleaner"
lipo -verify_arch arm64 x86_64 "$app/Contents/MacOS/space-cleaner"
chmod +x "$app/Contents/MacOS/space-cleaner"

icons="$work/SpaceCleaner.iconset"
mkdir -p "$icons"
for s in 16 32 128 256 512; do
    sips -z "$s" "$s" ui/space.png --out "$icons/icon_${s}x${s}.png" >/dev/null
    sips -z "$((s*2))" "$((s*2))" ui/space.png --out "$icons/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/SpaceCleaner.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundleExecutable</key><string>space-cleaner</string>
  <key>CFBundleIdentifier</key><string>local.spacecleaner.desktop</string>
  <key>CFBundleIconFile</key><string>SpaceCleaner.icns</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleDevelopmentRegion</key><string>ru</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSDesktopFolderUsageDescription</key><string>Для анализа размера файлов на Рабочем столе и очистки по вашему выбору.</string>
  <key>NSDocumentsFolderUsageDescription</key><string>Для анализа размера документов и очистки по вашему выбору.</string>
  <key>NSDownloadsFolderUsageDescription</key><string>Для анализа размера загрузок и очистки по вашему выбору.</string>
  <key>NSRemovableVolumesUsageDescription</key><string>Для анализа подключённого диска и очистки по вашему выбору.</string>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "$out/SpaceCleaner-macos-universal.zip"
echo "Готово — $out/SpaceCleaner-macos-universal.zip"
