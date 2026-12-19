#!/bin/bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
output_dir="${1:-"$repo_root/dist"}"
app_name="Hushwall"
app_bundle="$output_dir/$app_name.app"
dmg_path="$output_dir/$app_name.dmg"

cd "$repo_root"
cargo build --release -p wallpaper

target_dir="${CARGO_TARGET_DIR:-$repo_root/target}"
binary="$target_dir/release/wallpaper"
if [[ ! -x "$binary" ]]; then
	printf 'Release executable not found: %s\n' "$binary" >&2
	exit 1
fi

mkdir -p "$output_dir"
stage_dir="$(mktemp -d "${TMPDIR:-/tmp}/hushwall-package.XXXXXX")"
trap 'rm -rf "$stage_dir"' EXIT

staged_app="$stage_dir/$app_name.app"
mkdir -p "$staged_app/Contents/MacOS" "$staged_app/Contents/Resources"
cp "$binary" "$staged_app/Contents/MacOS/Hushwall"
cp "$repo_root/packaging/macos/Info.plist" "$staged_app/Contents/Info.plist"
cp "$repo_root/packaging/macos/AppIcon.icns" "$staged_app/Contents/Resources/AppIcon.icns"
chmod 755 "$staged_app/Contents/MacOS/Hushwall"

rm -rf "$app_bundle" "$dmg_path"
ditto "$staged_app" "$app_bundle"
codesign --force --deep --sign - "$app_bundle"
codesign --verify --deep --strict "$app_bundle"

dmg_root="$stage_dir/dmg"
mkdir -p "$dmg_root"
ditto "$app_bundle" "$dmg_root/$app_name.app"
ln -s /Applications "$dmg_root/Applications"
hdiutil create \
	-volname "$app_name" \
	-srcfolder "$dmg_root" \
	-ov \
	-format UDZO \
	"$dmg_path"

printf 'Created %s\nCreated %s\n' "$app_bundle" "$dmg_path"
