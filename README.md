# pxcheck

找出資料夾中重複或相似圖片的桌面應用程式，使用 Rust + [GPUI](https://gpui.rs) 開發。

## 功能

目前完成比對核心、命令列工具、GUI 的比對與保留／刪除操作，以及雜湊快取、設定、快捷鍵等改進（M4）。

- 選擇資料夾後掃描其中的圖片（可包含子資料夾）
- 找出內容完全相同的檔案（檔案雜湊）
- 找出視覺上相似的圖片（感知雜湊，預設 pHash，演算法可替換），可調整相似度門檻
- 依群組顯示疑似重複的圖片，每張圖提供「保留／刪除」按鈕；每組可「只保留建議的」或「全部保留」；內容完全相同的群組可以一鍵處理
- 群組可依種類、可釋放的空間、張數、路徑排序
- 在程式內預覽大圖，並可直接標記保留／刪除
- 確認後把標記刪除的檔案移到資源回收筒，或移到資料夾中的 `_duplicates`，不會永久刪除；移動前確認檔案沒有變動、同組要保留的檔案還在
- 可以在程式內復原上一次的移動
- 每個移動與復原的檔案都寫入操作記錄（Windows 上為 `%LOCALAPPDATA%\pxcheck\actions.log`）
- 雜湊快取：大小與修改時間沒變的圖片不重新讀檔，重新掃描同一資料夾明顯變快
- 記住設定與上次的資料夾；鍵盤快捷鍵（按 F1 查看）

## 平台

先以 Windows 為主要開發平台，之後支援 macOS 與 Linux。

## 建置與執行

需要 Rust 1.96 以上。Windows 上需要 MSVC 工具鏈（Visual Studio Build Tools）與 Windows SDK。

```sh
cargo run -p pxcheck            # GUI
cargo run -p pxcheck-cli -- <資料夾>   # 命令列，驗證比對核心用
cargo test --workspace
```

### 命令列工具

```sh
pxcheck-cli [選項] <資料夾>
      --hasher <名稱>  感知雜湊演算法：phash（預設，門檻 10）、dhash（門檻 12）
  -t, --threshold <N>  相似門檻：雜湊最多差幾位元算相似（預設依演算法而定）
      --top-level      只掃描第一層，不含子資料夾
      --cache <檔案>   使用並更新雜湊快取：大小與修改時間沒變的圖片不重新讀檔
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
