#!/usr/bin/env bash
# 建置 release 版，打包成目前平台發佈用的檔案，放在 dist/：
#   macOS：  pxcheck-<版本>-macos-<架構>.zip     pxcheck.app 與 pxcheck-cli
#   Linux：  pxcheck-<版本>-linux-<架構>.tar.gz  pxcheck、pxcheck-cli、pxcheck.desktop、pxcheck.png
#   Windows：pxcheck-<版本>-windows-<架構>.zip   pxcheck.exe（圖示已嵌入）、pxcheck-cli.exe（在 Git Bash 中執行）
# 最後一行印出產生的檔案，為相對於 repo 根目錄的路徑。
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

# 最低版本與 packaging/macos/Info.plist 的 LSMinimumSystemVersion 一致，也決定 actool 產生哪些版本用的圖示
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
        mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
        cp "$target/pxcheck" "$app/Contents/MacOS/"
        sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
        # 圖示：從 Icon Composer 文件產生 Assets.car（macOS 26 起，亮色白底、暗色黑灰底）
        # 與 AppIcon.icns（較早的版本）。需要 Xcode 26 以上，只有 Command Line Tools 時沒有 actool。
        # Info.plist 已寫好 CFBundleIconFile、CFBundleIconName，actool 產生的 plist 片段不需要。
        icon_plist="$dist/$name-icon.plist"
        icon_log="$dist/$name-actool.txt"
        # actool 無法處理時不一定回傳錯誤，也以產生的檔案確認
        if ! xcrun actool packaging/macos/AppIcon.icon --compile "$app/Contents/Resources" \
                --platform macosx --target-device mac --minimum-deployment-target "$MACOSX_DEPLOYMENT_TARGET" \
                --app-icon AppIcon --output-partial-info-plist "$icon_plist" \
                --output-format human-readable-text > "$icon_log" 2>&1 ||
            [ ! -f "$app/Contents/Resources/Assets.car" ] ||
            [ ! -f "$app/Contents/Resources/AppIcon.icns" ]; then
            cat "$icon_log" >&2
            echo "actool 沒有產生 Assets.car 與 AppIcon.icns：需要 Xcode 26 以上（xcode-select -p 應指向 Xcode.app）" >&2
            exit 1
        fi
        rm -f "$icon_plist" "$icon_log"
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
        cp "$target/pxcheck" "$target/pxcheck-cli" packaging/linux/pxcheck.desktop packaging/linux/pxcheck.png "$work/"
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
