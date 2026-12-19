#!/usr/bin/env bash
# 建置 release 版，打包成目前平台發佈用的檔案，放在 dist/：
#   macOS：  pxcheck-<版本>-macos-<架構>.zip     pxcheck.app 與 pxcheck-cli
#   Linux：  pxcheck-<版本>-linux-<架構>.tar.gz  pxcheck、pxcheck-cli、pxcheck.desktop
#   Windows：pxcheck-<版本>-windows-<架構>.zip   pxcheck.exe、pxcheck-cli.exe（在 Git Bash 中執行）
# 最後一行印出產生的檔案，為相對於 repo 根目錄的路徑。
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

# 最低版本與 packaging/macos/Info.plist 的 LSMinimumSystemVersion 一致
if [ "$(uname -s)" = Darwin ]; then
    export MACOSX_DEPLOYMENT_TARGET=15.0
fi
cargo build --release --locked -p pxcheck -p pxcheck-cli

target="${CARGO_TARGET_DIR:-$root/target}/release"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
arch="$(uname -m)"
case "$(uname -s)" in
    Darwin) platform=macos ;;
    Linux) platform=linux ;;
    MINGW* | MSYS* | CYGWIN*) platform=windows ;;
    *) echo "不支援的平台：$(uname -s)" >&2; exit 1 ;;
esac

name="pxcheck-$version-$platform-$arch"
dist="$root/dist"
work="$dist/$name"
rm -rf "$work"
mkdir -p "$work"

case "$platform" in
    macos)
        app="$work/pxcheck.app"
        mkdir -p "$app/Contents/MacOS"
        cp "$target/pxcheck" "$app/Contents/MacOS/"
        sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
        # 沒有開發者憑證，以 ad-hoc 簽署整個 .app，讓 Info.plist 也包含在簽章中。
        # 下載後第一次開啟會被 Gatekeeper 擋下，見 README。
        codesign --force --sign - "$app"
        cp "$target/pxcheck-cli" "$work/"
        out="$dist/$name.zip"
        rm -f "$out"
        # 不帶延伸屬性，否則 zip 中會多出 ._ 開頭的檔案
        ditto -c -k --norsrc --noextattr --noacl --keepParent "$work" "$out"
        ;;
    linux)
        cp "$target/pxcheck" "$target/pxcheck-cli" packaging/linux/pxcheck.desktop "$work/"
        out="$dist/$name.tar.gz"
        tar -czf "$out" -C "$dist" "$name"
        ;;
    windows)
        cp "$target/pxcheck.exe" "$target/pxcheck-cli.exe" "$work/"
        out="$dist/$name.zip"
        rm -f "$out"
        powershell.exe -NoProfile -Command \
            "Compress-Archive -Path '$(cygpath -w "$work")' -DestinationPath '$(cygpath -w "$out")'"
        ;;
esac

echo "${out#"$root"/}"
