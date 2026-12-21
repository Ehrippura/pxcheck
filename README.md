# pxcheck

找出資料夾中重複或相似圖片的桌面應用程式，使用 Rust + [GPUI](https://gpui.rs) 開發。

## 功能

目前完成比對核心、命令列工具、GUI 的比對與保留／刪除操作，以及雜湊快取、設定、快捷鍵等改進（M4）。M5（跨平台）進行中：macOS 已實機驗證，Linux 與 Windows 等 CI 執行後確認。

- 選擇資料夾後掃描其中的圖片（可包含子資料夾）
- 找出內容完全相同的檔案（檔案雜湊）
- 找出視覺上相似的圖片（感知雜湊，預設 pHash，演算法可替換），可調整相似度門檻
- 也比對顏色分布：構圖相同但換了配色的圖不會被當成重複
- 找得到像素被旋轉、鏡像過的複本，並說明是哪個方向的版本
- 依群組顯示疑似重複的圖片，每張圖提供「保留／刪除」按鈕；每組可「只保留建議的」或「全部保留」；內容完全相同的群組可以一鍵處理
- 群組可依種類、可釋放的空間、張數、路徑排序
- 在程式內預覽大圖，並可直接標記保留／刪除
- 確認後把標記刪除的檔案移到資源回收筒（macOS、Linux 為垃圾桶），或移到資料夾中的 `_duplicates`，不會永久刪除；移動前確認檔案沒有變動、同組要保留的檔案還在
- 可以在程式內復原上一次的移動（macOS 無法在程式內從垃圾桶復原，要在 Finder 的垃圾桶中「還原」）
- 每個移動與復原的檔案都寫入操作記錄（位置見下面的「資料存放位置」）
- 雜湊快取：大小與修改時間沒變的圖片不重新讀檔，重新掃描同一資料夾明顯變快
- 記住設定與上次的資料夾；鍵盤快捷鍵（按 F1 查看）
- 介面支援繁體中文（預設）、英文、日文，在工具列的語言選單中切換；命令列工具以 `--lang` 指定

## 平台

Windows、macOS 15 以上（Apple Silicon）、Linux。GitHub Actions 在三個平台上檢查、測試並打包（`.github/workflows/ci.yml`）。

### 資料存放位置

| | Windows | macOS | Linux |
|---|---|---|---|
| 設定 `settings.json` | `%APPDATA%\pxcheck\` | `~/Library/Application Support/pxcheck/` | `~/.config/pxcheck/` |
| 操作記錄 `actions.log` | `%LOCALAPPDATA%\pxcheck\` | `~/Library/Application Support/pxcheck/` | `~/.local/share/pxcheck/` |
| 雜湊快取 `cache/` | `%LOCALAPPDATA%\pxcheck\` | `~/Library/Caches/pxcheck/` | `~/.cache/pxcheck/` |

Linux 的位置依 `XDG_CONFIG_HOME`、`XDG_DATA_HOME`、`XDG_CACHE_HOME` 而定。

## 建置與執行

需要 Rust 1.96 以上。
- Windows：MSVC 工具鏈（Visual Studio Build Tools）與 Windows SDK。
- macOS：Xcode 或 Command Line Tools。
- Linux（Debian／Ubuntu）：`sudo apt install pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev libvulkan1`，執行時需要支援 Vulkan 的顯示驅動。

```sh
cargo run -p pxcheck            # GUI
cargo run -p pxcheck-cli -- <資料夾>   # 命令列，驗證比對核心用
cargo test --workspace
```

### 打包

```sh
packaging/package.sh   # 建置 release 版，輸出到 dist/
```

- Windows（在 Git Bash 中執行）：`pxcheck-<版本>-windows-x86_64.zip`
- macOS：`pxcheck-<版本>-macos-arm64.zip`，內含 `pxcheck.app` 與 `pxcheck-cli`。需要 Xcode 26 以上：圖示以 Xcode 的 `actool` 編譯，只有 Command Line Tools 時無法打包
- Linux：`pxcheck-<版本>-linux-x86_64.tar.gz`，內含 `pxcheck`、`pxcheck-cli`、`pxcheck.desktop` 與 `pxcheck.png`。`pxcheck` 放到 `PATH` 中的資料夾後，以下面的指令加入應用程式選單：

  ```sh
  install -Dm644 pxcheck.desktop ~/.local/share/applications/pxcheck.desktop
  install -Dm644 pxcheck.png ~/.local/share/icons/hicolor/512x512/apps/pxcheck.png
  ```

圖示的主圖是 `packaging/icon/pxcheck.png`（1024×1024、透明背景）。換圖後執行 `cargo run -p pxcheck-icons`，重新產生 Windows、Linux 的圖示檔與 macOS Icon Composer 文件中的圖層，再一起提交。macOS 的背景色（亮色白、暗色黑灰）寫在 `packaging/macos/AppIcon.icon/icon.json`。

macOS 的 `pxcheck.app` 沒有以開發者憑證簽署，從網路下載後第一次開啟會顯示「未打開「pxcheck」」，只有「完成」與「丟到垃圾桶」兩個按鈕。按「完成」後，到「系統設定 › 隱私權與安全性」的「安全性」中按「強制打開」；或解壓後執行下面的指令移除下載標記，之後就能直接開啟：

```sh
xattr -dr com.apple.quarantine pxcheck.app
```

### 命令列工具

```sh
pxcheck-cli [選項] <資料夾>
      --hasher <名稱>  感知雜湊演算法：phash（預設，門檻 10）、dhash（門檻 12）
  -t, --threshold <N>  相似門檻：雜湊最多差幾位元算相似（預設依演算法而定）
      --top-level      只掃描第一層，不含子資料夾
      --cache <檔案>   使用並更新雜湊快取：大小與修改時間沒變的圖片不重新讀檔
      --lang <語言>    顯示的語言：zh-TW（預設）、en、ja
```

輸出範例：

```
資料夾：F:\Photos（含子資料夾，phash 門檻 10）
共 29 張圖片，找到 5 組疑似重複

[1] 相似 · 3 張
  ★ 3840×2400 · 1.0 MB · img30.jpg（建議保留）
    3840×2400 · 1.0 MB · img30 - 複製.jpg（完全相同）
    1536×960 · 63.2 KB · img30_縮小.jpg（相似度 100%，距離 0）
```

產生手動測試用的範例圖片（每組含原圖、複本、縮小、重新壓縮、調亮、EXIF 轉向等版本）：

```sh
cargo run -p pxcheck-core --example make_samples -- <資料夾> [組數]
```

| Crate | 路徑 | 說明 |
|---|---|---|
| `pxcheck-core` | `crates/core` | 掃描、雜湊、分組，不依賴 GUI |
| `pxcheck-cli` | `crates/cli` | 命令列工具 |
| `pxcheck` | `crates/app` | GPUI 主程式 |

## 開發

詳細規劃見 [docs/PLAN.md](docs/PLAN.md)。
