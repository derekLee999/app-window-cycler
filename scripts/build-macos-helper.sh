#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/.." && pwd)"
manifest_path="$repo_root/native/macos-helper/Cargo.toml"
aarch64_binary="$repo_root/native/macos-helper/target/aarch64-apple-darwin/release/app-window-cycler-helper"
x86_64_binary="$repo_root/native/macos-helper/target/x86_64-apple-darwin/release/app-window-cycler-helper"
asset_path="$repo_root/assets/app-window-cycler"
checksum_path="$repo_root/native/macos-helper/app-window-cycler.sha256"

for path in "$manifest_path" "$asset_path" "$checksum_path"; do
  case "$path" in
    "$repo_root"/*) ;;
    *) echo "Resolved path escaped the repository: $path" >&2; exit 1 ;;
  esac
done

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "The macOS helper can only be built on macOS." >&2
  exit 1
fi

rustup target add aarch64-apple-darwin x86_64-apple-darwin

cargo build --locked --release --manifest-path "$manifest_path" --target aarch64-apple-darwin
cargo build --locked --release --manifest-path "$manifest_path" --target x86_64-apple-darwin

lipo -create -output "$asset_path" "$aarch64_binary" "$x86_64_binary"
chmod +x "$asset_path"

hash="$(shasum -a 256 "$asset_path" | awk '{print $1}')"
printf '%s  assets/app-window-cycler\n' "$hash" > "$checksum_path"

echo "Built assets/app-window-cycler"
echo "SHA-256: $hash"
