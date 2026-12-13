#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "$(uname -s)" != Darwin ]]; then
    echo "Для упаковки .app нужны macOS и инструменты Xcode." >&2
    exit 1
fi

target_dir="${CARGO_TARGET_DIR:-$PWD/target}"
min_version="${MACOSX_DEPLOYMENT_TARGET:-13.0}"
name="Space Cleaner"
version=$(awk -F '"' '/^version = /{print $2; exit}' Cargo.toml)
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "Ожидается числовая версия приложения из Cargo.toml (X.Y.Z)." >&2
    exit 1
fi

out="$PWD/dist"
archive="SpaceCleaner-macos-universal.zip"
work=$(mktemp -d "$target_dir/mac-bundle.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
app="$work/$name.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out"
lipo -create "$target_dir"/{aarch64,x86_64}-apple-darwin/release/space-cleaner \
    -output "$app/Contents/MacOS/space-cleaner"
chmod 755 "$app/Contents/MacOS/space-cleaner"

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
  <key>LSMinimumSystemVersion</key><string>$min_version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSDesktopFolderUsageDescription</key><string>Для анализа размера файлов на Рабочем столе и очистки по вашему выбору.</string>
  <key>NSDocumentsFolderUsageDescription</key><string>Для анализа размера документов и очистки по вашему выбору.</string>
  <key>NSDownloadsFolderUsageDescription</key><string>Для анализа размера загрузок и очистки по вашему выбору.</string>
  <key>NSRemovableVolumesUsageDescription</key><string>Для анализа подключённого диска и очистки по вашему выбору.</string>
</dict>
</plist>
PLIST
codesign --force --sign - --timestamp=none "$app"
ditto -c -k --keepParent "$app" "$work/$archive"

# Verify what the user will extract, including both slices and executable mode.
ditto -x -k "$work/$archive" "$work/check"
extracted="$work/check/$name.app"
executable="$extracted/Contents/MacOS/space-cleaner"
test -x "$executable"
test -s "$extracted/Contents/Resources/SpaceCleaner.icns"
plutil -lint "$extracted/Contents/Info.plist"
lipo "$executable" -verify_arch arm64 x86_64
codesign --verify --strict --all-architectures "$extracted"

mv -f "$work/$archive" "$out/$archive"
echo "Готово — $out/$archive"
